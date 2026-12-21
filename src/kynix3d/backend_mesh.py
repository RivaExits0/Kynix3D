"""Mesh backend: trimesh primitives + manifold3d booleans.

This is the lightweight path (no OpenCascade). Primitives are tessellated
meshes; booleans are delegated to manifold3d through trimesh. STEP export
and fillets are not available here -- see the build123d backend.
"""

from __future__ import annotations

from typing import Any

import numpy as np
import trimesh

from .errors import KynixError

Vec3 = tuple[float, float, float]


def _mesh(obj: Any) -> trimesh.Trimesh:
    """Normalize a trimesh boolean result (Trimesh or Scene) to one Trimesh."""
    if isinstance(obj, trimesh.Scene):
        meshes = list(obj.geometry.values())
        if not meshes:
            raise KynixError("boolean operation produced no geometry (empty result)")
        obj = trimesh.util.concatenate(meshes) if len(meshes) > 1 else meshes[0]
    if not isinstance(obj, trimesh.Trimesh):
        raise KynixError(f"boolean operation returned unexpected type: {type(obj).__name__}")
    return obj


def _frustum(r_bottom: float, r_top: float, height: float, sections: int) -> trimesh.Trimesh:
    """Tessellated cone frustum along +Z, centered at the origin."""
    angles = np.linspace(0, 2 * np.pi, sections, endpoint=False)
    cos, sin = np.cos(angles), np.sin(angles)
    z0, z1 = -height / 2, height / 2
    bottom = np.column_stack([r_bottom * cos, r_bottom * sin, np.full(sections, z0)])
    top = np.column_stack([r_top * cos, r_top * sin, np.full(sections, z1)])
    center_b = np.array([[0.0, 0.0, z0]])
    center_t = np.array([[0.0, 0.0, z1]])
    verts = np.vstack([bottom, top, center_b, center_t])
    cb, ct = 2 * sections, 2 * sections + 1
    faces: list[tuple[int, int, int]] = []
    for i in range(sections):
        j = (i + 1) % sections
        faces.append((i, j, sections + j))        # side
        faces.append((i, sections + j, sections + i))
        if r_bottom > 0:
            faces.append((j, i, cb))              # bottom cap
        if r_top > 0:
            faces.append((sections + i, sections + j, ct))  # top cap
    mesh = trimesh.Trimesh(vertices=verts, faces=np.array(faces), process=True)
    mesh.fix_normals()
    return mesh


class MeshBackend:
    """Stateless backend; every method returns a new trimesh.Trimesh."""

    name = "mesh"
    supports_step = False
    supports_fillet = False

    # -- primitives ---------------------------------------------------------
    def box(self, size: Vec3) -> trimesh.Trimesh:
        return trimesh.creation.box(extents=np.asarray(size, dtype=float))

    def cylinder(self, radius: float, height: float, sections: int = 64) -> trimesh.Trimesh:
        return trimesh.creation.cylinder(
            radius=radius, height=height, sections=sections, segment=None
        )

    def sphere(self, radius: float) -> trimesh.Trimesh:
        # trimesh >= 5 renamed ico_sphere -> icosphere; support both.
        make = getattr(trimesh.creation, "icosphere", None) or \
            trimesh.creation.ico_sphere
        return make(subdivisions=3, radius=radius)

    def cone(self, r_bottom: float, r_top: float, height: float,
             sections: int = 64) -> trimesh.Trimesh:
        if r_bottom == r_top:
            return self.cylinder(r_bottom, height, sections)
        return _frustum(r_bottom, r_top, height, sections)

    def torus(self, major_radius: float, minor_radius: float) -> trimesh.Trimesh:
        return trimesh.creation.torus(
            major_radius=major_radius, minor_radius=minor_radius,
            major_segments=48, minor_segments=24,
        )

    def revolve(self, profile: list[tuple[float, float]], angle_deg: float = 360.0,
                sections: int = 64) -> trimesh.Trimesh:
        """Lathe a closed (radius, z) profile around the Z axis.

        ``profile`` points are ordered around the cross-section (either
        winding works; normals are fixed afterwards). Radius 0 points are
        allowed (poles become duplicated vertices, cleaned by to_mesh()).
        """
        if len(profile) < 3:
            raise KynixError("revolve profile needs at least 3 points")
        if sections < 3:
            raise KynixError("revolve sections must be >= 3")
        if not (0 < angle_deg <= 360):
            raise KynixError("revolve angle must be in (0, 360]")
        pts = [(float(r), float(z)) for r, z in profile]
        if any(r < 0 for r, _ in pts):
            raise KynixError("revolve profile radius must be >= 0")
        full = angle_deg >= 360.0
        rings = sections if full else sections + 1
        thetas = [2 * np.pi * i / sections for i in range(rings)]
        verts: list[tuple[float, float, float]] = []
        for r, z in pts:
            for th in thetas:
                verts.append((r * np.cos(th), r * np.sin(th), z))
        faces: list[tuple[int, int, int]] = []
        n = len(pts)
        for i in range(n):
            i2 = (i + 1) % n
            for j in range(sections):
                j2 = (j + 1) % sections if full else j + 1
                a = i * rings + j
                b = i * rings + j2
                c = i2 * rings + j2
                d = i2 * rings + j
                faces.append((a, b, c))
                faces.append((a, c, d))
        mesh = trimesh.Trimesh(vertices=np.array(verts, dtype=float),
                               faces=np.array(faces), process=False)
        mesh.fix_normals()
        return mesh

    def mirror(self, obj: trimesh.Trimesh, axis: str = "X") -> trimesh.Trimesh:
        """Mirror across the world plane through the origin (axis = normal)."""
        key = str(axis).upper()
        if key not in ("X", "Y", "Z"):
            raise KynixError(f"unknown mirror axis {axis!r}: use 'X', 'Y' or 'Z'")
        scale = [1.0, 1.0, 1.0]
        scale["XYZ".index(key)] = -1.0
        out = obj.copy()
        out.apply_scale(scale)
        out.invert()  # negative determinant flipped winding; restore outward normals
        return out

    def subdivide(self, obj: trimesh.Trimesh, levels: int = 1) -> trimesh.Trimesh:
        """Midpoint-subdivide the mesh ``levels`` times (finer facets)."""
        if levels < 1:
            raise KynixError("subdivide levels must be >= 1")
        out = obj
        for _ in range(int(levels)):
            out = out.subdivide()
        out.fix_normals()
        return out

    def extrude_polygon(self, points: list[tuple[float, float]],
                        height: float) -> trimesh.Trimesh:
        try:
            from shapely.geometry import Polygon
        except ImportError as exc:  # pragma: no cover
            raise KynixError(
                "extrude_polygon needs shapely: pip install kynix3d"
            ) from exc
        if len(points) < 3:
            raise KynixError("extrude_polygon needs at least 3 points")
        return trimesh.creation.extrude_polygon(Polygon(points), height=height)

    # -- transforms ---------------------------------------------------------
    def translate(self, obj: trimesh.Trimesh, offset: Vec3) -> trimesh.Trimesh:
        out = obj.copy()
        out.apply_translation(np.asarray(offset, dtype=float))
        return out

    def rotate(self, obj: trimesh.Trimesh, axis: Vec3, angle_deg: float) -> trimesh.Trimesh:
        out = obj.copy()
        matrix = trimesh.transformations.rotation_matrix(
            np.deg2rad(angle_deg), np.asarray(axis, dtype=float), point=[0, 0, 0]
        )
        out.apply_transform(matrix)
        return out

    # -- booleans -----------------------------------------------------------
    def _boolean(self, op: str, a: trimesh.Trimesh, b: trimesh.Trimesh) -> trimesh.Trimesh:
        func = {"union": trimesh.boolean.union,
                "cut": trimesh.boolean.difference,
                "intersect": trimesh.boolean.intersection}[op]
        try:
            return _mesh(func([a, b], engine="manifold", check_volume=False))
        except Exception as exc:
            raise KynixError(
                f"mesh boolean '{op}' failed ({exc}). "
                "Is manifold3d installed? pip install manifold3d"
            ) from exc

    def union(self, a, b):
        return self._boolean("union", a, b)

    def cut(self, a, b):
        return self._boolean("cut", a, b)

    def intersect(self, a, b):
        return self._boolean("intersect", a, b)

    def scale(self, obj: trimesh.Trimesh, factor: float) -> trimesh.Trimesh:
        out = obj.copy()
        out.apply_scale(factor)
        return out

    def fillet(self, obj, radius):
        raise KynixError(
            "fillet is not available in the mesh backend. "
            "Install the CAD backend (pip install 'kynix3d[cad]') or set "
            "KYNIX3D_BACKEND=build123d."
        )

    def chamfer(self, obj, length):
        raise KynixError(
            "chamfer is not available in the mesh backend. "
            "Install the CAD backend (pip install 'kynix3d[cad]') or set "
            "KYNIX3D_BACKEND=build123d."
        )

    # -- queries ------------------------------------------------------------
    def tessellate(self, obj, tolerance: float = 0.1):
        return np.asarray(obj.vertices, dtype=float), np.asarray(obj.faces)

    def volume(self, obj) -> float:
        return abs(float(obj.volume))

    def area(self, obj) -> float:
        return float(obj.area)

    def bbox(self, obj) -> tuple[Vec3, Vec3]:
        lo, hi = obj.bounds
        return tuple(float(v) for v in lo), tuple(float(v) for v in hi)  # type: ignore[return-value]
