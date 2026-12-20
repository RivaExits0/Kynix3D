"""Scene persistence: scene.json with an operation log for undo/redo.

The scene is the single source of truth. Every command reads scene.json,
applies a change, and writes it back. Shapes are reconstructed by replaying
the operation log up to ``history_index``. Units are always millimetres.
"""

from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from .backends import get_backend, requested_backend
from .errors import DoichiError

SCENE_VERSION = "0.2.0"
UNITS = "mm"
SCENE_FILE = "scene.json"


@dataclass
class PartDef:
    """Stored description of one named part in the scene."""

    name: str
    primitive: str = ""
    params: dict[str, Any] = None  # type: ignore[assignment]
    color: str | None = None
    backend: str | None = None

    def __post_init__(self):
        if self.params is None:
            self.params = {}


class Scene:
    """A project: named parts, operation log, and history cursor.

    ``operations`` records every mutating command. ``history_index`` is the
    number of operations from the start that are currently applied.
    Undo decrements it; redo increments it. Shapes are rebuilt by replaying
    ``operations[:history_index]``.
    """

    def __init__(self, name: str = "project", backend: str = "auto"):
        self.name = name
        self.units = UNITS
        self.backend = backend
        self.version = SCENE_VERSION
        self.parts: dict[str, PartDef] = {}
        self.operations: list[dict] = []
        self.history_index: int = 0

    # -- persistence -------------------------------------------------------
    @classmethod
    def load(cls, path: str | Path) -> Scene:
        p = Path(path)
        if not p.is_file():
            raise DoichiError(f"scene file not found: {p}")
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise DoichiError(f"corrupted scene file {p}: {exc}") from exc
        if not isinstance(data, dict):
            raise DoichiError(f"corrupted scene file {p}: not a JSON object")
        if data.get("units", UNITS) != UNITS:
            raise DoichiError(f"scene {p} has unsupported units {data.get('units')!r}; expected 'mm'")
        scene = cls(name=data.get("name", p.stem), backend=data.get("backend") or "auto")
        scene.units = data.get("units", UNITS)
        scene.version = data.get("version", SCENE_VERSION)
        raw_parts = data.get("parts", {})
        scene.parts = {}
        for k, v in (raw_parts or {}).items():
            if not isinstance(v, dict):
                continue
            scene.parts[k] = PartDef(
                name=v.get("name", k),
                primitive=v.get("primitive", ""),
                params=v.get("params") or {},
                color=v.get("color"),
                backend=v.get("backend", scene.backend),
            )
        scene.operations = data.get("operations", []) or []
        if not isinstance(scene.operations, list):
            raise DoichiError(f"corrupted scene file {p}: operations must be a list")
        hi = data.get("history_index", len(scene.operations))
        try:
            scene.history_index = int(hi)
        except (TypeError, ValueError):
            scene.history_index = len(scene.operations)
        scene.history_index = max(0, min(scene.history_index, len(scene.operations)))
        scene.rebuild_parts()
        return scene

    def save(self, path: str | Path) -> None:
        p = Path(path)
        p.parent.mkdir(parents=True, exist_ok=True)
        self.rebuild_parts()
        data = {
            "name": self.name,
            "units": self.units,
            "backend": self.backend,
            "version": self.version,
            "parts": {k: asdict(v) for k, v in self.parts.items()},
            "operations": self.operations,
            "history_index": self.history_index,
        }
        p.write_text(json.dumps(data, indent=2), encoding="utf-8")

    # -- part tracking -----------------------------------------------------
    def rebuild_parts(self) -> None:
        parts: dict[str, PartDef] = {}
        for op in self.operations[: self.history_index]:
            kind = op.get("op")
            if kind == "add":
                parts[op["name"]] = PartDef(
                    name=op["name"],
                    primitive=op.get("primitive", ""),
                    params=dict(op.get("params") or {}),
                    color=op.get("color"),
                    backend=self.backend,
                )
            elif kind == "duplicate":
                old, new = op.get("old"), op.get("new")
                if old in parts:
                    pd = parts[old]
                    parts[new] = PartDef(
                        name=new,
                        primitive=pd.primitive,
                        params=dict(pd.params),
                        color=pd.color,
                        backend=pd.backend,
                    )
            elif kind == "rename":
                old, new = op.get("old"), op.get("new")
                if old in parts:
                    pd = parts.pop(old)
                    pd.name = new
                    parts[new] = pd
            elif kind == "delete":
                parts.pop(op.get("name"), None)
            elif kind == "color":
                if op.get("name") in parts:
                    parts[op["name"]].color = op.get("color")
            elif kind in ("subtract", "union", "intersect"):
                parts.pop(op.get("tool"), None)
        self.parts = parts

    def part_names(self) -> list[str]:
        return list(self.parts.keys())

    def has_part(self, name: str) -> bool:
        return name in self.parts

    def part_def(self, name: str) -> PartDef:
        if name not in self.parts:
            raise DoichiError(f"unknown part {name!r}; existing parts: {self.part_names()}")
        return self.parts[name]

    # -- shape reconstruction ---------------------------------------------
    def build_shapes(self) -> dict[str, Any]:
        backend_name = requested_backend(self.backend)
        be = get_backend(backend_name)
        shapes: dict[str, Any] = {}

        for op in self.operations[: self.history_index]:
            kind = op.get("op")
            if kind == "add":
                name = op["name"]
                params = op.get("params") or {}
                shape = _make_primitive(be, op.get("primitive", ""), params)
                shapes[name] = shape
            elif kind in ("subtract", "union", "intersect"):
                target = op["target"]
                tool = op["tool"]
                if target not in shapes:
                    raise DoichiError(f"unknown part {target!r}; existing parts: {list(shapes)}")
                if tool not in shapes:
                    raise DoichiError(f"unknown part {tool!r}; existing parts: {list(shapes)}")
                a, b = shapes[target], shapes[tool]
                if kind == "subtract":
                    shapes[target] = a.cut(b)
                elif kind == "union":
                    shapes[target] = a.union(b)
                else:
                    shapes[target] = a.intersect(b)
                shapes.pop(tool, None)
            elif kind == "move":
                name = op["name"]
                if name not in shapes:
                    raise DoichiError(f"unknown part {name!r}; existing parts: {list(shapes)}")
                by = tuple(float(v) for v in (op.get("by") or (0, 0, 0)))
                shapes[name] = shapes[name].translate(by)
            elif kind == "rotate":
                name = op["name"]
                if name not in shapes:
                    raise DoichiError(f"unknown part {name!r}; existing parts: {list(shapes)}")
                axis = op.get("axis", "Z")
                deg = float(op.get("deg", 0))
                pivot = op.get("pivot")
                shape = shapes[name]
                if pivot:
                    px, py, pz = (float(v) for v in pivot)
                    shape = shape.translate((-px, -py, -pz))
                    shape = shape.rotate(axis, deg)
                    shape = shape.translate((px, py, pz))
                else:
                    # Default: rotate around the part's own center.
                    lo, hi = shape.bbox
                    cx = (lo[0] + hi[0]) / 2.0
                    cy = (lo[1] + hi[1]) / 2.0
                    cz = (lo[2] + hi[2]) / 2.0
                    shape = shape.translate((-cx, -cy, -cz))
                    shape = shape.rotate(axis, deg)
                    shape = shape.translate((cx, cy, cz))
                shapes[name] = shape
            elif kind == "scale":
                name = op["name"]
                if name not in shapes:
                    raise DoichiError(f"unknown part {name!r}; existing parts: {list(shapes)}")
                factor = float(op.get("factor", 1))
                pivot = op.get("pivot")
                shape = shapes[name]
                if pivot:
                    px, py, pz = (float(v) for v in pivot)
                    shape = shape.translate((-px, -py, -pz))
                shape = shape.scale(factor)
                if pivot:
                    shape = shape.translate((px, py, pz))
                shapes[name] = shape
            elif kind == "rename":
                old, new = op["old"], op["new"]
                if old in shapes:
                    shapes[new] = shapes.pop(old)
            elif kind == "duplicate":
                old, new = op["old"], op["new"]
                if old in shapes:
                    shapes[new] = shapes[old].copy()
            elif kind == "delete":
                shapes.pop(op["name"], None)
            # color does not change shape

        return shapes

    def build_model(self):
        from .model import Model

        shapes = self.build_shapes()
        model = Model(name=self.name, backend=self.backend)
        for name, shape in shapes.items():
            pd = self.parts.get(name)
            color = pd.color if pd else None
            model.add(name, shape, color=color)
        return model

    # -- helpers -----------------------------------------------------------
    def part_def_from_op(self, op: dict) -> PartDef:
        if op.get("op") == "add":
            return PartDef(
                name=op["name"],
                primitive=op.get("primitive", ""),
                params=dict(op.get("params") or {}),
                color=op.get("color"),
                backend=self.backend,
            )
        if op.get("op") == "duplicate":
            old, new = op.get("old"), op.get("new")
            if old in self.parts:
                pd = self.parts[old]
                return PartDef(
                    name=new,
                    primitive=pd.primitive,
                    params=dict(pd.params),
                    color=pd.color,
                    backend=pd.backend,
                )
            return PartDef(name=new, backend=self.backend)
        if op.get("op") == "rename":
            old, new = op.get("old"), op.get("new")
            if old in self.parts:
                pd = self.parts[old]
                pd.name = new
                return pd
            return PartDef(name=new, backend=self.backend)
        return PartDef(name=op.get("name", "part"), backend=self.backend)


def _unknown(name: str, shapes: dict) -> None:
    raise DoichiError(f"unknown part {name!r}; existing parts: {list(shapes)}")


def _make_primitive(be: Any, prim: str, params: dict) -> "Shape":
    from .shapes import Shape

    if prim == "cube":
        size = tuple(float(v) for v in params["size"])
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        shape = Shape(be.box(size), be).translate(at)
        return shape
    if prim == "cylinder":
        r = float(params["radius"])
        h = float(params["height"])
        axis = params.get("axis", "Z")
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        seg = int(params.get("segments", 64))
        shape = Shape(be.cylinder(r, h, seg), be)
        if isinstance(axis, str) and axis.upper() == "X":
            shape = shape.rotate("Y", 90)
        elif isinstance(axis, str) and axis.upper() == "Y":
            shape = shape.rotate("X", -90)
        elif isinstance(axis, str) and axis.upper() not in ("Z",):
            shape = shape.rotate(axis, 0)
        return shape.translate(at)
    if prim == "sphere":
        r = float(params["radius"])
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        return Shape(be.sphere(r), be).translate(at)
    if prim == "cone":
        rb = float(params["radius_bottom"])
        rt = float(params["radius_top"])
        h = float(params["height"])
        axis = params.get("axis", "Z")
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        seg = int(params.get("segments", 64))
        shape = Shape(be.cone(rb, rt, h, seg), be)
        if isinstance(axis, str) and axis.upper() == "X":
            shape = shape.rotate("Y", 90)
        elif isinstance(axis, str) and axis.upper() == "Y":
            shape = shape.rotate("X", -90)
        return shape.translate(at)
    if prim == "torus":
        R = float(params["major_radius"])
        r = float(params["minor_radius"])
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        return Shape(be.torus(R, r), be).translate(at)
    if prim == "polygon":
        pts = [tuple(float(c) for c in p) for p in params["points"]]
        h = float(params["height"])
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        return Shape(be.extrude_polygon(pts, h), be).translate(at)
    if prim == "wedge":
        l = float(params["length"])
        w = float(params["width"])
        h = float(params["height"])
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        tri = [(0, 0), (l, 0), (0, w)]
        shape = Shape(be.extrude_polygon(tri, h), be)
        return shape.translate(at)
    if prim == "pipe":
        R = float(params["outer_radius"])
        r = float(params["inner_radius"])
        h = float(params["height"])
        axis = params.get("axis", "Z")
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        outer = Shape(be.cylinder(R, h, 64), be)
        inner = Shape(be.cylinder(r, h, 64), be)
        tube = outer.cut(inner)
        if isinstance(axis, str) and axis.upper() == "X":
            tube = tube.rotate("Y", 90)
        elif isinstance(axis, str) and axis.upper() == "Y":
            tube = tube.rotate("X", -90)
        return tube.translate(at)
    raise DoichiError(f"unknown primitive {prim!r}")
