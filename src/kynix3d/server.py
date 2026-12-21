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
from .errors import KynixError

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


def _safe_scene_path(name: str, ws_dir: Path) -> Path | None:
    """Resolve ws_dir/<name>/scene.json, rejecting traversal in ``name``."""
    try:
        from .workspace import _validate_name
        _validate_name(name)
    except KynixError:
        return None
    base = ws_dir.resolve()
    scene_path = (base / name / SCENE_FILE).resolve()
    if scene_path.parent.parent != base:
        return None
    return scene_path


def _project_state(name: str, ws_dir: Path) -> dict[str, Any] | None:
    """Return the serializable state of a project."""
    scene_path = _safe_scene_path(name, ws_dir)
    if scene_path is None:
        return None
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
    scene_path = _safe_scene_path(name, ws_dir)
    if scene_path is None:
        return None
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
        except KynixError as exc:
            self._send_json({"error": str(exc)}, 400)
        except KeyError as exc:
            self._send_json({"error": f"missing field: {exc}"}, 400)


def _pidfile(ws_dir: Path) -> Path:
    return ws_dir / ".kynix-server.pid"


def _read_pidfile(ws_dir: Path) -> dict[str, Any] | None:
    path = _pidfile(ws_dir)
    if not path.is_file():
        return None
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
        return {"pid": int(lines[0]), "port": int(lines[1]),
                "host": lines[2] if len(lines) > 2 else "127.0.0.1"}
    except (ValueError, IndexError, OSError):
        return None


def _pid_alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except (OSError, ProcessLookupError):
        return False


def _server_status(ws_dir: Path, default_host: str, default_port: int) -> dict[str, Any]:
    info = _read_pidfile(ws_dir)
    if info and _pid_alive(info["pid"]):
        return {"running": True, "pid": info["pid"],
                "host": info["host"], "port": info["port"],
                "url": f"http://{info['host']}:{info['port']}/",
                "workspace": str(ws_dir)}
    return {"running": False, "pid": None, "host": default_host,
            "port": default_port,
            "url": f"http://{default_host}:{default_port}/",
            "workspace": str(ws_dir)}


def start_server(args) -> int:
    """Start the viewer server. Returns 0 on success.

    Modes: foreground (blocking), ``--background`` (detached child process,
    pid recorded in the workspace), ``--status/--status-json`` and ``--stop``
    (both answered from the pidfile without binding a socket).
    """
    global _server, _server_thread

    ws_dir = workspace_dir(args.workspace)
    ws_dir.mkdir(parents=True, exist_ok=True)
    host = args.host
    port = args.port

    if getattr(args, "stop", False):
        return stop_server(ws_dir)
    if getattr(args, "status", False) or getattr(args, "status_json", False):
        status = _server_status(ws_dir, host, port)
        print(json.dumps(status) if args.status_json
              else json.dumps(status, indent=2))
        return 0

    if getattr(args, "background", False):
        # A daemon thread would die with this process; spawn a detached
        # child running the same CLI in foreground mode instead.
        import subprocess
        import sys

        log_path = ws_dir / ".kynix-server.log"
        log = open(log_path, "ab")
        child = subprocess.Popen(
            [sys.executable, "-m", "kynix3d.cli", "serve",
             "--host", str(host), "--port", str(port),
             "--workspace", str(ws_dir)],
            stdout=log, stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL, start_new_session=True,
        )
        print(f"server started in background (PID {child.pid})")
        print(f"url: http://{host}:{port}/ (may differ if the port was busy; see log)")
        print(f"log: {log_path}")
        if getattr(args, "open", False):
            import webbrowser
            webbrowser.open(f"http://{host}:{port}/")
        return 0

    # Find a free port if busy
    while True:
        try:
            # SSE keeps one request open; a threaded server is required so API
            # calls and mesh loading can continue while the browser is connected.
            _server = ThreadingHTTPServer((host, port), _Handler)
            break
        except OSError:
            port += 1
            print(f"port {port - 1} busy, trying {port}")

    _pidfile(ws_dir).write_text(f"{os.getpid()}\n{port}\n{host}\n", encoding="utf-8")
    url = f"http://{host}:{port}/"
    print(f"Kynix3D viewer server running at {url}")
    print(f"workspace: {ws_dir}")
    if getattr(args, "open", False):
        import webbrowser
        webbrowser.open(url)
    try:
        _server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        _server.server_close()
        info = _read_pidfile(ws_dir)
        if info and info["pid"] == os.getpid():
            _pidfile(ws_dir).unlink(missing_ok=True)
    return 0


def stop_server(ws_dir: Path | None = None) -> int:
    """Stop the background viewer server recorded in the workspace pidfile."""
    global _server
    ws = Path(ws_dir) if ws_dir is not None else workspace_dir()
    info = _read_pidfile(ws)
    if info and _pid_alive(info["pid"]):
        import signal

        os.kill(info["pid"], signal.SIGTERM)
        print(f"stopped viewer server (PID {info['pid']})")
    elif _server is not None:  # same-process server (embedded use)
        _server.shutdown()
        _server.server_close()
        _server = None
        print("server stopped")
        return 0
    else:
        print("no server running")
    _pidfile(ws).unlink(missing_ok=True)
    return 0
