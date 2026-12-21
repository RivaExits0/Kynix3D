"""Command layer: every command is verb-first, reads/writes scene.json,
and prints a short actionable result. Undo/redo via operation log replay.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

from .errors import KynixError
from .scene import Scene, _make_primitive
from .workspace import (
    create_project, delete_project, duplicate_project, get_active_project,
    list_projects, rename_project, set_active_project, workspace_dir,
)

SCENE_FILE = "scene.json"


def _load_scene(path: str | Path | None = None,
                project: str | Path | None = None) -> Scene:
    if project is not None:
        path = Path(project) / SCENE_FILE
    elif path is None:
        path = Path.cwd() / SCENE_FILE
    return Scene.load(path)


def _save_scene(scene: Scene, path: str | Path | None = None,
                project: str | Path | None = None) -> None:
    if project is not None:
        path = Path(project) / SCENE_FILE
    elif path is None:
        path = Path.cwd() / SCENE_FILE
    scene.save(path)


def _list_parts(scene: Scene) -> list[str]:
    return list(scene.parts.keys())


# -- init ------------------------------------------------------------------

def cmd_init(args) -> int:
    try:
        target = create_project(args.name, args.dir, args.backend)
    except KynixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    set_active_project(args.name, args.dir)
    print(f"created {target}/{SCENE_FILE}")
    print(f"active project: {args.name}")
    print(f"next: cd {target} && kynix add cube --name body --size 40 20 12")
    return 0


# -- add -------------------------------------------------------------------

def _primitive_args(prim: str, args) -> dict[str, Any]:
    params: dict[str, Any] = {}
    if prim in ("cube", "box"):
        params["size"] = [float(args.size[0]), float(args.size[1]), float(args.size[2])]
    elif prim == "cylinder":
        params["radius"] = float(args.radius)
        params["height"] = float(args.height)
        params["axis"] = args.axis.upper()
    elif prim == "sphere":
        params["radius"] = float(args.radius)
    elif prim == "cone":
        params["radius_bottom"] = float(args.radius_bottom)
        params["radius_top"] = float(args.radius_top)
        params["height"] = float(args.height)
        params["axis"] = args.axis.upper()
    elif prim == "torus":
        params["major_radius"] = float(args.major_radius)
        params["minor_radius"] = float(args.minor_radius)
    elif prim == "polygon":
        raw = args.points or []
        pts = []
        # Accept either a flat list of numbers (x y x y ...) or pairs.
        flat: list[float] = []
        for item in raw:
            if isinstance(item, (list, tuple)):
                flat.extend(item)
            else:
                flat.append(item)
        if len(flat) < 6 or len(flat) % 2 != 0:
            raise KynixError("polygon needs at least 3 points (x y pairs)")
        for i in range(0, len(flat), 2):
            pts.append([float(flat[i]), float(flat[i + 1])])
        params["points"] = pts
        params["height"] = float(args.height)
    elif prim == "wedge":
        params["length"] = float(args.length)
        params["width"] = float(args.width)
        params["height"] = float(args.height)
    elif prim == "pipe":
        params["outer_radius"] = float(args.outer_radius)
        params["inner_radius"] = float(args.inner_radius)
        params["height"] = float(args.height)
        params["axis"] = args.axis.upper()
    elif prim == "revolve":
        raw = args.points or []
        flat: list[float] = []
        for item in raw:
            if isinstance(item, (list, tuple)):
                flat.extend(item)
            else:
                flat.append(item)
        if len(flat) < 6 or len(flat) % 2 != 0:
            raise KynixError("revolve profile needs at least 3 points (r z pairs)")
        params["points"] = [[float(flat[i]), float(flat[i + 1])]
                            for i in range(0, len(flat), 2)]
        params["angle"] = float(args.angle)
        params["segments"] = int(args.segments)
    else:
        raise KynixError(f"unknown primitive {prim!r}")

    if args.at:
        params["at"] = [float(args.at[0]), float(args.at[1]), float(args.at[2])]
    return params


def cmd_add(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if scene.has_part(args.name):
        raise KynixError(
            f"duplicate part name {args.name!r}; existing parts: {scene.part_names()}"
        )
    primitive = "cube" if args.primitive == "box" else args.primitive
    params = _primitive_args(primitive, args)
    scene.operations.append(
        {
            "op": "add",
            "primitive": primitive,
            "name": args.name,
            "params": params,
            "color": args.color,
        }
    )
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)

    shapes = _build_all(scene)
    shape = shapes.get(args.name)
    if shape is None:
        print(f"added {args.primitive} '{args.name}'")
        return 0
    lo, hi = shape.bbox
    size = [hi[i] - lo[i] for i in range(3)]
    print(
        f"added {args.primitive} '{args.name}' "
        f"size={size[0]:.2f}x{size[1]:.2f}x{size[2]:.2f}mm "
        f"at={params.get('at', [0, 0, 0])}"
    )
    return 0


# -- boolean ---------------------------------------------------------------

def _op_boolean(scene: Scene, args, op: str) -> None:
    if args.target == args.tool:
        raise KynixError(f"cannot {op} a part with itself")
    if not scene.has_part(args.target):
        _unknown(scene, args.target)
    if not scene.has_part(args.tool):
        _unknown(scene, args.tool)
    scene.operations.append({"op": op, "target": args.target, "tool": args.tool})
    scene.parts.pop(args.tool, None)
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"{op}: '{args.target}' {op}ed with '{args.tool}' (tool removed)")


def cmd_subtract(args) -> int:
    scene = _load_scene(args.scene, args.project)
    _op_boolean(scene, args, "subtract")
    return 0


def cmd_union(args) -> int:
    scene = _load_scene(args.scene, args.project)
    _op_boolean(scene, args, "union")
    return 0


def cmd_intersect(args) -> int:
    scene = _load_scene(args.scene, args.project)
    _op_boolean(scene, args, "intersect")
    return 0


# -- move / rotate / scale -------------------------------------------------

def cmd_move(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    by = [float(args.by[0]), float(args.by[1]), float(args.by[2])]
    scene.operations.append({"op": "move", "name": args.name, "by": by})
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"moved '{args.name}' by {by[0]:.2f} {by[1]:.2f} {by[2]:.2f}mm")
    return 0


def cmd_rotate(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    pivot = [float(args.pivot[0]), float(args.pivot[1]), float(args.pivot[2])] if args.pivot else None
    scene.operations.append(
        {
            "op": "rotate",
            "name": args.name,
            "axis": args.axis.upper(),
            "deg": float(args.deg),
            "pivot": pivot,
        }
    )
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    where = f" around pivot {pivot}" if pivot else " around its center"
    print(f"rotated '{args.name}' {args.deg}° about {args.axis}{where}")
    return 0


def cmd_scale(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    factor = float(args.factor)
    if factor <= 0:
        raise KynixError(f"scale factor must be > 0, got {factor}")
    pivot = [float(args.pivot[0]), float(args.pivot[1]), float(args.pivot[2])] if args.pivot else None
    scene.operations.append(
        {"op": "scale", "name": args.name, "factor": factor, "pivot": pivot}
    )
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    where = f" around pivot {pivot}" if pivot else " around origin"
    print(f"scaled '{args.name}' by {factor}{where}")
    return 0


# -- rename / duplicate / delete / color ----------------------------------

def cmd_rename(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.old):
        _unknown(scene, args.old)
    if scene.has_part(args.new):
        raise KynixError(f"duplicate part name {args.new!r}; existing parts: {scene.part_names()}")
    scene.operations.append({"op": "rename", "old": args.old, "new": args.new})
    scene.parts[args.new] = scene.parts.pop(args.old)
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"renamed '{args.old}' -> '{args.new}'")
    return 0


def cmd_duplicate(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.old):
        _unknown(scene, args.old)
    if scene.has_part(args.new):
        raise KynixError(f"duplicate part name {args.new!r}; existing parts: {scene.part_names()}")
    scene.operations.append({"op": "duplicate", "old": args.old, "new": args.new})
    scene.parts[args.new] = scene.part_def_from_op(scene.operations[-1])  # type: ignore[attr-defined]
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"duplicated '{args.old}' -> '{args.new}'")
    return 0


def cmd_delete(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    scene.operations.append({"op": "delete", "name": args.name})
    del scene.parts[args.name]
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"deleted '{args.name}'")
    return 0


def cmd_color(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    scene.operations.append({"op": "color", "name": args.name, "color": args.color})
    scene.history_index = len(scene.operations)
    _save_scene(scene, args.scene, args.project)
    print(f"colored '{args.name}' {args.color}")
    return 0


# -- list / info -----------------------------------------------------------

def cmd_list(args) -> int:
    scene = _load_scene(args.scene, args.project)
    shapes = _build_all(scene)
    if args.json:
        report = {
            "name": scene.name,
            "units": scene.units,
            "backend": scene.backend,
            "scene_revision": scene.revision,
            "parts": [
                {
                    "name": n,
                    "size_mm": [round(s.size[i], 4) for i in range(3)],
                    "volume_mm3": round(s.volume_mm3, 4),
                }
                for n, s in shapes.items()
            ],
        }
        print(json.dumps(report, indent=2))
    else:
        print(f"scene: {scene.name}  backend: {scene.backend}  parts: {len(shapes)}")
        for n in scene.part_names():
            s = shapes[n]
            lo, hi = s.bbox
            size = [hi[i] - lo[i] for i in range(3)]
            print(f"  {n}: {size[0]:.2f}x{size[1]:.2f}x{size[2]:.2f}mm vol={s.volume_mm3:.2f}mm3")
    return 0


def cmd_info(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    shapes = _build_all(scene)
    s = shapes[args.name]
    lo, hi = s.bbox
    size = [hi[i] - lo[i] for i in range(3)]
    report = {
        "name": args.name,
        "size_mm": [round(v, 4) for v in size],
        "volume_mm3": round(s.volume_mm3, 4),
        "area_mm2": round(s.area_mm2, 4),
        "bbox": {"min": [round(v, 4) for v in lo], "max": [round(v, 4) for v in hi]},
        "color": scene.parts[args.name].color,
    }
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"part: {args.name}")
        print(f"  size: {size[0]:.2f}x{size[1]:.2f}x{size[2]:.2f}mm")
        print(f"  volume: {s.volume_mm3:.2f}mm3  area: {s.area_mm2:.2f}mm2")
        print(f"  bbox min: ({lo[0]:.2f}, {lo[1]:.2f}, {lo[2]:.2f})")
        print(f"  bbox max: ({hi[0]:.2f}, {hi[1]:.2f}, {hi[2]:.2f})")
        if scene.parts[args.name].color:
            print(f"  color: {scene.parts[args.name].color}")
    return 0


# -- undo / redo / history ------------------------------------------------

def cmd_undo(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if scene.history_index <= 0:
        print("nothing to undo")
        return 0
    scene.history_index -= 1
    _save_scene(scene, args.scene, args.project)
    print(f"undone: history at {scene.history_index}")
    return 0


def cmd_redo(args) -> int:
    scene = _load_scene(args.scene, args.project)
    if scene.history_index >= len(scene.operations):
        print("nothing to redo")
        return 0
    scene.history_index += 1
    _save_scene(scene, args.scene, args.project)
    print(f"redone: history at {scene.history_index}")
    return 0


def cmd_history(args) -> int:
    scene = _load_scene(args.scene, args.project)
    print(f"scene: {scene.name}  operations: {len(scene.operations)}  at: {scene.history_index}")
    for i, op in enumerate(scene.operations):
        mark = " <--" if i == scene.history_index - 1 else ""
        if i < scene.history_index:
            print(f"  [{i}] {op.get('op', '?')}{mark}")
        else:
            print(f"  [{i}] (pending) {op.get('op', '?')}{mark}")
    return 0


# -- check (validate) ------------------------------------------------------

def _overlap_axes(a, b, gap: float) -> list[tuple[int, float]]:
    """Return positive overlap depth for each axis, including a safety gap."""
    alo, ahi = a.bbox
    blo, bhi = b.bbox
    result = []
    for axis in range(3):
        depth = min(ahi[axis], bhi[axis]) - max(alo[axis], blo[axis])
        if depth > 0:
            result.append((axis, depth + gap))
    return result


def _solid_intersection_volume(a, b) -> float:
    """Return actual mesh intersection volume; bbox overlap alone is not enough."""
    try:
        import trimesh
        inter = trimesh.boolean.intersection(
            [a.to_mesh(), b.to_mesh()], engine="manifold", check_volume=False)
        return abs(float(inter.volume)) if hasattr(inter, "volume") else 0.0
    except Exception:
        return 0.0


def auto_repair_overlaps(scene: Scene, gap: float = 0.25, max_moves: int = 200) -> list[dict[str, Any]]:
    """Separate intersecting parts and record every translation in history."""
    if gap < 0:
        raise KynixError("repair gap must be >= 0")
    moved: list[dict[str, Any]] = []
    for _ in range(max_moves):
        shapes = _build_all(scene)
        names = [n for n in scene.part_names() if n in shapes]
        found = None
        for i, left_name in enumerate(names):
            for right_name in names[i + 1:]:
                overlaps = _overlap_axes(shapes[left_name], shapes[right_name], gap)
                # A bbox overlap is only a broad-phase candidate.  Do not move
                # parts that merely touch or whose boxes overlap while the
                # solids themselves do not (rings, emitters and decorations).
                if overlaps:
                    if _solid_intersection_volume(
                        shapes[left_name], shapes[right_name]) <= 1e-7:
                        continue
                    axis, distance = min(overlaps, key=lambda item: item[1])
                    llo, lhi = shapes[left_name].bbox
                    rlo, rhi = shapes[right_name].bbox
                    lcenter = (llo[axis] + lhi[axis]) / 2.0
                    rcenter = (rlo[axis] + rhi[axis]) / 2.0
                    direction = 1.0 if rcenter >= lcenter else -1.0
                    by = [0.0, 0.0, 0.0]
                    by[axis] = direction * distance
                    found = (left_name, right_name, axis, by)
                    break
            if found:
                break
        if not found:
            break
        left_name, right_name, axis, by = found
        scene.operations.append({"op": "move", "name": right_name, "by": by})
        scene.history_index = len(scene.operations)
        moved.append({"anchor": left_name, "part": right_name, "axis": axis, "by": by})
    return moved


def cmd_repair(args) -> int:
    scene = _load_scene(args.scene, args.project)
    moved = auto_repair_overlaps(scene, gap=float(args.gap), max_moves=int(args.max_moves))
    _save_scene(scene, args.scene, args.project)
    result = {"name": scene.name, "moves": moved, "count": len(moved)}
    if args.json:
        print(json.dumps(result, indent=2))
    else:
        print(f"repaired {len(moved)} overlap(s) in {scene.name}")
    return 0


def cmd_check(args) -> int:
    from .validate import validate_model

    scene = _load_scene(args.scene, args.project)
    if args.repair:
        moved = auto_repair_overlaps(scene, gap=float(args.gap), max_moves=int(args.max_moves))
        if moved:
            _save_scene(scene, args.scene, args.project)
    model = _build_model(scene)
    report = validate_model(model, strict=args.strict)
    report["scene_revision"] = scene.revision
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        state = "OK" if report["ok"] else "FAIL"
        print(f"{state}  {report['name']}  parts: {len(report['parts'])}")
        for issue in report["issues"]:
            where = f" [{issue['part']}]" if issue.get("part") else ""
            print(f"{issue['level']}{where}: {issue['message']}")
        if not report["issues"]:
            print("issues: none")
    return 0 if report["ok"] else 1


# -- keyframe / animate ------------------------------------------------------

def cmd_keyframe(args) -> int:
    from .animation import add_keyframe

    scene = _load_scene(args.scene, args.project)
    if not scene.has_part(args.name):
        _unknown(scene, args.name)
    op = add_keyframe(
        scene, args.name, int(args.frame),
        loc=args.loc, rot_axis=args.rotate_axis, rot_deg=args.rotate_deg or 0.0,
        scale=args.scale,
    )
    _save_scene(scene, args.scene, args.project)
    print(f"keyframe: '{args.name}' @ frame {op['frame']} "
          f"loc={op.get('loc', [0, 0, 0])} rot={op.get('rot')} "
          f"scale={op.get('scale', 1)} (revision {scene.revision})")
    return 0


def cmd_animate(args) -> int:
    import shutil
    import tempfile

    from PIL import Image

    from .animation import animated_model, parse_frame_range
    from .render import render_model

    scene = _load_scene(args.scene, args.project)
    frames = parse_frame_range(args.frames)
    out = Path(args.output)
    if out.suffix.lower() != ".gif":
        raise KynixError(
            f"animation output must be a .gif file, got {args.output!r}")
    tmpdir = Path(tempfile.mkdtemp(prefix="kynix-anim-"))
    images = []
    try:
        models = [animated_model(scene, fr) for fr in frames]
        lo = [min(m.bbox[0][k] for m in models) for k in range(3)]
        hi = [max(m.bbox[1][k] for m in models) for k in range(3)]
        for fr, model in zip(frames, models):
            png = tmpdir / f"frame_{fr:04d}.png"
            render_model(model, png, view=args.view,
                         size=_parse_size(args.size), tolerance=args.tolerance,
                         ground=False, axes=False,
                         bounds=(tuple(lo), tuple(hi)))
            images.append(Image.open(png).convert("RGB").copy())
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)
    out.parent.mkdir(parents=True, exist_ok=True)
    images[0].save(out, save_all=True, append_images=images[1:],
                   duration=100, loop=0, optimize=False)
    print(f"animation: {out} ({out.stat().st_size} bytes, "
          f"{len(frames)} frames {frames[0]}..{frames[-1]})")
    return 0


# -- screenshot / views ----------------------------------------------------

def cmd_screenshot(args) -> int:
    from .render import parse_clip, parse_highlight, render_model

    scene = _load_scene(args.scene, args.project)
    if getattr(args, "frame", None) is not None:
        from .animation import animated_model

        model = animated_model(scene, int(args.frame))
    else:
        model = _build_model(scene)
    highlight = parse_highlight(model, _split_multi(args.highlight)) if args.highlight else None
    clip = parse_clip(args.section) if args.section else None
    path = render_model(
        model,
        args.output,
        view=args.view or "iso",
        elev=args.el,
        azim=args.az,
        only=_split_multi(args.only),
        hide=_split_multi(args.hide),
        highlight=highlight,
        wireframe=args.wireframe,
        clip=clip,
        show_bbox=args.bbox,
        focus=args.focus,
        zoom=args.zoom,
        distance=args.distance,
        size=_parse_size(args.size),
        tolerance=args.tolerance,
        title=args.title,
    )
    print(f"screenshot: {path} ({path.stat().st_size} bytes, view={args.view or 'iso'})")
    return 0


def cmd_views(args) -> int:
    from .render import contact_sheet, parse_highlight

    scene = _load_scene(args.scene, args.project)
    model = _build_model(scene)
    highlight = parse_highlight(model, _split_multi(args.highlight)) if args.highlight else None
    path = contact_sheet(
        model,
        args.output,
        only=_split_multi(args.only),
        hide=_split_multi(args.hide),
        highlight=highlight,
        size=_parse_size(args.size),
        tolerance=args.tolerance,
    )
    print(f"views: {path} ({path.stat().st_size} bytes, 3x3 contact sheet)")
    return 0


# -- export ----------------------------------------------------------------

def cmd_export(args) -> int:
    from .export import export_model

    scene = _load_scene(args.scene, args.project)
    model = _build_model(scene)
    paths = export_model(
        model,
        args.output,
        args.format,
        fused=args.fused,
        per_part=args.per_part,
        tolerance=args.tolerance,
    )
    for p in paths:
        print(f"exported: {p} ({p.stat().st_size} bytes)")
    return 0


# -- batch -----------------------------------------------------------------

def cmd_batch(args) -> int:
    batch_path = Path(args.file)
    if not batch_path.is_file():
        raise KynixError(f"batch file not found: {batch_path}")
    # Read non-empty non-comment lines; each line is one kynix command.
    import shlex

    with batch_path.open(encoding="utf-8") as f:
        lines = [ln.strip() for ln in f if ln.strip() and not ln.startswith("#")]
    if not lines:
        print("batch: no commands")
        return 0
    from .cli import build_parser
    from .cli import main as cli_main

    parser = build_parser()
    for idx, line in enumerate(lines, start=1):
        try:
            tokens = shlex.split(line)
        except ValueError:
            print(f"batch line {idx}: invalid quoting: {line}", file=sys.stderr)
            return 2
        try:
            parser.parse_args(tokens)
        except SystemExit:
            print(f"batch line {idx}: invalid command: {line}", file=sys.stderr)
            return 2
        rc = cli_main(tokens)
        if rc != 0:
            print(f"batch line {idx} failed (exit {rc}): {line}", file=sys.stderr)
            return rc
        print(f"  [{idx}] {line}")
    print(f"batch complete: {len(lines)} commands")
    return 0


# -- helpers ---------------------------------------------------------------

def _split_multi(values: list[str] | None) -> list[str] | None:
    if not values:
        return None
    out: list[str] = []
    for value in values:
        out.extend(part.strip() for part in value.split(",") if part.strip())
    return out or None


def _parse_size(text: str) -> tuple[int, int]:
    import re

    match = re.fullmatch(r"\s*(\d+)\s*x\s*(\d+)\s*", text)
    if not match:
        raise KynixError(f"cannot parse size {text!r}; use WIDTHxHEIGHT, e.g. 900x675")
    width, height = int(match.group(1)), int(match.group(2))
    if width < 50 or height < 50:
        raise KynixError("size is too small (minimum 50x50)")
    return width, height


def _unknown(scene: Scene, name: str) -> None:
    raise KynixError(
        f"unknown part {name!r}; existing parts: {scene.part_names()}"
    )


def _build_all(scene: Scene) -> dict[str, Any]:
    """Replay the operation log. Delegates to Scene.build_shapes() so there
    is exactly one replay implementation (the duplicated copy diverged and
    produced KeyErrors instead of actionable KynixErrors)."""
    return scene.build_shapes()


def _build_model(scene: Scene) -> Any:
    return scene.build_model()


def _build_shape(scene: Scene, name: str, be: Any) -> Any:
    for op in scene.operations[: scene.history_index]:
        if op["op"] == "add" and op["name"] == name:
            return _make_primitive(be, op["primitive"], op.get("params") or {})
    raise KynixError(f"cannot build shape for part {name!r}")


def _build_shape_from_op(scene: Scene, name: str, be: Any, shapes_cache: dict) -> Any:
    if name in shapes_cache:
        return shapes_cache[name]
    # Rebuild by replaying from scratch (simple but correct for small scenes)
    all_shapes = _build_all(scene)
    if name not in all_shapes:
        raise KynixError(f"unknown part {name!r}")
    shapes_cache[name] = all_shapes[name]
    return all_shapes[name]


# -- workspace / project commands ------------------------------------------

def cmd_projects(args) -> int:
    ws = args.workspace
    projects = list_projects(ws)
    active = get_active_project(ws)
    if args.json:
        report = {
            "workspace": str(workspace_dir(ws)),
            "active": active,
            "projects": projects,
        }
        print(json.dumps(report, indent=2))
    else:
        wd = workspace_dir(ws)
        print(f"workspace: {wd}  active: {active or '(none)'}  "
              f"projects: {len(projects)}")
        for p in projects:
            mark = " *" if p["name"] == active else "  "
            print(f"{mark} {p['name']}: {p['parts']} parts, "
                  f"{p['operations']} ops, "
                  f"backend={p['backend']}")
    return 0


def cmd_use(args) -> int:
    ws = args.workspace
    projects = [p["name"] for p in list_projects(ws)]
    if args.name not in projects:
        raise KynixError(
            f"project {args.name!r} not found in {workspace_dir(ws)}; "
            f"existing: {projects}"
        )
    set_active_project(args.name, ws)
    print(f"active project: {args.name}")
    return 0


def cmd_rename_project(args) -> int:
    ws = args.workspace
    try:
        rename_project(args.old, args.new, ws)
    except KynixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(f"renamed project '{args.old}' -> '{args.new}'")
    return 0


def cmd_duplicate_project(args) -> int:
    ws = args.workspace
    try:
        duplicate_project(args.old, args.new, ws)
    except KynixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(f"duplicated project '{args.old}' -> '{args.new}'")
    return 0


def cmd_delete_project(args) -> int:
    ws = args.workspace
    try:
        delete_project(args.name, ws, yes=args.yes)
    except KynixError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    print(f"deleted project '{args.name}'")
    return 0


# -- serve -----------------------------------------------------------------

def cmd_serve(args) -> int:
    try:
        from .server import start_server
    except ImportError as exc:
        print(f"error: viewer server not available: {exc}", file=sys.stderr)
        return 2
    return start_server(args)
