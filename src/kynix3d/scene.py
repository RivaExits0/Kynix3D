"""Scene persistence: scene.json with an operation log for undo/redo.

The scene is the single source of truth. Every command reads scene.json,
applies a change, and writes it back. Shapes are reconstructed by replaying
the operation log up to ``history_index``. Units are always millimetres.
"""

from __future__ import annotations

import json
import os
import tempfile
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

from .backends import get_backend, requested_backend
from .errors import KynixError

SCENE_VERSION = "0.2.0"
UNITS = "mm"
SCENE_FILE = "scene.json"

_PRIMITIVES = {"cube", "box", "cylinder", "sphere", "cone", "torus",
               "polygon", "wedge", "pipe", "revolve"}

# Required fields per operation kind (operation-log schema).
_OP_REQUIRED: dict[str, tuple[str, ...]] = {
    "add": ("name", "primitive"),
    "subtract": ("target", "tool"),
    "union": ("target", "tool"),
    "intersect": ("target", "tool"),
    "move": ("name", "by"),
    "rotate": ("name", "deg"),
    "scale": ("name", "factor"),
    "rename": ("old", "new"),
    "duplicate": ("old", "new"),
    "delete": ("name",),
    "color": ("name",),
    "keyframe": ("name", "frame"),
}


def _is_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def validate_operations(operations: Any) -> None:
    """Validate the operation log schema; raise KynixError on the first bad op.

    This runs on both load and save so a corrupt or hand-edited scene.json
    fails with an actionable message instead of a bare KeyError deep inside
    shape replay.
    """
    if not isinstance(operations, list):
        raise KynixError("scene operations must be a list")
    for i, op in enumerate(operations):
        where = f"operation [{i}]"
        if not isinstance(op, dict):
            raise KynixError(f"{where}: expected an object, got {type(op).__name__}")
        kind = op.get("op")
        if kind not in _OP_REQUIRED:
            raise KynixError(
                f"{where}: unknown op {kind!r}; expected one of {sorted(_OP_REQUIRED)}"
            )
        where = f"{where} ({kind})"
        for field in _OP_REQUIRED[kind]:
            if field not in op:
                raise KynixError(f"{where}: missing required field {field!r}")
        if kind == "add":
            if not isinstance(op["name"], str) or not op["name"].strip():
                raise KynixError(f"{where}: 'name' must be a non-empty string")
            if op["primitive"] not in _PRIMITIVES:
                raise KynixError(
                    f"{where}: unknown primitive {op['primitive']!r}; "
                    f"use one of {sorted(_PRIMITIVES)}"
                )
            if "params" in op and not isinstance(op["params"], dict):
                raise KynixError(f"{where}: 'params' must be an object")
        elif kind in ("subtract", "union", "intersect"):
            for field in ("target", "tool"):
                if not isinstance(op[field], str) or not op[field]:
                    raise KynixError(f"{where}: {field!r} must be a part name string")
        elif kind in ("rename", "duplicate"):
            for field in ("old", "new"):
                if not isinstance(op[field], str) or not op[field]:
                    raise KynixError(f"{where}: {field!r} must be a part name string")
        elif kind == "move":
            by = op["by"]
            if (not isinstance(by, (list, tuple)) or len(by) != 3
                    or not all(_is_number(v) for v in by)):
                raise KynixError(f"{where}: 'by' must be [x, y, z] numbers")
        elif kind == "rotate":
            if not _is_number(op["deg"]):
                raise KynixError(f"{where}: 'deg' must be a number")
            if "axis" in op and not isinstance(op["axis"], str):
                raise KynixError(f"{where}: 'axis' must be a string like 'Z'")
        elif kind == "scale":
            if not _is_number(op["factor"]) or float(op["factor"]) <= 0:
                raise KynixError(f"{where}: 'factor' must be a number > 0")
        elif kind == "keyframe":
            frame = op["frame"]
            if not isinstance(frame, int) or isinstance(frame, bool) or frame < 0:
                raise KynixError(f"{where}: 'frame' must be an integer >= 0")
            if not isinstance(op["name"], str) or not op["name"]:
                raise KynixError(f"{where}: 'name' must be a part name string")
            loc = op.get("loc")
            if loc is not None and (not isinstance(loc, (list, tuple))
                                    or len(loc) != 3
                                    or not all(_is_number(v) for v in loc)):
                raise KynixError(f"{where}: 'loc' must be [x, y, z] numbers")
            rot = op.get("rot")
            if rot is not None:
                if (not isinstance(rot, dict) or not _is_number(rot.get("deg"))
                        or str(rot.get("axis", "Z")).upper() not in ("X", "Y", "Z")):
                    raise KynixError(
                        f"{where}: 'rot' must be {{'axis': 'X|Y|Z', 'deg': number}}")
            if "scale" in op and (not _is_number(op["scale"])
                                  or float(op["scale"]) <= 0):
                raise KynixError(f"{where}: 'scale' must be a number > 0")
        else:  # delete / color
            if not isinstance(op["name"], str) or not op["name"]:
                raise KynixError(f"{where}: 'name' must be a part name string")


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
        # Monotonic save counter persisted in scene.json; bumped by save().
        self.revision: int = 0

    @property
    def scene_revision(self) -> int:
        return self.revision

    # -- persistence -------------------------------------------------------
    @classmethod
    def load(cls, path: str | Path) -> Scene:
        p = Path(path)
        if not p.is_file():
            raise KynixError(f"scene file not found: {p}")
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
        except json.JSONDecodeError as exc:
            raise KynixError(f"corrupted scene file {p}: {exc}") from exc
        if not isinstance(data, dict):
            raise KynixError(f"corrupted scene file {p}: not a JSON object")
        if data.get("units", UNITS) != UNITS:
            raise KynixError(f"scene {p} has unsupported units {data.get('units')!r}; expected 'mm'")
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
            raise KynixError(f"corrupted scene file {p}: operations must be a list")
        try:
            validate_operations(scene.operations)
        except KynixError as exc:
            raise KynixError(f"corrupted scene file {p}: {exc}") from exc
        try:
            scene.revision = int(data.get("revision", 0))
        except (TypeError, ValueError):
            scene.revision = 0
        hi = data.get("history_index", len(scene.operations))
        try:
            scene.history_index = int(hi)
        except (TypeError, ValueError):
            scene.history_index = len(scene.operations)
        scene.history_index = max(0, min(scene.history_index, len(scene.operations)))
        scene.rebuild_parts()
        return scene

    def save(self, path: str | Path) -> None:
        """Atomically write scene.json (temp file in same dir + os.replace).

        Increments ``revision`` first, so every persisted state has a unique,
        monotonic revision agents/tools can use for cache keys and checks.
        """
        validate_operations(self.operations)
        p = Path(path)
        p.parent.mkdir(parents=True, exist_ok=True)
        self.rebuild_parts()
        self.revision += 1
        data = {
            "name": self.name,
            "units": self.units,
            "backend": self.backend,
            "version": self.version,
            "revision": self.revision,
            "parts": {k: asdict(v) for k, v in self.parts.items()},
            "operations": self.operations,
            "history_index": self.history_index,
        }
        payload = json.dumps(data, indent=2)
        fd, tmp_name = tempfile.mkstemp(
            dir=str(p.parent), prefix=f".{p.name}.", suffix=".tmp"
        )
        try:
            with os.fdopen(fd, "w", encoding="utf-8") as fh:
                fh.write(payload)
                fh.flush()
                os.fsync(fh.fileno())
            os.replace(tmp_name, p)
        except BaseException:
            try:
                os.unlink(tmp_name)
            except OSError:
                pass
            raise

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
            raise KynixError(f"unknown part {name!r}; existing parts: {self.part_names()}")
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
                    raise KynixError(f"unknown part {target!r}; existing parts: {list(shapes)}")
                if tool not in shapes:
                    raise KynixError(f"unknown part {tool!r}; existing parts: {list(shapes)}")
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
                    raise KynixError(f"unknown part {name!r}; existing parts: {list(shapes)}")
                by = tuple(float(v) for v in (op.get("by") or (0, 0, 0)))
                shapes[name] = shapes[name].translate(by)
            elif kind == "rotate":
                name = op["name"]
                if name not in shapes:
                    raise KynixError(f"unknown part {name!r}; existing parts: {list(shapes)}")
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
                    raise KynixError(f"unknown part {name!r}; existing parts: {list(shapes)}")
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
    raise KynixError(f"unknown part {name!r}; existing parts: {list(shapes)}")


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
    if prim == "revolve":
        pts = [tuple(float(c) for c in p) for p in params["points"]]
        angle = float(params.get("angle", 360))
        seg = int(params.get("segments", 64))
        at = tuple(float(v) for v in params.get("at", (0, 0, 0)))
        return Shape(be.revolve(pts, angle, seg), be).translate(at)
    raise KynixError(f"unknown primitive {prim!r}")
