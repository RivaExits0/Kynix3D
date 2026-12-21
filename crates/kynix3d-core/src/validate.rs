//! Mesh validation: watertight, winding, volume, area, thin-wall checks.
//! Errors fail validation; warnings only fail with strict mode.

use crate::math::Vec3;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};

pub const THIN_MM: f64 = 0.8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub level: String,
    pub part: Option<String>,
    pub message: String,
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartReport {
    pub name: String,
    pub size_mm: [f64; 3],
    pub volume_mm3: f64,
    pub area_mm2: f64,
    pub faces: usize,
    pub vertices: usize,
    pub watertight: bool,
    pub winding_consistent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub name: String,
    pub units: String,
    pub ok: bool,
    pub strict: bool,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size_mm: [f64; 3],
    pub volume_mm3: f64,
    pub parts: Vec<PartReport>,
    pub issues: Vec<Issue>,
}

fn issue(level: &str, part: Option<&str>, message: &str, hint: Option<&str>) -> Issue {
    Issue {
        level: level.to_string(),
        part: part.map(|s| s.to_string()),
        message: message.to_string(),
        hint: hint.map(|s| s.to_string()),
    }
}

/// Validate a single named mesh.
pub fn validate_mesh(name: &str, mesh: &Mesh, strict: bool) -> Vec<Issue> {
    let mut issues = Vec::new();
    let size = mesh.size();
    let volume = mesh.volume();
    let watertight = mesh.is_watertight();
    let winding = mesh.is_winding_consistent();

    if mesh.face_count() == 0 {
        issues.push(issue("error", Some(name),
            "part has no faces (empty solid)",
            Some("empty result: check primitive dimensions are > 0 and that no boolean cut removed the whole part")));
    }
    if volume <= 1e-9 {
        issues.push(issue(
            "error",
            Some(name),
            "part volume is zero",
            Some("the part collapsed: check boolean order and primitive dimensions"),
        ));
    }
    if let Some(s) = size {
        if s.x <= 0.0 || s.y <= 0.0 || s.z <= 0.0 {
            issues.push(issue(
                "error",
                Some(name),
                &format!(
                    "degenerate size [{:.4}, {:.4}, {:.4}]; a dimension is zero",
                    s.x, s.y, s.z
                ),
                Some("a size dimension is zero/negative — fix the primitive parameters"),
            ));
        }
    }
    if !watertight {
        issues.push(issue("error", Some(name),
            "part is not watertight (open mesh); check booleans create a closed solid",
            Some("common cause: a cutter ending flush/coplanar with a face; overshoot cutters past pierced faces by a few mm")));
    }
    if !winding {
        issues.push(issue(
            "error",
            Some(name),
            "part face winding is inconsistent",
            Some("inverted/inconsistent normals often follow negative scale or mirrored geometry"),
        ));
    }
    // Thin feature check
    if let Some(s) = size {
        let thin: Vec<f64> = [s.x, s.y, s.z]
            .into_iter()
            .filter(|&d| 0.0 < d && d < THIN_MM)
            .collect();
        if !thin.is_empty() {
            issues.push(issue(
                "warning",
                Some(name),
                &format!(
                    "thin feature {:?} mm (< {} mm); likely to break when 3D printing",
                    thin.iter()
                        .map(|v| (v * 1000.0).round() / 1000.0)
                        .collect::<Vec<_>>(),
                    THIN_MM
                ),
                Some(&format!(
                    "thicken the {:?} mm dimension(s) of {:?} to at least {} mm",
                    thin, name, THIN_MM
                )),
            ));
        }
    }
    // strict: warnings also fail (caller handles ok flag)
    issues
}

/// Validate an entire model (list of named meshes).
pub fn validate_model(name: &str, meshes: &[(String, Mesh)], strict: bool) -> ValidationReport {
    let mut issues = Vec::new();
    let mut part_reports = Vec::new();

    for (pname, mesh) in meshes {
        let size = mesh.size();
        let volume = mesh.volume();
        let area = mesh.area();
        let watertight = mesh.is_watertight();
        let winding = mesh.is_winding_consistent();

        part_reports.push(PartReport {
            name: pname.clone(),
            size_mm: size.map(|s| [s.x, s.y, s.z]).unwrap_or([0.0; 3]),
            volume_mm3: volume,
            area_mm2: area,
            faces: mesh.face_count(),
            vertices: mesh.vertex_count(),
            watertight,
            winding_consistent: winding,
        });

        issues.extend(validate_mesh(pname, mesh, strict));
    }

    // Overall bbox
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (_, mesh) in meshes {
        if let Some((l, h)) = mesh.bbox() {
            lo.x = lo.x.min(l.x);
            lo.y = lo.y.min(l.y);
            lo.z = lo.z.min(l.z);
            hi.x = hi.x.max(h.x);
            hi.y = hi.y.max(h.y);
            hi.z = hi.z.max(h.z);
        }
    }
    let bbox_min = if lo.x.is_finite() {
        [lo.x, lo.y, lo.z]
    } else {
        [0.0; 3]
    };
    let bbox_max = if hi.x.is_finite() {
        [hi.x, hi.y, hi.z]
    } else {
        [0.0; 3]
    };
    let size = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z];
    let total_volume: f64 = meshes.iter().map(|(_, m)| m.volume()).sum();

    let errors = issues.iter().filter(|i| i.level == "error").count();
    let ok = errors == 0 && !(strict && !issues.is_empty());

    ValidationReport {
        name: name.to_string(),
        units: "mm".to_string(),
        ok,
        strict,
        bbox_min,
        bbox_max,
        size_mm: size,
        volume_mm3: total_volume,
        parts: part_reports,
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::box_mesh;

    #[test]
    fn valid_box_passes() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let issues = validate_mesh("box", &m, false);
        let errors: Vec<_> = issues.iter().filter(|i| i.level == "error").collect();
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    }

    #[test]
    fn thin_wall_warns() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 0.5));
        let issues = validate_mesh("thin", &m, false);
        let warnings: Vec<_> = issues.iter().filter(|i| i.level == "warning").collect();
        assert!(!warnings.is_empty());
    }
}
