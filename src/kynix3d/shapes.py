"""Shape wrapper and primitive constructors.

Units are millimetres everywhere. Primitives are centered at the origin
unless ``at=`` is given; cylinders and cones run along +Z unless ``axis=``
says otherwise. Operations return new shapes (the receiver is unchanged),
so a shape can safely be reused in several parts.
"""

from __future__ import annotations

import math
from typing import Any

from .backends import get_backend
from .errors import KynixError

Vec3 = tuple[float, float, float]

_AXES: dict[str, Vec3] = {"x": (1.0, 0.0, 0.0), "y": (0.0, 1.0, 0.0), "z": (0.0, 0.0, 1.0)}


def _axis_vector(axis: str | Vec3) -> Vec3:
    if isinstance(axis, str):
        key = axis.lower()
        if key not in _AXES:
            raise KynixError(f"unknown axis {axis!r}: use 'X', 'Y', 'Z' or a 3-tuple")
        return _AXES[key]
    vec = tuple(float(c) for c in axis)
    if len(vec) != 3:
        raise KynixError(f"axis must have 3 components, got {axis!r}")
    length = math.sqrt(sum(c * c for c in vec))
    if length == 0:
        raise KynixError("axis must not be the zero vector")
    return (vec[0] / length, vec[1] / length, vec[2] / length)  # type: ignore[return-value]


class Shape:
    """A solid from one backend, with cabinet-style operators.

    ``a + b`` union, ``a - b`` cut, ``a & b`` intersect. Raises
    :class:`KynixError` if the two shapes come from different backends.
    """

    def __init__(self, obj: Any, backend: Any):
        self._obj = obj
        self.backend = backend

    # -- construction -------------------------------------------------------
    @classmethod
    def from_native(cls, obj: Any, backend: Any) -> "Shape":
        return cls(obj, backend)

    def copy(self) -> "Shape":
        try:
            return Shape(self._obj.copy(), self.backend)
        except Exception:
            return Shape(self._obj, self.backend)

    # -- transforms ---------------------------------------------------------
    def translate(self, offset: Vec3) -> "Shape":
        """Move by ``offset`` (mm). Returns a new shape."""
        vec = tuple(float(c) for c in offset)
        if len(vec) != 3:
            raise KynixError(f"translate offset must have 3 components, got {offset!r}")
        return Shape(self.backend.translate(self._obj, vec), self.backend)  # type: ignore[arg-type]

    def rotate(self, axis: str | Vec3, angle_deg: float) -> "Shape":
        """Rotate around an axis through the origin. Returns a new shape."""
        vec = _axis_vector(axis)
        return Shape(self.backend.rotate(self._obj, vec, float(angle_deg)), self.backend)

    def fillet(self, radius: float) -> "Shape":
        """Round all edges (build123d backend only, v0.1)."""
        return Shape(self.backend.fillet(self._obj, float(radius)), self.backend)

    def chamfer(self, length: float) -> "Shape":
        """Bevel all edges (build123d backend only, v0.1)."""
        return Shape(self.backend.chamfer(self._obj, float(length)), self.backend)

    def mirror(self, axis: str = "X") -> "Shape":
        """Mirror across the world plane through the origin (axis = plane normal)."""
        return Shape(self.backend.mirror(self._obj, str(axis).upper()),
                     self.backend)

    def subdivide(self, levels: int = 1) -> "Shape":
        """Finer mesh facets (mesh backend only; see backend error on CAD)."""
        return Shape(self.backend.subdivide(self._obj, int(levels)),
                     self.backend)

    def scale(self, factor: float) -> "Shape":
        """Uniform scale about the origin. Returns a new shape."""
        if factor <= 0:
            raise KynixError(f"scale factor must be > 0, got {factor}")
        return Shape(self.backend.scale(self._obj, float(factor)), self.backend)

    # -- booleans -----------------------------------------------------------
    def _check(self, other: "Shape") -> None:
        if not isinstance(other, Shape):
            raise KynixError(f"expected a Shape, got {type(other).__name__}")
        if other.backend.name != self.backend.name:
            raise KynixError(
                f"cannot combine {self.backend.name} and {other.backend.name} shapes; "
                "recreate both with the same backend (KYNIX3D_BACKEND=...)"
            )

    def union(self, other: "Shape") -> "Shape":
        self._check(other)
        return Shape(self.backend.union(self._obj, other._obj), self.backend)

    def cut(self, other: "Shape") -> "Shape":
        self._check(other)
        return Shape(self.backend.cut(self._obj, other._obj), self.backend)

    def intersect(self, other: "Shape") -> "Shape":
        self._check(other)
        return Shape(self.backend.intersect(self._obj, other._obj), self.backend)

    __add__ = union
    __sub__ = cut
    __and__ = intersect
    __or__ = union

    # -- queries ------------------------------------------------------------
    @property
    def volume_mm3(self) -> float:
        return self.backend.volume(self._obj)

    @property
    def area_mm2(self) -> float:
        return self.backend.area(self._obj)

    @property
    def bbox(self) -> tuple[Vec3, Vec3]:
        """(min corner, max corner) in mm."""
        return self.backend.bbox(self._obj)

    @property
    def size(self) -> Vec3:
        lo, hi = self.bbox
        return (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])

    def tessellate(self, tolerance: float = 0.1):
        """Return (vertices, faces) as numpy arrays for rendering/export."""
        import numpy as np

        verts, faces = self.backend.tessellate(self._obj, tolerance)
        return np.asarray(verts, dtype=float), np.asarray(faces, dtype=int)

    def to_mesh(self, tolerance: float = 0.1):
        """Tessellate into a trimesh.Trimesh (used for render/validate/mesh export).

        CAD tessellations contain duplicate seam vertices and degenerate
        triangles at sphere poles/fillet seams. Welding vertices at
        1e-5 mm (far below print/render scale) and dropping degenerate
        faces turns those into watertight meshes; without this step
        perfectly valid CAD solids report as open meshes.
        """
        import numpy as np
        import trimesh

        verts, faces = self.tessellate(tolerance)
        if len(faces) == 0:
            raise KynixError("shape tessellated to zero faces; is it a valid solid?")
        mesh = trimesh.Trimesh(vertices=np.array(verts, dtype=float, copy=True),
                               faces=np.array(faces, copy=True), process=False)
        try:
            trimesh.grouping.merge_vertices(mesh, digits_vertex=5)
        except (TypeError, AttributeError):  # very old trimesh: default process
            mesh.process()
        try:
            keep = np.asarray(mesh.nondegenerate_faces(), dtype=bool)
            if keep.shape == (len(mesh.faces),) and not keep.all():
                mesh.faces = np.asarray(mesh.faces)[keep]
        except Exception:
            pass
        mesh.remove_unreferenced_vertices()
        mesh.fix_normals()
        return mesh

    def __repr__(self) -> str:  # pragma: no cover - debugging aid
        try:
            size = self.size
            return (f"<Shape backend={self.backend.name} "
                    f"size={size[0]:.1f}x{size[1]:.1f}x{size[2]:.1f}mm "
                    f"vol={self.volume_mm3:.1f}mm3>")
        except Exception:
            return f"<Shape backend={self.backend.name}>"

    __str__ = __repr__


# -- primitives -------------------------------------------------------------

def _finish(shape: Shape, at: Vec3 | None, axis: str | Vec3 | None) -> Shape:
    """Apply axis rotation (cylinders/cones only) then translation."""
    if axis is not None:
        vec = _axis_vector(axis)
        if vec != (0.0, 0.0, 1.0):
            # Rotate +Z onto the requested axis: for X use -90 about Y,
            # for Y use +90 about X; arbitrary axes go through the backend.
            if vec == (1.0, 0.0, 0.0):
                shape = shape.rotate("Y", 90)
            elif vec == (0.0, 1.0, 0.0):
                shape = shape.rotate("X", -90)
            else:
                import numpy as np
                z = np.array([0.0, 0.0, 1.0])
                vv = np.asarray(vec, dtype=float)
                cross = np.cross(z, vv)
                sin = float(np.linalg.norm(cross))
                cos = float(np.dot(z, vv))
                if sin < 1e-9:
                    if cos < 0:  # vec is -Z
                        shape = shape.rotate("X", 180)
                    # else vec is +Z: no rotation
                else:
                    angle = math.degrees(math.acos(max(-1.0, min(1.0, cos))))
                    shape = shape.rotate(tuple(cross / sin), angle)
    if at is not None:
        shape = shape.translate(tuple(float(c) for c in at))
    return shape


def box(length: float, width: float, height: float, *,
        at: Vec3 | None = None, backend: str | None = None) -> Shape:
    """Axis-aligned box of ``length`` x ``width`` x ``height`` mm, centered."""
    if min(length, width, height) <= 0:
        raise KynixError("box dimensions must all be > 0")
    be = get_backend(backend)
    shape = Shape(be.box((float(length), float(width), float(height))), be)
    return _finish(shape, at, None)


def cylinder(radius: float, height: float, *,
             at: Vec3 | None = None, axis: str | Vec3 = "Z",
             segments: int = 64, backend: str | None = None) -> Shape:
    """Solid cylinder along +Z by default (mesh backend honors ``segments``)."""
    if radius <= 0 or height <= 0:
        raise KynixError("cylinder radius and height must be > 0")
    be = get_backend(backend)
    shape = Shape(be.cylinder(float(radius), float(height), int(segments)), be)
    return _finish(shape, at, axis)


def sphere(radius: float, *, at: Vec3 | None = None,
           backend: str | None = None) -> Shape:
    """Solid sphere centered at the origin (or ``at``)."""
    if radius <= 0:
        raise KynixError("sphere radius must be > 0")
    be = get_backend(backend)
    shape = Shape(be.sphere(float(radius)), be)
    return _finish(shape, at, None)


def cone(radius_bottom: float, radius_top: float, height: float, *,
         at: Vec3 | None = None, axis: str | Vec3 = "Z",
         segments: int = 64, backend: str | None = None) -> Shape:
    """Cone/frustum along +Z: ``radius_top=0`` is a pointed cone."""
    if radius_bottom < 0 or radius_top < 0 or height <= 0:
        raise KynixError("cone radii must be >= 0 and height > 0")
    if radius_bottom == 0 and radius_top == 0:
        raise KynixError("cone needs at least one radius > 0")
    be = get_backend(backend)
    shape = Shape(be.cone(float(radius_bottom), float(radius_top),
                          float(height), int(segments)), be)
    return _finish(shape, at, axis)


def torus(major_radius: float, minor_radius: float, *,
          at: Vec3 | None = None, backend: str | None = None) -> Shape:
    """Torus ring in the XY plane (axis +Z)."""
    if major_radius <= 0 or minor_radius <= 0:
        raise KynixError("torus radii must be > 0")
    be = get_backend(backend)
    shape = Shape(be.torus(float(major_radius), float(minor_radius)), be)
    return _finish(shape, at, None)


def wedge(length: float, width: float, height: float, *,
          at: Vec3 | None = None, backend: str | None = None) -> Shape:
    """Right wedge: triangular profile in XY extruded along Z, centered.

    The vertical face is at x=-length/2; the slope descends toward +X.
    Volume is length*width*height/2.
    """
    if min(length, width, height) <= 0:
        raise KynixError("wedge dimensions must all be > 0")
    be = get_backend(backend)
    tri = [(-length / 2, -width / 2), (length / 2, -width / 2),
           (-length / 2, width / 2)]
    shape = Shape(be.extrude_polygon(tri, float(height)), be)
    shape = shape.translate((0, 0, -float(height) / 2))
    return _finish(shape, at, None)


def pipe(outer_radius: float, inner_radius: float, height: float, *,
         at: Vec3 | None = None, axis: str | Vec3 = "Z",
         backend: str | None = None) -> Shape:
    """Hollow tube (cylinder shell) along ``axis``, centered at origin/``at``."""
    if outer_radius <= 0 or height <= 0:
        raise KynixError("pipe outer radius and height must be > 0")
    if not (0 <= inner_radius < outer_radius):
        raise KynixError("pipe inner radius must be >= 0 and < outer radius")
    be = get_backend(backend)
    outer = Shape(be.cylinder(float(outer_radius), float(height), 64), be)
    if inner_radius > 0:
        inner = Shape(be.cylinder(float(inner_radius), float(height) + 2.0, 64), be)
        shape = outer.cut(inner)
    else:
        shape = outer
    return _finish(shape, at, axis)


def revolve(profile: list[tuple[float, float]], *,
            angle: float = 360.0, sections: int = 64,
            at: Vec3 | None = None, axis: str | Vec3 = "Z",
            backend: str | None = None) -> Shape:
    """Lathe a closed (radius, z) profile around the Z axis (Blender "spin").

    ``profile`` is a closed polygon cross-section: radius >= 0 from the axis,
    z along it. A rectangle [(5,0),(15,0),(15,10),(5,10)] makes a tube;
    [(0,0),(10,0),(0,10)] makes a cone. ``angle`` < 360 leaves a wedge open.
    """
    be = get_backend(backend)
    shape = Shape(be.revolve([(float(r), float(z)) for r, z in profile],
                             float(angle), int(sections)), be)
    return _finish(shape, at, axis)


def array(shape: Shape, offset: Vec3, count: int) -> Shape:
    """Blender-style array modifier: ``count`` copies stepped by ``offset``, unioned."""
    if count < 1:
        raise KynixError(f"array count must be >= 1, got {count}")
    result = shape
    for i in range(1, int(count)):
        step = tuple(float(offset[k]) * i for k in range(3))
        result = result.union(shape.translate(step))
    return result


def extrude_polygon(points: list[tuple[float, float]], height: float, *,
                    at: Vec3 | None = None, backend: str | None = None) -> Shape:
    """Extrude a 2D polygon (XY) upward by ``height`` mm (z: 0..height, before ``at``)."""
    if height <= 0:
        raise KynixError("extrude_polygon height must be > 0")
    pts = [(float(x), float(y)) for x, y in points]
    be = get_backend(backend)
    shape = Shape(be.extrude_polygon(pts, float(height)), be)
    return _finish(shape, at, None)
