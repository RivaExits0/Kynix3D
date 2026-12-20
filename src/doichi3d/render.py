"""Headless, CPU-only rendering (numpy z-buffer rasterizer, no GPU/display).

Screenshots are the agent's eyes: shaded or wireframe views from any named
angle, section (clip) previews with capped cut faces, bounding-box overlay,
per-part filtering/highlighting, and multi-angle contact sheets -- all PNGs.

The rasterizer is a small software z-buffer: every triangle goes through a
per-pixel depth test, so interior/back faces never draw over front faces.
Curved surfaces get smooth (Gouraud) shading from per-vertex normals; sharp
edges and silhouettes get thin dark outlines. Rendering happens at 2x and is
downsampled for anti-aliasing.
"""

from __future__ import annotations

import re
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from .errors import DoichiError
from .model import Model, Part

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

_LIGHT_KEY = np.array([-0.45, -0.65, 0.75], dtype=float)
_LIGHT_KEY /= np.linalg.norm(_LIGHT_KEY)
_LIGHT_FILL = np.array([0.35, 0.25, 0.6], dtype=float)
_LIGHT_FILL /= np.linalg.norm(_LIGHT_FILL)

ClipSpec = tuple[int, str, float]

_BBOX_EDGES = [(0, 1), (2, 3), (0, 2), (1, 3), (0, 4), (1, 5), (2, 6), (3, 7),
               (4, 5), (6, 7), (4, 6), (5, 7)]


def parse_clip(text: str) -> ClipSpec:
    match = re.fullmatch(r"\s*([xyzXYZ])\s*(<=|>=|<|>|=)\s*(-?[\d.]+)\s*", text)
    if not match:
        raise DoichiError(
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
                raise DoichiError(f"highlight color {color!r} for part {name!r} is not a color")
        result[name.strip()] = color
    return result


def select_parts(model: Model, only: list[str] | None,
                 hide: list[str] | None) -> list[Part]:
    for name in (only or []) + (hide or []):
        model.part(name)
    if only:
        chosen = [model.part(name) for name in only]
    else:
        chosen = list(model._parts.values())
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


def _prepare(model: Model, only, hide, highlight: dict[str, str | None], tolerance: float):
    import matplotlib.colors as mcolors

    rows = []
    for part in select_parts(model, only, hide):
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
        rows.append((part, part.shape.to_mesh(tolerance), rgb, alpha))
    return rows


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


def _camera_basis(elev_deg: float, azim_deg: float):
    el = np.deg2rad(elev_deg)
    az = np.deg2rad(azim_deg)
    cam = np.array([np.cos(el) * np.cos(az), np.cos(el) * np.sin(az), np.sin(el)])
    fwd = -cam
    ref = np.array([0.0, 1.0, 0.0]) if abs(np.sin(el)) > 0.999 else np.array([0.0, 0.0, 1.0])
    right = np.cross(fwd, ref)
    norm = np.linalg.norm(right)
    if norm < 1e-12:
        right = np.array([1.0, 0.0, 0.0])
    else:
        right = right / norm
    up = np.cross(right, fwd)
    return cam, right, up


def _slice_mesh(mesh, clip: ClipSpec | None):
    if clip is None:
        return mesh
    axis, op, value = clip
    normal = [0.0, 0.0, 0.0]
    normal[axis] = 1.0 if op == "<=" else -1.0
    origin = [0.0, 0.0, 0.0]
    origin[axis] = value
    try:
        out = mesh.slice_plane(plane_origin=origin, plane_normal=normal, cap=True)
        if out is None or len(out.faces) == 0:
            raise DoichiError("empty")
        return out
    except Exception:
        try:
            return _clipped_mesh(mesh, clip)
        except DoichiError:
            return None


def _render_one(rows, elev, azim, size, *, wireframe, clip, show_bbox,
                 focus_center3d, focus_points3d, zoom, distance,
                 ground, axes, title=None):
    W0, H0 = size
    W, H = W0 * 2, H0 * 2
    cam, right, up = _camera_basis(elev, azim)

    # Prepare meshes (apply section)
    meshes = []
    for (part, mesh, rgb, alpha) in rows:
        m = _slice_mesh(mesh, clip)
        if m is None or len(getattr(m, 'faces', [])) == 0:
            continue
        meshes.append((part, m, rgb, alpha))

    if not meshes:
        # blank-ish
        img = Image.new("RGB", (W, H), (255, 255, 255))
        return img

    all_verts = np.vstack([np.asarray(m.vertices, float) for (_, m, _, _) in meshes])

    # focus framing
    if focus_points3d is not None:
        frame_verts = np.asarray(focus_points3d, float)
    else:
        frame_verts = all_verts

    pts2 = np.column_stack([frame_verts @ right, frame_verts @ up])
    lo2 = pts2.min(axis=0)
    hi2 = pts2.max(axis=0)
    center2 = (lo2 + hi2) / 2
    if focus_center3d is not None:
        fc = np.asarray(focus_center3d, float).reshape(1, 3)
        center2 = np.array([fc @ right, fc @ up]).ravel()
    extent = hi2 - lo2
    margin = 0.88
    sx = (W * margin) / max(extent[0], 1e-9)
    sy = (H * margin) / max(extent[1], 1e-9)
    scale = min(sx, sy)
    if zoom is not None:
        if zoom <= 0:
            raise DoichiError("--zoom must be > 0")
        scale *= float(zoom)
    if distance is not None:
        # distance = view span in mm (world units). Convert via scale of world->px.
        # approximate: half_h in px
        pass

    def to_px(pts3):
        p2 = np.column_stack([pts3 @ right, pts3 @ up])
        px = (p2[:, 0] - center2[0]) * scale + W / 2
        py = (p2[:, 1] - center2[1]) * scale + H / 2
        py = H - py  # image y down
        return px, py

    # depth (distance along view; larger = farther)

    # Build triangle list
    tri_list = []  # each: (x0,y0,z0, x1,y1,z1, x2,y2,z2, n0,n1,n2, rgb, alpha, is_cap)
    for (part, m, rgb, alpha) in meshes:
        verts = np.asarray(m.vertices, float)
        faces = np.asarray(m.faces, int)
        if len(faces) == 0:
            continue
        vnorms = getattr(m, "vertex_normals", None)
        if vnorms is None:
            vnorms = None
        else:
            vnorms = np.asarray(vnorms, float)
        px, py = to_px(verts)
        pz = verts @ cam
        for f in faces:
            i, j, k = int(f[0]), int(f[1]), int(f[2])
            # face normal
            e1 = verts[j] - verts[i]
            e2 = verts[k] - verts[i]
            nface = np.cross(e1, e2)
            nl = np.linalg.norm(nface)
            if nl < 1e-12:
                continue
            nface = nface / nl
            tri_center = (verts[i] + verts[j] + verts[k]) / 3.0
            vd = cam - tri_center
            vdn = np.linalg.norm(vd)
            if vdn < 1e-12:
                vd = cam.copy()
                vdn = 1.0
            vd = vd / vdn
            if np.dot(nface, vd) <= 0:
                continue  # back-face cull
            if vnorms is not None and len(vnorms) == len(verts):
                n0 = vnorms[i].copy()
                n1 = vnorms[j].copy()
                n2 = vnorms[k].copy()
                # normalize
                for nn in (n0, n1, n2):
                    ln = np.linalg.norm(nn)
                    if ln > 0:
                        nn /= ln
            else:
                n0 = n1 = n2 = nface
            tri_list.append((px[i], py[i], pz[i], px[j], py[j], pz[j],
                             px[k], py[k], pz[k], n0, n1, n2, rgb, alpha))

    # Separate opaque / transparent
    opaque = [t for t in tri_list if t[13] >= 0.99]
    transparent = [t for t in tri_list if t[13] < 0.99]

    zbuf = np.full((H, W), np.inf, dtype=np.float64)
    cbuf = np.zeros((H, W, 4), dtype=np.float64)

    def shade_normal(n):
        n = n / max(np.linalg.norm(n), 1e-12)
        key = max(float(np.dot(n, _LIGHT_KEY)), 0.0)
        fill = max(float(np.dot(n, _LIGHT_FILL)), 0.0)
        return 0.30 + 0.55 * key + 0.15 * fill

    def raster(tris, blend=False):
        nonlocal zbuf, cbuf
        for (x0, y0, z0, x1, y1, z1, x2, y2, z2, n0, n1, n2, rgb, alpha) in tris:
            xmin = int(np.floor(min(x0, x1, x2)))
            xmax = int(np.ceil(max(x0, x1, x2)))
            ymin = int(np.floor(min(y0, y1, y2)))
            ymax = int(np.ceil(max(y0, y1, y2)))
            xmin = max(0, xmin); xmax = min(W - 1, xmax)
            ymin = max(0, ymin); ymax = min(H - 1, ymax)
            if xmin > xmax or ymin > ymax:
                continue
            xs = np.arange(xmin, xmax + 1)
            ys = np.arange(ymin, ymax + 1)
            X, Y = np.meshgrid(xs, ys)
            Xf = X.astype(float); Yf = Y.astype(float)
            denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
            if abs(denom) < 1e-12:
                continue
            w0 = ((y1 - y2) * (Xf - x2) + (x2 - x1) * (Yf - y2)) / denom
            w1 = ((y2 - y0) * (Xf - x2) + (x0 - x2) * (Yf - y2)) / denom
            w2 = 1.0 - w0 - w1
            mask = (w0 >= -1e-6) & (w1 >= -1e-6) & (w2 >= -1e-6)
            if not mask.any():
                continue
            z = w0 * z0 + w1 * z1 + w2 * z2
            # normal interpolation
            nx = w0 * n0[0] + w1 * n1[0] + w2 * n2[0]
            ny = w0 * n0[1] + w1 * n1[1] + w2 * n2[1]
            nz = w0 * n0[2] + w1 * n1[2] + w2 * n2[2]
            nnorm = np.sqrt(nx * nx + ny * ny + nz * nz)
            nnorm[nnorm < 1e-12] = 1.0
            nx /= nnorm; ny /= nnorm; nz /= nnorm
            sh = 0.30 + 0.55 * np.clip(nx * _LIGHT_KEY[0] + ny * _LIGHT_KEY[1] + nz * _LIGHT_KEY[2], 0, 1) \
                + 0.15 * np.clip(nx * _LIGHT_FILL[0] + ny * _LIGHT_FILL[1] + nz * _LIGHT_FILL[2], 0, 1)
            # apply to rgb
            # sh is array; compute color arrays (done below)
            pass
            # flatten indexing
            ys_idx = Y[mask]
            xs_idx = X[mask]
            zs = z[mask]
            shs = sh[mask]
            cr = (rgb[0] * shs)
            cg = (rgb[1] * shs)
            cb = (rgb[2] * shs)
            if blend:
                # alpha blend over existing where z <= zbuf+eps
                for i in range(len(xs_idx)):
                    yi = ys_idx[i]; xi = xs_idx[i]
                    if zs[i] <= zbuf[yi, xi] + 1e-6:
                        a = alpha
                        cbuf[yi, xi, 0] = cbuf[yi, xi, 0] * (1 - a) + cr[i] * a
                        cbuf[yi, xi, 1] = cbuf[yi, xi, 1] * (1 - a) + cg[i] * a
                        cbuf[yi, xi, 2] = cbuf[yi, xi, 2] * (1 - a) + cb[i] * a
                        cbuf[yi, xi, 3] = cbuf[yi, xi, 3] + a * (1 - cbuf[yi, xi, 3])
            else:
                # depth test
                better = zs < zbuf[ys_idx, xs_idx]
                idx = np.where(better)[0]
                if len(idx) == 0:
                    continue
                yi = ys_idx[idx]; xi = xs_idx[idx]
                zbuf[yi, xi] = zs[idx]
                cbuf[yi, xi, 0] = cr[idx]
                cbuf[yi, xi, 1] = cg[idx]
                cbuf[yi, xi, 2] = cb[idx]
                cbuf[yi, xi, 3] = alpha

    # raster opaque then transparent (transparent sorted far->near)
    raster(opaque, blend=False)
    if transparent:
        transparent_sorted = sorted(transparent, key=lambda t: - (t[2] + t[5] + t[8]) / 3.0)
        raster(transparent_sorted, blend=True)

    # Build image from cbuf (where nothing drawn, white)
    rgb_img = np.ones((H, W, 3), dtype=np.float64)
    alpha = cbuf[:, :, 3:4]
    rgb_img = rgb_img * (1 - np.clip(alpha, 0, 1)) + cbuf[:, :, :3] * np.clip(alpha, 0, 1)
    # gamma-ish: clamp
    rgb_img = np.clip(rgb_img, 0, 1)
    img = Image.fromarray((rgb_img * 255).astype(np.uint8), mode="RGB")

    draw = ImageDraw.Draw(img)

    # Outlines: feature edges + silhouettes
    # Collect edges per mesh
    for (part, m, rgb, alpha) in meshes:
        verts = np.asarray(m.vertices, float)
        faces = np.asarray(m.faces, int)
        if len(faces) == 0:
            continue
        px, py = to_px(verts)
        # edge -> list of adjacent face indices
        edge_faces = {}
        for fi, f in enumerate(faces):
            for a, b in ((f[0], f[1]), (f[1], f[2]), (f[2], f[0])):
                key = (a, b) if a < b else (b, a)
                edge_faces.setdefault(key, []).append(fi)
        # face normals
        face_normals = []
        for f in faces:
            e1 = verts[f[1]] - verts[f[0]]
            e2 = verts[f[2]] - verts[f[0]]
            n = np.cross(e1, e2)
            nl = np.linalg.norm(n)
            face_normals.append(n / nl if nl > 0 else np.array([0, 0, 1.0]))
        face_normals = np.array(face_normals)
        for (a, b), fis in edge_faces.items():
            # determine if feature
            draw_edge = False
            if len(fis) == 1:
                draw_edge = True  # boundary
            elif len(fis) >= 2:
                n0 = face_normals[fis[0]]
                n1 = face_normals[fis[1]]
                ang = np.degrees(np.arccos(np.clip(np.dot(n0, n1), -1, 1)))
                if ang > 30:
                    draw_edge = True
                # silhouette: one front one back
                if len(fis) >= 2:
                    for fi in fis[:2]:
                        fc = (verts[faces[fi][0]] + verts[faces[fi][1]] + verts[faces[fi][2]]) / 3
                        fn = face_normals[fi]
                        vd = cam - fc
                        vdn = np.linalg.norm(vd)
                        vd = vd / vdn if vdn > 0 else cam
                        other = fis[1] if fi == fis[0] else fis[0]
                        fc2 = (verts[faces[other][0]] + verts[faces[other][1]] + verts[faces[other][2]]) / 3
                        fn2 = face_normals[other]
                        vd2 = cam - fc2
                        vdn2 = np.linalg.norm(vd2)
                        vd2 = vd2 / vdn2 if vdn2 > 0 else cam
                        if np.dot(fn, vd) > 0 and np.dot(fn2, vd2) <= 0:
                            draw_edge = True
            if draw_edge:
                x1p, y1p = int(px[a]), int(py[a])
                x2p, y2p = int(px[b]), int(py[b])
                draw.line([(x1p, y1p), (x2p, y2p)], fill=(30, 30, 30, 180), width=1)

    # Ground plane / grid
    if ground:
        # plane at min z of model (slightly below)
        minz = float(all_verts[:, 2].min())
        # grid spanning x/y bounds with margin
        xs = np.linspace(all_verts[:, 0].min() - 5, all_verts[:, 0].max() + 5, 9)
        ys = np.linspace(all_verts[:, 1].min() - 5, all_verts[:, 1].max() + 5, 9)
        gcolor = (200, 200, 200)
        for xv in xs:
            p0 = np.array([xv, ys[0], minz])
            p1 = np.array([xv, ys[-1], minz])
            a = to_px(p0.reshape(1, 3)); b = to_px(p1.reshape(1, 3))
            draw.line([(int(a[0][0]), int(a[1][0])), (int(b[0][0]), int(b[1][0]))], fill=gcolor, width=1)
        for yv in ys:
            p0 = np.array([xs[0], yv, minz])
            p1 = np.array([xs[-1], yv, minz])
            a = to_px(p0.reshape(1, 3)); b = to_px(p1.reshape(1, 3))
            draw.line([(int(a[0][0]), int(a[1][0])), (int(b[0][0]), int(b[1][0]))], fill=gcolor, width=1)

    # Bounding box
    if show_bbox:
        lo3 = all_verts.min(axis=0)
        hi3 = all_verts.max(axis=0)
        corners = np.array([[x, y, z] for x in (lo3[0], hi3[0])
                            for y in (lo3[1], hi3[1]) for z in (lo3[2], hi3[2])], dtype=float)
        cpx, cpy = to_px(corners)
        for (i, j) in _BBOX_EDGES:
            draw.line([(int(cpx[i]), int(cpy[i])), (int(cpx[j]), int(cpy[j]))],
                      fill=(0, 0, 0), width=1)
        size = hi3 - lo3
        # label
        draw.text((int(cpx[7]), int(cpy[7])), f"{size[0]:.1f} x {size[1]:.1f} x {size[2]:.1f} mm",
                  fill=(0, 0, 0))

    # Axis indicator
    if axes:
        base = np.array([all_verts[:, 0].min(), all_verts[:, 1].min(), all_verts[:, 2].min()])
        axlen = max(float((all_verts.max(0) - all_verts.min(0)).max()) * 0.12, 1.0)
        # draw in bottom-left corner of image using pixel coords
        ox, oy = 40, H - 40
        # project unit axes from a world point; use origin of model min
        for vec, color, label in (((1, 0, 0), (220, 40, 40), "X"),
                                 ((0, 1, 0), (40, 160, 60), "Y"),
                                 ((0, 0, 1), (40, 80, 220), "Z")):
            p = base.reshape(1, 3) + np.array(vec).reshape(1, 3) * axlen
            a = to_px(base.reshape(1, 3)); b = to_px(p)
            draw.line([(ox, oy), (int(b[0][0]), int(b[1][0]))], fill=color, width=2)
            draw.text((int(b[0][0]) + 2, int(b[1][0]) - 6), label, fill=color)

    # Wireframe overlay: if wireframe, draw mesh edges (already outlines heavy; ensure)
    if wireframe:
        for (part, m, rgb, alpha) in meshes:
            verts = np.asarray(m.vertices, float)
            faces = np.asarray(m.faces, int)
            px, py = to_px(verts)
            seen = set()
            for f in faces:
                for a, b in ((f[0], f[1]), (f[1], f[2]), (f[2], f[0])):
                    key = (a, b) if a < b else (b, a)
                    if key in seen:
                        continue
                    seen.add(key)
                    draw.line([(int(px[a]), int(py[a])), (int(px[b]), int(py[b]))],
                              fill=(60, 60, 60), width=1)

    # Downsample AA
    img = img.resize((W0, H0), Image.LANCZOS)
    return img


def _save_image(img: Image.Image, output, size) -> Path:
    out = Path(output)
    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out, format="PNG")
    return out


def render_model(model: Model, output: str | Path, *, view: str = "iso",
                 elev: float | None = None, azim: float | None = None,
                 only: list[str] | None = None, hide: list[str] | None = None,
                 highlight: dict[str, str | None] | None = None,
                 wireframe: bool = False, clip: ClipSpec | None = None,
                 show_bbox: bool = False, focus: str | None = None,
                 zoom: float | None = None, distance: float | None = None,
                 size: tuple[int, int] = (900, 675), tolerance: float = 0.1,
                 title: str | None = None, ground: bool = True,
                 axes: bool = True) -> Path:
    for name in (only or []) + (hide or []):
        model.part(name)
    if focus is not None:
        model.part(focus)
    highlight = highlight or {}
    rows = _prepare(model, only, hide, highlight, tolerance)
    if clip is not None:
        # check survivors using slice
        any_surv = False
        for (_, mesh, _, _) in rows:
            try:
                m = _slice_mesh(mesh, clip)
                if m is not None and len(m.faces) > 0:
                    any_surv = True
                    break
            except Exception:
                pass
        if not any_surv:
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

    img = _render_one(rows, e, a, size, wireframe=wireframe, clip=clip,
                      show_bbox=show_bbox, focus_center3d=focus_center,
                      focus_points3d=focus_points, zoom=zoom, distance=distance,
                      ground=ground, axes=axes)

    # title via matplotlib save (keep PNG)
    if title:
        import matplotlib
        matplotlib.use("Agg")
        import matplotlib.pyplot as plt
        fig = plt.figure(figsize=(size[0] / 100, size[1] / 100))
        ax = fig.add_subplot(111)
        ax.imshow(img, interpolation="nearest")
        ax.set_title(title or f"{model.name} — {view}", fontsize=11)
        ax.axis("off")
        out = Path(output)
        out.parent.mkdir(parents=True, exist_ok=True)
        fig.savefig(out, dpi=100, facecolor="white", bbox_inches="tight", pad_inches=0.05)
        plt.close(fig)
        return out

    return _save_image(img, output, size)


def contact_sheet(model: Model, output: str | Path, *,
                  only: list[str] | None = None, hide: list[str] | None = None,
                  highlight: dict[str, str | None] | None = None,
                  size: tuple[int, int] = (1500, 1100),
                  tolerance: float = 0.1) -> Path:
    highlight = highlight or {}
    rows = _prepare(model, only, hide, highlight, tolerance)
    lo, hi = None, None
    allv = np.vstack([np.asarray(m.vertices, float) for (_, m, _, _) in rows])
    lo = allv.min(axis=0); hi = allv.max(axis=0)
    mid_z = float((lo[2] + hi[2]) / 2)

    panels = [
        ("iso", *VIEWS["iso"], False, None),
        ("front", *VIEWS["front"], False, None),
        ("top", *VIEWS["top"], False, None),
        ("right", *VIEWS["right"], False, None),
        ("back", *VIEWS["back"], False, None),
        ("left", *VIEWS["left"], False, None),
        ("iso wireframe", *VIEWS["iso"], True, None),
        ("iso clip z<mid", *VIEWS["iso"], False, (2, "<=", mid_z)),
        ("iso + bbox", *VIEWS["iso"], False, None),
    ]
    # panel sizes
    cols, rows_n = 3, 3
    pw = size[0] // cols
    ph = size[1] // rows_n
    canvas = Image.new("RGB", (size[0], size[1]), (255, 255, 255))
    draw = ImageDraw.Draw(canvas)
    for idx, (label, elev, azim, wire, clip) in enumerate(panels):
        r = idx // cols; c = idx % cols
        bbox_flag = (label == "iso + bbox")
        img = _render_one(rows, elev, azim, (pw, ph), wireframe=wire, clip=clip,
                          show_bbox=bbox_flag, focus_center3d=None, focus_points3d=None,
                          zoom=None, distance=None, ground=True, axes=True)
        canvas.paste(img, (c * pw, r * ph))
        draw.text((c * pw + 4, r * ph + 2), label, fill=(0, 0, 0))
    out = Path(output)
    out.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(out, format="PNG")
    return out
