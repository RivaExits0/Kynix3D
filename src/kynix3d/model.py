"""A model is a set of named parts. Names are how an agent refers back to
geometry ("the lid", "the handle") in render/validate/export commands.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from .backends import get_backend
from .errors import KynixError
from .shapes import Shape

# Distinct, colorblind-friendly-ish default palette (matplotlib hex).
PALETTE = [
    "#4C78A8", "#F58518", "#54A24B", "#E45756", "#72B7B2",
    "#EECA3B", "#B279A2", "#FF9DA6", "#9D755D", "#BAB0AC",
]

Vec3 = tuple[float, float, float]


@dataclass
class Part:
    """One named solid inside a model."""

    name: str
    shape: Shape
    color: str | None = None


class Model:
    """Container of named parts that share one backend and unit (mm)."""

    def __init__(self, name: str = "model", backend: str | None = None,
                 units: str = "mm"):
        if units != "mm":
            raise KynixError("Kynix3D models are always in mm (units='mm')")
        self.name = name
        self.units = units
        self._backend_name = backend  # resolved lazily on first add()
        self._parts: dict[str, Part] = {}

    # -- backend ------------------------------------------------------------
    @property
    def backend(self):
        return get_backend(self._backend_name)

    @property
    def backend_name(self) -> str:
        if self._backend_name:
            return get_backend(self._backend_name).name
        if self._parts:
            return next(iter(self._parts.values())).shape.backend.name
        return get_backend().name

    # -- parts --------------------------------------------------------------
    def add(self, name: str, shape: Shape, color: str | None = None) -> Model:
        """Add a named part. Returns self so calls can be chained."""
        if not isinstance(shape, Shape):
            raise KynixError(
                f"part {name!r}: expected a Shape from kynix3d primitives, "
                f"got {type(shape).__name__}"
            )
        if not name or not str(name).strip():
            raise KynixError("part name must not be empty")
        if name in self._parts:
            raise KynixError(
                f"duplicate part name {name!r}; existing parts: {self.names}. "
                "Rename one of them."
            )
        if self._backend_name is None and self._parts:
            self._backend_name = next(iter(self._parts.values())).shape.backend.name
        if self._backend_name is not None:
            model_backend = get_backend(self._backend_name)
            if shape.backend.name != model_backend.name:
                if model_backend.name == "mesh":
                    # Exact CAD solids can always be tessellated into the
                    # mesh backend; the reverse is not possible.
                    shape = Shape(shape.to_mesh(), model_backend)
                else:
                    raise KynixError(
                        f"part {name!r} uses the {shape.backend.name} backend but "
                        f"this model uses {model_backend.name}; recreate the shape "
                        "with the same backend (KYNIX3D_BACKEND=...)"
                    )
        self._parts[name] = Part(name=name, shape=shape, color=color)
        return self

    def part(self, name: str) -> Part:
        if name not in self._parts:
            raise KynixError(
                f"no part named {name!r}; available parts: {self.names or '(none)'}"
            )
        return self._parts[name]

    def remove(self, name: str) -> Part:
        part = self.part(name)
        del self._parts[name]
        return part

    @property
    def names(self) -> list[str]:
        return list(self._parts.keys())

    def __contains__(self, name: object) -> bool:
        return name in self._parts

    def __len__(self) -> int:
        return len(self._parts)

    def __iter__(self):
        return iter(self._parts.values())

    def items(self):
        return self._parts.items()

    def color_of(self, part: Part) -> str:
        if part.color:
            return part.color
        index = self.names.index(part.name)
        return PALETTE[index % len(PALETTE)]

    # -- whole-model queries --------------------------------------------------
    def _require_parts(self) -> None:
        if not self._parts:
            raise KynixError("model has no parts; add at least one with Model.add()")

    @property
    def bbox(self) -> tuple[Vec3, Vec3]:
        self._require_parts()
        lo = [min(p.shape.bbox[0][i] for p in self._parts.values()) for i in range(3)]
        hi = [max(p.shape.bbox[1][i] for p in self._parts.values()) for i in range(3)]
        return (tuple(lo), tuple(hi))  # type: ignore[return-value]

    @property
    def size(self) -> Vec3:
        lo, hi = self.bbox
        return (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2])

    @property
    def volume_mm3(self) -> float:
        """Sum of part volumes (overlaps are counted twice; see validate)."""
        return sum(p.shape.volume_mm3 for p in self._parts.values())

    def fused(self) -> Shape:
        """Union of all parts into a single solid."""
        self._require_parts()
        parts = list(self._parts.values())
        result = parts[0].shape
        for part in parts[1:]:
            result = result.union(part.shape)
        return result

    def to_meshes(self, tolerance: float = 0.1) -> dict[str, Any]:
        """Tessellate every part; keys are part names."""
        return {name: part.shape.to_mesh(tolerance)
                for name, part in self._parts.items()}

    def to_scene(self, tolerance: float = 0.1):
        """Build a trimesh Scene with one named, colored node per part.

        Each part gets a PBR material with its display color so GLB exports
        carry per-part colors (STL/OBJ ignore materials, as usual).
        """
        import trimesh

        scene = trimesh.Scene()
        meshes = self.to_meshes(tolerance)
        for part in self:
            mesh = meshes[part.name]
            try:
                import matplotlib.colors as mcolors

                rgb = mcolors.to_rgb(self.color_of(part))
                material = trimesh.visual.material.PBRMaterial(
                    name=part.name,
                    baseColorFactor=[float(rgb[0]), float(rgb[1]),
                                     float(rgb[2]), 1.0],
                )
                mesh.visual = trimesh.visual.TextureVisuals(material=material)
            except Exception:
                pass  # older trimesh without PBR support: plain geometry
            scene.add_geometry(mesh, node_name=part.name, geom_name=part.name)
        return scene

    def __repr__(self) -> str:  # pragma: no cover - debugging aid
        return f"<Model {self.name!r} backend={self.backend_name} parts={self.names}>"
