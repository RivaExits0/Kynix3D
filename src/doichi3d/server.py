"""Live viewer server: HTTP API + Server-Sent Events for the browser viewer.

Serves a single-page viewer that shows the workspace project sidebar
(live-updating) and a 3D view of the active project. All geometry is
computed on the CPU (headless) and sent to the browser as compact JSON.
"""

from __future__ import annotations

import json
import os
import queue
import threading
import time
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
from pathlib import Path
from typing import Any

from .workspace import (
    create_project, delete_project, duplicate_project, get_active_project,
    list_projects, rename_project, set_active_project, workspace_dir,
)
from .scene import Scene, SCENE_FILE
from .commands import _build_all, _build_model
from .errors import DoichiError

_VIEWER_DIR = Path(__file__).parent / "viewer"
_clients: list[queue.Queue] = []
_clients_lock = threading.Lock()
_server: ThreadingHTTPServer | None = None
_server_thread: threading.Thread | None = None


def _broadcast(event: str, data: dict[str, Any] | None = None) -> None:
    """Push an SSE event to all connected clients."""
    msg = f"event: {event}\n"
    if data is not None:
        msg += f"data: {json.dumps(data)}\n"
    msg += "\n"
    with _clients_lock:
        dead = []
        for q in _clients:
            try:
                q.put_nowait(msg)
            except Exception:
                dead.append(q)
        for q in dead:
            _clients.remove(q)


def _project_state(name: str, ws_dir: Path) -> dict[str, Any] | None:
    """Return the serializable state of a project."""
    scene_path = ws_dir / name / SCENE_FILE
    if not scene_path.is_file():
        return None
    scene = Scene.load(scene_path)
    shapes = _build_all(scene)
    parts = []
    overall_lo = [float("inf"), float("inf"), float("inf")]
    overall_hi = [float("-inf"), float("-inf"), float("-inf")]
    for pname in scene.part_names():
        shape = shapes[pname]
        lo, hi = shape.bbox
        size = [hi[i] - lo[i] for i in range(3)]
        for i in range(3):
            overall_lo[i] = min(overall_lo[i], lo[i])
            overall_hi[i] = max(overall_hi[i], hi[i])
        parts.append({
            "name": pname,
            "size_mm": [round(v, 3) for v in size],
            "volume_mm3": round(shape.volume_mm3, 3),
            "color": scene.parts[pname].color,
        })
    overall_size = [overall_hi[i] - overall_lo[i] for i in range(3)] if parts else [0.0, 0.0, 0.0]
    return {
        "name": scene.name,
        "backend": scene.backend,
        "parts": parts,
        "overall_bbox": {
            "min": [round(v, 3) for v in overall_lo] if parts else [0.0, 0.0, 0.0],
            "max": [round(v, 3) for v in overall_hi] if parts else [0.0, 0.0, 0.0],
            "size_mm": [round(v, 3) for v in overall_size],
        },
        "operations": len(scene.operations),
        "history_index": scene.history_index,
    }


def _mesh_state(name: str, ws_dir: Path) -> dict[str, Any] | None:
    """Return tessellated mesh data for the viewer."""
    scene_path = ws_dir / name / SCENE_FILE
    if not scene_path.is_file():
        return None
    scene = Scene.load(scene_path)
    model = _build_model(scene)
    meshes = []
    for part in model:
        mesh = part.shape.to_mesh(0.1)
        meshes.append({
            "name": part.name,
            "vertices": mesh.vertices.flatten().tolist(),
            "faces": mesh.faces.flatten().tolist(),
            "color": model.color_of(part),
        })
    return {"meshes": meshes}


class _Handler(BaseHTTPRequestHandler):
    """HTTP request handler for the viewer server."""

    def log_message(self, fmt, *args):  # silence default logging
        pass

    def _send_json(self, data: dict[str, Any], status: int = 200) -> None:
        body = json.dumps(data).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _send_file(self, path: Path, content_type: str) -> None:
        if not path.is_file():
            self.send_response(404)
            self.end_headers()
            return
        body = path.read_bytes()
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self) -> None:
        from urllib.parse import urlparse, parse_qs

        parsed = urlparse(self.path)
        path = parsed.path
        qs = parse_qs(parsed.query)
        ws_dir = workspace_dir(qs.get("workspace", [None])[0])

        if path == "/":
            self._send_file(_VIEWER_DIR / "index.html", "text/html")
        elif path == "/viewer.js":
            self._send_file(_VIEWER_DIR / "viewer.js", "application/javascript")
        elif path == "/api/projects":
            projects = list_projects(ws_dir)
            active = get_active_project(ws_dir)
            self._send_json({
                "workspace": str(ws_dir),
                "active": active,
                "projects": projects,
            })
        elif path == "/api/project":
            name = qs.get("name", [None])[0]
            if not name:
                self._send_json({"error": "missing name"}, 400)
                return
            state = _project_state(name, ws_dir)
            if state is None:
                self._send_json({"error": f"project {name} not found"}, 404)
                return
            self._send_json(state)
        elif path == "/api/mesh":
            name = qs.get("name", [None])[0]
            if not name:
                self._send_json({"error": "missing name"}, 400)
                return
            state = _mesh_state(name, ws_dir)
            if state is None:
                self._send_json({"error": f"project {name} not found"}, 404)
                return
            self._send_json(state)
        elif path == "/api/events":
            # Server-Sent Events
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.send_header("Connection", "keep-alive")
            self.end_headers()
            q: queue.Queue = queue.Queue()
            with _clients_lock:
                _clients.append(q)
            try:
                self.wfile.write(b": connected\n\n")
                while True:
                    try:
                        msg = q.get(timeout=30)
                        self.wfile.write(msg.encode("utf-8"))
                        self.wfile.flush()
                    except queue.Empty:
                        self.wfile.write(b": ping\n\n")
                        self.wfile.flush()
            except (BrokenPipeError, ConnectionResetError):
                pass
            finally:
                with _clients_lock:
                    if q in _clients:
                        _clients.remove(q)
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self) -> None:
        from urllib.parse import urlparse, parse_qs

        parsed = urlparse(self.path)
        path = parsed.path
        ws_dir = workspace_dir(parse_qs(parsed.query).get("workspace", [None])[0])

        length = int(self.headers.get("Content-Length", 0))
        body = self.rfile.read(length)
        try:
            data = json.loads(body) if body else {}
        except json.JSONDecodeError:
            data = {}

        try:
            if path == "/api/project/create":
                name = data["name"]
                backend = data.get("backend", "auto")
                create_project(name, ws_dir, backend)
                set_active_project(name, ws_dir)
                _broadcast("project_created", {
                    "name": name,
                    "path": str(ws_dir / name),
                })
                self._send_json({"ok": True, "name": name})
            elif path == "/api/project/use":
                set_active_project(data["name"], ws_dir)
                _broadcast("active_changed", {"name": data["name"]})
                self._send_json({"ok": True})
            elif path == "/api/project/rename":
                rename_project(data["old"], data["new"], ws_dir)
                _broadcast("project_renamed", {
                    "old": data["old"], "new": data["new"],
                })
                self._send_json({"ok": True})
            elif path == "/api/project/duplicate":
                duplicate_project(data["old"], data["new"], ws_dir)
                _broadcast("project_created", {
                    "name": data["new"],
                    "path": str(ws_dir / data["new"]),
                })
                self._send_json({"ok": True})
            elif path == "/api/project/delete":
                delete_project(data["name"], ws_dir, yes=True)
                _broadcast("project_deleted", {"name": data["name"]})
                self._send_json({"ok": True})
            else:
                self._send_json({"error": "unknown endpoint"}, 404)
        except DoichiError as exc:
            self._send_json({"error": str(exc)}, 400)


def start_server(args) -> int:
    """Start the viewer server. Returns 0 on success."""
    global _server, _server_thread

    ws_dir = workspace_dir(args.workspace)
    ws_dir.mkdir(parents=True, exist_ok=True)

    host = args.host
    port = args.port

    # Find a free port if busy
    import socket
    while True:
        try:
            # SSE keeps one request open; a threaded server is required so API
            # calls and mesh loading can continue while the browser is connected.
            _server = ThreadingHTTPServer((host, port), _Handler)
            break
        except OSError:
            port += 1
            print(f"port {port - 1} busy, trying {port}")

    url = f"http://{host}:{port}/"
    print(f"Doichi3D viewer server running at {url}")
    print(f"workspace: {ws_dir}")

    if args.status or args.status_json:
        status = {"url": url, "workspace": str(ws_dir), "port": port}
        if args.status_json:
            print(json.dumps(status))
        else:
            print(json.dumps(status, indent=2))
        return 0

    if args.background:
        _server_thread = threading.Thread(
            target=_server.serve_forever, daemon=True
        )
        _server_thread.start()
        print(f"server started in background (PID {os.getpid()})")
        if args.open:
            import webbrowser
            webbrowser.open(url)
        return 0

    # Blocking mode
    try:
        _server.serve_forever()
    except KeyboardInterrupt:
        pass
    _server.server_close()
    return 0


def stop_server() -> int:
    """Stop the background server."""
    global _server, _server_thread
    if _server is None:
        print("no server running")
        return 0
    _server.shutdown()
    _server.server_close()
    _server = None
    print("server stopped")
    return 0
