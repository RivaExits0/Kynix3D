"""Workspace management: projects, active project, atomic scene writes,
file locking, and the live viewer server.
"""

from __future__ import annotations

import fcntl
import json
import os
from pathlib import Path
from typing import Any

from .errors import KynixError
from .scene import Scene, SCENE_FILE

DEFAULT_WORKSPACE = "./kynix_projects"
VALID_NAME_CHARS = set(
    "abcdefghijklmnopqrstuvwxyz"
    "ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    "0123456789-_"
)


def workspace_dir(override: str | None = None) -> Path:
    """Resolve the workspace directory."""
    if override:
        return Path(override)
    env = os.environ.get("KYNIX3D_WORKSPACE")
    if env:
        return Path(env)
    return Path(DEFAULT_WORKSPACE)


def _validate_name(name: str) -> None:
    if not name or not name.strip():
        raise KynixError("project name must not be empty")
    if ".." in name or "/" in name or "\\" in name:
        raise KynixError(
            f"invalid project name {name!r}: no path separators or '..' allowed"
        )
    # Allow non-ASCII letters/digits but block path tricks
    for ch in name:
        if ch in VALID_NAME_CHARS:
            continue
        if ch.isalnum():  # non-ASCII letters/digits OK
            continue
        if ch in ("-", "_", " "):
            continue
        raise KynixError(
            f"invalid project name {name!r}: use letters, digits, '-', '_' "
            f"or spaces"
        )


def list_projects(ws: str | Path | None = None) -> list[dict[str, Any]]:
    """List all projects in the workspace with metadata."""
    wd = workspace_dir(ws)
    if not wd.is_dir():
        return []
    projects = []
    for entry in sorted(wd.iterdir()):
        if not entry.is_dir():
            continue
        scene_path = entry / SCENE_FILE
        if not scene_path.is_file():
            continue
        try:
            scene = Scene.load(scene_path)
            stat = scene_path.stat()
            projects.append({
                "name": entry.name,
                "path": str(entry),
                "scene": scene.name,
                "backend": scene.backend,
                "parts": len(scene.parts),
                "operations": len(scene.operations),
                "history_index": scene.history_index,
                "modified": stat.st_mtime,
            })
        except Exception:
            # Corrupted scene - still list it
            stat = scene_path.stat()
            projects.append({
                "name": entry.name,
                "path": str(entry),
                "scene": entry.name,
                "backend": "unknown",
                "parts": 0,
                "operations": 0,
                "history_index": 0,
                "modified": stat.st_mtime,
            })
    return projects


def active_project_file(ws: str | Path | None = None) -> Path:
    """Path to the active project marker file."""
    return workspace_dir(ws) / ".active"


def get_active_project(ws: str | Path | None = None) -> str | None:
    """Read the active project name from the marker file."""
    marker = active_project_file(ws)
    if not marker.is_file():
        return None
    return marker.read_text(encoding="utf-8").strip() or None


def set_active_project(name: str, ws: str | Path | None = None) -> None:
    """Set the active project."""
    wd = workspace_dir(ws)
    wd.mkdir(parents=True, exist_ok=True)
    marker = active_project_file(ws)
    marker.write_text(name + "\n", encoding="utf-8")


def _project_dir(ws: str | Path | None, name: str) -> Path:
    """Resolve ``workspace/<name>`` with name validation + containment.

    Every project operation goes through here so a name like ``../x`` can
    never escape the workspace (delete/rename included).
    """
    _validate_name(name)
    wd = workspace_dir(ws).resolve()
    target = (wd / name).resolve()
    if target.parent != wd:
        raise KynixError(f"invalid project name {name!r}: escapes the workspace")
    return target


def create_project(
    name: str, ws: str | Path | None = None, backend: str = "auto"
) -> Path:
    """Create a new project folder with scene.json."""
    _validate_name(name)
    wd = workspace_dir(ws)
    wd.mkdir(parents=True, exist_ok=True)
    target = _project_dir(ws, name)
    if target.exists() and any(target.iterdir()):
        raise KynixError(
            f"project {name!r} already exists in {wd}; pick another name"
        )
    target.mkdir(parents=True, exist_ok=True)
    scene = Scene(name=name, backend=backend)
    scene.save(target / SCENE_FILE)  # atomic (temp file + os.replace)
    return target


def delete_project(name: str, ws: str | Path | None = None, yes: bool = False) -> None:
    """Delete a project folder."""
    if not yes:
        raise KynixError("use --yes to confirm project deletion")
    wd = workspace_dir(ws)
    target = _project_dir(ws, name)
    if not target.is_dir():
        raise KynixError(f"project {name!r} not found in {wd}")
    import shutil
    shutil.rmtree(target)
    # Clear active if it was this project
    active = get_active_project(ws)
    if active == name:
        marker = active_project_file(ws)
        if marker.is_file():
            marker.unlink()


def rename_project(old: str, new: str, ws: str | Path | None = None) -> None:
    """Rename a project."""
    _validate_name(new)
    wd = workspace_dir(ws)
    src = _project_dir(ws, old)
    dst = _project_dir(ws, new)
    if not src.is_dir():
        raise KynixError(f"project {old!r} not found in {wd}")
    if dst.exists():
        raise KynixError(f"project {new!r} already exists")
    src.rename(dst)
    active = get_active_project(ws)
    if active == old:
        set_active_project(new, ws)


def duplicate_project(old: str, new: str, ws: str | Path | None = None) -> None:
    """Duplicate a project."""
    _validate_name(new)
    wd = workspace_dir(ws)
    src = _project_dir(ws, old)
    dst = _project_dir(ws, new)
    if not src.is_dir():
        raise KynixError(f"project {old!r} not found in {wd}")
    if dst.exists():
        raise KynixError(f"project {new!r} already exists")
    import shutil
    shutil.copytree(src, dst)
    # Reset scene name in the copy
    scene_path = dst / SCENE_FILE
    if scene_path.is_file():
        scene = Scene.load(scene_path)
        scene.name = new
        scene.save(scene_path)


class FileLock:
    """Simple file lock using fcntl.flock."""

    def __init__(self, path: str | Path):
        self.path = Path(path)
        self._fd: int | None = None

    def __enter__(self):
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self._fd = os.open(self.path, os.O_CREAT | os.O_RDWR, 0o644)
        try:
            fcntl.flock(self._fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            os.close(self._fd)
            self._fd = None
            raise KynixError(
                f"could not acquire lock on {self.path}; another process "
                f"may be using the workspace"
            )
        return self

    def __exit__(self, *args):
        if self._fd is not None:
            try:
                fcntl.flock(self._fd, fcntl.LOCK_UN)
            finally:
                os.close(self._fd)
                self._fd = None
