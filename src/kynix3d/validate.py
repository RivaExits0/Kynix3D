"""Model validation: is it a real, printable solid (in mm)?

Errors (not watertight, zero volume/size, empty) fail validation.
Warnings (very thin features, parts overlapping each other) are printed
but only fail with ``strict=True``.
"""

from __future__ import annotations

from .errors import KynixError
from .model import Model

THIN_MM = 0.8


def _issue(level: str, part: str | None, message: str,
           hint: str | None = None) -> dict:
    """One validation issue, with an agent-actionable fix hint when known."""
    return {"level": level, "part": part, "message": message, "hint": hint}


def validate_model(model: Model, tolerance: float = 0.1, *,
                   strict: bool = False, check_overlaps: bool = True) -> dict:
    """Validate every part; returns a JSON-serializable report dict."""
    if len(model) == 0:
        raise KynixError("model has no parts to validate")
    issues: list[dict] = []
    part_reports: list[dict] = []
    meshes = model.to_meshes(tolerance)

    for name, part in model.items():
        mesh = meshes[name]
        lo, hi = part.shape.bbox
        size = [hi[i] - lo[i] for i in range(3)]
        volume = part.shape.volume_mm3
        watertight = bool(mesh.is_watertight)
        winding = bool(mesh.is_winding_consistent)
        part_reports.append({
            "name": name,
            "color": model.color_of(part),
            "bbox": {"min": [round(float(v), 4) for v in lo],
                     "max": [round(float(v), 4) for v in hi]},
            "size_mm": [round(float(v), 4) for v in size],
            "volume_mm3": round(float(volume), 4),
            "area_mm2": round(float(part.shape.area_mm2), 4),
            "faces": len(mesh.faces),
            "vertices": len(mesh.vertices),
            "watertight": watertight,
            "winding_consistent": winding,
        })
        if len(mesh.faces) == 0:
            issues.append(_issue(
                "error", name, "part has no faces (empty solid)",
                hint="empty result: check primitive dimensions are > 0 and "
                     "that no boolean cut removed the whole part"))
        if volume <= 1e-9:
            issues.append(_issue(
                "error", name, "part volume is zero",
                hint="the part collapsed: check boolean order (cutters must "
                     "not engulf the part) and primitive dimensions"))
        if any(s <= 0 for s in size):
            issues.append(_issue(
                "error", name, f"degenerate size {size}; a dimension is zero",
                hint="a size dimension is zero/negative — fix the primitive "
                     "parameters (all dimensions must be > 0)"))
        if not watertight:
            issues.append(_issue(
                "error", name,
                "part is not watertight (open mesh); check booleans create a "
                "closed solid -- slicers/STEP exports need a closed solid",
                hint="common cause: a cutter ending flush/coplanar with a "
                     "face, or parts only touching at a face — overshoot "
                     "cutters past pierced faces by a few mm and embed fused "
                     "parts by ~0.5-2 mm instead of face contact"))
        if not winding:
            issues.append(_issue(
                "error", name, "part face winding is inconsistent",
                hint="inverted/inconsistent normals often follow negative "
                     "scale or mirrored geometry — check transforms before "
                     "this part in the operation history"))
        thin = [round(float(s), 3) for s in size if 0 < s < THIN_MM]
        if thin:
            issues.append(_issue(
                "warning", name,
                f"thin feature {thin} mm (< {THIN_MM} mm); likely to break when "
                "3D printing or fail to mesh",
                hint=f"thicken the {thin} mm dimension(s) of {name!r} to at "
                     f"least {THIN_MM} mm, or accept the risk for a display model"))

    if check_overlaps and len(meshes) > 1:
        import trimesh

        names = list(meshes)
        for i in range(len(names)):
            for j in range(i + 1, len(names)):
                a_name, b_name = names[i], names[j]
                a, b = meshes[a_name], meshes[b_name]
                if not (a.is_watertight and b.is_watertight):
                    continue
                try:
                    inter = trimesh.boolean.intersection(
                        [a, b], engine="manifold", check_volume=False)
                    inter_volume = abs(float(inter.volume)) \
                        if hasattr(inter, "volume") else 0.0
                except Exception:
                    continue  # overlap check is best-effort in v0.1
                smaller = min(abs(float(a.volume)), abs(float(b.volume)))
                if smaller > 0 and inter_volume / smaller > 0.05:
                    issues.append(_issue(
                        "warning", None,
                        f"parts {a_name!r} and {b_name!r} overlap by "
                        f"{100 * inter_volume / smaller:.0f}% of the smaller part; "
                        "union them (a + b) or move them apart if accidental",
                        hint="if accidental: move one part (kynix move / "
                             "kynix_move_part) or run `kynix3d repair`. If "
                             "intentional (wheels, struts, embedded details): "
                             "union the parts or accept the assembly overlap"))

    lo, hi = model.bbox
    errors = [i for i in issues if i["level"] == "error"]
    ok = not errors and not (strict and issues)
    return {
        "name": model.name,
        "backend": model.backend_name,
        "units": "mm",
        "ok": ok,
        "strict": strict,
        "bbox": {"min": [round(float(v), 4) for v in lo],
                 "max": [round(float(v), 4) for v in hi]},
        "size_mm": [round(float(hi[i] - lo[i]), 4) for i in range(3)],
        "volume_mm3": round(float(model.volume_mm3), 4),
        "parts": part_reports,
        "issues": issues,
    }
