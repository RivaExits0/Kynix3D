"""Headless, CPU-only rendering (matplotlib Agg, no GPU/display).

Screenshots are the agent's eyes: shaded or wireframe views from any named
angle, a crude section (clip) preview, bounding-box overlay, per-part
filtering/highlighting, and multi-angle contact sheets -- all small PNGs.

Renderer design: a small orthographic painter's-algorithm renderer built
on matplotlib 2D collections. This is deliberate -- mplot3d's per-collection
depth sorting draws wrong triangles on top of each other for large planar
faces (half a box lid can end up wearing the bottom face's shading). Here
every triangle of every part goes into ONE globally depth-sorted draw,
and large triangles are subdivided first so centroid depth stays local
enough for the sort to be correct.
"""

from __future__ import annotations

import re
from pathlib import Path

import matplotlib

matplotlib.use("Agg")  # must run before pyplot import; headless by design

import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
from matplotlib.collections import LineCollection, PolyCollection  # noqa: E402

from .errors import DoichiError  # noqa: E402
from .model import Model, Part  # noqa: E402

Vec3 = tuple[float, float, float]

# (elevation, azimuth) in degrees; azim=-90 puts the camera on -Y (front).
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

_LIGHT = np.array([-0.45, -0.65, 0.75], dtype=float)
_LIGHT = _LIGHT / np.linalg.norm(_LIGHT)

ClipSpec = tuple[int, str, float]  # axis index, "<="|">=", value

_BBOX_EDGES = [(0, 1), (2, 3), (0, 2), (1, 3), (0, 4), (1, 5), (2, 6), (3, 7),
               (4, 5), (6, 7), (4, 6), (5, 7)]


def parse_clip(text: str) -> ClipSpec:
    """Parse '--clip z<12' / 'z>=0' / 'x=30' (cut at 30 keeping x<=30)."""
    match = re.fullmatch(r"\s*([xyzXYZ])\s*(<=|>=|<|>|=)\s*(-?[\d.]+)\s*", text)
    if not match:
        raise DoichiError(
            f"cannot parse clip {text!r}; use e.g. --clip z<12 or --clip x>=0"
        )
    axis = "xyz".index(match.group(1).lower())
    op = {"<": "<=", "<=": "<=", ">": ">=", ">=": ">=", "=": "<="}[match.group(2)]
    return axis, op, float(match.group(3))


def parse_highlight(model: Model, specs: list[str] | None) -> dict[str, str | None]:
    """Parse ['lid', 'handle:#ff0000'] into {part_name: color-or-None}."""
    result: dict[str, str | None] = {}
    for spec in specs or []:
        name, _, color = spec.partition(":")
        model.part(name.strip())  # raises a helpful error if unknown
        color = color.strip() or None
        if color is not None:
            import matplotlib.colors as mcolors

            if not mcolors.is_color_like(color):
                raise DoichiError(f"highlight color {color!r} for part {name!r} is not a color")
        result[name.strip()] = color
    return result


def select_parts(model: Model, only: list[str] | None,
                 hide: list[str] | None) -> list[Part]:
    """Validate --only/--hide names and return the visible parts."""
    for name in (only or []) + (hide or []):
        model.part(name)
    if only:
        chosen = [model.part(name) for name in only]
    else:
        chosen = list(model._parts.values())  # noqa: SLF001 - same package
    hidden = set(hide or [])
    chosen = [p for p in chosen if p.name not in hidden]
    if not chosen:
        raise DoichiError(
            "nothing to render: --only/--hide filtered out every part "
            f"(parts: {model.names})"
        )
    return chosen


def _clipped_mesh(mesh, clip: ClipSpec | None):
    if clip is None:
        return mesh
    axis, op, value = clip
    centers = np.asarray(mesh.triangles_center, dtype=float)[:, axis]
    keep = centers <= value if op == "<=" else centers >= value
    if not keep.any():
        raise DoichiError(
            f"clip {'xyz'[axis]}{op}{value} removes every face; "
            "move the clip value or flip the comparison"
        )
    import trimesh

    faces = np.asarray(mesh.faces)[keep]
    used, remapped = np.unique(faces, return_inverse=True)
    return trimesh.Trimesh(
        vertices=np.asarray(mesh.vertices)[used],
        faces=remapped.reshape(faces.shape), process=False,
    )


def _clip_has_survivors(rows, clip: ClipSpec | None) -> bool:
    """True if at least one face of any part survives the clip plane."""
    if clip is None:
        return True
    axis, op, value = clip
    for _, mesh, _, _ in rows:
        centers = np.asarray(mesh.triangles_center, dtype=float)[:, axis]
        if bool((centers <= value if op == "<=" else centers >= value).any()):
            return True
    return False


def _prepare(model: Model, only, hide, highlight: dict[str, str | None],
             tolerance: float):
    """Tessellate selected parts once; returns (part, mesh, rgb, alpha) rows."""
    import matplotlib.colors as mcolors

    rows = []
    for part in select_parts(model, only, hide):
        base = highlight.get(part.name, model.color_of(part)) \
            if part.name in highlight else model.color_of(part)
        rgb = tuple(float(c) for c in mcolors.to_rgb(base))  # type: ignore[assignment]
        alpha = 1.0
        if highlight and part.name not in highlight:
            grey = sum(rgb) / 3
            rgb = (grey * 0.6 + rgb[0] * 0.4,
                   grey * 0.6 + rgb[1] * 0.4,
                   grey * 0.6 + rgb[2] * 0.4)
            alpha = 0.45
        rows.append((part, part.shape.to_mesh(tolerance), rgb, alpha))
    return rows


def _bounds(rows) -> tuple[np.ndarray, np.ndarray]:
    lo = np.min([mesh.bounds[0] for _, mesh, _, _ in rows], axis=0)
    hi = np.max([mesh.bounds[1] for _, mesh, _, _ in rows], axis=0)
    return np.asarray(lo, dtype=float), np.asarray(hi, dtype=float)


def _resolve_view(view: str, elev: float | None, azim: float | None) -> tuple[float, float]:
    if view in VIEWS:
        base_elev, base_azim = VIEWS[view]
    elif elev is None and azim is None:
        raise DoichiError(
            f"unknown view {view!r}; use one of {sorted(VIEWS)} or pass --az/--el"
        )
    else:
        base_elev, base_azim = VIEWS["iso"]
    return (base_elev if elev is None else elev,
            base_azim if azim is None else azim)


# -- camera and geometry -------------------------------------------------------

def _camera_basis(elev_deg: float, azim_deg: float):
    """Return (cam_dir, right, up) unit vectors for an orthographic camera.

    cam_dir points from the origin toward the camera. Azimuth -90 (front)
    puts the camera on -Y looking toward +Y with +X to the right; near the
    top/bottom poles the screen-up reference flips to world +Y so the top
    view reads X-right/Y-up (matching the previous mplot3d orientations).
    """
    el = np.deg2rad(elev_deg)
    az = np.deg2rad(azim_deg)
    cam = np.array([np.cos(el) * np.cos(az), np.cos(el) * np.sin(az), np.sin(el)])
    fwd = -cam
    ref = np.array([0.0, 1.0, 0.0]) if abs(np.sin(el)) > 0.999 else np.array([0.0, 0.0, 1.0])
    right = np.cross(fwd, ref)
    norm = np.linalg.norm(right)
    if norm < 1e-12:  # degenerate custom angles; fall back to world X
        right = np.array([1.0, 0.0, 0.0])
    else:
        right = right / norm
    up = np.cross(right, fwd)
    return cam, right, up


def _project(vertices: np.ndarray, right: np.ndarray, up: np.ndarray) -> np.ndarray:
    return np.column_stack([vertices @ right, vertices @ up])


def _subdivide(vertices: np.ndarray, faces: np.ndarray, max_edge: float,
               max_faces: int = 220_000) -> tuple[np.ndarray, np.ndarray]:
    """Split triangles with an edge longer than ``max_edge`` (midpoint, x4).

    Only oversized triangles split, so dense curved surfaces are untouched
    while huge planar triangles become grids the depth sort handles correctly.
    If a pass would exceed ``max_faces`` the previous level is kept.
    """
    verts = np.asarray(vertices, dtype=float)
    tris = np.asarray(faces, dtype=int)
    for _ in range(16):
        if len(tris) == 0 or max_edge <= 0:
            break
        a = verts[tris[:, 0]]
        b = verts[tris[:, 1]]
        c = verts[tris[:, 2]]
        longest = np.maximum(
            np.maximum(np.linalg.norm(b - a, axis=1), np.linalg.norm(c - b, axis=1)),
            np.linalg.norm(a - c, axis=1),
        )
        split = longest > max_edge
        if not split.any():
            break
        vert_list = verts.tolist()
        cache: dict[tuple[int, int], int] = {}

        def midpoint(i: int, j: int) -> int:
            key = (i, j) if i < j else (j, i)
            index = cache.get(key)
            if index is None:
                vi, vj = vert_list[key[0]], vert_list[key[1]]
                vert_list.append([(vi[0] + vj[0]) / 2, (vi[1] + vj[1]) / 2, (vi[2] + vj[2]) / 2])
                index = cache[key] = len(vert_list) - 1
            return index

        new_faces: list[tuple[int, int, int]] = []
        for face, do_split in zip(tris.tolist(), split.tolist()):
            if not do_split:
                new_faces.append(tuple(face))
                continue
            ia, ib, ic = face
            ab, bc, ca = midpoint(ia, ib), midpoint(ib, ic), midpoint(ic, ia)
            new_faces += [(ia, ab, ca), (ab, ib, bc), (ca, bc, ic), (ab, bc, ca)]
        if len(new_faces) > max_faces:
            break
        verts = np.asarray(vert_list, dtype=float)
        tris = np.asarray(new_faces, dtype=int)
    return verts, tris


def _panel_geometries(rows, clip: ClipSpec | None, max_edge: float, cache: dict):
    """Per-part (vertices, faces, shown_mesh) for one clip state, cached.

    ``shown_mesh`` is the (possibly clipped) unsplit mesh, used for wireframe
    edges. Parts entirely beyond the clip plane map to None.
    """
    key_clip = clip
    result = []
    for index, (_, mesh, _, _) in enumerate(rows):
        key = (key_clip, index)
        if key in cache:
            result.append(cache[key])
            continue
        try:
            shown = _clipped_mesh(mesh, clip)
        except DoichiError:
            cache[key] = None
            result.append(None)
            continue
        verts = np.asarray(shown.vertices, dtype=float)
        faces = np.asarray(shown.faces, dtype=int)
        # Dense meshes already have small triangles; only split sparse ones.
        if 0 < len(faces) <= 60_000:
            verts, faces = _subdivide(verts, faces, max_edge)
        entry = (verts, faces, shown)
        cache[key] = entry
        result.append(entry)
    return result


def _triangle_colors(tris: np.ndarray, rgb: tuple[float, float, float],
                     alpha: float) -> np.ndarray:
    normals = np.cross(tris[:, 1] - tris[:, 0], tris[:, 2] - tris[:, 0])
    lengths = np.linalg.norm(normals, axis=1)
    lengths[lengths == 0] = 1.0
    normals = normals / lengths[:, None]
    diffuse = 0.45 + 0.55 * np.clip(normals @ _LIGHT, 0, 1)
    colors = np.empty((len(tris), 4))
    colors[:, 0] = rgb[0] * diffuse
    colors[:, 1] = rgb[1] * diffuse
    colors[:, 2] = rgb[2] * diffuse
    colors[:, 3] = alpha
    return colors


def _unique_edges(faces: np.ndarray) -> np.ndarray:
    edges = np.vstack([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    edges = np.sort(edges, axis=1)
    return np.unique(edges, axis=0)


def _fit(ax, points2d: np.ndarray, center2d: np.ndarray | None,
         zoom: float | None, distance: float | None, ratio: float) -> None:
    lo = points2d.min(axis=0)
    hi = points2d.max(axis=0)
    center = (lo + hi) / 2 if center2d is None else np.asarray(center2d, dtype=float)
    extent = np.maximum(hi - center, center - lo) * 2
    if distance is not None:
        half_h = float(distance) / (2 * ratio)
    else:
        half_h = max(extent[1] / 2, extent[0] / (2 * ratio)) * 1.12
        if zoom is not None:
            if zoom <= 0:
                raise DoichiError("--zoom must be > 0")
            half_h /= float(zoom)
    half_h = max(half_h, 1e-9)
    ax.set_xlim(center[0] - half_h * ratio, center[0] + half_h * ratio)
    ax.set_ylim(center[1] - half_h, center[1] + half_h)
    ax.set_aspect("equal", adjustable="box")
    ax.axis("off")


def _draw_panel(ax, rows, elev: float, azim: float, *, wireframe: bool,
                clip: ClipSpec | None, show_bbox: bool,
                focus_center3d: np.ndarray | None = None,
                focus_points3d: np.ndarray | None = None,
                zoom: float | None = None, distance: float | None = None,
                ratio: float = 4 / 3, cache: dict | None = None) -> None:
    cam, right, up = _camera_basis(elev, azim)
    lo3, hi3 = _bounds(rows)
    max_edge = max(float((hi3 - lo3).max()) / 20, 1e-9)
    geoms = _panel_geometries(rows, clip, max_edge, cache if cache is not None else {})

    polys: list[np.ndarray] = []
    colors: list[np.ndarray] = []
    depths: list[np.ndarray] = []
    wire_segments: list[np.ndarray] = []
    wire_colors: list[np.ndarray] = []
    for (_, _, rgb, alpha), geom in zip(rows, geoms):
        if geom is None:
            continue
        verts, faces, shown = geom
        if len(faces) == 0:
            continue
        tris = verts[faces]
        polys.append(_project(verts, right, up)[faces])
        if wireframe:
            rgba = np.tile(np.array([rgb[0], rgb[1], rgb[2], alpha * 0.18]), (len(faces), 1))
        else:
            rgba = _triangle_colors(tris, rgb, alpha)
        colors.append(rgba)
        depths.append(tris.mean(axis=1) @ cam)
        if wireframe:
            shown_verts = np.asarray(shown.vertices, dtype=float)
            proj = _project(shown_verts, right, up)
            edges = _unique_edges(np.asarray(shown.faces, dtype=int))
            wire_segments.append(proj[edges])
            wire_colors.append(np.tile(
                np.array([rgb[0], rgb[1], rgb[2], 0.9 if alpha >= 1 else alpha]),
                (len(edges), 1)))

    if polys:
        all_polys = np.vstack(polys)
        all_colors = np.vstack(colors)
        all_depths = np.concatenate(depths)
        order = np.argsort(all_depths, kind="stable")  # far -> near
        coll = PolyCollection(
            all_polys[order], facecolors=all_colors[order],
            edgecolors=None if wireframe else (0, 0, 0, 0.07),
            linewidths=0.35 if wireframe else 0.07, antialiased=True,
        )
        ax.add_collection(coll)
    if wire_segments:
        ax.add_collection(LineCollection(
            np.vstack(wire_segments), colors=np.vstack(wire_colors), linewidths=0.35))

    if show_bbox:
        corners = np.array([[x, y, z] for x in (lo3[0], hi3[0])
                            for y in (lo3[1], hi3[1]) for z in (lo3[2], hi3[2])], dtype=float)
        proj_corners = _project(corners, right, up)
        segments = proj_corners[np.asarray(_BBOX_EDGES)]
        ax.add_collection(LineCollection(segments, colors="black", linewidths=0.8))
        size = hi3 - lo3
        ax.text(proj_corners[7, 0], proj_corners[7, 1],
                f"{size[0]:.1f} x {size[1]:.1f} x {size[2]:.1f} mm",
                fontsize=9, color="black", clip_on=False)

    if focus_points3d is not None:
        frame_points = np.asarray(focus_points3d, dtype=float)
    else:
        frame_points = np.vstack([np.asarray(mesh.vertices, dtype=float)
                                  for _, mesh, _, _ in rows])
    center2d = None
    if focus_center3d is not None:
        center2d = _project(np.asarray(focus_center3d, dtype=float).reshape(1, 3), right, up)[0]
    _fit(ax, _project(frame_points, right, up), center2d, zoom, distance, ratio)


def _save(fig, output: str | Path, size: tuple[int, int]) -> Path:
    out = Path(output)
    out.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(out, dpi=100, facecolor="white", bbox_inches="tight", pad_inches=0.05)
    plt.close(fig)
    return out


def render_model(model: Model, output: str | Path, *, view: str = "iso",
                 elev: float | None = None, azim: float | None = None,
                 only: list[str] | None = None, hide: list[str] | None = None,
                 highlight: dict[str, str | None] | None = None,
                 wireframe: bool = False, clip: ClipSpec | None = None,
                 show_bbox: bool = False, focus: str | None = None,
                 zoom: float | None = None, distance: float | None = None,
                 size: tuple[int, int] = (900, 675), tolerance: float = 0.1,
                 title: str | None = None) -> Path:
    """Render one PNG view of ``model`` (headless). Returns the output path."""
    for name in (only or []) + (hide or []):
        model.part(name)
    if focus is not None:
        model.part(focus)
    highlight = highlight or {}
    rows = _prepare(model, only, hide, highlight, tolerance)
    if clip is not None and not _clip_has_survivors(rows, clip):
        axis, op, value = clip
        raise DoichiError(
            f"clip {'xyz'[axis]}{op}{value} removes every face of the "
            "selected parts; move the clip value or flip the comparison"
        )
    e, a = _resolve_view(view, elev, azim)

    focus_center = None
    focus_points = None
    if focus is not None:
        part = model.part(focus)
        plo, phi = part.shape.bbox
        focus_center = (np.asarray(plo, dtype=float) + np.asarray(phi, dtype=float)) / 2
        mesh_by_name = {p.name: mesh for p, mesh, _, _ in rows}
        if focus in mesh_by_name:
            focus_points = np.asarray(mesh_by_name[focus].vertices, dtype=float)
        else:
            focus_points = np.asarray(part.shape.to_mesh(tolerance).vertices, dtype=float)

    fig = plt.figure(figsize=(size[0] / 100, size[1] / 100))
    ax = fig.add_subplot(111)
    _draw_panel(ax, rows, e, a, wireframe=wireframe, clip=clip,
                show_bbox=show_bbox, focus_center3d=focus_center,
                focus_points3d=focus_points, zoom=zoom, distance=distance,
                ratio=size[0] / size[1], cache={})
    ax.set_title(title or f"{model.name} — {view}", fontsize=11)
    return _save(fig, output, size)


def contact_sheet(model: Model, output: str | Path, *,
                  only: list[str] | None = None, hide: list[str] | None = None,
                  highlight: dict[str, str | None] | None = None,
                  size: tuple[int, int] = (1500, 1100),
                  tolerance: float = 0.1) -> Path:
    """Render a 3x3 sheet: iso/front/top · right/back/left · wireframe/clip/bbox."""
    highlight = highlight or {}
    rows = _prepare(model, only, hide, highlight, tolerance)
    lo, hi = _bounds(rows)
    mid_z = float((lo[2] + hi[2]) / 2)

    panels: list[tuple[str, float, float, bool, ClipSpec | None, bool]] = [
        ("iso", *VIEWS["iso"], False, None, False),
        ("front", *VIEWS["front"], False, None, False),
        ("top", *VIEWS["top"], False, None, False),
        ("right", *VIEWS["right"], False, None, False),
        ("back", *VIEWS["back"], False, None, False),
        ("left", *VIEWS["left"], False, None, False),
        ("iso wireframe", *VIEWS["iso"], True, None, False),
        ("iso clip z<mid", *VIEWS["iso"], False, (2, "<=", mid_z), False),
        ("iso + bbox", *VIEWS["iso"], False, None, True),
    ]
    cache: dict = {}
    fig = plt.figure(figsize=(size[0] / 100, size[1] / 100))
    for index, (label, elev, azim, wire, clip, bbox_flag) in enumerate(panels, start=1):
        ax = fig.add_subplot(3, 3, index)
        _draw_panel(ax, rows, elev, azim, wireframe=wire, clip=clip,
                    show_bbox=bbox_flag, ratio=size[0] / size[1], cache=cache)
        ax.set_title(label, fontsize=10)
    fig.suptitle(f"{model.name} — contact sheet", fontsize=13)
    return _save(fig, output, size)
