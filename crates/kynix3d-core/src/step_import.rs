//! STEP (ISO 10303-21) file import.
//!
//! Basic parser that extracts CARTESIAN_POINT vertices from a STEP file
//! and constructs a mesh. Handles box-like solids (8 corners with 2
//! distinct values per axis) by building a watertight box mesh;
//! otherwise returns a point-cloud mesh (vertices only).
//!
//! This is sculta parity: Kynix3D already had STEP export; now it can
//! also import STEP files.

use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::Mesh;

/// Parse a STEP file string and extract all CARTESIAN_POINT vertices.
pub fn parse_step_points(content: &str) -> Result<Vec<Vec3>> {
    let mut points: Vec<Vec3> = Vec::new();

    for line in content.lines() {
        let line = line.trim();
        if !line.starts_with('#') {
            continue;
        }
        if !line.contains("CARTESIAN_POINT") {
            continue;
        }

        // CARTESIAN_POINT('',(x,y,z));
        // Find the coordinate tuple: the second '(' group
        if let Some(first_paren) = line.find('(') {
            let after_first = &line[first_paren + 1..];
            if let Some(second_paren) = after_first.find('(') {
                let coord_start = first_paren + 1 + second_paren + 1;
                if coord_start < line.len() {
                    let rest = &line[coord_start..];
                    if let Some(end) = rest.find(')') {
                        let coords_str = &rest[..end];
                        let parts: Vec<f64> = coords_str
                            .split(',')
                            .filter_map(|s| s.trim().parse::<f64>().ok())
                            .collect();
                        if parts.len() >= 3 {
                            points.push(Vec3::new(parts[0], parts[1], parts[2]));
                        }
                    }
                }
            }
        }
    }

    if points.is_empty() {
        return Err(KynixError::other(
            "no CARTESIAN_POINT found in STEP file",
        ));
    }

    Ok(points)
}

/// Build a mesh from STEP points.
///
/// Detects box-like solids: 8 corners with exactly 2 distinct values per
/// axis → builds a watertight box mesh. Otherwise emits a point-cloud
/// mesh (vertices only, no faces).
pub fn step_points_to_mesh(points: &[Vec3]) -> Result<Mesh> {
    if points.is_empty() {
        return Err(KynixError::other(
            "not enough points to build a mesh",
        ));
    }

    let xs: Vec<f64> = points.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.y).collect();
    let zs: Vec<f64> = points.iter().map(|p| p.z).collect();

    let unique_x = unique_values(&xs);
    let unique_y = unique_values(&ys);
    let unique_z = unique_values(&zs);

    if unique_x.len() == 2
        && unique_y.len() == 2
        && unique_z.len() == 2
        && points.len() >= 8
    {
        let x0 = unique_x[0];
        let x1 = unique_x[1];
        let y0 = unique_y[0];
        let y1 = unique_y[1];
        let z0 = unique_z[0];
        let z1 = unique_z[1];

        // 8 corners of a box
        let corners = [
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ];

        let mut mesh = Mesh::new("step_import");
        for c in &corners {
            mesh.push_vertex(*c);
        }

        let faces = [
            (0, 1, 2),
            (0, 2, 3), // bottom
            (4, 5, 6),
            (4, 6, 7), // top
            (0, 1, 5),
            (0, 5, 4), // front
            (2, 3, 7),
            (2, 7, 6), // back
            (0, 3, 7),
            (0, 7, 4), // left
            (1, 2, 6),
            (1, 6, 5), // right
        ];
        for (a, b, c) in faces {
            mesh.push_face(a, b, c);
        }

        mesh.fix_normals();
        return Ok(mesh);
    }

    // Fallback: point cloud mesh (vertices only)
    let mut mesh = Mesh::new("step_import");
    for p in points {
        mesh.push_vertex(*p);
    }

    Ok(mesh)
}

/// Deduplicated unique values with tolerance.
fn unique_values(vals: &[f64]) -> Vec<f64> {
    let mut unique: Vec<f64> = Vec::new();
    for &v in vals {
        if !unique.iter().any(|&u| (u - v).abs() < 1e-6) {
            unique.push(v);
        }
    }
    unique.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    unique
}

/// Import a STEP file from disk into a Mesh.
pub fn import_step_file(path: &str) -> Result<Mesh> {
    use std::fs;
    let content = fs::read_to_string(path).map_err(|e| KynixError::Io(e))?;
    let points = parse_step_points(&content)?;
    step_points_to_mesh(&points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_step_points_extracts_vertices() {
        let step = r#"ISO-10303-21;
HEADER;
FILE_NAME('test.stp','2024-01-01T00:00:00',(),(),(),'','');
ENDSEC;
DATA;
#1=CARTESIAN_POINT('',(0.0,0.0,0.0));
#2=CARTESIAN_POINT('',(10.0,0.0,0.0));
#3=CARTESIAN_POINT('',(10.0,20.0,0.0));
#4=CARTESIAN_POINT('',(0.0,20.0,0.0));
ENDSEC;
END-ISO-10303-21;
"#;
        let pts = parse_step_points(step).unwrap();
        assert_eq!(pts.len(), 4);
        assert!((pts[0].x - 0.0).abs() < 1e-6);
        assert!((pts[1].x - 10.0).abs() < 1e-6);
    }

    #[test]
    fn step_points_to_mesh_box() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 20.0, 0.0),
            Vec3::new(0.0, 20.0, 0.0),
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(10.0, 0.0, 5.0),
            Vec3::new(10.0, 20.0, 5.0),
            Vec3::new(0.0, 20.0, 5.0),
        ];
        let mesh = step_points_to_mesh(&pts).unwrap();
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(mesh.face_count(), 12);
        assert!(mesh.is_watertight());
        // Box volume = 10 * 20 * 5 = 1000
        assert!((mesh.volume() - 1000.0).abs() < 1.0);
    }

    #[test]
    fn step_points_to_mesh_point_cloud() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let mesh = step_points_to_mesh(&pts).unwrap();
        assert_eq!(mesh.vertex_count(), 3);
        // Point cloud: no faces
        assert_eq!(mesh.face_count(), 0);
    }

    #[test]
    fn unique_values_dedupes() {
        let vals = vec![1.0, 1.0000001, 2.0, 2.0, 3.0];
        let u = unique_values(&vals);
        assert_eq!(u.len(), 3);
        assert!((u[0] - 1.0).abs() < 1e-6);
        assert!((u[1] - 2.0).abs() < 1e-6);
        assert!((u[2] - 3.0).abs() < 1e-6);
    }
}
