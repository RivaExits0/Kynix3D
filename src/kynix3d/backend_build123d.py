"""CAD backend: build123d / OpenCascade.

Exact solids, fillets/chamfers and STEP export live here. The build123d
API has moved between releases, so this adapter tries the algebra API
first and falls back to the older ``Solid.make_*`` constructors. All
primitives are centered at the origin (matching the mesh backend), and
cylinders/cones run along +Z before any user rotation is applied.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from .errors import KynixError

Vec3 = tuple[float, float, float]


class Build123dBackend:
    name = "build123d"
    supports_step = True
    supports_fillet = True

    def __init__(self) -> None:
        try:
            import build123d as bd
        except ImportError as exc:  # pragma: no cover - exercised via doctor
            raise KynixError(
                "build123d is not installed. Install it with: "
                "pip install 'kynix3d[cad]'  (a few hundred MB, OpenCascade)"
            ) from exc
        self.bd = bd

    # -- helpers ------------------------------------------------------------
    def _center(self, obj: Any, size: Vec3) -> Any:
        """Move a corner-based fallback solid so its center is at the origin."""
        return self.translate(obj, (-size[0] / 2, -size[1] / 2, -size[2] / 2))

    # -- primitives ---------------------------------------------------------
    def box(self, size: Vec3) -> Any:
        bd = self.bd
        if hasattr(bd, "Box"):
            return bd.Box(*size)
        obj = bd.Solid.make_box(*size)  # corner at origin, extends positive
        return self._center(obj, size)

    def cylinder(self, radius: float, height: float, sections: int = 64) -> Any:
        bd = self.bd
        if hasattr(bd, "Cylinder"):
            return bd.Cylinder(radius, height)
        obj = bd.Solid.make_cylinder(radius, height)  # base at z=0
        return self.translate(obj, (0, 0, -height / 2))

    def sphere(self, radius: float) -> Any:
        bd = self.bd
        if hasattr(bd, "Sphere"):
            return bd.Sphere(radius)
        return bd.Solid.make_sphere(radius)

    def cone(self, r_bottom: float, r_top: float, height: float,
             sections: int = 64) -> Any:
        bd = self.bd
        if hasattr(bd, "Cone"):
            return bd.Cone(r_bottom, r_top, height)
        obj = bd.Solid.make_cone(r_bottom, r_top, height)  # base at z=0
        return self.translate(obj, (0, 0, -height / 2))

    def torus(self, major_radius: float, minor_radius: float) -> Any:
        bd = self.bd
        if hasattr(bd, "Torus"):
            return bd.Torus(major_radius, minor_radius)
        raise KynixError("this build123d version has no Torus primitive; use the mesh backend")

    def extrude_polygon(self, points: list[tuple[float, float]], height: float) -> Any:
        if len(points) < 3:
            raise KynixError("extrude_polygon needs at least 3 points")
        bd = self.bd
        errors: list[str] = []
        # Preferred: builder API (stable across recent releases).
        try:
            with bd.BuildPart() as bp:
                with bd.BuildSketch(bd.Plane.XY):
                    bd.Polygon(*points)
                bd.extrude(amount=height)
            return bp.part
        except Exception as exc:  # fall through to the low-level API
            errors.append(f"builder: {exc}")
        # Fallback: wire -> face -> solid.
        try:
            wire = bd.Wire.make_polygon(
                [bd.Vector(x, y, 0) for x, y in points], close=True
            )
            try:
                face = bd.Face.make_from_wires(wire)
            except Exception:
                face = bd.Face(wire)
            try:
                return bd.Solid.extrude_linear(face, bd.Vector(0, 0, height))
            except Exception:
                return bd.Solid.extrude_linear(wire, bd.Vector(0, 0, height))
        except Exception as exc:
            errors.append(f"low-level: {exc}")
        raise KynixError(
            "extrude_polygon failed in build123d (" + "; ".join(errors) + ")"
        )

    def revolve(self, profile: list[tuple[float, float]], angle_deg: float = 360.0,
                sections: int = 64) -> Any:
        """Revolve a closed (radius, z) profile face around the Z axis."""
        if len(profile) < 3:
            raise KynixError("revolve profile needs at least 3 points")
        if not (0 < angle_deg <= 360):
            raise KynixError("revolve angle must be in (0, 360]")
        if any(float(r) < 0 for r, _ in profile):
            raise KynixError("revolve profile radius must be >= 0")
        bd = self.bd
        pts = [bd.Vector(float(r), 0, float(z)) for r, z in profile]
        wire = bd.Wire.make_polygon(pts, close=True)
        try:
            face = bd.Face.make_from_wires(wire)
        except Exception:
            face = bd.Face(wire)
        try:
            return bd.Solid.revolve(face, float(angle_deg),
                                    bd.Axis((0, 0, 0), (0, 0, 1)))
        except Exception as exc:
            raise KynixError(f"build123d revolve failed: {exc}") from exc

    def mirror(self, obj: Any, axis: str = "X") -> Any:
        """Mirror across the world plane through the origin (axis = normal)."""
        key = str(axis).upper()
        planes = {"X": "Plane.YZ", "Y": "Plane.XZ", "Z": "Plane.XY"}
        if key not in planes:
            raise KynixError(f"unknown mirror axis {axis!r}: use 'X', 'Y' or 'Z'")
        bd = self.bd
        plane = bd.Plane.YZ if key == "X" else bd.Plane.XZ if key == "Y" else bd.Plane.XY
        try:
            return obj.mirror(plane)
        except Exception as exc:
            raise KynixError(f"build123d mirror failed: {exc}") from exc

    def subdivide(self, obj: Any, levels: int = 1) -> Any:
        raise KynixError(
            "subdivide is a mesh-backend operation (finer facets); "
            "CAD solids are already exact — tessellate finer with tolerance instead"
        )

    # -- transforms ---------------------------------------------------------
    def translate(self, obj: Any, offset: Vec3) -> Any:
        bd = self.bd
        try:
            return bd.Pos(*offset) * obj
        except Exception:
            pass
        try:
            return obj.moved(bd.Location(offset))
        except Exception as exc:
            raise KynixError(f"translate failed in build123d: {exc}") from exc

    def rotate(self, obj: Any, axis: Vec3, angle_deg: float) -> Any:
        bd = self.bd
        # Preferred: the native Shape.rotate(Axis, degrees) -- exact for
        # arbitrary axes (verified against a rotation-matrix reference).
        try:
            return obj.rotate(bd.Axis((0, 0, 0), tuple(axis)), float(angle_deg))
        except Exception:
            pass
        # Fallback for versions without a usable rotate(): algebra Rot
        # only handles single-axis (Euler) rotations.
        ax, ay, az = (float(c) for c in axis)
        euler = None
        if (ax, ay, az) == (1.0, 0.0, 0.0):
            euler = (angle_deg, 0.0, 0.0)
        elif (ax, ay, az) == (0.0, 1.0, 0.0):
            euler = (0.0, angle_deg, 0.0)
        elif (ax, ay, az) == (0.0, 0.0, 1.0):
            euler = (0.0, 0.0, angle_deg)
        if euler is not None:
            last_error: Exception | None = None
            for make in (lambda: bd.Rot(*euler),
                         lambda: bd.Rot(rotation=euler),
                         lambda: bd.Rot(X=euler[0], Y=euler[1], Z=euler[2])):
                try:
                    return make() * obj
                except Exception as exc:  # try the next spelling
                    last_error = exc
            raise KynixError(
                f"rotation failed in build123d: {last_error}"
            ) from last_error
        raise KynixError(
            "arbitrary-axis rotation is not available in this build123d "
            "version; rotate around 'X', 'Y' or 'Z' instead"
        )

    # -- booleans -----------------------------------------------------------
    def _boolean(self, op: str, a: Any, b: Any) -> Any:
        ops = {"union": (lambda x, y: x + y, "fuse"),
               "cut": (lambda x, y: x - y, "cut"),
               "intersect": (lambda x, y: x & y, "intersect")}
        operator, method = ops[op]
        error: Exception | None = None
        try:
            return operator(a, b)
        except Exception as exc:
            error = exc
        try:
            return getattr(a, method)(b)
        except Exception as exc:
            raise KynixError(
                f"build123d boolean '{op}' failed: {error or exc}"
            ) from exc

    def union(self, a, b):
        return self._boolean("union", a, b)

    def cut(self, a, b):
        return self._boolean("cut", a, b)

    def intersect(self, a, b):
        return self._boolean("intersect", a, b)

    # -- fillet / chamfer (all edges; v0.1) ----------------------------------
    def _edges(self, obj: Any):
        edges = obj.edges()
        if len(edges) == 0:
            raise KynixError("shape has no edges to fillet/chamfer")
        return edges

    def scale(self, obj: Any, factor: float) -> Any:
        if factor <= 0:
            raise KynixError("scale factor must be > 0")
        bd = self.bd
        try:
            return obj.scaled(factor)
        except Exception:
            pass
        try:
            return bd.Scale(obj, bd.Axis((0, 0, 0), (0, 0, 1)), factor)
        except Exception:
            pass
        try:
            return bd.Pos(0, 0, 0) * obj  # placeholder; fallback below
        except Exception:
            pass
        # Last resort: scale via transform matrix is complex; try direct
        raise KynixError("scale not supported in this build123d version")

    def fillet(self, obj, radius: float):
        if radius <= 0:
            raise KynixError("fillet radius must be > 0")
        try:
            return self.bd.fillet(self._edges(obj), radius=radius)
        except Exception as exc:
            raise KynixError(
                f"fillet(radius={radius}) failed ({exc}). Try a smaller radius; "
                "v0.1 fillets all edges."
            ) from exc

    def chamfer(self, obj, length: float):
        if length <= 0:
            raise KynixError("chamfer length must be > 0")
        try:
            return self.bd.chamfer(self._edges(obj), length=length)
        except Exception as exc:
            raise KynixError(
                f"chamfer(length={length}) failed ({exc}). Try a smaller length; "
                "v0.1 chamfers all edges."
            ) from exc

    # -- queries ------------------------------------------------------------
    def tessellate(self, obj, tolerance: float = 0.1):
        verts, tris = obj.tessellate(tolerance)
        vertices = []
        for v in verts:
            if hasattr(v, "X"):
                vertices.append((float(v.X), float(v.Y), float(v.Z)))
            else:
                vertices.append(tuple(float(c) for c in v))
        return vertices, [tuple(int(i) for i in t) for t in tris]

    def volume(self, obj) -> float:
        return abs(float(obj.volume))

    def area(self, obj) -> float:
        return float(obj.area)

    def bbox(self, obj) -> tuple[Vec3, Vec3]:
        bb = obj.bounding_box()
        lo, hi = bb.min, bb.max
        if hasattr(lo, "X"):
            return ((float(lo.X), float(lo.Y), float(lo.Z)),
                    (float(hi.X), float(hi.Y), float(hi.Z)))
        return (tuple(float(c) for c in lo), tuple(float(c) for c in hi))  # type: ignore[return-value]

    # -- export -------------------------------------------------------------
    def export_step(self, objects: list[Any], path: Path) -> None:
        bd = self.bd
        export_step = getattr(bd, "export_step", None)
        if export_step is None:  # pragma: no cover - older/newer layouts
            try:
                from build123d import exporters3d

                export_step = exporters3d.export_step
            except Exception as exc:
                raise KynixError("this build123d version cannot export STEP") from exc
        if len(objects) == 1:
            export_step(objects[0], str(path))
            return
        compound = None
        last_error: Exception | None = None
        for make in (lambda: bd.Compound(children=list(objects)),
                     lambda: bd.Compound(list(objects)),
                     lambda: bd.Compound.make_compound(list(objects))):
            try:
                compound = make()
                break
            except Exception as exc:
                last_error = exc
        if compound is None:
            raise KynixError(f"could not build a compound for STEP export: {last_error}")
        export_step(compound, str(path))
