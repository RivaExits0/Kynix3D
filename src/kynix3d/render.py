"""Headless, CPU-only rendering (numpy z-buffer rasterizer, no GPU/display).

Screenshots are the agent's eyes: shaded or wireframe views from any named
angle, section (clip) previews with capped cut faces, bounding-box overlay,
per-part filtering/highlighting, and multi-angle contact sheets -- all PNGs.

The rasterizer (rasterizer.py) is a software z-buffer: every triangle goes
through a per-pixel depth test, so interior/back faces never draw over front
faces. Curved surfaces get smooth (Gouraud) shading from per-vertex normals;
sharp edges and silhouettes get thin dark outlines. Rendering happens at 2x
and is downsampled for anti-aliasing.
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

import numpy as np
from PIL import Image

from .errors import KynixError
from .model import Model, Part
from .rasterizer import render_scene, DEFAULT_LIGHTS, AMBIENT, Light

Vec3 = tuple[float, float, float]

VIEWS: dict[str, tuple[float, float]] = {
    "front": (0, -90),
    "back": (0, 90),
    "right": (0, 0),
    "left": (0, 180),
    "top": (90, -90),
    "bottom": (-90, -90),
    "iso": (25, -55),
    "iso_back": (25, 125),
}

ClipSpec = tuple[int, str, float]


def parse_clip(text: str) -> ClipSpec:
    match = re.fullmatch(r"\s*([xyzXYZ])\s*(<=|>=|<|>|=)\s*(-?[\d.]+)\s*", text)
    if not match:
        raise KynixError(
            f"cannot parse clip {text!r}; use e.g. --clip z<12 or --clip x>=0"
        )
    axis = "xyz".index(match.group(1).lower())
    op = {"<": "<=", "<=": "<=", ">": ">=", ">=": ">=", "=": "<="}[match.group(2)]
    return axis, op, float(match.group(3))


def parse_highlight(model: Model, specs: list[str] | None) -> dict[str, str | None]:
    result: dict[str, str | None] = {}
    for spec in specs or []:
        name, _, color = spec.partition(":")
        model.part(name.strip())
        color = color.strip() or None
        if color is not None:
            import matplotlib.colors as mcolors

            if not mcolors.is_color_like(color):
                raise KynixError(
                    f"highlight color {color!r} for part {name!r} is not a color"
                )
        result[name.strip()] = color
    return result


def select_parts(model: Model, only: list[str] | None,
                 hide: list[str] | None) -> list[Part]:
    for name in (only or []) + (hide or []):
        model.part(name)
    if only:
        chosen = [model.part(name) for name in only]
    else:
        chosen = list(model._parts.values())  # noqa: SLF001 - same package
    hidden = set(hide or [])
    chosen = [p for p in chosen if p.name not in hidden]
    if not chosen:
        raise KynixError(
            "nothing to render: --only/--hide filtered out every part "
            f"(parts: {model.names})"
        )
    return chosen


def _clipped_mesh(mesh, clip: ClipSpec | None):
    from .rasterizer import _clipped_mesh_fallback
    return _clipped_mesh_fallback(mesh, clip)


def _build_meshes(model: Model, only, hide, highlight: dict[str, str | None],
                  tolerance: float) -> list[dict[str, Any]]:
    """Convert selected parts to rasterizer mesh dicts with colors."""
    import matplotlib.colors as mcolors

    meshes = []
    for part in select_parts(model, only, hide):
        mesh = part.shape.to_mesh(tolerance)
        base = highlight.get(part.name, model.color_of(part)) \
            if part.name in highlight else model.color_of(part)
        rgb = tuple(float(c) for c in mcolors.to_rgb(base))
        alpha = 1.0
        if highlight and part.name not in highlight:
            grey = sum(rgb) / 3
            rgb = (grey * 0.6 + rgb[0] * 0.4,
                   grey * 0.6 + rgb[1] * 0.4,
                   grey * 0.6 + rgb[2] * 0.4)
            alpha = 0.45
        meshes.append({
            "vertices": np.asarray(mesh.vertices, dtype=float),
            "faces": np.asarray(mesh.faces, dtype=int),
            "color": rgb,
            "name": part.name,
        })
    return meshes


def _camera_pos(elev: float, azim: float, target: np.ndarray,
                distance: float) -> np.ndarray:
    el = np.deg2rad(elev)
    az = np.deg2rad(azim)
    cam_dir = np.array([np.cos(el) * np.cos(az), np.cos(el) * np.sin(az), np.sin(el)])
    return target - cam_dir * distance


def render_model(model: Model, output: str | Path, *, view: str = "iso",
                 elev: float | None = None, azim: float | None = None,
                 only: list[str] | None = None, hide: list[str] | None = None,
                 highlight: dict[str, str | None] | None = None,
                 wireframe: bool = False, clip: ClipSpec | None = None,
                 show_bbox: bool = False, focus: str | None = None,
                 zoom: float | None = None, distance: float | None = None,
                 size: tuple[int, int] = (900, 675), tolerance: float = 0.1,
                 title: str | None = None, ground: bool = True,
                 axes: bool = True,
                 bounds: tuple[Vec3, Vec3] | None = None) -> Path:
    """Render ``model`` to a PNG.

    ``bounds`` overrides the auto-framing box (min, max in mm) — animation
    passes the union bounds over all frames so the camera stays fixed and
    motion is actually visible between frames.
    """
    for name in (only or []) + (hide or []):
        model.part(name)
    if focus is not None:
        model.part(focus)
    highlight = highlight or {}
    rows = _build_meshes(model, only, hide, highlight, tolerance)

    # Apply section (real boolean cut with capped face)
    import trimesh
    meshes = []
    for m in rows:
        tm = trimesh.Trimesh(vertices=m["vertices"], faces=m["faces"], process=False)
        if clip is not None:
            axis, op, value = clip
            normal = [0.0, 0.0, 0.0]
            normal[axis] = 1.0 if op == "<=" else -1.0
            origin = [0.0, 0.0, 0.0]
            origin[axis] = value
            try:
                tm = tm.slice_plane(plane_origin=origin, plane_normal=normal, cap=True)
            except Exception:
                pass
        if len(getattr(tm, "faces", [])) == 0:
            continue
        meshes.append({"vertices": np.asarray(tm.vertices, float),
                       "faces": np.asarray(tm.faces, int),
                       "color": m["color"],
                       "name": m["name"]})

    if not meshes:
        raise KynixError(
            "clip removes every face of the selected parts; "
            "move the clip value or flip the comparison"
        )

    e, a = _resolve_view(view, elev, azim)

    # Scene bounds (caller-provided fixed bounds win — animation framing)
    if bounds is not None:
        lo = np.asarray(bounds[0], dtype=float)
        hi = np.asarray(bounds[1], dtype=float)
    else:
        all_verts = np.vstack([m["vertices"] for m in meshes])
        lo = all_verts.min(axis=0)
        hi = all_verts.max(axis=0)
    center = (lo + hi) / 2
    extent = float((hi - lo).max())
    if extent == 0:
        extent = 1.0

    # Camera distance based on framing
    view_dist = extent * 2.5
    if distance is not None:
        view_dist = float(distance)
    if zoom is not None:
        view_dist /= float(zoom)

    cam_pos = _camera_pos(e, a, center, view_dist)
    # At (near-)vertical elevations the +Z up vector is parallel to the view
    # direction and _look_at degenerates; use +Y as up for top/bottom views.
    up = np.array([0.0, 1.0, 0.0]) if abs(e) > 80 else np.array([0.0, 0.0, 1.0])

    img = render_scene(
        meshes, size[0], size[1],
        camera_pos=tuple(cam_pos),
        camera_target=tuple(center),
        camera_up=tuple(up),
        lights=DEFAULT_LIGHTS,
        background=(1.0, 1.0, 1.0),
        show_ground=ground,
        show_axes=axes,
        wireframe=wireframe,
        section=clip,
        supersample=2,
    )

    # Save with optional title overlay
    out = Path(output)
    out.parent.mkdir(parents=True, exist_ok=True)
    if title:
        img = _add_title(img, f"{model.name} — {view}")
    img.save(out, format="PNG")
    return out


def _add_title(img: Image.Image, title: str) -> Image.Image:
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    fig = plt.figure(figsize=(img.width / 100, img.height / 100), dpi=100)
    ax = fig.add_subplot(111)
    ax.imshow(img, interpolation="nearest")
    ax.set_title(title, fontsize=11)
    ax.axis("off")
    from io import BytesIO
    buf = BytesIO()
    fig.savefig(buf, format="png", dpi=100, facecolor="white",
                bbox_inches="tight", pad_inches=0.05)
    plt.close(fig)
    buf.seek(0)
    return Image.open(buf)


def contact_sheet(model: Model, output: str | Path, *,
                  only: list[str] | None = None, hide: list[str] | None = None,
                  highlight: dict[str, str | None] | None = None,
                  size: tuple[int, int] = (1500, 1100),
                  tolerance: float = 0.1) -> Path:
    highlight = highlight or {}
    meshes = _build_meshes(model, only, hide, highlight, tolerance)
    if not meshes:
        raise KynixError("nothing to render: no parts")

    all_verts = np.vstack([m["vertices"] for m in meshes])
    lo = all_verts.min(axis=0)
    hi = all_verts.max(axis=0)
    mid_z = float((lo[2] + hi[2]) / 2)

    panels = [
        ("iso", *VIEWS["iso"], False, None),
        ("front", *VIEWS["front"], False, None),
        ("top", *VIEWS["top"], False, None),
        ("right", *VIEWS["right"], False, None),
        ("back", *VIEWS["back"], False, None),
        ("left", *VIEWS["left"], False, None),
        ("wireframe", *VIEWS["iso"], True, None),
        (f"section z={mid_z:.1f}", *VIEWS["iso"], False, (2, "<=", mid_z)),
        ("bbox", *VIEWS["iso"], False, None),
    ]
    cols, rows_n = 3, 3
    pw = size[0] // cols
    ph = size[1] // rows_n
    canvas = Image.new("RGB", (size[0], size[1]), (255, 255, 255))

    for idx, (label, elev, azim, wire, clip) in enumerate(panels):
        r = idx // cols
        c = idx % cols
        bbox_flag = (label == "bbox")

        # Build meshes with clip applied
        panel_meshes = []
        for m in meshes:
            import trimesh
            tm = trimesh.Trimesh(vertices=m["vertices"], faces=m["faces"], process=False)
            if clip is not None:
                axis, op, value = clip
                normal = [0.0, 0.0, 0.0]
                normal[axis] = 1.0 if op == "<=" else -1.0
                origin = [0.0, 0.0, 0.0]
                origin[axis] = value
                try:
                    tm = tm.slice_plane(plane_origin=origin, plane_normal=normal, cap=True)
                except Exception:
                    pass
            panel_meshes.append({"vertices": np.asarray(tm.vertices, float),
                                 "faces": np.asarray(tm.faces, int),
                                 "color": m["color"],
                                 "name": m["name"]})

        if panel_meshes:
            all_pv = np.vstack([m["vertices"] for m in panel_meshes])
            plo = all_pv.min(axis=0)
            phi = all_pv.max(axis=0)
            pc = (plo + phi) / 2
            pext = float((phi - plo).max())
            if pext == 0:
                pext = 1.0
            vdist = pext * 2.5
            cam_pos = _camera_pos(elev, azim, pc, vdist)

            panel_up = (0.0, 1.0, 0.0) if abs(elev) > 80 else (0.0, 0.0, 1.0)
            img = render_scene(
                panel_meshes, pw, ph,
                camera_pos=tuple(cam_pos),
                camera_target=tuple(pc),
                camera_up=panel_up,
                lights=DEFAULT_LIGHTS,
                show_ground=True,
                show_axes=True,
                wireframe=wire,
                section=clip,
                supersample=2,
            )
        else:
            img = Image.new("RGB", (pw, ph), (255, 255, 255))

        canvas.paste(img, (c * pw, r * ph))

    # Panel labels
    from PIL import ImageDraw
    draw = ImageDraw.Draw(canvas)
    for idx, (label, _, _, _, _) in enumerate(panels):
        r = idx // cols
        c = idx % cols
        draw.text((c * pw + 4, r * ph + 2), label, fill=(0, 0, 0))

    out = Path(output)
    out.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(out, format="PNG")
    return out


def _resolve_view(view: str, elev: float | None, azim: float | None) -> tuple[float, float]:
    if view in VIEWS:
        base_elev, base_azim = VIEWS[view]
    elif elev is None and azim is None:
        raise KynixError(
            f"unknown view {view!r}; use one of {sorted(VIEWS)} or pass --az/--el"
        )
    else:
        base_elev, base_azim = VIEWS["iso"]
    return (base_elev if elev is None else elev,
            base_azim if azim is None else azim)
