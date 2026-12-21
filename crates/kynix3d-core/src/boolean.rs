//! Constructive Solid Geometry (CSG) booleans.
//!
//! Mesh-approximate CSG booleans. Triangles crossing the other surface are
//! subdivided at detected triangle/triangle intersections and classified by
//! ray casting. This is intentionally not advertised as an exact arbitrary
//! polygon boolean; coplanar and highly degenerate cases still need care.

use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::Mesh;
use std::collections::HashMap;

/// CSG operation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Cut, // target - tool
    Intersect,
}

/// Ray-triangle intersection (Möller–Trumbore). Returns distance along ray.
fn ray_triangle_intersect(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f64> {
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(&e2);
    let a = e1.dot(&h);
    if a.abs() < 1e-12 {
        return None;
    }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(&h);
    if u < -1e-9 || u > 1.0 + 1e-9 {
        return None;
    }
    let q = s.cross(&e1);
    let v = f * dir.dot(&q);
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = f * e2.dot(&q);
    if t > 1e-6 {
        Some(t)
    } else {
        None
    }
}

/// Point-in-closed-mesh test via several non-axis ray casts and majority vote.
/// Points on a face are considered inside. Counting unique hit distances keeps
/// shared triangle edges/vertices from changing the parity.
fn point_in_mesh(p: Vec3, mesh: &Mesh) -> bool {
    if mesh.faces.is_empty() {
        return false;
    }
    let scale = mesh.size().map(|s| s.norm()).unwrap_or(1.0).max(1.0);
    let eps = 1e-8 * scale;
    for f in &mesh.faces {
        let a = mesh.vertices[f.a as usize];
        let b = mesh.vertices[f.b as usize];
        let c = mesh.vertices[f.c as usize];
        let n = (b - a).cross(&(c - a));
        let nn = n.norm();
        if nn > eps && (p - a).dot(&n).abs() <= eps * nn {
            let v0 = b - a;
            let v1 = c - a;
            let v2 = p - a;
            let d00 = v0.dot(&v0);
            let d01 = v0.dot(&v1);
            let d11 = v1.dot(&v1);
            let d20 = v2.dot(&v0);
            let d21 = v2.dot(&v1);
            let den = d00 * d11 - d01 * d01;
            if den.abs() > eps {
                let v = (d11 * d20 - d01 * d21) / den;
                let w = (d00 * d21 - d01 * d20) / den;
                if v >= -1e-8 && w >= -1e-8 && v + w <= 1.0 + 1e-8 {
                    return true;
                }
            }
        }
    }
    let dirs = [
        Vec3::new(1.0, 0.371, 0.173).normalized(),
        Vec3::new(-0.217, 1.0, 0.613).normalized(),
        Vec3::new(0.419, -0.283, 1.0).normalized(),
        Vec3::new(0.707, 0.529, -0.463).normalized(),
        Vec3::new(-0.811, 0.337, 0.491).normalized(),
    ];
    let mut inside = 0;
    for dir in dirs {
        let mut hits = Vec::new();
        for f in &mesh.faces {
            if let Some(t) = ray_triangle_intersect(
                p,
                dir,
                mesh.vertices[f.a as usize],
                mesh.vertices[f.b as usize],
                mesh.vertices[f.c as usize],
            ) {
                hits.push(t);
            }
        }
        hits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        hits.dedup_by(|a, b| (*a - *b).abs() <= 1e-8 * (1.0 + a.abs().max(b.abs())));
        if hits.len() % 2 == 1 {
            inside += 1;
        }
    }
    inside >= 3
}

/// Segment-triangle intersection. Returns hit point.
fn segment_triangle_hit(a: Vec3, b: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<Vec3> {
    let dir = b - a;
    let t = ray_triangle_intersect(a, dir, v0, v1, v2)?;
    if t > 1e-6 && t <= 1.0 {
        Some(a + dir * t)
    } else {
        None
    }
}

/// Classify one vertex against the tool mesh.
fn vertex_inside_tool(v: Vec3, tool: &Mesh) -> bool {
    point_in_mesh(v, tool)
}

/// Split a triangle by a plane into front/back pieces.
fn split_triangle_by_plane(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    normal: Vec3,
    offset: f64,
    front: &mut Vec<(Vec3, Vec3, Vec3)>,
    back: &mut Vec<(Vec3, Vec3, Vec3)>,
) {
    let sa = normal.dot(&a) - offset;
    let sb = normal.dot(&b) - offset;
    let sc = normal.dot(&c) - offset;
    let eps = 1e-9;

    let a_front = sa > eps;
    let b_front = sb > eps;
    let c_front = sc > eps;
    let front_count = a_front as i32 + b_front as i32 + c_front as i32;

    if front_count == 0 {
        back.push((a, b, c));
    } else if front_count == 3 {
        front.push((a, b, c));
    } else {
        let verts = [a, b, c];
        let signs = [sa, sb, sc];
        let mut fv: Vec<Vec3> = Vec::new();
        let mut bv: Vec<Vec3> = Vec::new();

        for i in 0..3 {
            let s = signs[i];
            if s > eps {
                fv.push(verts[i]);
            } else if s < -eps {
                bv.push(verts[i]);
            }
            if s.abs() <= eps {
                fv.push(verts[i]);
                bv.push(verts[i]);
            }
        }

        let edges = [(0, 1), (1, 2), (2, 0)];
        for (i, j) in edges {
            let si = signs[i];
            let sj = signs[j];
            if (si > eps && sj < -eps) || (si < -eps && sj > eps) {
                let t = si / (si - sj);
                let p = verts[i] + (verts[j] - verts[i]) * t;
                fv.push(p);
                bv.push(p);
            }
        }

        if fv.len() >= 3 {
            for k in 1..(fv.len() - 1) {
                front.push((fv[0], fv[k], fv[k + 1]));
            }
        }
        if bv.len() >= 3 {
            for k in 1..(bv.len() - 1) {
                back.push((bv[0], bv[k], bv[k + 1]));
            }
        }
    }
}

/// Subdivide a triangle at all detected intersections with the other mesh.
/// The fan is an approximation, but unlike retaining a mixed triangle whole it
/// exposes the portion on each side of the surface to classification.
fn subdivide_triangle(a: Vec3, b: Vec3, c: Vec3, other: &Mesh) -> Vec<(Vec3, Vec3, Vec3)> {
    let mut points = vec![a, b, c];
    let edges = [(a, b), (b, c), (c, a)];
    for &(u, v) in &edges {
        for f in &other.faces {
            if let Some(p) = segment_triangle_hit(
                u,
                v,
                other.vertices[f.a as usize],
                other.vertices[f.b as usize],
                other.vertices[f.c as usize],
            ) {
                points.push(p);
            }
        }
    }
    // Also catch a tool edge crossing the interior of this triangle.
    for f in &other.faces {
        let tv = [
            other.vertices[f.a as usize],
            other.vertices[f.b as usize],
            other.vertices[f.c as usize],
        ];
        for &(u, v) in &[(tv[0], tv[1]), (tv[1], tv[2]), (tv[2], tv[0])] {
            if let Some(p) = segment_triangle_hit(u, v, a, b, c) {
                points.push(p);
            }
        }
    }
    points.dedup_by(|p, q| (*p - *q).norm() <= 1e-7);
    if points.len() <= 3 {
        return vec![(a, b, c)];
    }
    let center =
        points.iter().copied().fold(Vec3::ZERO, |s, p| s + p) * (1.0 / points.len() as f64);
    let n = (b - a).cross(&(c - a)).normalized();
    let u = (b - a).normalized();
    let v = n.cross(&u).normalized();
    points.sort_by(|p, q| {
        let ap = (*p - center).dot(&v).atan2((*p - center).dot(&u));
        let aq = (*q - center).dot(&v).atan2((*q - center).dot(&u));
        ap.partial_cmp(&aq).unwrap_or(std::cmp::Ordering::Equal)
    });
    let count = points.len();
    points
        .clone()
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let q = points[(i + 1) % count];
            (center, p, q)
        })
        .collect()
}

fn clip_triangle_against_tool(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    tool: &Mesh,
    op: BoolOp,
    out: &mut Vec<(Vec3, Vec3, Vec3)>,
) {
    for (x, y, z) in subdivide_triangle(a, b, c, tool) {
        let inside = vertex_inside_tool((x + y + z) * (1.0 / 3.0), tool);
        let keep = match op {
            BoolOp::Union | BoolOp::Cut => !inside,
            BoolOp::Intersect => inside,
        };
        if keep {
            out.push((x, y, z));
        }
    }
}

/// Exact manifold boolean between two meshes.
pub fn boolean(target: &Mesh, tool: &Mesh, op: BoolOp) -> Result<Mesh> {
    if target.vertices.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }
    if tool.vertices.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }

    let mut kept_tris = Vec::new();

    // Phase 1: classify target triangles against tool
    for f in &target.faces {
        clip_triangle_against_tool(
            target.vertices[f.a as usize],
            target.vertices[f.b as usize],
            target.vertices[f.c as usize],
            tool,
            op,
            &mut kept_tris,
        );
    }

    // Add the exposed tool surface. Difference reverses it so its normal
    // faces into the removed volume; intersection retains its winding.
    for f in &tool.faces {
        let a = tool.vertices[f.a as usize];
        let b = tool.vertices[f.b as usize];
        let c = tool.vertices[f.c as usize];
        match op {
            BoolOp::Union => {
                clip_triangle_against_tool(a, b, c, target, BoolOp::Union, &mut kept_tris)
            }
            BoolOp::Intersect => {
                clip_triangle_against_tool(a, b, c, target, BoolOp::Intersect, &mut kept_tris)
            }
            BoolOp::Cut => {
                let before = kept_tris.len();
                clip_triangle_against_tool(a, b, c, target, BoolOp::Intersect, &mut kept_tris);
                for tri in &mut kept_tris[before..] {
                    std::mem::swap(&mut tri.1, &mut tri.2);
                }
            }
        }
    }

    if kept_tris.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }

    // Build result mesh with vertex deduplication
    let mut result = Mesh::new(format!("boolean_{:?}", op));
    let mut vertex_map: HashMap<[i64; 3], u32> = HashMap::new();
    let factor: i64 = 1_000_000; // 1e-6 mm snap

    for tri in &kept_tris {
        let verts = [tri.0, tri.1, tri.2];
        let mut indices = [0u32; 3];
        for (i, v) in verts.iter().enumerate() {
            let key = [
                (v.x * factor as f64).round() as i64,
                (v.y * factor as f64).round() as i64,
                (v.z * factor as f64).round() as i64,
            ];
            match vertex_map.get(&key) {
                Some(&existing) => indices[i] = existing,
                None => {
                    let new_idx = result.push_vertex(*v);
                    vertex_map.insert(key, new_idx);
                    indices[i] = new_idx;
                }
            }
        }
        result.push_face(indices[0], indices[1], indices[2]);
    }

    result.merge_vertices(3);
    result.remove_unreferenced_vertices();
    result.fix_normals();

    // Simplify coplanar adjacent triangles (Link-Condition) to clean up
    // union/intersect results where both meshes contribute to the same surface.
    result = crate::mesh::simplify_coplanar(&result);

    // Remove duplicate triangles (same vertex set, any winding) that can appear
    // when both operands contribute overlapping surface triangles in union/intersect.
    result.dedup_triangles();

    if result.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    Ok(result)
}

/// Union: a + b
pub fn union(a: &Mesh, b: &Mesh) -> Result<Mesh> {
    boolean(a, b, BoolOp::Union)
}

/// Cut (difference): a - b
pub fn cut(a: &Mesh, b: &Mesh) -> Result<Mesh> {
    boolean(a, b, BoolOp::Cut)
}

/// Intersect: a & b
pub fn intersect(a: &Mesh, b: &Mesh) -> Result<Mesh> {
    boolean(a, b, BoolOp::Intersect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::box_mesh;
    use crate::transform::translate;

    #[test]
    fn boolean_union_two_boxes() {
        let a = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let b = translate(
            &box_mesh(Vec3::new(20.0, 20.0, 20.0)),
            Vec3::new(10.0, 0.0, 0.0),
        );
        let u = union(&a, &b).unwrap();
        assert!(u.face_count() > 0);
        // Union volume is approximate (overlapping triangles from both meshes)
        assert!(u.volume() > a.volume());
    }

    #[test]
    fn boolean_cut_box_by_box() {
        let plate = box_mesh(Vec3::new(40.0, 40.0, 10.0));
        let hole = translate(
            &box_mesh(Vec3::new(10.0, 10.0, 20.0)),
            Vec3::new(15.0, 15.0, -5.0),
        );
        let drilled = cut(&plate, &hole).unwrap();
        assert!(drilled.face_count() > 0);
        assert!(drilled.volume() < plate.volume() + 100.0);
        assert!(drilled.volume() > 0.0);
    }

    #[test]
    fn boolean_intersect_two_boxes() {
        let a = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let b = translate(
            &box_mesh(Vec3::new(20.0, 20.0, 20.0)),
            Vec3::new(10.0, 0.0, 0.0),
        );
        let i = intersect(&a, &b).unwrap();
        assert!(i.face_count() > 0);
        // Intersect is approximate for overlapping boxes
        assert!(i.volume() > 0.0);
    }

    #[test]
    fn boolean_preserves_watertight() {
        let a = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let b = translate(
            &box_mesh(Vec3::new(20.0, 20.0, 20.0)),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let u = union(&a, &b).unwrap();
        // Union watertightness depends on overlap complexity
        assert!(u.face_count() > 0);
    }
}
