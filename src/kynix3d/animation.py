"""Keyframe animation over the scene operation log.

A ``keyframe`` operation records a pose *delta* for a part at a frame:
optional translation (``loc``), rotation (``rot``: axis + degrees, applied
about the part's own center) and uniform ``scale``. Poses are interpolated
linearly between keys (and clamped outside the keyed range), so agents can
render any frame — or a whole frame sheet / GIF — from the same scene.json
that holds the static model. Keyframe ops participate in undo/redo like
every other operation.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from .errors import KynixError
from .model import Model
from .scene import Scene

Vec3 = tuple[float, float, float]


@dataclass(frozen=True)
class Pose:
    loc: Vec3 = (0.0, 0.0, 0.0)
    axis: str | None = None
    deg: float = 0.0
    scale: float = 1.0

    def is_identity(self) -> bool:
        return (self.loc == (0.0, 0.0, 0.0) and self.deg == 0.0
                and self.scale == 1.0)


def _pose_from_op(op: dict) -> Pose:
    loc = op.get("loc") or (0.0, 0.0, 0.0)
    rot = op.get("rot") or {}
    return Pose(
        loc=tuple(float(v) for v in loc),  # type: ignore[arg-type]
        axis=str(rot.get("axis", "Z")).upper() if rot else None,
        deg=float(rot.get("deg", 0.0)),
        scale=float(op.get("scale", 1.0)),
    )


def keyframes_for(scene: Scene, name: str) -> list[tuple[int, Pose]]:
    keys = []
    for op in scene.operations[: scene.history_index]:
        if op.get("op") == "keyframe" and op.get("name") == name:
            keys.append((int(op["frame"]), _pose_from_op(op)))
    keys.sort(key=lambda kv: kv[0])
    return keys


def interpolate_pose(keys: list[tuple[int, Pose]], frame: int) -> Pose:
    """Pose at ``frame``: clamped before/after, linearly interpolated between."""
    if not keys:
        return Pose()
    if frame <= keys[0][0]:
        return keys[0][1]
    if frame >= keys[-1][0]:
        return keys[-1][1]
    for (f0, p0), (f1, p1) in zip(keys, keys[1:]):
        if f0 <= frame <= f1:
            t = 0.0 if f1 == f0 else (frame - f0) / (f1 - f0)
            loc = tuple(p0.loc[k] + (p1.loc[k] - p0.loc[k]) * t for k in range(3))
            return Pose(
                loc=loc,  # type: ignore[arg-type]
                axis=p0.axis or p1.axis,
                deg=p0.deg + (p1.deg - p0.deg) * t,
                scale=p0.scale + (p1.scale - p0.scale) * t,
            )
    return keys[-1][1]  # pragma: no cover - unreachable given clamps


def animated_model(scene: Scene, frame: int) -> Model:
    """Build the scene model with every part posed at ``frame``."""
    if frame < 0:
        raise KynixError(f"frame must be >= 0, got {frame}")
    base = scene.build_model()
    model = Model(name=scene.name, backend=scene.backend)
    for part in base:
        shape = part.shape
        keys = keyframes_for(scene, part.name)
        pose = interpolate_pose(keys, int(frame)) if keys else Pose()
        if not pose.is_identity():
            lo, hi = shape.bbox
            center = tuple((lo[k] + hi[k]) / 2.0 for k in range(3))
            shape = shape.translate(tuple(-c for c in center))  # type: ignore[arg-type]
            if pose.scale != 1.0:
                shape = shape.scale(pose.scale)
            if pose.deg:
                shape = shape.rotate(pose.axis or "Z", pose.deg)
            shape = shape.translate(center).translate(pose.loc)
        model.add(part.name, shape, color=part.color)
    return model


def add_keyframe(scene: Scene, name: str, frame: int, *,
                 loc: Any = None, rot_axis: str | None = None,
                 rot_deg: float = 0.0, scale: float | None = None) -> dict:
    """Append a keyframe op for ``name`` (caller saves the scene)."""
    if not scene.has_part(name):
        raise KynixError(
            f"unknown part {name!r}; existing parts: {scene.part_names()}")
    if int(frame) < 0:
        raise KynixError(f"frame must be >= 0, got {frame}")
    op: dict[str, Any] = {"op": "keyframe", "name": name, "frame": int(frame)}
    if loc is not None:
        if len(loc) != 3:
            raise KynixError(f"'loc' must be [x, y, z], got {loc!r}")
        op["loc"] = [float(v) for v in loc]
    if rot_axis is not None or rot_deg:
        axis = str(rot_axis or "Z").upper()
        if axis not in ("X", "Y", "Z"):
            raise KynixError(f"unknown rotation axis {rot_axis!r}; use X, Y or Z")
        op["rot"] = {"axis": axis, "deg": float(rot_deg)}
    if scale is not None:
        if float(scale) <= 0:
            raise KynixError(f"keyframe scale must be > 0, got {scale}")
        op["scale"] = float(scale)
    scene.operations.append(op)
    scene.history_index = len(scene.operations)
    return op


def parse_frame_range(text: str) -> list[int]:
    """Parse ``"0:24"``, ``"0..24"`` or a single ``"7"`` into a frame list."""
    import re

    m = re.fullmatch(r"\s*(\d+)\s*(?::|\.\.)\s*(\d+)\s*", text)
    if m:
        start, end = int(m.group(1)), int(m.group(2))
        if end < start:
            raise KynixError(f"frame range {text!r} goes backwards ({start}..{end})")
        frames = list(range(start, end + 1))
    elif re.fullmatch(r"\s*\d+\s*", text):
        frames = [int(text.strip())]
    else:
        raise KynixError(
            f"cannot parse frame range {text!r}; use e.g. '0:24' or '5'")
    if len(frames) > 240:
        raise KynixError(f"frame range {text!r} has {len(frames)} frames (max 240)")
    return frames


__all__ = [
    "Pose",
    "add_keyframe",
    "animated_model",
    "interpolate_pose",
    "keyframes_for",
    "parse_frame_range",
]
