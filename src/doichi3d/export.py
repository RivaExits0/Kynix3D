"""Export a model to STL / STEP / GLB / OBJ / 3MF.

Mesh formats (STL, GLB, OBJ) work on both backends. STEP needs exact CAD
solids, so it requires the build123d backend and fails with a clear
message on the mesh backend.

Modes: assembly (default, parts stay separate where the format allows),
``fused`` (union everything into one solid), ``per_part`` (one file each).
"""

from __future__ import annotations

from pathlib import Path

from .errors import DoichiError
from .model import Model

_SUFFIX_TO_FORMAT = {
    ".stl": "stl", ".step": "step", ".stp": "step",
    ".glb": "glb", ".obj": "obj", ".3mf": "3mf",
}
_FORMATS = ("stl", "step", "glb", "obj", "3mf")


def _resolve_format(output: Path, fmt: str | None) -> str:
    suffix = output.suffix.lower()
    if fmt is None:
        if suffix not in _SUFFIX_TO_FORMAT:
            raise DoichiError(
                f"cannot infer format from extension {suffix or '(none)'!r}; "
                f"use one of {list(_FORMATS)} (e.g. -o model.stl --format stl)"
            )
        return _SUFFIX_TO_FORMAT[suffix]
    fmt = fmt.lower().lstrip(".")
    if fmt == "stp":
        fmt = "step"
    if fmt not in _FORMATS:
        raise DoichiError(f"unknown format {fmt!r}; use one of {list(_FORMATS)}")
    if suffix in _SUFFIX_TO_FORMAT and _SUFFIX_TO_FORMAT[suffix] != fmt:
        raise DoichiError(
            f"output extension {suffix} does not match --format {fmt}; "
            "rename the output or drop --format"
        )
    return fmt


def _safe_name(name: str) -> str:
    return "".join(c if c.isalnum() or c in "-_" else "_" for c in name)


def export_model(model: Model, output: str | Path, fmt: str | None = None, *,
                 fused: bool = False, per_part: bool = False,
                 tolerance: float = 0.1) -> list[Path]:
    """Export ``model``; returns the written file paths."""
    if len(model) == 0:
        raise DoichiError("model has no parts to export")
    if fused and per_part:
        raise DoichiError("--fused and --per-part cannot be combined")
    out = Path(output)
    fmt = _resolve_format(out if not per_part else Path("part.stl"), fmt)

    if fmt == "step" and not model.backend.supports_step:
        raise DoichiError(
            "STEP export needs the build123d (OpenCascade) backend. "
            "Install it with pip install 'doichi3d[cad]', then export again "
            "-- or use STL/GLB/OBJ with the mesh backend."
        )

    if per_part:
        if out.exists() and out.is_file():
            raise DoichiError(f"--per-part output {out} is a file, not a directory")
        out.mkdir(parents=True, exist_ok=True)
        written: list[Path] = []
        for name, part in model.items():
            target = out / f"{_safe_name(name)}.{fmt}"
            written.extend(_export_shapes(model, [part.shape], target, fmt,
                                          fused=False, tolerance=tolerance))
        return written

    out.parent.mkdir(parents=True, exist_ok=True) if str(out.parent) else None
    shapes = [model.fused()] if fused else [p.shape for p in model]
    return _export_shapes(model, shapes, out, fmt, fused=fused, tolerance=tolerance)


def _export_shapes(model: Model, shapes, target: Path, fmt: str, *,
                   fused: bool, tolerance: float) -> list[Path]:
    if fmt == "step":
        model.backend.export_step([s._obj for s in shapes], target)
        return [target]
    if fused or len(shapes) == 1:
        mesh = shapes[0].to_mesh(tolerance)
        mesh.export(str(target))
        return [target]
    # Assembly: a named trimesh scene (GLB keeps part names; STL merges).
    scene = model.to_scene(tolerance)
    scene.export(str(target))
    return [target]
