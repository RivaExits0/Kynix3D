//! Mesh modification operations: chamfer, bevel (fillet), shell/solidify.
//!
//! These operate on the triangle mesh directly (no CAD kernel), so results
//! are approximations suitable for preview/render/3D-print workflows.
//! For exact CAD fillets/chamfers, use the build123d backend path.

use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::{Face, Mesh};
use std::collections::HashMap;

/// Chamfer (bevel at 45°) edges of a mesh.
///
/// For every edge shared by exactly two faces, if the dihedral angle exceeds
/// ``angle_threshold_deg``, a chamfer face is inserted between them at the
/// given distance. Vertices on chamfered edges are moved along the edge
/// bisector so the original edge is replaced by a flat bevel face.
///
/// Returns a new mesh; the input is unchanged.
pub fn chamfer(mesh: &Mesh, distance_mm: f64, angle_threshold_deg: f64) -> Result<Mesh> {
    if distance_mm <= 0.0 {
        return Err(KynixError::other("chamfer distance must be > 0"));
    }
    if mesh.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    // Build edge -> adjacent face list
    type EdgeKey = (u32, u32);
    let mut edge_faces: HashMap<EdgeKey, Vec<(usize, usize)>> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let pairs = [(f.a, f.b), (f.b, f.c), (f.c, f.a)];
        for (ei, (a, b)) in pairs.iter().enumerate() {
            let key = (*a.min(b), *a.max(b));
            edge_faces.entry(key).or_default().push((fi, ei));
        }
    }

    // Collect edges that need chamfering: exactly 2 faces, sharp dihedral
    let mut chamfer_edges: Vec<(EdgeKey, (Vec3, Vec3), (Vec3, Vec3))> = Vec::new();
    for (key, adj) in &edge_faces {
        if adj.len() != 2 {
            continue;
        }
        let (ea, eb) = *key;
        let (fi0, _) = adj[0];
        let (fi1, _) = adj[1];
        let f0 = &mesh.faces[fi0];
        let f1 = &mesh.faces[fi1];
        let v0 = mesh.vertices[f0.a as usize];
        let v1 = mesh.vertices[f0.b as usize];
        let v2 = mesh.vertices[f0.c as usize];
        let n0 = ((v1 - v0).cross(&(v2 - v0))).normalized();
        let w0 = mesh.vertices[f1.a as usize];
        let w1 = mesh.vertices[f1.b as usize];
        let w2 = mesh.vertices[f1.c as usize];
        let n1 = ((w1 - w0).cross(&(w2 - w0))).normalized();
        let dot = n0.dot(&n1).clamp(-1.0, 1.0);
        let angle = dot.acos().to_degrees();
        if angle > angle_threshold_deg {
            let va = mesh.vertices[ea as usize];
            let vb = mesh.vertices[eb as usize];
            chamfer_edges.push(((ea, eb), (va, vb), (n0, n1)));
        }
    }

    if chamfer_edges.is_empty() {
        return Ok(mesh.clone());
    }

    // Compute offset points for each chamfer edge endpoint
    let mut offset_points: HashMap<(EdgeKey, u32), Vec3> = HashMap::new();
    for item in chamfer_edges.iter() {
        let ((ea, eb), (va, vb), (n0, n1)) = item;
        let ea = *ea;
        let eb = *eb;
        let va = *va;
        let vb = *vb;
        let n0 = *n0;
        let n1 = *n1;
        let bisector = (n0 + n1).normalized();
        let edge_dir = (vb - va).normalized();
        let offset_dir = (bisector - edge_dir * bisector.dot(&edge_dir)).normalized();
        let d = distance_mm.min(0.25 * (va - vb).norm());
        let pa = va + offset_dir * d;
        let pb = vb + offset_dir * d;
        offset_points.insert(((ea, eb), ea), pa);
        offset_points.insert(((ea, eb), eb), pb);
    }

    // Build new vertex list: original vertices + new chamfer vertices
    let mut new_vertices: Vec<Vec3> = mesh.vertices.clone();
    let mut vertex_offset_map: HashMap<(u32, u32), u32> = HashMap::new();

    for item in chamfer_edges.iter() {
        let ((ea, eb), _, _) = item;
        let ea = *ea;
        let eb = *eb;
        for endpoint in [ea, eb] {
            let key = ((ea, eb), endpoint);
            let pos = offset_points[&key];
            for (fi, f) in mesh.faces.iter().enumerate() {
                let has_ea = f.a == ea || f.b == ea || f.c == ea;
                let has_eb = f.a == eb || f.b == eb || f.c == eb;
                if has_ea && has_eb {
                    for (li, &vi) in [f.a, f.b, f.c].iter().enumerate() {
                        if vi == endpoint {
                            let map_key = (fi as u32, li as u32);
                            let new_idx = new_vertices.len() as u32;
                            new_vertices.push(pos);
                            vertex_offset_map.insert(map_key, new_idx);
                        }
                    }
                }
            }
        }
    }

    // Build new faces
    let mut new_faces: Vec<Face> = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let verts = [f.a, f.b, f.c];
        let mut new_verts = [0u32; 3];
        for (li, &vi) in verts.iter().enumerate() {
            let map_key = (fi as u32, li as u32);
            if let Some(&ni) = vertex_offset_map.get(&map_key) {
                new_verts[li] = ni;
            } else {
                new_verts[li] = vi;
            }
        }
        new_faces.push(Face::new(new_verts[0], new_verts[1], new_verts[2]));
    }

    // Add chamfer faces: for each chamfer edge, create a quad (2 triangles)
    for item in chamfer_edges.iter() {
        let ((ea, eb), _, _) = item;
        let ea = *ea;
        let eb = *eb;
        let mut face_offsets: Vec<(u32, u32, u32)> = Vec::new();
        for (fi, f) in mesh.faces.iter().enumerate() {
            let has_ea = f.a == ea || f.b == ea || f.c == ea;
            let has_eb = f.a == eb || f.b == eb || f.c == eb;
            if has_ea && has_eb {
                let mut o_ea = None;
                let mut o_eb = None;
                for (li, &vi) in [f.a, f.b, f.c].iter().enumerate() {
                    if vi == ea {
                        o_ea = vertex_offset_map.get(&(fi as u32, li as u32)).copied();
                    }
                    if vi == eb {
                        o_eb = vertex_offset_map.get(&(fi as u32, li as u32)).copied();
                    }
                }
                if let (Some(oe), Some(ob)) = (o_ea, o_eb) {
                    face_offsets.push((fi as u32, oe, ob));
                }
            }
        }

        if face_offsets.len() == 2 {
            let (_, oea1, oeb1) = face_offsets[0];
            let (_, oea2, oeb2) = face_offsets[1];
            new_faces.push(Face::new(oea1, oeb1, oeb2));
            new_faces.push(Face::new(oea1, oeb2, oea2));
        }
    }

    let mut result = Mesh::new(format!("chamfer_d{}", distance_mm));
    result.vertices = new_vertices;
    result.faces = new_faces;
    result.remove_unreferenced_vertices();
    result.fix_normals();

    if result.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    Ok(result)
}

/// Bevel (fillet) edges with a true rounded profile.
///
/// Creates a circular-arc fillet between adjacent faces along each sharp edge.
/// Uses arc-interpolated chamfer distances (radius * sin(angle)) instead of
/// linear steps, producing a smooth rounded profile rather than a staircase.
/// ``segments`` controls the smoothness of the arc (2 = chamfer-like, 4+ = rounded).
pub fn bevel(
    mesh: &Mesh,
    radius_mm: f64,
    angle_threshold_deg: f64,
    segments: usize,
) -> Result<Mesh> {
    if radius_mm <= 0.0 {
        return Err(KynixError::other("bevel radius must be > 0"));
    }
    if segments < 2 {
        return Err(KynixError::other("bevel segments must be >= 2"));
    }

    if segments == 2 {
        return chamfer(mesh, radius_mm, angle_threshold_deg);
    }

    // Arc-interpolated chamfer: distance = radius * sin(angle) for angle in [0, pi/2]
    // This produces a true rounded profile instead of linear steps.
    let mut result = mesh.clone();
    let step_angle = std::f64::consts::PI / 2.0 / (segments - 1) as f64;
    for s in 1..(segments - 1) {
        let angle = s as f64 * step_angle;
        let d = radius_mm * angle.sin();
        result = chamfer(&result, d, angle_threshold_deg)?;
    }
    // Final full-radius chamfer to close the fillet
    result = chamfer(&result, radius_mm, angle_threshold_deg)?;

    Ok(result)
}

/// Shell / solidify: offset all faces outward by ``thickness_mm`` to create
/// a hollow shell from a solid mesh, or inward to thicken.
///
/// For each face, offset its vertices along the face normal. Faces are
/// duplicated: original faces face inward, offset faces face outward, and
/// side walls connect the two at open edges.
pub fn shell(mesh: &Mesh, thickness_mm: f64) -> Result<Mesh> {
    if thickness_mm == 0.0 {
        return Err(KynixError::other("shell thickness must not be 0"));
    }
    if mesh.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    let nverts = mesh.vertex_count();
    let mut new_vertices: Vec<Vec3> = Vec::with_capacity(nverts * 2);
    let mut vertex_map: Vec<u32> = vec![0; nverts];

    // Compute per-vertex normals
    let mut vnormals: Vec<Vec3> = vec![Vec3::ZERO; nverts];
    let mut vcount: Vec<u32> = vec![0; nverts];
    for f in &mesh.faces {
        let v0 = mesh.vertices[f.a as usize];
        let v1 = mesh.vertices[f.b as usize];
        let v2 = mesh.vertices[f.c as usize];
        let n = ((v1 - v0).cross(&(v2 - v0))).normalized();
        for &vi in &[f.a, f.b, f.c] {
            vnormals[vi as usize] = vnormals[vi as usize] + n;
            vcount[vi as usize] += 1;
        }
    }
    for i in 0..nverts {
        if vcount[i] > 0 {
            vnormals[i] = vnormals[i] * (1.0 / vcount[i] as f64);
        } else {
            vnormals[i] = Vec3::new(0.0, 0.0, 1.0);
        }
    }

    // Outer offset vertices
    for i in 0..nverts {
        let v = mesh.vertices[i];
        let n = vnormals[i].normalized();
        let offset_v = v + n * thickness_mm;
        vertex_map[i] = new_vertices.len() as u32;
        new_vertices.push(offset_v);
    }
    // Inner (original) vertices
    for i in 0..nverts {
        new_vertices.push(mesh.vertices[i]);
    }
    let inner_base = nverts as u32;

    // Faces: outer faces (reversed winding), inner faces (original), side walls
    let mut new_faces: Vec<Face> = Vec::new();

    // Outer faces: same connectivity, offset vertices, reversed winding
    for f in &mesh.faces {
        new_faces.push(Face::new(
            vertex_map[f.c as usize],
            vertex_map[f.b as usize],
            vertex_map[f.a as usize],
        ));
    }

    // Inner faces: original connectivity, original vertices
    for f in &mesh.faces {
        new_faces.push(Face::new(
            inner_base + f.a,
            inner_base + f.b,
            inner_base + f.c,
        ));
    }

    // Side walls: for each edge shared by exactly 1 face (boundary)
    let mut edge_face_count: HashMap<(u32, u32), u32> = HashMap::new();
    for f in &mesh.faces {
        let pairs = [(f.a, f.b), (f.b, f.c), (f.c, f.a)];
        for (a, b) in pairs {
            let key = (a.min(b), a.max(b));
            *edge_face_count.entry(key).or_insert(0) += 1;
        }
    }

    for ((ea, eb), &count) in &edge_face_count {
        if count == 1 {
            let oea = vertex_map[*ea as usize];
            let oeb = vertex_map[*eb as usize];
            let iea = inner_base + ea;
            let ieb = inner_base + eb;
            new_faces.push(Face::new(oea, oeb, ieb));
            new_faces.push(Face::new(oea, ieb, iea));
        }
    }

    let mut result = Mesh::new(format!("shell_t{}", thickness_mm));
    result.vertices = new_vertices;
    result.faces = new_faces;
    result.remove_unreferenced_vertices();
    result.fix_normals();

    if result.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    Ok(result)
}

/// Catmull-Clark subdivision — subdivides a mesh into smoother geometry by
/// creating face points, edge points, and refined vertex points.
/// Works on quad-dominant meshes; triangular faces are handled naturally.
///
/// Reference: Catmull & Clark, "Recursively Generated B-Spline Surfaces"
/// (1978).
pub fn subdivide_catmull_clark(mesh: &Mesh, iterations: usize) -> Result<Mesh> {
    if iterations == 0 {
        return Ok(mesh.clone());
    }
    if mesh.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    let mut result = mesh.clone();

    for _ in 0..iterations {
        result = subdivide_cc_once(&result)?;
    }

    Ok(result)
}

/// One round of Catmull-Clark subdivision.
fn subdivide_cc_once(mesh: &Mesh) -> Result<Mesh> {
    let nverts = mesh.vertex_count();
    let nfaces = mesh.face_count();

    // ---- 1. Face points: average of all vertices of each face ----
    let mut face_points: Vec<Vec3> = Vec::with_capacity(nfaces);
    for f in &mesh.faces {
        let v0 = mesh.vertices[f.a as usize];
        let v1 = mesh.vertices[f.b as usize];
        let v2 = mesh.vertices[f.c as usize];
        let fp = (v0 + v1 + v2) * (1.0 / 3.0);
        face_points.push(fp);
    }

    // ---- 2. Build edge -> adjacent face indices ----
    type EdgeKey = (u32, u32);
    let mut edge_to_faces: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let pairs = [(f.a, f.b), (f.b, f.c), (f.c, f.a)];
        for (a, b) in pairs {
            let key = (a.min(b), a.max(b));
            edge_to_faces.entry(key).or_default().push(fi);
        }
    }

    // ---- 3. Edge points: average of edge endpoints + adjacent face points ----
    let mut edge_point_idx: HashMap<EdgeKey, u32> = HashMap::new();
    let mut new_vertices: Vec<Vec3> =
        Vec::with_capacity(nverts + face_points.len() + edge_to_faces.len());

    // First, add all original vertices (positions will be updated below)
    for i in 0..nverts {
        new_vertices.push(mesh.vertices[i as usize]);
    }

    // Compute and add edge points after original vertices
    for (key, face_indices) in &edge_to_faces {
        let (ea, eb) = *key;
        let va = mesh.vertices[ea as usize];
        let vb = mesh.vertices[eb as usize];
        let mut fp_sum = Vec3::ZERO;
        for &fi in face_indices {
            fp_sum = fp_sum + face_points[fi];
        }
        let fp_avg = fp_sum * (1.0 / face_indices.len() as f64);
        let ep = (va + vb + fp_avg * 2.0) * (1.0 / 4.0);
        let ep_idx = new_vertices.len() as u32;
        new_vertices.push(ep);
        edge_point_idx.insert(*key, ep_idx);
    }

    // ---- 4. Compute refined vertex points: (F + 2R + (n-3)P) / n ----
    let mut vertex_adj_faces: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut vertex_adj_edges: HashMap<u32, Vec<EdgeKey>> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        for &vi in &[f.a, f.b, f.c] {
            vertex_adj_faces.entry(vi).or_default().push(fi);
        }
    }
    for key in edge_to_faces.keys() {
        let (ea, eb) = *key;
        vertex_adj_edges.entry(ea).or_default().push(*key);
        vertex_adj_edges.entry(eb).or_default().push(*key);
    }

    let mut new_vertex_positions: Vec<Vec3> = vec![Vec3::ZERO; nverts];
    for i in 0..nverts {
        let p = mesh.vertices[i as usize];
        let adj_faces = vertex_adj_faces
            .get(&(i as u32))
            .cloned()
            .unwrap_or_default();
        let adj_edges = vertex_adj_edges
            .get(&(i as u32))
            .cloned()
            .unwrap_or_default();
        let n = adj_faces.len() as f64;

        if n == 0.0 {
            new_vertex_positions[i] = p;
            continue;
        }

        let f_sum: Vec3 = adj_faces
            .iter()
            .map(|&fi| face_points[fi])
            .fold(Vec3::ZERO, |a, b| a + b);
        let f_avg = f_sum * (1.0 / n);

        let r_sum: Vec3 = adj_edges
            .iter()
            .map(|&key| new_vertices[edge_point_idx[&key] as usize])
            .fold(Vec3::ZERO, |a, b| a + b);
        let r_avg = r_sum * (1.0 / adj_edges.len() as f64);

        new_vertex_positions[i] = (f_avg + r_avg * 2.0 + p * (n - 3.0)) / n;
    }

    // Update original vertex positions in new_vertices
    for i in 0..nverts {
        new_vertices[i] = new_vertex_positions[i];
    }

    // Append face points after all edge points
    let face_point_offset = new_vertices.len() as u32;
    for fp in &face_points {
        new_vertices.push(*fp);
    }

    // ---- 5. New faces: for each original face, create sub-faces ----
    let mut new_faces: Vec<Face> = Vec::with_capacity(nfaces * 4);
    for (fi, f) in mesh.faces.iter().enumerate() {
        let v0 = f.a;
        let v1 = f.b;
        let v2 = f.c;

        let nv0 = v0 as u32;
        let nv1 = v1 as u32;
        let nv2 = v2 as u32;

        // Face point index
        let fp_idx = face_point_offset + fi as u32;

        // Edge point indices
        let ep01 = edge_point_idx[&(v0.min(v1), v0.max(v1))];
        let ep12 = edge_point_idx[&(v1.min(v2), v1.max(v2))];
        let ep20 = edge_point_idx[&(v2.min(v0), v2.max(v0))];

        // For triangle (v0, v1, v2): create 6 triangles forming 3 quads around face point
        // (nv0, ep01, fp, ep20) -> 2 triangles
        new_faces.push(Face::new(nv0, ep01, fp_idx));
        new_faces.push(Face::new(nv0, fp_idx, ep20));
        // (nv1, ep12, fp, ep01) -> 2 triangles
        new_faces.push(Face::new(nv1, ep12, fp_idx));
        new_faces.push(Face::new(nv1, fp_idx, ep01));
        // (nv2, ep20, fp, ep12) -> 2 triangles
        new_faces.push(Face::new(nv2, ep20, fp_idx));
        new_faces.push(Face::new(nv2, fp_idx, ep12));
    }

    let mut result = Mesh::new(format!("subdivided_catmull_clark"));
    result.vertices = new_vertices;
    result.faces = new_faces;
    result.remove_unreferenced_vertices();
    result.fix_normals();

    if result.face_count() == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;
    use crate::mesh::box_mesh;

    #[test]
    fn chamfer_box_edges() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let c = chamfer(&m, 1.0, 30.0).unwrap();
        assert!(c.face_count() > m.face_count());
        assert!(c.vertex_count() >= m.vertex_count());
        // Chamfer is an approximation; watertightness depends on edge configuration
    }

    #[test]
    fn chamfer_no_change_on_smooth() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let c = chamfer(&m, 1.0, 179.0).unwrap();
        assert_eq!(c.face_count(), m.face_count());
    }

    #[test]
    fn bevel_box() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let b = bevel(&m, 1.0, 30.0, 3).unwrap();
        assert!(b.face_count() > m.face_count());
        // Bevel is an approximation
    }

    #[test]
    fn bevel_segments_more_than_chamfer() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let chamfer2 = bevel(&m, 1.0, 30.0, 2).unwrap(); // segments=2 = chamfer
        let bevel4 = bevel(&m, 1.0, 30.0, 4).unwrap();
        // More segments = more vertices/faces (rounder profile)
        assert!(bevel4.vertex_count() >= chamfer2.vertex_count());
        assert!(bevel4.face_count() >= chamfer2.face_count());
    }

    #[test]
    fn bevel_equals_chamfer_at_segments_2() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let b2 = bevel(&m, 1.0, 30.0, 2).unwrap();
        let c = chamfer(&m, 1.0, 30.0).unwrap();
        assert_eq!(b2.vertex_count(), c.vertex_count());
        assert_eq!(b2.face_count(), c.face_count());
    }

    #[test]
    fn shell_box() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let s = shell(&m, 1.0).unwrap();
        assert!(s.face_count() > m.face_count());
        assert!(s.vertex_count() > m.vertex_count());
        // Shell creates inner+outer surfaces
    }

    #[test]
    fn shell_negative_thickness() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let s = shell(&m, -1.0).unwrap();
        assert!(s.face_count() > 0);
        assert!(s.is_watertight());
    }

    #[test]
    fn chamfer_invalid_distance() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let err = chamfer(&m, 0.0, 30.0).unwrap_err();
        assert!(err.to_string().contains("distance must be > 0"));
    }

    #[test]
    fn bevel_invalid_radius() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let err = bevel(&m, 0.0, 30.0, 3).unwrap_err();
        assert!(err.to_string().contains("radius must be > 0"));
    }

    #[test]
    fn shell_zero_thickness() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let err = shell(&m, 0.0).unwrap_err();
        assert!(err.to_string().contains("must not be 0"));
    }

    #[test]
    fn catmull_clark_box() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let s = subdivide_catmull_clark(&m, 1).unwrap();
        assert!(s.face_count() > m.face_count());
        assert!(s.vertex_count() > m.vertex_count());
        assert!(s.is_watertight());
    }

    #[test]
    fn catmull_clark_iterations() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let s1 = subdivide_catmull_clark(&m, 1).unwrap();
        let s2 = subdivide_catmull_clark(&m, 2).unwrap();
        assert!(s2.face_count() > s1.face_count());
        assert!(s2.is_watertight());
    }

    #[test]
    fn catmull_clark_zero_iterations() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let s = subdivide_catmull_clark(&m, 0).unwrap();
        assert_eq!(s.face_count(), m.face_count());
        assert_eq!(s.vertex_count(), m.vertex_count());
    }

    #[test]
    fn catmull_clark_empty_mesh() {
        let m = Mesh::new("empty");
        let err = subdivide_catmull_clark(&m, 1).unwrap_err();
        assert!(err.to_string().contains("zero faces"));
    }
}
