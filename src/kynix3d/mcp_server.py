"""Kynix3D MCP server: agent-first tools over a confined workspace.

Architecture (inspired by the MIT-licensed openscad-mcp project, written
fresh against Kynix3D's own scene.json operation-log model):

* **Pure helpers first.** Every tool's logic is a plain function taking an
  :class:`~kynix3d.agent_workspace.AgentWorkspace` and returning a
  JSON-serializable dict with ``ok`` / ``error`` structured results. These
  helpers need no MCP SDK and are unit-tested directly.
* **Thin MCP adapter.** ``create_server()`` registers the helpers as MCP
  tools (``kynix_create``, ``kynix_read``, ...) with tool annotations.
  The ``mcp`` package is imported lazily inside ``create_server`` and is
  an optional dependency (``pip install 'kynix3d[mcp]'``); both the MCP
  v1 ``FastMCP`` API and the v2 ``MCPServer`` rename are supported.
* **Confined workspace.** All paths are relative to one workspace root,
  enforced by AgentWorkspace (no absolute paths, no traversal), writes are
  atomic, edits are exact-snippet with etag optimistic concurrency.
* **Dependency-aware render cache.** Preview renders are cached under
  ``.kynix_cache/renders/`` keyed by the scene *content hash* plus every
  render parameter, so any scene edit automatically invalidates entries.

Tools: kynix_create, kynix_read, kynix_edit, kynix_list_files,
kynix_check, kynix_get_info, kynix_measure, kynix_preview, kynix_export,
kynix_interference, kynix_section, kynix_mass_properties,
kynix_print_report, kynix_clear_cache, plus semantic scene editing
(kynix_add_part, kynix_move_part, kynix_rotate_part, kynix_scale_part,
kynix_delete_part, kynix_rename_part, kynix_set_color, kynix_boolean,
kynix_undo, kynix_redo, kynix_distance) and animation
(kynix_keyframe, kynix_export_animation, preview ``frame=``).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import sys
from pathlib import Path
from typing import Any

from .agent_workspace import (
    MAX_FILE_BYTES,
    AgentWorkspace,
    AgentWorkspaceError,
    sha256_hex,
)
from .errors import KynixError
from .scene import SCENE_FILE, Scene

CACHE_DIRNAME = ".kynix_cache"
_EXPORT_FORMATS = ("stl", "step", "stp", "glb", "obj", "3mf")


# --------------------------------------------------------------------------
# structured results / errors
# --------------------------------------------------------------------------

def _ok(**data: Any) -> dict:
    return {"ok": True, "error": None, **data}


def _err(code: str, message: str) -> dict:
    return {"ok": False, "error": {"code": code, "message": message}}


def _from_exception(exc: Exception) -> dict:
    if isinstance(exc, AgentWorkspaceError):
        return _err(exc.code, exc.message)
    if isinstance(exc, KynixError):
        return _err("kynix_error", str(exc))
    return _err("internal_error", f"{type(exc).__name__}: {exc}")


def _round3(values) -> list[float]:
    return [round(float(v), 4) for v in values]


# --------------------------------------------------------------------------
# render cache (dependency-aware: key includes scene content hash)
# --------------------------------------------------------------------------

class RenderCache:
    """Content-addressed PNG cache for preview renders."""

    def __init__(self, workspace_root: str | Path):
        self.dir = Path(workspace_root) / CACHE_DIRNAME / "renders"

    def key_for(self, scene_content: bytes, params: dict[str, Any]) -> str:
        h = hashlib.sha256()
        h.update(scene_content)
        h.update(json.dumps(params, sort_keys=True, default=str).encode("utf-8"))
        return h.hexdigest()

    def get(self, key: str) -> Path | None:
        p = self.dir / f"{key}.png"
        return p if p.is_file() and p.stat().st_size > 0 else None

    def put(self, key: str, rendered: Path) -> Path:
        self.dir.mkdir(parents=True, exist_ok=True)
        dest = self.dir / f"{key}.png"
        shutil.copyfile(rendered, dest)
        return dest

    def clear(self) -> int:
        if not self.dir.is_dir():
            return 0
        removed = 0
        for p in self.dir.glob("*.png"):
            p.unlink()
            removed += 1
        return removed

    def stats(self) -> dict:
        files = list(self.dir.glob("*.png")) if self.dir.is_dir() else []
        return {
            "entries": len(files),
            "bytes": sum(p.stat().st_size for p in files),
            "dir": CACHE_DIRNAME + "/renders",
        }


# --------------------------------------------------------------------------
# file tools
# --------------------------------------------------------------------------

def create_file(ws: AgentWorkspace, path: str, content: str,
                expected_etag: str | None = None) -> dict:
    try:
        r = ws.create(path, content, expected_etag=expected_etag)
        return _ok(path=r.path, etag=r.etag, size_bytes=r.size_bytes, created=r.created)
    except Exception as exc:  # structured errors for agents
        return _from_exception(exc)


def read_file(ws: AgentWorkspace, path: str) -> dict:
    try:
        r = ws.read(path)
        return _ok(path=r.path, content=r.content, etag=r.etag, size_bytes=r.size_bytes)
    except Exception as exc:
        return _from_exception(exc)


def edit_file(ws: AgentWorkspace, path: str, old_string: str, new_string: str,
              expected_etag: str | None = None, replace_all: bool = False) -> dict:
    try:
        r = ws.edit(path, old_string, new_string,
                    expected_etag=expected_etag, replace_all=replace_all)
        return _ok(path=r.path, etag=r.etag, size_bytes=r.size_bytes)
    except Exception as exc:
        return _from_exception(exc)


def list_files(ws: AgentWorkspace, prefix: str = "") -> dict:
    try:
        return _ok(files=ws.list_files(prefix))
    except Exception as exc:
        return _from_exception(exc)


def clear_cache(ws: AgentWorkspace, cache: RenderCache) -> dict:
    try:
        removed = cache.clear()
        return _ok(removed=removed, cache=cache.stats())
    except Exception as exc:
        return _from_exception(exc)


# --------------------------------------------------------------------------
# semantic scene editing (transactional: trial-build before save)
# --------------------------------------------------------------------------

_PRIMITIVE_PARAMS: dict[str, list[str]] = {
    "cube": ["size"], "box": ["size"],
    "cylinder": ["radius", "height"],
    "sphere": ["radius"],
    "cone": ["radius_bottom", "radius_top", "height"],
    "torus": ["major_radius", "minor_radius"],
    "polygon": ["points", "height"],
    "wedge": ["length", "width", "height"],
    "pipe": ["outer_radius", "inner_radius", "height"],
    "revolve": ["points"],
}


def _require_part(scene: Scene, name: str) -> None:
    if name not in scene.parts:
        raise KynixError(
            f"unknown part {name!r}; existing parts: {scene.part_names()}"
        )


def _mutate_scene(ws: AgentWorkspace, path: str, mutate) -> dict:
    """Load scene, apply ``mutate(scene)``, trial-build, then save atomically.

    On any error the file on disk is untouched (the mutation only ever
    reaches disk through the final atomic save).
    """
    try:
        scene, sabs, rel, _etag, _raw = _load_scene(ws, path)
        mutate(scene)
        scene.history_index = len(scene.operations)
        shapes = scene.build_shapes()  # trial build: fail before saving
        scene.save(sabs)
        parts = []
        for name in scene.part_names():
            shape = shapes.get(name)
            if shape is None:
                continue
            parts.append({
                "name": name,
                "size_mm": _round3(shape.size),
                "volume_mm3": round(float(shape.volume_mm3), 4),
            })
        return _ok(path=rel, scene_revision=scene.revision,
                   parts=parts, part_names=scene.part_names())
    except Exception as exc:
        return _from_exception(exc)


def add_part(ws: AgentWorkspace, path: str, name: str, primitive: str,
             params: dict | None = None, color: str | None = None) -> dict:
    """Add a primitive part to a scene (params per primitive, see hints)."""
    def mutate(scene: Scene) -> None:
        prim = "cube" if primitive == "box" else primitive
        if prim not in _PRIMITIVE_PARAMS:
            raise KynixError(
                f"unknown primitive {primitive!r}; use one of "
                f"{sorted(set(_PRIMITIVE_PARAMS))}"
            )
        if scene.has_part(name):
            raise KynixError(
                f"duplicate part name {name!r}; existing parts: {scene.part_names()}"
            )
        p = dict(params or {})
        missing = [k for k in _PRIMITIVE_PARAMS[prim] if k not in p]
        if missing:
            raise KynixError(
                f"primitive {prim!r} needs params {missing}; "
                f"full param set: {_PRIMITIVE_PARAMS[prim]} "
                "(plus optional 'at': [x,y,z] center offset in mm)"
            )
        scene.operations.append({
            "op": "add", "primitive": prim, "name": name,
            "params": p, "color": color,
        })
    return _mutate_scene(ws, path, mutate)


def move_part(ws: AgentWorkspace, path: str, name: str, by: list) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, name)
        if len(by) != 3:
            raise KynixError(f"'by' must be [dx, dy, dz], got {by!r}")
        scene.operations.append(
            {"op": "move", "name": name, "by": [float(v) for v in by]})
    return _mutate_scene(ws, path, mutate)


def rotate_part(ws: AgentWorkspace, path: str, name: str, axis: str = "Z",
                deg: float = 0.0, pivot: list | None = None) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, name)
        if str(axis).upper() not in ("X", "Y", "Z"):
            raise KynixError(f"unknown axis {axis!r}; use 'X', 'Y' or 'Z'")
        scene.operations.append({
            "op": "rotate", "name": name, "axis": str(axis).upper(),
            "deg": float(deg),
            "pivot": [float(v) for v in pivot] if pivot else None,
        })
    return _mutate_scene(ws, path, mutate)


def scale_part(ws: AgentWorkspace, path: str, name: str, factor: float,
               pivot: list | None = None) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, name)
        if float(factor) <= 0:
            raise KynixError(f"scale factor must be > 0, got {factor}")
        scene.operations.append({
            "op": "scale", "name": name, "factor": float(factor),
            "pivot": [float(v) for v in pivot] if pivot else None,
        })
    return _mutate_scene(ws, path, mutate)


def delete_part(ws: AgentWorkspace, path: str, name: str) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, name)
        scene.operations.append({"op": "delete", "name": name})
    return _mutate_scene(ws, path, mutate)


def rename_part(ws: AgentWorkspace, path: str, old: str, new: str) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, old)
        if scene.has_part(new):
            raise KynixError(
                f"duplicate part name {new!r}; existing parts: {scene.part_names()}")
        scene.operations.append({"op": "rename", "old": old, "new": new})
    return _mutate_scene(ws, path, mutate)


def set_part_color(ws: AgentWorkspace, path: str, name: str, color: str) -> dict:
    def mutate(scene: Scene) -> None:
        _require_part(scene, name)
        scene.operations.append({"op": "color", "name": name, "color": color})
    return _mutate_scene(ws, path, mutate)


def boolean_parts(ws: AgentWorkspace, path: str, target: str, tool: str,
                  op: str = "subtract") -> dict:
    def mutate(scene: Scene) -> None:
        if op not in ("subtract", "union", "intersect"):
            raise KynixError(
                f"unknown boolean op {op!r}; use subtract, union or intersect")
        if target == tool:
            raise KynixError(f"cannot {op} a part with itself")
        _require_part(scene, target)
        _require_part(scene, tool)
        scene.operations.append({"op": op, "target": target, "tool": tool})
    return _mutate_scene(ws, path, mutate)


def undo_scene(ws: AgentWorkspace, path: str) -> dict:
    try:
        scene, sabs, rel, _etag, _raw = _load_scene(ws, path)
        if scene.history_index <= 0:
            return _ok(path=rel, scene_revision=scene.revision, undone=False,
                       message="nothing to undo")
        scene.history_index -= 1
        scene.save(sabs)
        return _ok(path=rel, scene_revision=scene.revision, undone=True,
                   part_names=scene.part_names())
    except Exception as exc:
        return _from_exception(exc)


def redo_scene(ws: AgentWorkspace, path: str) -> dict:
    try:
        scene, sabs, rel, _etag, _raw = _load_scene(ws, path)
        if scene.history_index >= len(scene.operations):
            return _ok(path=rel, scene_revision=scene.revision, redone=False,
                       message="nothing to redo")
        scene.history_index += 1
        scene.save(sabs)
        return _ok(path=rel, scene_revision=scene.revision, redone=True,
                   part_names=scene.part_names())
    except Exception as exc:
        return _from_exception(exc)


# --------------------------------------------------------------------------
# scene resolution / loading
# --------------------------------------------------------------------------

def _resolve_scene(ws: AgentWorkspace, path: str) -> Path:
    """Resolve ``path`` to a scene.json inside the workspace.

    Accepts a scene.json file or a directory containing one. Anything else
    is a structured error (geometry tools only operate on scene.json).
    """
    raw = (path or "").strip()
    if raw in ("", "."):
        resolved = ws.root / SCENE_FILE
    else:
        resolved = ws.resolve(raw)
        if resolved.is_dir():
            resolved = resolved / SCENE_FILE
    if resolved.name != SCENE_FILE:
        raise AgentWorkspaceError(
            "not_a_scene",
            f"geometry tools operate on {SCENE_FILE}, got {resolved.name!r}; "
            f"pass a {SCENE_FILE} file or its project directory",
        )
    if not resolved.is_file():
        raise AgentWorkspaceError(
            "not_found", f"no such scene file in workspace: {ws.relative(resolved)}"
        )
    return resolved


def _load_scene(ws: AgentWorkspace, path: str):
    """Return (scene, absolute_path, rel_path, etag, raw_bytes)."""
    resolved = _resolve_scene(ws, path)
    raw = resolved.read_bytes()
    if len(raw) > ws.max_file_bytes:
        raise AgentWorkspaceError(
            "file_too_large", f"{resolved.name}: scene exceeds workspace size limit"
        )
    scene = Scene.load(resolved)
    rel = ws.relative(resolved)
    return scene, resolved, rel, "sha256:" + sha256_hex(raw), raw


def _sanitize_stem(name: str) -> str:
    stem = "".join(c if c.isalnum() or c in "-_" else "_" for c in name)
    return stem.strip("_") or "model"


def _file_info(ws: AgentWorkspace, absolute: Path) -> dict:
    data = absolute.read_bytes()
    return {
        "path": ws.relative(absolute),
        "size_bytes": len(data),
        "sha256": sha256_hex(data),
    }


def _png_nonwhite_pixels(path: Path) -> int:
    """Count non-white pixels; a preview must never be a blank frame."""
    import numpy as np
    from PIL import Image

    arr = np.asarray(Image.open(path).convert("RGB")).astype(int)
    return int((np.abs(arr - 255).sum(axis=2) > 10).sum())


# --------------------------------------------------------------------------
# geometry tools (scene.json operation-log model)
# --------------------------------------------------------------------------

def check_scene(ws: AgentWorkspace, path: str, strict: bool = False) -> dict:
    try:
        from .validate import validate_model

        scene, _abs, rel, etag, _raw = _load_scene(ws, path)
        report = validate_model(scene.build_model(), strict=strict)
        report["scene_revision"] = scene.revision
        report["path"] = rel
        report["etag"] = etag
        return _ok(**report)
    except Exception as exc:
        return _from_exception(exc)


def get_info(ws: AgentWorkspace, path: str) -> dict:
    try:
        scene, _abs, rel, etag, _raw = _load_scene(ws, path)
        shapes = scene.build_shapes()
        parts = []
        for name in scene.part_names():
            shape = shapes.get(name)
            if shape is None:
                continue
            lo, hi = shape.bbox
            parts.append({
                "name": name,
                "color": scene.parts[name].color,
                "primitive": scene.parts[name].primitive,
                "bbox": {"min": _round3(lo), "max": _round3(hi)},
                "size_mm": _round3(shape.size),
                "volume_mm3": round(float(shape.volume_mm3), 4),
                "area_mm2": round(float(shape.area_mm2), 4),
            })
        info: dict[str, Any] = {
            "name": scene.name,
            "backend": scene.backend,
            "units": scene.units,
            "version": scene.version,
            "scene_revision": scene.revision,
            "operations": len(scene.operations),
            "history_index": scene.history_index,
            "path": rel,
            "etag": etag,
            "parts": parts,
        }
        if parts:
            model = scene.build_model()
            lo, hi = model.bbox
            info["bbox"] = {"min": _round3(lo), "max": _round3(hi)}
            info["size_mm"] = _round3(model.size)
            info["volume_mm3"] = round(float(model.volume_mm3), 4)
        return _ok(**info)
    except Exception as exc:
        return _from_exception(exc)


def measure_scene(ws: AgentWorkspace, path: str, part: str | None = None) -> dict:
    try:
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        shapes = scene.build_shapes()
        if part is not None and part not in shapes:
            raise KynixError(
                f"unknown part {part!r}; existing parts: {list(shapes)}"
            )
        names = [part] if part else list(shapes)
        parts = []
        for name in names:
            shape = shapes[name]
            lo, hi = shape.bbox
            parts.append({
                "name": name,
                "bbox": {"min": _round3(lo), "max": _round3(hi)},
                "size_mm": _round3(shape.size),
                "volume_mm3": round(float(shape.volume_mm3), 4),
                "area_mm2": round(float(shape.area_mm2), 4),
                "center_mm": _round3([(lo[i] + hi[i]) / 2 for i in range(3)]),
            })
        out: dict[str, Any] = {"path": rel, "parts": parts}
        if not part and shapes:
            model = scene.build_model()
            out["size_mm"] = _round3(model.size)
            out["volume_mm3"] = round(float(model.volume_mm3), 4)
        return _ok(**out)
    except Exception as exc:
        return _from_exception(exc)


def keyframe_scene(ws: AgentWorkspace, path: str, name: str, frame: int, *,
                   loc: list | None = None, rot_axis: str | None = None,
                   rot_deg: float = 0.0, scale: float | None = None) -> dict:
    """Record a pose keyframe for a part and save the scene atomically."""
    try:
        from .animation import add_keyframe

        scene, sabs, rel, _etag, _raw = _load_scene(ws, path)
        op = add_keyframe(scene, name, int(frame), loc=loc,
                          rot_axis=rot_axis, rot_deg=float(rot_deg),
                          scale=scale)
        scene.save(sabs)
        return _ok(path=rel, scene_revision=scene.revision, keyframe=op)
    except Exception as exc:
        return _from_exception(exc)


def preview_scene(ws: AgentWorkspace, cache: RenderCache, path: str, *,
                  output: str | None = None, view: str = "iso",
                  width: int = 900, height: int = 675,
                  only: list[str] | None = None, hide: list[str] | None = None,
                  clip: str | None = None, wireframe: bool = False,
                  tolerance: float = 0.1, use_cache: bool = True,
                  frame: int | None = None) -> dict:
    try:
        from .render import parse_clip, render_model

        if not (50 <= int(width) <= 4000 and 50 <= int(height) <= 4000):
            raise KynixError("preview size must be within 50..4000 px per side")
        if view not in ("front", "back", "right", "left", "top", "bottom", "iso", "iso_back"):
            raise KynixError(f"unknown view {view!r}")
        scene, _abs, rel, _etag, raw = _load_scene(ws, path)
        stem = _sanitize_stem(scene.name)
        out_rel = output or f"previews/{stem}-{view}.png"
        out_abs = ws.resolve(out_rel)
        if out_abs.suffix.lower() != ".png":
            raise AgentWorkspaceError(
                "invalid_output", f"preview output must be a .png file, got {out_rel!r}"
            )
        params = {
            "view": view, "width": int(width), "height": int(height),
            "only": only, "hide": hide, "clip": clip,
            "wireframe": bool(wireframe), "tolerance": float(tolerance),
            "scene_revision": scene.revision, "frame": frame,
        }
        key = cache.key_for(raw, params)
        cached_path = cache.get(key) if use_cache else None
        cached = cached_path is not None
        if cached:
            out_abs.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(cached_path, out_abs)
        else:
            if frame is not None:
                from .animation import animated_model

                model = animated_model(scene, int(frame))
            else:
                model = scene.build_model()
            render_model(
                model, out_abs, view=view,
                only=only, hide=hide,
                clip=parse_clip(clip) if clip else None,
                wireframe=wireframe,
                size=(int(width), int(height)), tolerance=float(tolerance),
                ground=False, axes=False,
            )
            cache.put(key, out_abs)
        nonwhite = _png_nonwhite_pixels(out_abs)
        if nonwhite == 0:
            return _err("blank_render",
                        "rendered PNG is blank (no model pixels); "
                        "check view/clip/part filters")
        info = _file_info(ws, out_abs)
        return _ok(view=view, cached=cached, nonwhite_pixels=nonwhite,
                   cache_key=key, frame=frame, **info)
    except Exception as exc:
        return _from_exception(exc)


def export_animation(ws: AgentWorkspace, path: str, *,
                     output: str | None = None, frames: str = "0:12",
                     view: str = "iso", width: int = 480, height: int = 360,
                     tolerance: float = 0.1) -> dict:
    """Render an animated GIF from the scene's keyframes."""
    try:
        import tempfile as _tempfile

        from PIL import Image

        from .animation import animated_model, parse_frame_range
        from .render import render_model

        if not (50 <= int(width) <= 4000 and 50 <= int(height) <= 4000):
            raise KynixError("animation frame size must be within 50..4000 px")
        frame_list = parse_frame_range(frames)
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        stem = _sanitize_stem(scene.name)
        out_rel = output or f"previews/{stem}-animation.gif"
        out_abs = ws.resolve(out_rel)
        if out_abs.suffix.lower() != ".gif":
            raise AgentWorkspaceError(
                "invalid_output",
                f"animation output must be a .gif file, got {out_rel!r}")
        cache_dir = ws.root / CACHE_DIRNAME
        cache_dir.mkdir(parents=True, exist_ok=True)
        tmpdir = Path(_tempfile.mkdtemp(prefix="anim-", dir=str(cache_dir)))
        images = []
        try:
            models = [animated_model(scene, fr) for fr in frame_list]
            lo = [min(m.bbox[0][k] for m in models) for k in range(3)]
            hi = [max(m.bbox[1][k] for m in models) for k in range(3)]
            for fr, model in zip(frame_list, models):
                png = tmpdir / f"f{fr:04d}.png"
                render_model(model, png, view=view,
                             size=(int(width), int(height)),
                             tolerance=float(tolerance),
                             ground=False, axes=False,
                             bounds=(tuple(lo), tuple(hi)))
                images.append(Image.open(png).convert("RGB").copy())
        finally:
            shutil.rmtree(tmpdir, ignore_errors=True)
        out_abs.parent.mkdir(parents=True, exist_ok=True)
        images[0].save(out_abs, save_all=True, append_images=images[1:],
                       duration=100, loop=0, optimize=False)
        info = _file_info(ws, out_abs)
        return _ok(scene_path=rel, frames=frame_list,
                   frame_count=len(frame_list), **info)
    except Exception as exc:
        return _from_exception(exc)


def export_scene(ws: AgentWorkspace, path: str, *,
                 output: str | None = None, format: str | None = None,
                 fused: bool = False, per_part: bool = False,
                 tolerance: float = 0.1) -> dict:
    try:
        from .export import export_model

        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        stem = _sanitize_stem(scene.name)
        fmt = format.lower().lstrip(".") if format else None
        if output:
            out_abs = ws.resolve(output)
            if out_abs.suffix == "" and fmt and not per_part:
                out_abs = out_abs / f"{stem}.{fmt}"
        else:
            out_abs = ws.root / "exports" / (f"{stem}_parts" if per_part
                                             else f"{stem}.{fmt or 'stl'}")
        written = export_model(scene.build_model(), out_abs, fmt,
                               fused=fused, per_part=per_part,
                               tolerance=float(tolerance))
        files = [_file_info(ws, p) for p in written]
        return _ok(scene_path=rel, files=files)
    except Exception as exc:
        return _from_exception(exc)


def _intersection_volume(mesh_a, mesh_b) -> float:
    import trimesh

    result = trimesh.boolean.intersection(
        [mesh_a, mesh_b], engine="manifold", check_volume=False)
    if hasattr(result, "geometry"):  # Scene
        meshes = list(result.geometry.values())
        if not meshes:
            return 0.0
        result = (trimesh.util.concatenate(meshes) if len(meshes) > 1
                  else meshes[0])
    return abs(float(result.volume)) if hasattr(result, "volume") else 0.0


def interference_scene(ws: AgentWorkspace, path: str, *,
                       tolerance: float = 0.1) -> dict:
    try:
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        meshes = scene.build_model().to_meshes(float(tolerance))
        names = list(meshes)
        pairs = []
        for i in range(len(names)):
            for j in range(i + 1, len(names)):
                a_name, b_name = names[i], names[j]
                a, b = meshes[a_name], meshes[b_name]
                # Broad phase: bounding boxes must overlap with volume.
                alo, ahi = a.bounds
                blo, bhi = b.bounds
                overlap = [min(ahi[k], bhi[k]) - max(alo[k], blo[k])
                           for k in range(3)]
                if not all(v > 0 for v in overlap):
                    continue
                if not (a.is_watertight and b.is_watertight):
                    continue
                try:
                    vol = _intersection_volume(a, b)
                except Exception:
                    continue  # best-effort, mirrors validate.py
                if vol <= 1e-7:
                    continue
                smaller = min(abs(float(a.volume)), abs(float(b.volume)))
                pairs.append({
                    "a": a_name, "b": b_name,
                    "intersection_volume_mm3": round(vol, 4),
                    "fraction_of_smaller": round(vol / smaller, 4) if smaller > 0 else 0.0,
                    "bbox_overlap_mm": _round3(overlap),
                })
        pairs.sort(key=lambda p: -p["intersection_volume_mm3"])
        return _ok(path=rel, pairs=pairs, interference_count=len(pairs))
    except Exception as exc:
        return _from_exception(exc)


def part_distance(ws: AgentWorkspace, path: str, a_name: str, b_name: str,
                  *, tolerance: float = 0.1) -> dict:
    """Clearance between two parts: intersection, bbox gap, approx distance.

    ``bbox_gap_mm`` is an exact lower bound (0 when bounding boxes overlap);
    ``vertex_distance_mm`` is an approximate upper bound from mesh vertices
    (KD-tree), so the true clearance lies between the two when they differ.
    """
    try:
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        shapes = scene.build_shapes()
        for n in (a_name, b_name):
            if n not in shapes:
                raise KynixError(
                    f"unknown part {n!r}; existing parts: {list(shapes)}")
        model = scene.build_model()
        meshes = model.to_meshes(float(tolerance))
        ma, mb = meshes[a_name], meshes[b_name]
        alo, ahi = ma.bounds
        blo, bhi = mb.bounds
        gaps = [max(0.0, max(blo[k] - ahi[k], alo[k] - bhi[k])) for k in range(3)]
        bbox_gap = float(sum(g * g for g in gaps) ** 0.5)
        inter_vol = 0.0
        if bbox_gap == 0.0 and ma.is_watertight and mb.is_watertight:
            try:
                inter_vol = _intersection_volume(ma, mb)
            except Exception:
                inter_vol = 0.0
        vertex_dist = None
        if inter_vol <= 1e-7:
            from scipy.spatial import cKDTree

            tree = cKDTree(mb.vertices)
            dists, _idx = tree.query(ma.vertices, k=1)
            vertex_dist = round(float(dists.min()), 4) if len(dists) else None
        return _ok(
            path=rel, a=a_name, b=b_name,
            intersecting=inter_vol > 1e-7,
            intersection_volume_mm3=round(inter_vol, 4),
            bbox_gap_mm=round(bbox_gap, 4),
            vertex_distance_mm=vertex_dist,
        )
    except Exception as exc:
        return _from_exception(exc)


def mass_properties(ws: AgentWorkspace, path: str, *,
                    density_g_cm3: float | None = None,
                    tolerance: float = 0.1) -> dict:
    try:
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        model = scene.build_model()
        meshes = model.to_meshes(float(tolerance))
        parts = []
        total_vol = 0.0
        weighted = [0.0, 0.0, 0.0]
        for part in model:
            mesh = meshes[part.name]
            vol = abs(float(mesh.volume))
            center = [float(v) for v in mesh.center_mass]
            entry = {
                "name": part.name,
                "volume_mm3": round(vol, 4),
                "area_mm2": round(float(mesh.area), 4),
                "centroid_mm": _round3(center),
            }
            if density_g_cm3 is not None:
                entry["mass_g"] = round(vol / 1000.0 * float(density_g_cm3), 4)
            parts.append(entry)
            total_vol += vol
            for k in range(3):
                weighted[k] += center[k] * vol
        fused_volume = None
        try:
            fused_volume = round(float(model.fused().volume_mm3), 4)
        except Exception:
            pass
        out: dict[str, Any] = {
            "path": rel, "parts": parts,
            "total_volume_mm3": round(total_vol, 4),
            "fused_volume_mm3": fused_volume,
        }
        if density_g_cm3 is not None:
            out["density_g_cm3"] = float(density_g_cm3)
            out["total_mass_g"] = round(total_vol / 1000.0 * float(density_g_cm3), 4)
        if total_vol > 0:
            out["centroid_mm"] = _round3([w / total_vol for w in weighted])
        return _ok(**out)
    except Exception as exc:
        return _from_exception(exc)


def section_scene(ws: AgentWorkspace, cache: RenderCache, path: str, *,
                  axis: str = "z", at: float = 0.0, side: str = "<=",
                  render: bool = False, tolerance: float = 0.1) -> dict:
    try:
        from .render import parse_clip

        if axis.lower() not in ("x", "y", "z"):
            raise KynixError(f"unknown section axis {axis!r}; use x, y or z")
        if side not in ("<=", ">=", "<", ">", "="):
            raise KynixError(f"unknown section side {side!r}; use <= or >=")
        clip_text = f"{axis}{side}{float(at)}"
        clip = parse_clip(clip_text)
        ax, op, value = clip
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        model = scene.build_model()
        meshes = model.to_meshes(float(tolerance))
        normal = [0.0, 0.0, 0.0]
        normal[ax] = 1.0 if op == "<=" else -1.0
        origin = [0.0, 0.0, 0.0]
        origin[ax] = value
        parts = []
        kept_total = 0.0
        for part in model:
            mesh = meshes[part.name]
            original = abs(float(mesh.volume))
            kept_mesh = None
            try:
                kept_mesh = mesh.slice_plane(
                    plane_origin=origin, plane_normal=normal, cap=True)
            except Exception:
                kept_mesh = None
            if kept_mesh is None or len(getattr(kept_mesh, "faces", [])) == 0:
                kept_vol = 0.0
                kept_bbox = None
            else:
                kept_vol = abs(float(kept_mesh.volume))
                lo, hi = kept_mesh.bounds
                kept_bbox = {"min": _round3(lo), "max": _round3(hi)}
            kept_total += kept_vol
            parts.append({
                "name": part.name,
                "volume_before_mm3": round(original, 4),
                "volume_after_mm3": round(kept_vol, 4),
                "removed_mm3": round(original - kept_vol, 4),
                "bbox_after": kept_bbox,
            })
        out: dict[str, Any] = {
            "path": rel, "axis": axis.lower(), "at": float(at), "side": op,
            "parts": parts, "kept_volume_mm3": round(kept_total, 4),
        }
        if render:
            preview = preview_scene(
                ws, cache, path, clip=clip_text, tolerance=float(tolerance))
            out["render"] = preview
        return _ok(**out)
    except Exception as exc:
        return _from_exception(exc)


def print_report(ws: AgentWorkspace, path: str, *,
                 density_g_cm3: float = 1.24,
                 bed_x_mm: float = 220.0, bed_y_mm: float = 220.0,
                 tolerance: float = 0.1) -> dict:
    """Printability report: validation + thin walls, overhangs, bed fit, mass."""
    try:
        import numpy as np

        from .validate import THIN_MM, validate_model

        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        model = scene.build_model()
        report = validate_model(model, tolerance=float(tolerance))
        meshes = model.to_meshes(float(tolerance))
        parts = []
        for part in model:
            mesh = meshes[part.name]
            lo, hi = part.shape.bbox
            size = [float(hi[i] - lo[i]) for i in range(3)]
            normals = np.asarray(mesh.face_normals, dtype=float)
            areas = np.asarray(mesh.area_faces, dtype=float)
            total_area = float(areas.sum()) or 1.0
            # Steep downward faces (>45 deg from vertical-down) need support.
            steep_down = float(areas[normals[:, 2] < -0.7071].sum()) if len(areas) else 0.0
            parts.append({
                "name": part.name,
                "size_mm": _round3(size),
                "min_dimension_mm": round(min(size), 4),
                "thin": bool(0 < min(size) < THIN_MM),
                "watertight": bool(mesh.is_watertight),
                "volume_mm3": round(abs(float(mesh.volume)), 4),
                "estimated_mass_g": round(
                    abs(float(mesh.volume)) / 1000.0 * float(density_g_cm3), 4),
                "steep_downward_area_fraction": round(steep_down / total_area, 4),
            })
        lo, hi = model.bbox
        size = [float(hi[i] - lo[i]) for i in range(3)]
        fits_bed = size[0] <= float(bed_x_mm) and size[1] <= float(bed_y_mm)
        issues = list(report["issues"])
        if not fits_bed:
            issues.append({
                "level": "error", "part": None,
                "message": f"model footprint {size[0]:.1f}x{size[1]:.1f} mm "
                           f"exceeds bed {bed_x_mm}x{bed_y_mm} mm (flat orientation)",
                "hint": "rotate the model (kynix_rotate_part / --rotate), "
                        "scale it down, split it into per-part exports "
                        "(--per-part), or use a larger bed parameter",
            })
        errors = [i for i in issues if i["level"] == "error"]
        return _ok(
            path=rel, printable=not errors,
            parts=parts, issues=issues,
            total_volume_mm3=report["volume_mm3"],
            estimated_mass_g=round(
                float(report["volume_mm3"]) / 1000.0 * float(density_g_cm3), 4),
            density_g_cm3=float(density_g_cm3),
            bed_mm=[float(bed_x_mm), float(bed_y_mm)],
            fits_bed=fits_bed,
            size_mm=_round3(size),
            scene_revision=scene.revision,
        )
    except Exception as exc:
        return _from_exception(exc)


# --------------------------------------------------------------------------
# agent query / layout tools
# --------------------------------------------------------------------------

def _part_snapshot(scene: Scene, name: str) -> dict:
    pd = scene.parts[name]
    return {"primitive": pd.primitive, "params": pd.params, "color": pd.color}


def diff_scenes(ws: AgentWorkspace, path: str, other_path: str) -> dict:
    """Structured diff between two scene.json files (parts added/removed/changed)."""
    try:
        scene_a, _a, rel_a, _ea, _ra = _load_scene(ws, path)
        scene_b, _b, rel_b, _eb, _rb = _load_scene(ws, other_path)
        names_a, names_b = set(scene_a.parts), set(scene_b.parts)
        changed = []
        for name in sorted(names_a & names_b):
            pa, pb = _part_snapshot(scene_a, name), _part_snapshot(scene_b, name)
            fields = {}
            for field in ("primitive", "color"):
                if pa[field] != pb[field]:
                    fields[field] = [pa[field], pb[field]]
            keys = set(pa["params"]) | set(pb["params"])
            param_diff = {
                k: [pa["params"].get(k), pb["params"].get(k)]
                for k in sorted(keys)
                if pa["params"].get(k) != pb["params"].get(k)
            }
            if param_diff:
                fields["params"] = param_diff
            if fields:
                changed.append({"name": name, "fields": fields})
        return _ok(
            a={"path": rel_a, "revision": scene_a.revision,
               "operations": len(scene_a.operations)},
            b={"path": rel_b, "revision": scene_b.revision,
               "operations": len(scene_b.operations)},
            added=sorted(names_b - names_a),
            removed=sorted(names_a - names_b),
            changed=changed,
        )
    except Exception as exc:
        return _from_exception(exc)


def preview_sheet(ws: AgentWorkspace, cache: RenderCache, path: str, *,
                  output: str | None = None, frame: int | None = None,
                  width: int = 1500, height: int = 1100,
                  tolerance: float = 0.1) -> dict:
    """3x3 contact sheet in one call (the agent's multi-angle eyes)."""
    try:
        from .render import contact_sheet

        scene, _abs, rel, _etag, raw = _load_scene(ws, path)
        stem = _sanitize_stem(scene.name)
        out_rel = output or f"previews/{stem}-sheet.png"
        out_abs = ws.resolve(out_rel)
        if out_abs.suffix.lower() != ".png":
            raise AgentWorkspaceError(
                "invalid_output", f"sheet output must be a .png file, got {out_rel!r}")
        params = {"kind": "sheet", "width": int(width), "height": int(height),
                  "tolerance": float(tolerance), "frame": frame,
                  "scene_revision": scene.revision}
        key = cache.key_for(raw, params)
        cached = cache.get(key)
        if cached is not None:
            out_abs.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(cached, out_abs)
            was_cached = True
        else:
            if frame is not None:
                from .animation import animated_model

                model = animated_model(scene, int(frame))
            else:
                model = scene.build_model()
            contact_sheet(model, out_abs, size=(int(width), int(height)),
                          tolerance=float(tolerance))
            cache.put(key, out_abs)
            was_cached = False
        nonwhite = _png_nonwhite_pixels(out_abs)
        if nonwhite == 0:
            return _err("blank_render", "contact sheet is blank")
        info = _file_info(ws, out_abs)
        return _ok(scene_path=rel, cached=was_cached, frame=frame,
                   nonwhite_pixels=nonwhite, cache_key=key, **info)
    except Exception as exc:
        return _from_exception(exc)


def part_at_point(ws: AgentWorkspace, path: str, point: list, *,
                  tolerance: float = 0.1) -> dict:
    """Which part contains (x, y, z)? Plus the nearest part by bbox distance."""
    try:
        if len(point) != 3:
            raise KynixError(f"'point' must be [x, y, z], got {point!r}")
        pt = [float(v) for v in point]
        scene, _abs, rel, _etag, _raw = _load_scene(ws, path)
        model = scene.build_model()
        meshes = model.to_meshes(float(tolerance))
        inside, approx_inside = [], []
        nearest = None
        for name, shape in [(p.name, p.shape) for p in model]:
            lo, hi = shape.bbox
            in_bbox = all(lo[k] - 1e-9 <= pt[k] <= hi[k] + 1e-9 for k in range(3))
            gap = float(sum(max(lo[k] - pt[k], pt[k] - hi[k], 0.0) ** 2
                            for k in range(3)) ** 0.5)
            if nearest is None or gap < nearest["bbox_distance_mm"]:
                nearest = {"name": name, "bbox_distance_mm": round(gap, 4)}
            if not in_bbox:
                continue
            approx_inside.append(name)
            mesh = meshes[name]
            try:
                hit = bool(mesh.contains_points([pt])[0])
            except Exception:
                hit = in_bbox  # no ray engine: bbox containment only (approx)
            if hit:
                inside.append(name)
        return _ok(
            path=rel, point=pt,
            inside_parts=inside,
            bbox_parts=approx_inside,
            exact=bool(inside) or not approx_inside,
            nearest=nearest,
        )
    except Exception as exc:
        return _from_exception(exc)


def arrange_on_bed(ws: AgentWorkspace, path: str, *,
                   bed_x_mm: float = 220.0, bed_y_mm: float = 220.0,
                   gap_mm: float = 2.0, apply: bool = False) -> dict:
    """Shelf-pack part footprints onto a print bed (top view, XY).

    Dry-run by default: returns the placement plan. With ``apply=True`` the
    moves are recorded as scene operations (trial-built, then saved).
    """
    try:
        scene, sabs, rel, _etag, _raw = _load_scene(ws, path)
        shapes = scene.build_shapes()
        items = []
        for name in scene.part_names():
            lo, hi = shapes[name].bbox
            w, d = float(hi[0] - lo[0]), float(hi[1] - lo[1])
            if w > bed_x_mm or d > bed_y_mm:
                raise KynixError(
                    f"part {name!r} footprint {w:.1f}x{d:.1f} mm exceeds "
                    f"the {bed_x_mm}x{bed_y_mm} mm bed even alone")
            items.append({"name": name, "lo": lo, "hi": hi, "w": w, "d": d})
        items.sort(key=lambda it: -(it["w"] * it["d"]))
        placements = []
        x = y = row_depth = 0.0
        used_x = used_y = 0.0
        for it in items:
            if x + it["w"] > bed_x_mm:
                x = 0.0
                y += row_depth + gap_mm
                row_depth = 0.0
            if y + it["d"] > bed_y_mm:
                raise KynixError(
                    f"parts do not fit on a {bed_x_mm}x{bed_y_mm} mm bed "
                    f"(ran out of y at part {it['name']!r}); split the "
                    "project (per-part export) or use a larger bed")
            target_min = [x, y, float(it["lo"][2])]
            delta = [round(target_min[0] - float(it["lo"][0]), 4),
                     round(target_min[1] - float(it["lo"][1]), 4), 0.0]
            placements.append({
                "name": it["name"],
                "size_xy_mm": [round(it["w"], 4), round(it["d"], 4)],
                "from_min_xy": _round3(it["lo"][:2]),
                "to_min_xy": _round3(target_min[:2]),
                "move_by": delta,
            })
            x += it["w"] + gap_mm
            row_depth = max(row_depth, it["d"])
            used_x = max(used_x, target_min[0] + it["w"])
            used_y = max(used_y, target_min[1] + it["d"])
        result: dict[str, Any] = {
            "path": rel, "placements": placements, "applied": False,
            "bed_mm": [float(bed_x_mm), float(bed_y_mm)],
            "used_mm": [round(used_x, 4), round(used_y, 4)],
        }
        if apply:
            for pl in placements:
                if pl["move_by"][:2] == [0.0, 0.0]:
                    continue
                scene.operations.append({
                    "op": "move", "name": pl["name"],
                    "by": [pl["move_by"][0], pl["move_by"][1], 0.0]})
            scene.history_index = len(scene.operations)
            scene.build_shapes()  # trial build before saving
            scene.save(sabs)
            result["applied"] = True
            result["scene_revision"] = scene.revision
        return _ok(**result)
    except Exception as exc:
        return _from_exception(exc)


# --------------------------------------------------------------------------
# MCP server adapter (optional dependency, imported lazily)
# --------------------------------------------------------------------------

def _load_server_class():
    try:  # MCP SDK v1
        from mcp.server.fastmcp import FastMCP

        return FastMCP
    except ImportError:
        pass
    try:  # MCP SDK v2 renamed FastMCP -> MCPServer
        from mcp.server.mcpserver import MCPServer

        return MCPServer
    except ImportError as exc:
        raise RuntimeError(
            "the MCP SDK is not installed; install with: "
            "pip install 'kynix3d[mcp]'"
        ) from exc


def _tool_annotations(**kwargs):
    try:
        from mcp.types import ToolAnnotations

        return ToolAnnotations(**kwargs)
    except Exception:
        return None


_READ_ONLY = _tool_annotations(
    read_only_hint=True, destructive_hint=False,
    idempotent_hint=True, open_world_hint=False)
_WRITE = _tool_annotations(
    read_only_hint=False, destructive_hint=False,
    idempotent_hint=False, open_world_hint=False)
_IDEMPOTENT_WRITE = _tool_annotations(
    read_only_hint=False, destructive_hint=False,
    idempotent_hint=True, open_world_hint=False)


def create_server(workspace_root: str | Path | None = None, *,
                  max_file_bytes: int = MAX_FILE_BYTES):
    """Build the MCP server bound to one confined workspace.

    ``workspace_root`` defaults to ``$KYNIX3D_MCP_WORKSPACE`` or the cwd.
    """
    server_cls = _load_server_class()
    root = (workspace_root
            or os.environ.get("KYNIX3D_MCP_WORKSPACE")
            or os.getcwd())
    ws = AgentWorkspace(root, max_file_bytes=max_file_bytes)
    cache = RenderCache(ws.root)
    server = server_cls(
        "Kynix3D",
        instructions=(
            "Kynix3D headless 3D modeling over scene.json projects. "
            "Golden loop: create/edit files -> kynix_check -> "
            "kynix_preview (look at the PNG) -> fix -> kynix_export. "
            "All paths are relative to the workspace root. Units are mm."
        ),
    )

    @server.tool(name="kynix_create", annotations=_WRITE)
    def kynix_create(path: str, content: str,
                     expected_etag: str | None = None) -> dict[str, Any]:
        """Create a new workspace file (fails if it already exists)."""
        return create_file(ws, path, content, expected_etag)

    @server.tool(name="kynix_read", annotations=_READ_ONLY)
    def kynix_read(path: str) -> dict[str, Any]:
        """Read a workspace file; returns content + etag for safe edits."""
        return read_file(ws, path)

    @server.tool(name="kynix_edit", annotations=_WRITE)
    def kynix_edit(path: str, old_string: str, new_string: str,
                   expected_etag: str | None = None,
                   replace_all: bool = False) -> dict[str, Any]:
        """Exact snippet replacement (optimistic concurrency via etag)."""
        return edit_file(ws, path, old_string, new_string,
                         expected_etag, replace_all)

    @server.tool(name="kynix_list_files", annotations=_READ_ONLY)
    def kynix_list_files(prefix: str = "") -> dict[str, Any]:
        """List workspace files with sizes and etags."""
        return list_files(ws, prefix)

    @server.tool(name="kynix_check", annotations=_READ_ONLY)
    def kynix_check(path: str, strict: bool = False) -> dict[str, Any]:
        """Validate a scene.json project (watertight, volume, overlaps)."""
        return check_scene(ws, path, strict)

    @server.tool(name="kynix_get_info", annotations=_READ_ONLY)
    def kynix_get_info(path: str) -> dict[str, Any]:
        """Scene metadata + per-part bbox/size/volume summary."""
        return get_info(ws, path)

    @server.tool(name="kynix_measure", annotations=_READ_ONLY)
    def kynix_measure(path: str, part: str | None = None) -> dict[str, Any]:
        """Measure parts (size, bbox, volume, area) of a scene."""
        return measure_scene(ws, path, part)

    @server.tool(name="kynix_preview", annotations=_IDEMPOTENT_WRITE)
    def kynix_preview(path: str, output: str | None = None,
                      view: str = "iso", width: int = 900, height: int = 675,
                      only: list[str] | None = None,
                      hide: list[str] | None = None,
                      clip: str | None = None, wireframe: bool = False,
                      tolerance: float = 0.1,
                      use_cache: bool = True,
                      frame: int | None = None) -> dict[str, Any]:
        """Render a real PNG preview (cached by scene content + params).
        With ``frame`` set, renders the animated pose at that frame."""
        return preview_scene(ws, cache, path, output=output, view=view,
                             width=width, height=height, only=only, hide=hide,
                             clip=clip, wireframe=wireframe,
                             tolerance=tolerance, use_cache=use_cache,
                             frame=frame)

    @server.tool(name="kynix_keyframe", annotations=_WRITE)
    def kynix_keyframe(path: str, name: str, frame: int,
                       loc: list | None = None,
                       rot_axis: str | None = None, rot_deg: float = 0.0,
                       scale: float | None = None) -> dict[str, Any]:
        """Record a pose keyframe (loc delta / rotation about part center / scale)."""
        return keyframe_scene(ws, path, name, frame, loc=loc,
                              rot_axis=rot_axis, rot_deg=rot_deg, scale=scale)

    @server.tool(name="kynix_export_animation", annotations=_IDEMPOTENT_WRITE)
    def kynix_export_animation(path: str, output: str | None = None,
                               frames: str = "0:12", view: str = "iso",
                               width: int = 480, height: int = 360,
                               tolerance: float = 0.1) -> dict[str, Any]:
        """Render an animated GIF from the scene's keyframes."""
        return export_animation(ws, path, output=output, frames=frames,
                                view=view, width=width, height=height,
                                tolerance=tolerance)

    @server.tool(name="kynix_export", annotations=_IDEMPOTENT_WRITE)
    def kynix_export(path: str, output: str | None = None,
                     format: str | None = None, fused: bool = False,
                     per_part: bool = False,
                     tolerance: float = 0.1) -> dict[str, Any]:
        """Export STL/STEP/GLB/OBJ/3MF from a scene."""
        return export_scene(ws, path, output=output, format=format,
                            fused=fused, per_part=per_part,
                            tolerance=tolerance)

    @server.tool(name="kynix_interference", annotations=_READ_ONLY)
    def kynix_interference(path: str, tolerance: float = 0.1) -> dict[str, Any]:
        """Pairwise solid-interference volumes between parts."""
        return interference_scene(ws, path, tolerance=tolerance)

    @server.tool(name="kynix_section", annotations=_IDEMPOTENT_WRITE)
    def kynix_section(path: str, axis: str = "z", at: float = 0.0,
                      side: str = "<=", render: bool = False,
                      tolerance: float = 0.1) -> dict[str, Any]:
        """Real section cut: kept/removed volume per part (+ optional PNG)."""
        return section_scene(ws, cache, path, axis=axis, at=at, side=side,
                             render=render, tolerance=tolerance)

    @server.tool(name="kynix_mass_properties", annotations=_READ_ONLY)
    def kynix_mass_properties(path: str,
                              density_g_cm3: float | None = None,
                              tolerance: float = 0.1) -> dict[str, Any]:
        """Volume/area/centroid (and mass at a given density) per part."""
        return mass_properties(ws, path, density_g_cm3=density_g_cm3,
                               tolerance=tolerance)

    @server.tool(name="kynix_print_report", annotations=_READ_ONLY)
    def kynix_print_report(path: str, density_g_cm3: float = 1.24,
                           bed_x_mm: float = 220.0, bed_y_mm: float = 220.0,
                           tolerance: float = 0.1) -> dict[str, Any]:
        """3D-print report: validation, thin walls, overhangs, bed fit, mass."""
        return print_report(ws, path, density_g_cm3=density_g_cm3,
                            bed_x_mm=bed_x_mm, bed_y_mm=bed_y_mm,
                            tolerance=tolerance)

    # -- semantic scene editing (transactional, structured) ------------------
    @server.tool(name="kynix_add_part", annotations=_WRITE)
    def kynix_add_part(path: str, name: str, primitive: str,
                       params: dict | None = None,
                       color: str | None = None) -> dict[str, Any]:
        """Add a primitive part to a scene (e.g. primitive='cube',
        params={'size': [40, 20, 12], 'at': [0, 0, 6]}). Trial-built before
        saving; on error the scene file is untouched."""
        return add_part(ws, path, name, primitive, params, color)

    @server.tool(name="kynix_move_part", annotations=_WRITE)
    def kynix_move_part(path: str, name: str, by: list) -> dict[str, Any]:
        """Translate a part by [dx, dy, dz] mm."""
        return move_part(ws, path, name, by)

    @server.tool(name="kynix_rotate_part", annotations=_WRITE)
    def kynix_rotate_part(path: str, name: str, axis: str = "Z",
                          deg: float = 0.0,
                          pivot: list | None = None) -> dict[str, Any]:
        """Rotate a part (around its center unless pivot is given)."""
        return rotate_part(ws, path, name, axis, deg, pivot)

    @server.tool(name="kynix_scale_part", annotations=_WRITE)
    def kynix_scale_part(path: str, name: str, factor: float,
                         pivot: list | None = None) -> dict[str, Any]:
        """Scale a part uniformly (factor > 0)."""
        return scale_part(ws, path, name, factor, pivot)

    @server.tool(name="kynix_delete_part", annotations=_WRITE)
    def kynix_delete_part(path: str, name: str) -> dict[str, Any]:
        """Delete a part (undoable via kynix_undo)."""
        return delete_part(ws, path, name)

    @server.tool(name="kynix_rename_part", annotations=_WRITE)
    def kynix_rename_part(path: str, old: str, new: str) -> dict[str, Any]:
        """Rename a part."""
        return rename_part(ws, path, old, new)

    @server.tool(name="kynix_set_color", annotations=_WRITE)
    def kynix_set_color(path: str, name: str, color: str) -> dict[str, Any]:
        """Set a part's display/export color."""
        return set_part_color(ws, path, name, color)

    @server.tool(name="kynix_boolean", annotations=_WRITE)
    def kynix_boolean(path: str, target: str, tool: str,
                      op: str = "subtract") -> dict[str, Any]:
        """Boolean: subtract|union|intersect target with tool (tool consumed)."""
        return boolean_parts(ws, path, target, tool, op)

    @server.tool(name="kynix_undo", annotations=_WRITE)
    def kynix_undo(path: str) -> dict[str, Any]:
        """Undo the last scene operation."""
        return undo_scene(ws, path)

    @server.tool(name="kynix_redo", annotations=_WRITE)
    def kynix_redo(path: str) -> dict[str, Any]:
        """Redo the last undone scene operation."""
        return redo_scene(ws, path)

    @server.tool(name="kynix_distance", annotations=_READ_ONLY)
    def kynix_distance(path: str, a: str, b: str,
                       tolerance: float = 0.1) -> dict[str, Any]:
        """Clearance between two parts (intersection + bbox gap + approx distance)."""
        return part_distance(ws, path, a, b, tolerance=tolerance)

    @server.tool(name="kynix_diff", annotations=_READ_ONLY)
    def kynix_diff(path: str, other_path: str) -> dict[str, Any]:
        """Structured diff between two scene.json files (added/removed/changed parts)."""
        return diff_scenes(ws, path, other_path)

    @server.tool(name="kynix_preview_sheet", annotations=_IDEMPOTENT_WRITE)
    def kynix_preview_sheet(path: str, output: str | None = None,
                            frame: int | None = None,
                            width: int = 1500, height: int = 1100,
                            tolerance: float = 0.1) -> dict[str, Any]:
        """3x3 contact sheet preview (cached like kynix_preview)."""
        return preview_sheet(ws, cache, path, output=output, frame=frame,
                             width=width, height=height, tolerance=tolerance)

    @server.tool(name="kynix_part_at_point", annotations=_READ_ONLY)
    def kynix_part_at_point(path: str, point: list,
                            tolerance: float = 0.1) -> dict[str, Any]:
        """Which part contains (x, y, z)? Plus nearest part by bbox distance."""
        return part_at_point(ws, path, point, tolerance=tolerance)

    @server.tool(name="kynix_arrange_on_bed", annotations=_WRITE)
    def kynix_arrange_on_bed(path: str, bed_x_mm: float = 220.0,
                             bed_y_mm: float = 220.0, gap_mm: float = 2.0,
                             apply: bool = False) -> dict[str, Any]:
        """Shelf-pack parts onto a print bed (dry-run unless apply=true)."""
        return arrange_on_bed(ws, path, bed_x_mm=bed_x_mm, bed_y_mm=bed_y_mm,
                              gap_mm=gap_mm, apply=apply)

    @server.tool(name="kynix_clear_cache", annotations=_IDEMPOTENT_WRITE)
    def kynix_clear_cache() -> dict[str, Any]:
        """Clear the dependency-aware render cache."""
        return clear_cache(ws, cache)

    # Exposed for tests / embedding.
    server._kynix_workspace = ws  # type: ignore[attr-defined]
    server._kynix_cache = cache  # type: ignore[attr-defined]
    return server


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        prog="kynix3d-mcp",
        description="Kynix3D MCP server (stdio). Workspace defaults to "
                    "$KYNIX3D_MCP_WORKSPACE or the current directory.",
    )
    parser.add_argument("--workspace", default=None,
                        help="confined workspace root directory")
    args = parser.parse_args(argv)
    try:
        server = create_server(args.workspace)
    except RuntimeError as exc:
        print(f"kynix3d-mcp: {exc}", file=sys.stderr)
        return 2
    server.run()
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())


__all__ = [
    "CACHE_DIRNAME",
    "RenderCache",
    "add_part",
    "arrange_on_bed",
    "diff_scenes",
    "part_at_point",
    "preview_sheet",
    "boolean_parts",
    "check_scene",
    "clear_cache",
    "create_file",
    "create_server",
    "delete_part",
    "edit_file",
    "export_animation",
    "export_scene",
    "get_info",
    "keyframe_scene",
    "interference_scene",
    "list_files",
    "main",
    "mass_properties",
    "measure_scene",
    "move_part",
    "part_distance",
    "preview_scene",
    "print_report",
    "read_file",
    "redo_scene",
    "rename_part",
    "rotate_part",
    "scale_part",
    "section_scene",
    "set_part_color",
    "undo_scene",
]
