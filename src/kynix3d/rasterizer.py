"""Z-buffer rasterizer for headless 3D preview rendering.

Replaces the painter's algorithm with a per-pixel depth test so that
interior faces never draw over front faces and flat faces are shaded
cleanly without triangle fans or visible grids.

CPU-only, headless, numpy vectorised per triangle. Typical model renders
in well under 2 seconds.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Any

import numpy as np
from PIL import Image

ClipSpec = tuple[int, str, float]


@dataclass
class Light:
    direction: tuple[float, float, float]  # points from surface toward light
    intensity: float
    color: tuple[float, float, float] = (1.0, 1.0, 1.0)


# Default lighting: key + fill + ambient. Directions are in *camera* space
# (the space _shade() is called with): the camera sits at +Z looking toward
# -Z, so a light near the camera has a positive Z component. (The previous
# negative-Z lights made every visible face render at ambient-only darkness.)
DEFAULT_LIGHTS = [
    Light(direction=(-0.45, 0.65, 0.75), intensity=0.75),  # key: upper-left of camera
    Light(direction=(0.65, -0.15, 0.55), intensity=0.3),   # fill: right of camera
]
AMBIENT = 0.25


def _normalize(v: np.ndarray) -> np.ndarray:
    n = np.linalg.norm(v)
    if n == 0:
        return v
    return v / n


def _look_at(eye: np.ndarray, target: np.ndarray, up: np.ndarray) -> np.ndarray:
    """Build a view matrix (world -> camera space)."""
    f = _normalize(target - eye)
    r = _normalize(np.cross(f, up))
    u = np.cross(r, f)
    m = np.eye(4)
    m[0, :3] = r
    m[1, :3] = u
    m[2, :3] = -f
    m[0, 3] = -np.dot(r, eye)
    m[1, 3] = -np.dot(u, eye)
    m[2, 3] = np.dot(f, eye)
    return m


def _orthographic(left: float, right: float, bottom: float, top: float,
                  near: float, far: float) -> np.ndarray:
    m = np.eye(4)
    m[0, 0] = 2 / (right - left)
    m[1, 1] = 2 / (top - bottom)
    m[2, 2] = -2 / (far - near)
    m[0, 3] = -(right + left) / (right - left)
    m[1, 3] = -(top + bottom) / (top - bottom)
    m[2, 3] = -(far + near) / (far - near)
    return m


def _project(points3d: np.ndarray, mvp: np.ndarray) -> np.ndarray:
    """Project Nx3 points to Nx3 (x, y, depth) in NDC [-1, 1]."""
    ones = np.ones((len(points3d), 1))
    homogeneous = np.hstack([points3d, ones])
    clip = homogeneous @ mvp.T
    w = clip[:, 3:]
    w[w == 0] = 1e-6
    ndc = clip[:, :3] / w
    return ndc


def _screen_space(ndc: np.ndarray, width: int, height: int) -> np.ndarray:
    """Map NDC [-1,1] to pixel coordinates [0, width-1] x [0, height-1]."""
    x = (ndc[:, 0] + 1) * 0.5 * (width - 1)
    y = (1 - (ndc[:, 1] + 1) * 0.5) * (height - 1)  # flip Y
    z = ndc[:, 2]  # depth in [-1, 1], closer = more negative after ortho
    return np.column_stack([x, y, z])


def _compute_face_normals(vertices: np.ndarray,
                          faces: np.ndarray) -> np.ndarray:
    v0 = vertices[faces[:, 0]]
    v1 = vertices[faces[:, 1]]
    v2 = vertices[faces[:, 2]]
    n = np.cross(v1 - v0, v2 - v0)
    lens = np.linalg.norm(n, axis=1, keepdims=True)
    lens[lens == 0] = 1
    return n / lens


def _compute_vertex_normals(vertices: np.ndarray,
                            faces: np.ndarray) -> np.ndarray:
    """Average face normals at each vertex (smooth shading)."""
    normals = np.zeros_like(vertices)
    face_norms = _compute_face_normals(vertices, faces)
    np.add.at(normals, faces[:, 0], face_norms)
    np.add.at(normals, faces[:, 1], face_norms)
    np.add.at(normals, faces[:, 2], face_norms)
    lens = np.linalg.norm(normals, axis=1, keepdims=True)
    lens[lens == 0] = 1
    return normals / lens


def _edge_mask(vertices: np.ndarray,
               faces: np.ndarray,
               angle_threshold_deg: float = 30.0) -> np.ndarray:
    """Return per-edge mask True where two adjacent faces form a sharp edge."""
    face_norms = _compute_face_normals(vertices, faces)
    # Build edge -> face list
    edges = {}
    for fi, face in enumerate(faces):
        pairs = [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])]
        for a, b in pairs:
            key = (min(a, b), max(a, b))
            edges.setdefault(key, []).append(fi)

    edge_flags = np.zeros((len(faces), 3), dtype=bool)
    cos_thresh = math.cos(math.radians(angle_threshold_deg))

    for (a, b), face_list in edges.items():
        if len(face_list) < 2:
            # Silhouette/boundary edge: mark it so the caller outlines it.
            for fi in face_list:
                face = faces[fi]
                for ei in range(3):
                    if {int(face[ei]), int(face[(ei + 1) % 3])} == {int(a), int(b)}:
                        edge_flags[fi, ei] = True
                        break
            continue
        n0 = face_norms[face_list[0]]
        n1 = face_norms[face_list[1]]
        if np.dot(n0, n1) < cos_thresh:
            # Find which edge index in each face
            for fi in face_list:
                face = faces[fi]
                edge_idx = None
                for ei in range(3):
                    if face[ei] == a and face[(ei + 1) % 3] == b:
                        edge_idx = ei
                        break
                    if face[ei] == b and face[(ei + 1) % 3] == a:
                        edge_idx = ei
                        break
                if edge_idx is not None:
                    edge_flags[fi, edge_idx] = True
    return edge_flags


def _shade(normals: np.ndarray, lights: list[Light],
           ambient: float, view_dir: np.ndarray) -> np.ndarray:
    """Phong-like shading: ambient + diffuse key + diffuse fill."""
    # normals: Nx3, already normalized
    result = np.full((len(normals), 3), ambient, dtype=float)
    for light in lights:
        l = _normalize(np.asarray(light.direction, dtype=float))
        diff = np.clip(normals @ l, 0, 1)
        result += diff[:, None] * np.asarray(light.color) * light.intensity
    result = np.clip(result, 0, 1)
    return result


def _rasterize_triangles(screen_verts: np.ndarray,
                         depths: np.ndarray,
                         face_colors: np.ndarray,
                         face_normals: np.ndarray,
                         vertex_normals: np.ndarray,
                         faces: np.ndarray,
                         width: int, height: int,
                         lights: list[Light], ambient: float,
                         view_dir: np.ndarray,
                         edge_flags: np.ndarray | None,
                         wireframe: bool = False,
                         outline_color: tuple[float, float, float] = (0.05, 0.05, 0.05),
                         outline_width: int = 1,
                         image: np.ndarray | None = None,
                         zbuffer: np.ndarray | None = None,
                         background: tuple[float, float, float] = (1.0, 1.0, 1.0)) -> np.ndarray:
    """Rasterize all triangles with a z-buffer. Returns HxWx3 RGB array.

    When ``image``/``zbuffer`` are given, triangles are drawn into those
    buffers in place (so several meshes accumulate into one frame);
    otherwise fresh buffers filled with ``background`` are created.
    """
    if image is None:
        image = np.full((height, width, 3), background, dtype=float)
    if zbuffer is None:
        zbuffer = np.full((height, width), np.inf, dtype=float)

    # Shade per vertex (smooth normals) then interpolate per pixel.
    shaded_vertices = _shade(vertex_normals, lights, ambient, view_dir)

    for fi in range(len(faces)):
        f = faces[fi]
        tri = screen_verts[f]  # 3x3 (x, y, z)
        # Skip degenerate
        if tri[0, 0] == tri[1, 0] == tri[2, 0] and tri[0, 1] == tri[1, 1] == tri[2, 1]:
            continue

        # Bounding box in screen space
        min_x = max(0, int(np.floor(tri[:, 0].min())))
        max_x = min(width - 1, int(np.ceil(tri[:, 0].max())))
        min_y = max(0, int(np.floor(tri[:, 1].min())))
        max_y = min(height - 1, int(np.ceil(tri[:, 1].max())))
        if min_x > max_x or min_y > max_y:
            continue

        # Create pixel grid for this bbox
        xs = np.arange(min_x, max_x + 1, dtype=float)
        ys = np.arange(min_y, max_y + 1, dtype=float)
        xx, yy = np.meshgrid(xs, ys)
        px = xx.ravel()
        py = yy.ravel()

        # Barycentric coordinates: solve p = v0 + u*(v1-v0) + v*(v2-v0)
        # with Cramer's rule. det(a, b) = a.x*b.y - a.y*b.x, denom = det(e0, e1):
        #   u = det(p-v0, e1) / denom,  v = det(e0, p-v0) / denom,  w = 1-u-v
        # Weights: w -> vertex 0, u -> vertex 1, v -> vertex 2.
        v0, v1, v2 = tri[0], tri[1], tri[2]
        e0 = v1[:2] - v0[:2]
        e1 = v2[:2] - v0[:2]
        denom = e0[0] * e1[1] - e0[1] * e1[0]
        if abs(denom) < 1e-12:
            continue

        p = np.column_stack([px, py])
        d20 = p - v0[:2]
        u = (d20[:, 0] * e1[1] - d20[:, 1] * e1[0]) / denom
        v = (e0[0] * d20[:, 1] - e0[1] * d20[:, 0]) / denom
        w = 1.0 - u - v

        inside = (u >= -1e-4) & (v >= -1e-4) & (w >= -1e-4) & (u <= 1 + 1e-4) & (v <= 1 + 1e-4) & (w <= 1 + 1e-4)
        if not inside.any():
            continue

        # Only keep inside pixels for all interpolants
        u_in = u[inside]
        v_in = v[inside]
        w_in = w[inside]

        # Interpolate depth (w: vertex0, u: vertex1, v: vertex2)
        z = w_in * v0[2] + u_in * v1[2] + v_in * v2[2]
        px_in = px[inside].astype(int)
        py_in = py[inside].astype(int)

        # Depth test (closer = smaller z in NDC orthographic)
        current = zbuffer[py_in, px_in]
        closer = z < current
        if not closer.any():
            continue

        # Update z-buffer
        zbuffer[py_in[closer], px_in[closer]] = z[closer]

        # Interpolate shaded color (w: vertex0, u: vertex1, v: vertex2)
        tri_shade = shaded_vertices[f]  # 3x3
        interp = (w_in[:, None] * tri_shade[0] +
                  u_in[:, None] * tri_shade[1] +
                  v_in[:, None] * tri_shade[2])

        # Apply face color tint
        face_tint = face_colors[fi] if face_colors.ndim == 2 else face_colors
        interp = interp * face_tint[None, :]

        interp = np.clip(interp, 0, 1)

        # Write pixels
        image[py_in[closer], px_in[closer]] = interp[closer]

        # Edges: draw dark lines on sharp edges / silhouette
        if edge_flags is not None and not wireframe:
            ef = edge_flags[fi]
            edge_segments = [(0, 1), (1, 2), (2, 0)]
            for ei, (a, b) in enumerate(edge_segments):
                if ef[ei]:  # sharp or silhouette edge only (not every triangle edge)
                    va = tri[a]
                    vb = tri[b]
                    _draw_line(image, zbuffer, va[:2], vb[:2],
                               outline_color, outline_width,
                               depths=(float(va[2]), float(vb[2])))

    return image


def _draw_line(image: np.ndarray, zbuffer: np.ndarray,
               p0: np.ndarray, p1: np.ndarray,
               color: tuple[float, float, float], width: int,
               depths: tuple[float, float] | None = None) -> None:
    """Draw a dark line (Bresenham-like) into image.

    When endpoint depths (NDC z, closer = smaller) are given, each pixel is
    drawn only where it is at least as close as the z-buffer contents, so
    edges of occluded parts never streak across visible faces.
    """
    h, w = image.shape[:2]
    x0, y0 = int(round(p0[0])), int(round(p0[1]))
    x1, y1 = int(round(p1[0])), int(round(p1[1]))
    dx = abs(x1 - x0)
    dy = abs(y1 - y0)
    sx = 1 if x0 < x1 else -1
    sy = 1 if y0 < y1 else -1
    err = dx - dy
    pts = []
    x, y = x0, y0
    while True:
        pts.append((x, y))
        if x == x1 and y == y1:
            break
        e2 = 2 * err
        if e2 > -dy:
            err -= dy
            x += sx
        if e2 < dx:
            err += dx
            y += sy
    n = max(1, len(pts) - 1)
    for i, (x, y) in enumerate(pts):
        if not (0 <= x < w and 0 <= y < h):
            continue
        if depths is not None:
            z = depths[0] + (depths[1] - depths[0]) * (i / n)
            if z > zbuffer[y, x] + 1e-6:
                continue  # occluded by a closer surface
        for dy2 in range(-width // 2, width // 2 + 1):
            for dx2 in range(-width // 2, width // 2 + 1):
                nx, ny = x + dx2, y + dy2
                if 0 <= nx < w and 0 <= ny < h:
                    image[ny, nx] = np.array(color)


def render_scene(meshes: list[dict], width: int, height: int,
                 camera_pos: tuple[float, float, float],
                 camera_target: tuple[float, float, float],
                 camera_up: tuple[float, float, float] = (0, 0, 1),
                 lights: list[Light] | None = None,
                 background: tuple[float, float, float] = (1.0, 1.0, 1.0),
                 show_ground: bool = True,
                 show_axes: bool = True,
                 wireframe: bool = False,
                 section: tuple[int, str, float] | None = None,
                 supersample: int = 2) -> Image.Image:
    """Render a list of meshes to a PIL Image.

    Each mesh dict: {"vertices": Nx3, "faces": Fx3, "color": (r,g,b),
    "name": str}
    """
    if lights is None:
        lights = DEFAULT_LIGHTS

    ss = max(1, int(supersample))
    rw, rh = width * ss, height * ss

    # Camera matrices
    view = _look_at(np.asarray(camera_pos), np.asarray(camera_target),
                    np.asarray(camera_up))

    # Determine scene bounds from all meshes
    all_verts = np.vstack([m["vertices"] for m in meshes])
    lo = all_verts.min(axis=0)
    hi = all_verts.max(axis=0)
    center = (lo + hi) / 2
    extent = float((hi - lo).max())
    if extent == 0:
        extent = 1.0

    # Orthographic volume that frames the model with margin
    margin = extent * 0.15
    size = extent * 1.1 + margin
    ortho = _orthographic(-size, size, -size, size, 0.1, size * 4)
    mvp = ortho @ view

    # Project all vertices
    all_projected = _project(all_verts, mvp)
    screen_all = _screen_space(all_projected, rw, rh)

    # Build output image
    image = np.full((rh, rw, 3), background, dtype=float)
    zbuffer = np.full((rh, rw), np.inf, dtype=float)

    view_dir = _normalize(np.asarray(camera_target) - np.asarray(camera_pos))

    # Ground first: it has no depth buffer of its own, so drawing it after
    # the meshes streaks grid lines across the model.
    if show_ground:
        _draw_ground(image, zbuffer, center, extent, view, mvp, rw, rh)

    for mesh in meshes:
        verts = mesh["vertices"]
        faces = mesh["faces"]
        color = np.asarray(mesh.get("color", (0.5, 0.5, 0.5)), dtype=float)

        # Project this mesh's vertices
        idx = None  # we need per-mesh indices; recompute projection for simplicity
        proj = _project(verts, mvp)
        screen = _screen_space(proj, rw, rh)

        # Face normals in camera space (use world normals transformed by view rotation)
        view_rot = view[:3, :3]
        face_norms = _compute_face_normals(verts, faces)
        face_norms_cam = (face_norms @ view_rot.T)
        face_norms_cam = face_norms_cam / np.linalg.norm(face_norms_cam, axis=1, keepdims=True)

        # Back-face culling. In camera space the camera sits at +Z looking
        # toward -Z, so a visible face's outward normal points toward the
        # camera: its Z component is positive.
        view_dir_cam = np.array([0.0, 0.0, 1.0])
        front = np.dot(face_norms_cam, view_dir_cam) > 0
        if not front.any():
            # Inverted-winding mesh (all normals point inward): fall back to
            # drawing every face instead of rendering an empty frame.
            front = np.ones(len(faces), dtype=bool)
        culled_faces = faces[front]

        if len(culled_faces) == 0:
            continue

        # Vertex normals for smooth shading
        vertex_norms = _compute_vertex_normals(verts, faces)
        vertex_norms_cam = (vertex_norms @ view_rot.T)
        lens = np.linalg.norm(vertex_norms_cam, axis=1, keepdims=True)
        lens[lens == 0] = 1
        vertex_norms_cam = vertex_norms_cam / lens

        # Edge flags for outlines
        edge_flags = _edge_mask(verts, culled_faces)

        # Shade vertices
        shaded = _shade(vertex_norms_cam, lights, AMBIENT, view_dir_cam)

        # Face colors (repeat per vertex)
        face_colors = np.tile(color, (len(culled_faces), 1))

        # Rasterize into the shared frame/z-buffer (result must be kept:
        # discarding it was the empty-PNG bug).
        image = _rasterize_triangles(screen, proj[:, 2], face_colors,
                                     face_norms_cam[front], shaded,
                                     culled_faces, rw, rh, lights, AMBIENT,
                                     view_dir_cam, edge_flags,
                                     wireframe=wireframe,
                                     image=image, zbuffer=zbuffer,
                                     background=background)

    # Axes indicator
    if show_axes:
        _draw_axes(image, zbuffer, center, extent, view, mvp, rw, rh)

    # Downsample for anti-aliasing
    if ss > 1:
        image = image.reshape(height, ss, width, ss, 3).mean(axis=(1, 3))
        image = np.clip(image, 0, 1)

    image = (np.clip(image, 0, 1) * 255).astype(np.uint8)
    return Image.fromarray(image, "RGB")


def _draw_ground(image: np.ndarray, zbuffer: np.ndarray, center: np.ndarray,
                 extent: float, view: np.ndarray, mvp: np.ndarray,
                 rw: int, rh: int) -> None:
    """Draw a subtle ground grid at the model's base."""
    h, w = image.shape[:2]
    # Ground at min Z
    z_ground = center[2] - extent * 0.5
    # Grid lines
    step = extent / 10
    half = extent * 0.6
    color = np.array([0.9, 0.9, 0.9], dtype=float)

    # Build grid lines as thin boxes
    for i in range(-10, 11):
        x = center[0] + i * step
        # Line along Y
        pts = np.array([
            [x, center[1] - half, z_ground],
            [x, center[1] + half, z_ground],
        ])
        proj = _project(pts, mvp)
        screen = _screen_space(proj, w, h)
        _draw_line(image, zbuffer, screen[0, :2], screen[1, :2], color, 1)

        y = center[1] + i * step
        pts = np.array([
            [center[0] - half, y, z_ground],
            [center[0] + half, y, z_ground],
        ])
        proj = _project(pts, mvp)
        screen = _screen_space(proj, w, h)
        _draw_line(image, zbuffer, screen[0, :2], screen[1, :2], color, 1)


def _clipped_mesh_fallback(mesh, clip: ClipSpec | None):
    """Fallback clip: keep faces whose centroids are on the kept side."""
    if clip is None:
        return mesh
    import trimesh

    axis, op, value = clip
    centers = np.asarray(mesh.triangles_center, dtype=float)[:, axis]
    keep = centers <= value if op == "<=" else centers >= value
    if not keep.any():
        return None
    faces = np.asarray(mesh.faces)[keep]
    used, remapped = np.unique(faces, return_inverse=True)
    return trimesh.Trimesh(
        vertices=np.asarray(mesh.vertices)[used],
        faces=remapped.reshape(faces.shape), process=False,
    )


def _draw_axes(image: np.ndarray, zbuffer: np.ndarray, center: np.ndarray,
               extent: float, view: np.ndarray, mvp: np.ndarray, rw: int,
               rh: int) -> None:
    """Draw small XYZ axis indicator in the bottom-left corner."""
    h, w = image.shape[:2]
    axis_len = extent * 0.15
    origin = center + np.array([0, 0, extent * 0.4])  # float above model
    colors = {"x": np.array([1, 0, 0]), "y": np.array([0, 1, 0]), "z": np.array([0, 0, 1])}
    dirs = {"x": np.array([axis_len, 0, 0]),
            "y": np.array([0, axis_len, 0]),
            "z": np.array([0, 0, axis_len])}

    # Position in bottom-left corner of screen (offset from origin projection)
    proj_origin = _project(np.array([origin]), mvp)[0]
    screen_origin = _screen_space(np.array([proj_origin]), w, h)[0]
    ox, oy = int(screen_origin[0]), int(screen_origin[1])

    # Draw axes as lines from origin (we'll just draw colored lines at fixed screen positions)
    # Simple approach: draw three short lines from a corner point
    pad = 30
    for name, dvec in dirs.items():
        p0 = origin
        p1 = origin + dvec
        pts = np.array([p0, p1])
        proj = _project(pts, mvp)
        screen = _screen_space(proj, w, h)
        # Offset to corner
        screen[:, 0] += ox - screen[0, 0] + pad
        screen[:, 1] += oy - screen[0, 1] + pad
        _draw_line(image, zbuffer, screen[0, :2], screen[1, :2], colors[name], 2)
