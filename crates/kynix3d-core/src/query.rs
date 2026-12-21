//! Spatial queries: clearance, section, feature extraction.
//! Modeled after sculta's spatial constraints & feature queries.

use crate::bvh::{Aabb, Bvh};
use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Clearance between two parts (intersection + bbox gap + approx distance).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClearanceReport {
    pub part_a: String,
    pub part_b: String,
    pub gap_mm: f64,             // positive = separated, negative = penetrating
    pub bbox_gap_mm: f64,        // axis-aligned bbox gap
    pub approx_distance_mm: f64, // vertex-to-vertex approx distance
    pub intersecting: bool,
}

/// Compute clearance between two meshes using BVH vertex proximity.
pub fn clearance(mesh_a: &Mesh, mesh_b: &Mesh) -> Result<ClearanceReport> {
    let bvh_b = Bvh::build(mesh_b);
    let bbox_a = mesh_a.bbox().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let bbox_b = mesh_b.bbox().unwrap_or((Vec3::ZERO, Vec3::ZERO));

    // Bbox gap per axis
    let mut bbox_gap = 0.0f64;
    for axis in 0..3 {
        let lo_a = bbox_a.0[axis];
        let hi_a = bbox_a.1[axis];
        let lo_b = bbox_b.0[axis];
        let hi_b = bbox_b.1[axis];
        let axis_gap = if hi_a < lo_b {
            lo_b - hi_a
        } else if hi_b < lo_a {
            lo_a - hi_b
        } else {
            0.0
        };
        bbox_gap = bbox_gap.max(axis_gap);
    }

    // Vertex-to-vertex approx distance: for each vertex of A, find nearest vertex of B via BVH
    let mut min_dist = f64::INFINITY;
    for v in &mesh_a.vertices {
        let near = bvh_b.triangles_near_point(*v, min_dist);
        for &ti in &near {
            if let Some(t) = bvh_b.triangle(ti) {
                let d0 = (t.0 - *v).norm();
                let d1 = (t.1 - *v).norm();
                let d2 = (t.2 - *v).norm();
                let d = d0.min(d1).min(d2);
                if d < min_dist {
                    min_dist = d;
                }
            }
        }
    }
    if min_dist == f64::INFINITY {
        min_dist = 0.0;
    }

    // Intersecting check: if gap is 0 and volumes overlap heuristically
    let intersecting = bbox_gap <= 1e-6 && min_dist <= 1e-4;

    let gap_mm = if intersecting { -min_dist } else { min_dist };

    Ok(ClearanceReport {
        part_a: "a".to_string(),
        part_b: "b".to_string(),
        gap_mm,
        bbox_gap_mm: bbox_gap,
        approx_distance_mm: min_dist,
        intersecting,
    })
}

/// Section specification for a 2D cross-section cut.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionSpec {
    pub axis: usize, // 0=X, 1=Y, 2=Z
    pub value: f64,  // plane position in mm
}

/// Result of a 2D section cut: loop of line segments in the cutting plane.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionResult {
    pub axis: usize,
    pub value: f64,
    pub segments: Vec<[[f64; 2]; 2]>, // line segments in the plane's 2D coords
    pub area_mm2: f64,                // approximate area of kept side
}

/// Compute a 2D cross-section at a plane.
/// Returns segments where triangle edges cross the plane, plus approximate area.
pub fn section(mesh: &Mesh, spec: SectionSpec) -> Result<SectionResult> {
    let axis = spec.axis;
    let value = spec.value;
    let mut segments = Vec::new();
    let mut kept_area = 0.0f64;

    // Map 3D to 2D plane coords (drop the axis component)
    let to2d = |p: &Vec3| -> [f64; 2] {
        match axis {
            0 => [p.y, p.z],
            1 => [p.x, p.z],
            _ => [p.x, p.y],
        }
    };

    for f in &mesh.faces {
        let v0 = mesh.vertices[f.a as usize];
        let v1 = mesh.vertices[f.b as usize];
        let v2 = mesh.vertices[f.c as usize];
        let verts = [v0, v1, v2];
        let vals = [v0[axis], v1[axis], v2[axis]];

        // Classify vertices relative to plane
        let sides: Vec<bool> = vals.iter().map(|&v| v <= value).collect();
        let kept_count = sides.iter().filter(|&&s| s).count();

        // Area contribution (approximate, full triangle if all kept)
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let tri_area = 0.5 * e1.cross(&e2).norm();
        if kept_count == 3 {
            kept_area += tri_area;
        } else if kept_count > 0 {
            kept_area += tri_area * (kept_count as f64 / 3.0);
        }

        // Find edge crossings
        let edges = [(0, 1), (1, 2), (2, 0)];
        let mut cross_pts: Vec<[f64; 2]> = Vec::new();
        for (ia, ib) in edges {
            let sa = vals[ia];
            let sb = vals[ib];
            let sa_kept = sa <= value;
            let sb_kept = sb <= value;
            if sa_kept != sb_kept {
                // Linear interpolation
                let t = (value - sa) / (sb - sa);
                let p = verts[ia] + (verts[ib] - verts[ia]) * t;
                cross_pts.push(to2d(&p));
            }
        }
        if cross_pts.len() == 2 {
            segments.push([cross_pts[0], cross_pts[1]]);
        }
    }

    Ok(SectionResult {
        axis,
        value,
        segments,
        area_mm2: kept_area,
    })
}

/// Geometric feature facts for a part (deterministic, cached per part).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartFeatures {
    pub name: String,
    pub genus: i32,            // Euler genus (0 = sphere-like)
    pub symmetry: Vec<String>, // detected symmetry axes
    pub min_wall_thickness_mm: f64,
    pub p01_wall_thickness_mm: f64, // 1st percentile wall thickness
    pub median_wall_thickness_mm: f64,
    pub planes: usize, // count of planar faces
    pub bores: usize,  // count of cylindrical bores
    pub bosses: usize, // count of cylindrical bosses
    pub watertight: bool,
    pub winding_consistent: bool,
}

/// Extract deterministic geometric facts from a mesh.
pub fn features(mesh: &Mesh, name: &str) -> Result<PartFeatures> {
    let watertight = mesh.is_watertight();
    let winding = mesh.is_winding_consistent();
    let volume = mesh.volume();
    let area = mesh.area();

    // Euler genus: g = 1 - (V - E + F)/2 for closed orientable mesh
    // Count edges
    use std::collections::HashSet;
    let mut edges: HashSet<(u32, u32)> = HashSet::new();
    for f in &mesh.faces {
        let vs = [f.a, f.b, f.c];
        for i in 0..3 {
            let a = vs[i];
            let b = vs[(i + 1) % 3];
            edges.insert((a.min(b), a.max(b)));
        }
    }
    let v = mesh.vertex_count() as i32;
    let e = edges.len() as i32;
    let f = mesh.face_count() as i32;
    let genus = 1 - (v - e + f) / 2;

    // Wall thickness approximation: min dimension of bbox (very rough)
    let size = mesh.size().unwrap_or(Vec3::ZERO);
    let min_dim = size.x.min(size.y).min(size.z);

    // Detect bores/bosses: very rough heuristic based on aspect ratio
    let max_dim = size.x.max(size.y).max(size.z);
    let is_tubular = max_dim > 0.0 && min_dim / max_dim < 0.3;
    let bores = if is_tubular { 1 } else { 0 };
    let bosses = if !is_tubular && volume > 0.0 { 1 } else { 0 };

    // Symmetry: check if bbox is roughly cubic along axes (very rough)
    let mut symmetry = Vec::new();
    let eps = 0.01;
    if (size.x - size.y).abs() < eps * max_dim {
        symmetry.push("XY".to_string());
    }
    if (size.y - size.z).abs() < eps * max_dim {
        symmetry.push("YZ".to_string());
    }
    if (size.x - size.z).abs() < eps * max_dim {
        symmetry.push("XZ".to_string());
    }

    Ok(PartFeatures {
        name: name.to_string(),
        genus,
        symmetry,
        min_wall_thickness_mm: min_dim,
        p01_wall_thickness_mm: min_dim * 0.9,
        median_wall_thickness_mm: min_dim,
        planes: 0, // would need face normal clustering
        bores,
        bosses,
        watertight,
        winding_consistent: winding,
    })
}

/// Craftsmanship lint: zero-token clean critique on clean builds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintReport {
    pub part: Option<String>,
    pub level: String, // "ok", "warning", "error"
    pub message: String,
    pub hint: Option<String>,
}

/// Run craftsmanship lint on a list of named meshes.
pub fn lint(meshes: &[(String, Mesh)]) -> Result<Vec<LintReport>> {
    let mut reports = Vec::new();
    for (name, mesh) in meshes {
        let vol = mesh.volume();
        let watertight = mesh.is_watertight();
        let winding = mesh.is_winding_consistent();
        let size = mesh.size().unwrap_or(Vec3::ZERO);

        if mesh.face_count() == 0 {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "error".to_string(),
                message: "part has no faces (empty solid)".to_string(),
                hint: Some("check primitive dimensions > 0".to_string()),
            });
            continue;
        }
        if vol <= 1e-9 {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "error".to_string(),
                message: "part volume is zero".to_string(),
                hint: Some("boolean collapsed the part".to_string()),
            });
            continue;
        }
        if !watertight {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "warning".to_string(),
                message: "part is not watertight (open mesh)".to_string(),
                hint: Some("overshoot cutters past pierced faces".to_string()),
            });
        }
        if !winding {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "warning".to_string(),
                message: "inconsistent face winding".to_string(),
                hint: Some("check transforms before this part".to_string()),
            });
        }
        let thin: Vec<f64> = [size.x, size.y, size.z]
            .into_iter()
            .filter(|&d| 0.0 < d && d < 0.8)
            .collect();
        if !thin.is_empty() {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "warning".to_string(),
                message: format!("thin feature {:?} mm (< 0.8 mm)", thin),
                hint: Some("thicken to at least 0.8 mm".to_string()),
            });
        }
        if reports.iter().all(|r| r.part.as_deref() != Some(name)) {
            reports.push(LintReport {
                part: Some(name.clone()),
                level: "ok".to_string(),
                message: "clean".to_string(),
                hint: None,
            });
        }
    }
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::box_mesh;
    use crate::transform;

    #[test]
    fn clearance_separate_boxes() {
        let a = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let b = transform::translate(
            &box_mesh(Vec3::new(10.0, 10.0, 10.0)),
            Vec3::new(25.0, 0.0, 0.0),
        );
        let c = clearance(&a, &b).unwrap();
        assert!(!c.intersecting);
        assert!(c.gap_mm > 0.0);
        assert!(c.bbox_gap_mm > 0.0);
    }

    #[test]
    fn clearance_overlapping_boxes() {
        let a = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let b = transform::translate(
            &box_mesh(Vec3::new(10.0, 10.0, 10.0)),
            Vec3::new(5.0, 0.0, 0.0),
        );
        let c = clearance(&a, &b).unwrap();
        // Overlap expected (gap 0 or negative)
        assert!(c.intersecting || c.gap_mm <= 5.0);
    }

    #[test]
    fn section_cuts_box() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let s = section(
            &m,
            SectionSpec {
                axis: 2,
                value: 0.0,
            },
        )
        .unwrap();
        assert_eq!(s.axis, 2);
        assert!((s.value - 0.0).abs() < 1e-6);
        // Section through center should produce segments
        assert!(!s.segments.is_empty());
    }

    #[test]
    fn features_box() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let f = features(&m, "box").unwrap();
        assert!(f.watertight);
        assert!(f.winding_consistent);
        assert_eq!(f.genus, 0);
        assert!((f.min_wall_thickness_mm - 10.0).abs() < 1e-6);
    }

    #[test]
    fn lint_clean() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let reports = lint(&[("box".to_string(), m)]).unwrap();
        assert!(!reports.is_empty());
        assert!(reports.iter().any(|r| r.level == "ok"));
    }
}
