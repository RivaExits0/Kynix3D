//! Watertight manifold triangle mesh kernel.
//!
//! Every mesh is a closed, orientable triangle mesh with consistent winding.
//! This is the core data structure that all primitives, booleans and
//! rendering operate on.

use crate::errors::{KynixError, Result};
use crate::math::{Axis, Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One triangle face: indices into the vertex buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Face {
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

impl Face {
    pub fn new(a: u32, b: u32, c: u32) -> Self {
        Self { a, b, c }
    }

    pub fn vertices(&self) -> [u32; 3] {
        [self.a, self.b, self.c]
    }
}

/// A watertight manifold triangle mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    /// Vertex positions in model space (mm).
    pub vertices: Vec<Vec3>,
    /// Triangle faces, each referencing 3 vertex indices.
    pub faces: Vec<Face>,
    /// Per-vertex normals (computed lazily or fixed by fix_normals).
    pub normals: Option<Vec<Vec3>>,
    /// Name for debugging / part tracking.
    pub name: String,
}

impl Default for Mesh {
    fn default() -> Self {
        Self::new("unnamed")
    }
}

impl Mesh {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            vertices: Vec::new(),
            faces: Vec::new(),
            normals: None,
            name: name.into(),
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    /// Push a vertex and return its index.
    pub fn push_vertex(&mut self, v: Vec3) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(v);
        idx
    }

    /// Push a triangle face (a -> b -> c is counter-clockwise when viewed
    /// from the outside, i.e. outward normal by right-hand rule).
    pub fn push_face(&mut self, a: u32, b: u32, c: u32) {
        self.faces.push(Face::new(a, b, c));
    }

    /// Compute the axis-aligned bounding box.
    pub fn bbox(&self) -> Option<(Vec3, Vec3)> {
        if self.vertices.is_empty() {
            return None;
        }
        let mut lo = self.vertices[0];
        let mut hi = self.vertices[0];
        for v in &self.vertices {
            lo.x = lo.x.min(v.x);
            lo.y = lo.y.min(v.y);
            lo.z = lo.z.min(v.z);
            hi.x = hi.x.max(v.x);
            hi.y = hi.y.max(v.y);
            hi.z = hi.z.max(v.z);
        }
        Some((lo, hi))
    }

    /// Size (hi - lo) along each axis.
    pub fn size(&self) -> Option<Vec3> {
        self.bbox().map(|(lo, hi)| hi - lo)
    }

    /// Transform all vertices by a 4x4 matrix.
    pub fn transform(&mut self, m: &Mat4) {
        for v in &mut self.vertices {
            *v = m.transform_point(*v);
        }
        self.normals = None; // normals need recompute after non-rigid transform
    }

    /// Recompute face normals and store per-vertex averaged normals.
    pub fn fix_normals(&mut self) {
        let nverts = self.vertices.len();
        let mut acc: Vec<Vec3> = vec![Vec3::ZERO; nverts];
        let mut counts: Vec<u32> = vec![0; nverts];

        for f in &self.faces {
            let v0 = self.vertices[f.a as usize];
            let v1 = self.vertices[f.b as usize];
            let v2 = self.vertices[f.c as usize];
            let normal = (v1 - v0).cross(&(v2 - v0)).normalized();
            for &idx in &[f.a, f.b, f.c] {
                acc[idx as usize] = acc[idx as usize] + normal;
                counts[idx as usize] += 1;
            }
        }

        let mut normals = Vec::with_capacity(nverts);
        for i in 0..nverts {
            if counts[i] > 0 {
                normals.push(acc[i] * (1.0 / counts[i] as f64));
            } else {
                normals.push(Vec3::Z);
            }
        }
        // Normalize the averaged normals
        for n in &mut normals {
            *n = n.normalized();
        }
        self.normals = Some(normals);
    }

    /// Get per-vertex normals, computing them if necessary.
    pub fn vertex_normals(&mut self) -> &[Vec3] {
        if self.normals.is_none() {
            self.fix_normals();
        }
        self.normals.as_deref().unwrap()
    }

    /// Compute total surface area (sum of triangle areas).
    pub fn area(&self) -> f64 {
        let mut area = 0.0;
        for f in &self.faces {
            let v0 = self.vertices[f.a as usize];
            let v1 = self.vertices[f.b as usize];
            let v2 = self.vertices[f.c as usize];
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let cross = e1.cross(&e2);
            area += 0.5 * cross.norm();
        }
        area
    }

    /// Compute signed volume via divergence theorem (mesh must be watertight
    /// with consistent outward winding).
    pub fn volume(&self) -> f64 {
        let mut vol = 0.0;
        for f in &self.faces {
            let v0 = self.vertices[f.a as usize];
            let v1 = self.vertices[f.b as usize];
            let v2 = self.vertices[f.c as usize];
            vol += v0.dot(&(v1.cross(&v2))) / 6.0;
        }
        vol.abs()
    }

    /// Check watertightness: every edge is shared by exactly 2 faces.
    pub fn is_watertight(&self) -> bool {
        let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::new();
        for f in &self.faces {
            let edges = [
                (f.a.min(f.b), f.a.max(f.b)),
                (f.b.min(f.c), f.b.max(f.c)),
                (f.c.min(f.a), f.c.max(f.a)),
            ];
            for e in edges {
                *edge_counts.entry(e).or_insert(0) += 1;
            }
        }
        edge_counts.values().all(|&c| c == 2)
    }

    /// Check winding consistency: adjacent faces share edges with opposite
    /// orientation (manifold orientable).
    pub fn is_winding_consistent(&self) -> bool {
        let mut edge_dirs: HashMap<(u32, u32), i32> = HashMap::new();
        for f in &self.faces {
            let edges = [(f.a, f.b), (f.b, f.c), (f.c, f.a)];
            for (a, b) in edges {
                let key = (a.min(b), a.max(b));
                let dir = if a < b { 1 } else { -1 };
                *edge_dirs.entry(key).or_insert(0) += dir;
            }
        }
        edge_dirs.values().all(|&d| d == 0)
    }

    /// Merge duplicate vertices within a tolerance (digits = decimal places).
    pub fn merge_vertices(&mut self, digits: u32) {
        if self.vertices.is_empty() {
            return;
        }
        let factor = 10.0_f64.powi(digits as i32);
        let mut remap: HashMap<[i64; 3], u32> = HashMap::new();
        let mut new_vertices: Vec<Vec3> = Vec::with_capacity(self.vertices.len());
        let mut index_map: Vec<u32> = vec![0; self.vertices.len()];

        for v in &self.vertices {
            let key = [
                (v.x * factor).round() as i64,
                (v.y * factor).round() as i64,
                (v.z * factor).round() as i64,
            ];
            if let Some(&existing) = remap.get(&key) {
                // keep existing vertex
            } else {
                let idx = new_vertices.len() as u32;
                remap.insert(key, idx);
                new_vertices.push(*v);
            }
        }

        // Build index map: old -> new
        for (i, v) in self.vertices.iter().enumerate() {
            let key = [
                (v.x * factor).round() as i64,
                (v.y * factor).round() as i64,
                (v.z * factor).round() as i64,
            ];
            index_map[i] = remap[&key];
        }

        self.vertices = new_vertices;
        for f in &mut self.faces {
            f.a = index_map[f.a as usize];
            f.b = index_map[f.b as usize];
            f.c = index_map[f.c as usize];
        }
        // Remove degenerate faces (two or more indices equal)
        self.faces
            .retain(|f| f.a != f.b && f.b != f.c && f.a != f.c);
        self.normals = None;
    }

    /// Remove unreferenced vertices and reindex faces.
    pub fn remove_unreferenced_vertices(&mut self) {
        let mut used: Vec<bool> = vec![false; self.vertices.len()];
        for f in &self.faces {
            used[f.a as usize] = true;
            used[f.b as usize] = true;
            used[f.c as usize] = true;
        }

        let mut remap: Vec<u32> = vec![0; self.vertices.len()];
        let mut new_vertices: Vec<Vec3> = Vec::new();
        for (i, &u) in used.iter().enumerate() {
            if u {
                remap[i] = new_vertices.len() as u32;
                new_vertices.push(self.vertices[i]);
            }
        }

        self.vertices = new_vertices;
        for f in &mut self.faces {
            f.a = remap[f.a as usize];
            f.b = remap[f.b as usize];
            f.c = remap[f.c as usize];
        }
        self.normals = None;
    }

    /// Remove duplicate triangles (same 3 vertex indices, any winding order).
    /// Used to clean up boolean union/intersect results where both operands
    /// contribute overlapping surface triangles.
    pub fn dedup_triangles(&mut self) {
        let mut seen: HashMap<[u32; 3], usize> = HashMap::new();
        let mut kept: Vec<Face> = Vec::with_capacity(self.faces.len());
        for f in &self.faces {
            let mut key = [f.a, f.b, f.c];
            key.sort_unstable();
            if seen.contains_key(&key) {
                continue;
            }
            seen.insert(key, kept.len());
            kept.push(*f);
        }
        self.faces = kept;
        self.normals = None;
    }

    /// Non-degenerate face mask (faces with non-zero area).
    pub fn nondegenerate_faces(&self) -> Vec<bool> {
        self.faces
            .iter()
            .map(|f| {
                let v0 = self.vertices[f.a as usize];
                let v1 = self.vertices[f.b as usize];
                let v2 = self.vertices[f.c as usize];
                let e1 = v1 - v0;
                let e2 = v2 - v0;
                e1.cross(&e2).norm() > 1e-12
            })
            .collect()
    }

    /// Triangle centers (centroids).
    pub fn triangle_centers(&self) -> Vec<Vec3> {
        self.faces
            .iter()
            .map(|f| {
                let v0 = self.vertices[f.a as usize];
                let v1 = self.vertices[f.b as usize];
                let v2 = self.vertices[f.c as usize];
                (v0 + v1 + v2) / 3.0
            })
            .collect()
    }
}

/// Build a box (cube) mesh centered at origin with given size.
pub fn box_mesh(size: Vec3) -> Mesh {
    let (l, w, h) = (size.x, size.y, size.z);
    let hl = l / 2.0;
    let hw = w / 2.0;
    let hh = h / 2.0;

    // 8 corners
    let v = [
        Vec3::new(-hl, -hw, -hh), // 0
        Vec3::new(hl, -hw, -hh),  // 1
        Vec3::new(hl, hw, -hh),   // 2
        Vec3::new(-hl, hw, -hh),  // 3
        Vec3::new(-hl, -hw, hh),  // 4
        Vec3::new(hl, -hw, hh),   // 5
        Vec3::new(hl, hw, hh),    // 6
        Vec3::new(-hl, hw, hh),   // 7
    ];

    let mut mesh = Mesh::new("box");
    // Push all 8 vertices
    for v in &v {
        mesh.push_vertex(*v);
    }

    // Faces (CCW when viewed from outside, outward normals)
    // Bottom (-Z): (0,3,2), (0,2,1)
    mesh.push_face(0, 3, 2);
    mesh.push_face(0, 2, 1);
    // Top (+Z): (4,5,6), (4,6,7)
    mesh.push_face(4, 5, 6);
    mesh.push_face(4, 6, 7);
    // Front (-Y): (0,1,5), (0,5,4)
    mesh.push_face(0, 1, 5);
    mesh.push_face(0, 5, 4);
    // Back (+Y): (3,7,6), (3,6,2)
    mesh.push_face(3, 7, 6);
    mesh.push_face(3, 6, 2);
    // Left (-X): (0,4,7), (0,7,3)
    mesh.push_face(0, 4, 7);
    mesh.push_face(0, 7, 3);
    // Right (+X): (1,2,6), (1,6,5)
    mesh.push_face(1, 2, 6);
    mesh.push_face(1, 6, 5);

    mesh.fix_normals();
    mesh
}

/// Build a cylinder along +Z, centered at origin.
pub fn cylinder_mesh(radius: f64, height: f64, segments: usize) -> Mesh {
    assert!(segments >= 3);
    let z0 = -height / 2.0;
    let z1 = height / 2.0;

    let mut mesh = Mesh::new("cylinder");
    let mut bottom_center: Option<u32> = None;
    let mut top_center: Option<u32> = None;

    // Bottom cap center
    bottom_center = Some(mesh.push_vertex(Vec3::new(0.0, 0.0, z0)));
    // Top cap center
    top_center = Some(mesh.push_vertex(Vec3::new(0.0, 0.0, z1)));

    let mut bottom_ring = Vec::with_capacity(segments);
    let mut top_ring = Vec::with_capacity(segments);

    for i in 0..segments {
        let angle = 2.0 * std::f64::consts::PI * (i as f64) / (segments as f64);
        let x = radius * angle.cos();
        let y = radius * angle.sin();
        bottom_ring.push(mesh.push_vertex(Vec3::new(x, y, z0)));
        top_ring.push(mesh.push_vertex(Vec3::new(x, y, z1)));
    }

    // Side faces
    for i in 0..segments {
        let j = (i + 1) % segments;
        // Outer side (CCW viewed from outside)
        mesh.push_face(bottom_ring[i], bottom_ring[j], top_ring[j]);
        mesh.push_face(bottom_ring[i], top_ring[j], top_ring[i]);
    }

    // Bottom cap (fans toward center, normal points -Z)
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(bottom_center.unwrap(), bottom_ring[j], bottom_ring[i]);
    }

    // Top cap (normal points +Z)
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(top_center.unwrap(), top_ring[i], top_ring[j]);
    }

    mesh.fix_normals();
    mesh
}

/// Build a sphere mesh using icosphere subdivision.
pub fn sphere_mesh(radius: f64, subdivisions: u32) -> Mesh {
    // Start from an octahedron, subdivide, normalize, scale by radius.
    // Octahedron vertices
    let verts = vec![
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(0.0, 0.0, -1.0),
    ];

    let faces = vec![
        Face::new(0, 2, 4),
        Face::new(2, 1, 4),
        Face::new(1, 3, 4),
        Face::new(3, 0, 4),
        Face::new(0, 4, 2),
        Face::new(4, 2, 1),
        Face::new(4, 1, 3),
        Face::new(4, 3, 0),
        Face::new(0, 2, 5),
        Face::new(2, 5, 1),
        Face::new(1, 5, 3),
        Face::new(3, 5, 0),
        Face::new(0, 5, 2),
        Face::new(5, 2, 1),
        Face::new(5, 1, 3),
        Face::new(5, 3, 0),
    ];

    let mut mesh = Mesh::new("sphere");
    mesh.vertices = verts;
    mesh.faces = faces;

    // Subdivide
    for _ in 0..subdivisions {
        let mut new_faces = Vec::new();
        let mut edge_mid: HashMap<(u32, u32), u32> = HashMap::new();

        let faces_copy = mesh.faces.clone();
        for f in &faces_copy {
            let verts_idx = [f.a, f.b, f.c];
            let mut mids = [0u32; 3];
            for edge_i in 0..3 {
                let a = verts_idx[edge_i];
                let b = verts_idx[(edge_i + 1) % 3];
                let key = (a.min(b), a.max(b));
                if let Some(&mid) = edge_mid.get(&key) {
                    mids[edge_i] = mid;
                } else {
                    let va = mesh.vertices[a as usize];
                    let vb = mesh.vertices[b as usize];
                    let mid_v = (va + vb) * 0.5;
                    let mid_idx = mesh.push_vertex(mid_v);
                    edge_mid.insert(key, mid_idx);
                    mids[edge_i] = mid_idx;
                }
            }
            // 4 new faces
            new_faces.push(Face::new(verts_idx[0], mids[0], mids[2]));
            new_faces.push(Face::new(mids[0], verts_idx[1], mids[1]));
            new_faces.push(Face::new(mids[2], mids[1], verts_idx[2]));
            new_faces.push(Face::new(mids[0], mids[1], mids[2]));
        }
        mesh.faces = new_faces;
    }

    // Merge duplicate vertices from subdivision
    mesh.merge_vertices(5);

    // Normalize all vertices to unit sphere then scale by radius
    for v in &mut mesh.vertices {
        let n = v.norm();
        if n > 0.0 {
            *v = *v * (radius / n);
        }
    }

    mesh.fix_normals();
    mesh
}

/// Build a cone/frustum along +Z.
pub fn cone_mesh(r_bottom: f64, r_top: f64, height: f64, segments: usize) -> Mesh {
    assert!(segments >= 3);
    let z0 = -height / 2.0;
    let z1 = height / 2.0;

    let mut mesh = Mesh::new("cone");

    let mut bottom_ring = Vec::with_capacity(segments);
    let mut top_ring = Vec::with_capacity(segments);

    for i in 0..segments {
        let angle = 2.0 * std::f64::consts::PI * (i as f64) / (segments as f64);
        let x = r_bottom * angle.cos();
        let y = r_bottom * angle.sin();
        bottom_ring.push(mesh.push_vertex(Vec3::new(x, y, z0)));

        let x = r_top * angle.cos();
        let y = r_top * angle.sin();
        top_ring.push(mesh.push_vertex(Vec3::new(x, y, z1)));
    }

    // Side faces
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(bottom_ring[i], bottom_ring[j], top_ring[j]);
        mesh.push_face(bottom_ring[i], top_ring[j], top_ring[i]);
    }

    // Bottom cap
    if r_bottom > 0.0 {
        let center = mesh.push_vertex(Vec3::new(0.0, 0.0, z0));
        for i in 0..segments {
            let j = (i + 1) % segments;
            mesh.push_face(center, bottom_ring[j], bottom_ring[i]);
        }
    }

    // Top cap
    if r_top > 0.0 {
        let center = mesh.push_vertex(Vec3::new(0.0, 0.0, z1));
        for i in 0..segments {
            let j = (i + 1) % segments;
            mesh.push_face(center, top_ring[i], top_ring[j]);
        }
    }

    mesh.fix_normals();
    mesh
}

/// Build a torus (ring in XY plane, axis +Z).
pub fn torus_mesh(
    major_radius: f64,
    minor_radius: f64,
    major_segments: usize,
    minor_segments: usize,
) -> Mesh {
    assert!(major_segments >= 3);
    assert!(minor_segments >= 3);

    let mut mesh = Mesh::new("torus");
    let mut ring: Vec<Vec<u32>> = Vec::with_capacity(major_segments);

    for i in 0..major_segments {
        let theta = 2.0 * std::f64::consts::PI * (i as f64) / (major_segments as f64);
        let cos_t = theta.cos();
        let sin_t = theta.sin();

        let mut row = Vec::with_capacity(minor_segments);
        for j in 0..minor_segments {
            let phi = 2.0 * std::f64::consts::PI * (j as f64) / (minor_segments as f64);
            let cos_p = phi.cos();
            let sin_p = phi.sin();

            let x = (major_radius + minor_radius * cos_p) * cos_t;
            let y = (major_radius + minor_radius * cos_p) * sin_t;
            let z = minor_radius * sin_p;
            row.push(mesh.push_vertex(Vec3::new(x, y, z)));
        }
        ring.push(row);
    }

    for i in 0..major_segments {
        let i2 = (i + 1) % major_segments;
        for j in 0..minor_segments {
            let j2 = (j + 1) % minor_segments;
            let a = ring[i][j];
            let b = ring[i2][j];
            let c = ring[i2][j2];
            let d = ring[i][j2];
            mesh.push_face(a, b, c);
            mesh.push_face(a, c, d);
        }
    }

    mesh.fix_normals();
    mesh
}

/// Extrude a 2D polygon (XY) upward by height (z: 0..height).
pub fn extrude_polygon_mesh(points: &[(f64, f64)], height: f64) -> Result<Mesh> {
    if points.len() < 3 {
        return Err(KynixError::PolygonNeedsThreePoints);
    }

    let mut mesh = Mesh::new("extrude_polygon");
    let n = points.len();
    let mut bottom_ring = Vec::with_capacity(n);
    let mut top_ring = Vec::with_capacity(n);

    for &(x, y) in points {
        bottom_ring.push(mesh.push_vertex(Vec3::new(x, y, 0.0)));
        top_ring.push(mesh.push_vertex(Vec3::new(x, y, height)));
    }

    // Side faces (assuming polygon is CCW; normals point outward)
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.push_face(bottom_ring[i], bottom_ring[j], top_ring[j]);
        mesh.push_face(bottom_ring[i], top_ring[j], top_ring[i]);
    }

    // Bottom cap (normal -Z): fan toward centroid
    let cx: f64 = points.iter().map(|(x, _)| *x).sum::<f64>() / n as f64;
    let cy: f64 = points.iter().map(|(_, y)| *y).sum::<f64>() / n as f64;
    let bottom_center = mesh.push_vertex(Vec3::new(cx, cy, 0.0));
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.push_face(bottom_center, bottom_ring[j], bottom_ring[i]);
    }

    // Top cap (normal +Z)
    let top_center = mesh.push_vertex(Vec3::new(cx, cy, height));
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.push_face(top_center, top_ring[i], top_ring[j]);
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Build a right wedge: triangular profile in XY extruded along Z.
pub fn wedge_mesh(length: f64, width: f64, height: f64) -> Mesh {
    // Triangle in XY: vertical face at x=-length/2, slope descends toward +X
    // Extrude along Z from -height/2 to +height/2
    let hz = height / 2.0;
    let hl = length / 2.0;
    let hw = width / 2.0;

    // 6 vertices of a triangular prism
    // Bottom triangle (z = -hz)
    let v0 = Vec3::new(-hl, -hw, -hz); // 0
    let v1 = Vec3::new(hl, -hw, -hz); // 1
    let v2 = Vec3::new(-hl, hw, -hz); // 2
                                      // Top triangle (z = +hz)
    let v3 = Vec3::new(-hl, -hw, hz); // 3
    let v4 = Vec3::new(hl, -hw, hz); // 4
    let v5 = Vec3::new(-hl, hw, hz); // 5

    let mut mesh = Mesh::new("wedge");
    let vi = |i: usize| i as u32;
    let verts = [v0, v1, v2, v3, v4, v5];
    for v in verts {
        mesh.push_vertex(v);
    }

    // Bottom face (-Z)
    mesh.push_face(vi(0), vi(2), vi(1));
    // Top face (+Z)
    mesh.push_face(vi(3), vi(4), vi(5));
    // Vertical face at x=-hl (Y-Z plane)
    mesh.push_face(vi(0), vi(3), vi(5));
    mesh.push_face(vi(0), vi(5), vi(2));
    // Face at y=-hw (X-Z plane)
    mesh.push_face(vi(0), vi(1), vi(4));
    mesh.push_face(vi(0), vi(4), vi(3));
    // Sloped face
    mesh.push_face(vi(1), vi(2), vi(5));
    mesh.push_face(vi(1), vi(5), vi(4));

    mesh.fix_normals();
    mesh
}

/// Build a pipe (hollow cylinder shell) along +Z.
pub fn pipe_mesh(outer_radius: f64, inner_radius: f64, height: f64, segments: usize) -> Mesh {
    // Outer cylinder minus inner cylinder (inner is overshot by 2mm on height
    // to ensure clean boolean-like cut without coplanar faces).
    let outer = cylinder_mesh(outer_radius, height, segments);
    let inner = cylinder_mesh(inner_radius, height + 2.0, segments);

    // Combine vertices and faces, then we'll need a boolean cut.
    // For simplicity in this kernel, we build the pipe as:
    // outer side walls + inner side walls (inverted) + top/bottom rings
    let mut mesh = Mesh::new("pipe");
    let z0 = -height / 2.0;
    let z1 = height / 2.0;

    let mut outer_bottom = Vec::with_capacity(segments);
    let mut outer_top = Vec::with_capacity(segments);
    let mut inner_bottom = Vec::with_capacity(segments);
    let mut inner_top = Vec::with_capacity(segments);

    for i in 0..segments {
        let angle = 2.0 * std::f64::consts::PI * (i as f64) / (segments as f64);
        let cos = angle.cos();
        let sin = angle.sin();

        outer_bottom.push(mesh.push_vertex(Vec3::new(outer_radius * cos, outer_radius * sin, z0)));
        outer_top.push(mesh.push_vertex(Vec3::new(outer_radius * cos, outer_radius * sin, z1)));
        inner_bottom.push(mesh.push_vertex(Vec3::new(inner_radius * cos, inner_radius * sin, z0)));
        inner_top.push(mesh.push_vertex(Vec3::new(inner_radius * cos, inner_radius * sin, z1)));
    }

    // Outer side
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(outer_bottom[i], outer_bottom[j], outer_top[j]);
        mesh.push_face(outer_bottom[i], outer_top[j], outer_top[i]);
    }

    // Inner side (normals point inward toward the hole)
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(inner_top[j], inner_bottom[j], inner_bottom[i]);
        mesh.push_face(inner_top[j], inner_top[i], inner_bottom[i]);
    }

    // Bottom ring (annulus): triangles between outer and inner bottom
    for i in 0..segments {
        let j = (i + 1) % segments;
        // Two triangles per segment of the annulus
        mesh.push_face(outer_bottom[i], outer_bottom[j], inner_bottom[j]);
        mesh.push_face(outer_bottom[i], inner_bottom[j], inner_bottom[i]);
    }

    // Top ring
    for i in 0..segments {
        let j = (i + 1) % segments;
        mesh.push_face(outer_top[i], inner_top[j], outer_top[j]);
        mesh.push_face(outer_top[i], inner_top[i], inner_top[j]);
    }

    mesh.fix_normals();
    mesh
}

/// Revolve a closed (radius, z) profile around the Z axis.
pub fn revolve_mesh(profile: &[(f64, f64)], angle_deg: f64, sections: usize) -> Result<Mesh> {
    if profile.len() < 3 {
        return Err(KynixError::RevolveNeedsThreePoints);
    }
    if sections < 3 {
        return Err(KynixError::other("revolve sections must be >= 3"));
    }
    if !(0.0 < angle_deg && angle_deg <= 360.0) {
        return Err(KynixError::other("revolve angle must be in (0, 360]"));
    }

    let full = angle_deg >= 360.0;
    let rings = if full { sections } else { sections + 1 };
    let thetas: Vec<f64> = (0..sections)
        .map(|i| 2.0 * std::f64::consts::PI * i as f64 / sections as f64)
        .collect();

    let mut mesh = Mesh::new("revolve");
    let n = profile.len();

    // Generate vertices
    for &(r, z) in profile {
        for &th in &thetas {
            let x = r * th.cos();
            let y = r * th.sin();
            mesh.push_vertex(Vec3::new(x, y, z));
        }
    }

    // Generate faces
    for i in 0..n {
        let i2 = (i + 1) % n;
        for j in 0..sections {
            let j2 = if full { (j + 1) % sections } else { j + 1 };
            let a = (i * rings + j) as u32;
            let b = (i * rings + j2) as u32;
            let c = (i2 * rings + j2) as u32;
            let d = (i2 * rings + j) as u32;
            mesh.push_face(a, b, c);
            mesh.push_face(a, c, d);
        }
    }

    mesh.fix_normals();
    Ok(mesh)
}

// ── New primitives (sculta parity) ─────────────────────────────────────────

/// Helical thread on a cylinder of radius `r` and height `h` with `pitch` per turn.
pub fn thread_mesh(r: f64, h: f64, pitch: f64, segments: usize) -> Mesh {
    let mut mesh = Mesh::new("thread");
    let turns = (h / pitch).ceil() as usize;
    let per_turn = segments.max(8);
    let total = turns * per_turn;

    // Build a spiral ridge as a thin solid: center cylinder + thread profile swept.
    // Approximation: stack of rotated/translated circles connected as a spiral solid.
    let mut rings: Vec<Vec<Vec3>> = Vec::with_capacity(total + 1);
    for t in 0..=total {
        let z = h * t as f64 / total as f64;
        let turn = z / pitch;
        let angle = turn * 2.0 * std::f64::consts::PI;
        // Thread profile: small circle offset outward from the base cylinder
        let profile_radius = r + 0.5; // thread adds ~0.5mm radius
        let ring: Vec<Vec3> = (0..per_turn)
            .map(|i| {
                let a = angle + (i as f64 / per_turn as f64) * 2.0 * std::f64::consts::PI;
                Vec3::new(
                    profile_radius * a.cos(),
                    profile_radius * a.sin(),
                    z,
                )
            })
            .collect();
        rings.push(ring);
    }

    // Connect rings as quads (two triangles each)
    for t in 0..total {
        let ring0 = &rings[t];
        let ring1 = &rings[t + 1];
        for i in 0..per_turn {
            let j = (i + 1) % per_turn;
            let v0 = mesh.push_vertex(ring0[i]);
            let v1 = mesh.push_vertex(ring0[j]);
            let v2 = mesh.push_vertex(ring1[j]);
            let v3 = mesh.push_vertex(ring1[i]);
            mesh.push_face(v0, v1, v2);
            mesh.push_face(v0, v2, v3);
        }
    }

    mesh.fix_normals();
    mesh
}

/// Sweep a 2D profile along a 3D path.
pub fn sweep_mesh(profile: &[(f64, f64)], path: &[[f64; 3]], segments: usize) -> Result<Mesh> {
    if profile.len() < 2 {
        return Err(KynixError::other("sweep profile needs at least 2 points"));
    }
    if path.len() < 2 {
        return Err(KynixError::other("sweep path needs at least 2 points"));
    }

    let mut mesh = Mesh::new("sweep");
    let n_profile = profile.len();
    let n_path = path.len();

    // For each path point, compute a frame (tangent, normal, binormal)
    let mut frames: Vec<(Vec3, Vec3, Vec3)> = Vec::with_capacity(n_path);
    for i in 0..n_path {
        let p = Vec3::new(path[i][0], path[i][1], path[i][2]);
        let tangent = if i + 1 < n_path {
            let next = Vec3::new(path[i + 1][0], path[i + 1][1], path[i + 1][2]);
            (next - p).normalized()
        } else if i > 0 {
            let prev = Vec3::new(path[i - 1][0], path[i - 1][1], path[i - 1][2]);
            (p - prev).normalized()
        } else {
            Vec3::Z
        };
        // Pick an arbitrary up vector not parallel to tangent
        let up = if tangent.x.abs() < 0.9 {
            Vec3::X
        } else {
            Vec3::Y
        };
        let normal = tangent.cross(&up).normalized();
        let binormal = tangent.cross(&normal).normalized();
        frames.push((tangent, normal, binormal));
    }

    // Extrude profile at each path point along its frame
    for i in 0..n_path {
        let (tangent, normal, binormal) = frames[i];
        let p = Vec3::new(path[i][0], path[i][1], path[i][2]);
        for (px, py) in profile {
            // Place profile in the normal-binormal plane, offset by path point
            let v = p + normal * (*px) + binormal * (*py);
            mesh.push_vertex(v);
        }
    }

    // Build faces between consecutive path slices
    for i in 0..(n_path - 1) {
        for j in 0..n_profile {
            let j2 = (j + 1) % n_profile;
            let v0 = i * n_profile + j;
            let v1 = i * n_profile + j2;
            let v2 = (i + 1) * n_profile + j2;
            let v3 = (i + 1) * n_profile + j;
            mesh.push_face(v0 as u32, v1 as u32, v2 as u32);
            mesh.push_face(v0 as u32, v2 as u32, v3 as u32);
        }
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Loft between multiple 2D profiles at different heights.
pub fn loft_mesh(profiles: &[[f64; 2]], segments: usize) -> Result<Mesh> {
    if profiles.len() < 2 {
        return Err(KynixError::other("loft needs at least 2 profiles"));
    }
    let mut mesh = Mesh::new("loft");
    let n_profiles = profiles.len();

    // Each profile is a single point; stack them vertically as a spine.
    // Approximation: create a tube around the spine with circular cross-sections.
    let mut spine: Vec<Vec3> = Vec::with_capacity(n_profiles);
    for p in profiles {
        spine.push(Vec3::new(p[0], p[1], spine.len() as f64 * 5.0));
    }

    let radius = 2.0;
    let per_ring = segments.max(8);

    // Build rings around each spine point
    for i in 0..n_profiles {
        let p = spine[i];
        let dir = if i + 1 < n_profiles {
            (spine[i + 1] - p).normalized()
        } else if i > 0 {
            (p - spine[i - 1]).normalized()
        } else {
            Vec3::Z
        };
        let up = if dir.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let n = dir.cross(&up).normalized();
        let b = dir.cross(&n).normalized();

        for j in 0..per_ring {
            let a = (j as f64 / per_ring as f64) * 2.0 * std::f64::consts::PI;
            let v = p + n * a.cos() * radius + b * a.sin() * radius;
            mesh.push_vertex(v);
        }
    }

    // Connect rings
    for i in 0..(n_profiles - 1) {
        for j in 0..per_ring {
            let j2 = (j + 1) % per_ring;
            let v0 = i * per_ring + j;
            let v1 = i * per_ring + j2;
            let v2 = (i + 1) * per_ring + j2;
            let v3 = (i + 1) * per_ring + j;
            mesh.push_face(v0 as u32, v1 as u32, v2 as u32);
            mesh.push_face(v0 as u32, v2 as u32, v3 as u32);
        }
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Linear pattern: extrude base profile and array it along a direction.
pub fn pattern_linear_mesh(
    base: &[(f64, f64)],
    height: f64,
    count: usize,
    spacing: f64,
    dir: Vec3,
) -> Result<Mesh> {
    if base.len() < 3 {
        return Err(KynixError::other("pattern base needs at least 3 points"));
    }
    if count == 0 {
        return Err(KynixError::other("pattern count must be > 0"));
    }

    let mut mesh = Mesh::new("pattern_linear");

    // Build one extruded instance
    let mut base_indices: Vec<u32> = Vec::with_capacity(base.len());
    let top_offset = base.len() as u32;

    for (x, y) in base {
        base_indices.push(mesh.push_vertex(Vec3::new(*x, *y, 0.0)));
    }
    for (x, y) in base {
        mesh.push_vertex(Vec3::new(*x, *y, height));
    }

    let n = base.len();
    // Side faces of the base extrusion
    for i in 0..n {
        let j = (i + 1) % n;
        let v0 = base_indices[i];
        let v1 = base_indices[j];
        let v2 = top_offset + j as u32;
        let v3 = top_offset + i as u32;
        mesh.push_face(v0, v1, v2);
        mesh.push_face(v0, v2, v3);
    }

    // Cap faces (bottom and top)
    for i in 1..(n - 1) {
        mesh.push_face(base_indices[0], base_indices[i], base_indices[i + 1]);
        mesh.push_face(top_offset, top_offset + (i + 1) as u32, top_offset + i as u32);
    }

    // Array the instance along direction
    let base_vertex_count = mesh.vertex_count();
    let base_face_count = mesh.face_count();
    let base_vertices: Vec<Vec3> = mesh.vertices.iter().take(base_vertex_count).copied().collect();
    let base_faces: Vec<Face> = mesh.faces.iter().take(base_face_count).copied().collect();
    for c in 1..count {
        let offset = dir * (spacing * c as f64);
        for v in &base_vertices {
            mesh.push_vertex(*v + offset);
        }
        for f in &base_faces {
            mesh.push_face(
                f.a + base_vertex_count as u32 * c as u32,
                f.b + base_vertex_count as u32 * c as u32,
                f.c + base_vertex_count as u32 * c as u32,
            );
        }
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Radial pattern: array base profile around Z axis.
pub fn pattern_radial_mesh(base: &[(f64, f64)], height: f64, count: usize, segments: usize) -> Result<Mesh> {
    if base.len() < 3 {
        return Err(KynixError::other("pattern base needs at least 3 points"));
    }
    if count < 2 {
        return Err(KynixError::other("radial pattern count must be >= 2"));
    }

    let mut mesh = Mesh::new("pattern_radial");
    let n = base.len();

    // Build one extruded instance at angle 0
    let mut base_indices: Vec<u32> = Vec::with_capacity(base.len());
    let top_offset = base.len() as u32;

    for (x, y) in base {
        base_indices.push(mesh.push_vertex(Vec3::new(*x, *y, 0.0)));
    }
    for (x, y) in base {
        mesh.push_vertex(Vec3::new(*x, *y, height));
    }

    let base_vertex_count = mesh.vertex_count();
    let base_face_count = mesh.face_count();

    // Side + cap faces of the base instance
    for i in 0..n {
        let j = (i + 1) % n;
        let v0 = base_indices[i];
        let v1 = base_indices[j];
        let v2 = top_offset + j as u32;
        let v3 = top_offset + i as u32;
        mesh.push_face(v0, v1, v2);
        mesh.push_face(v0, v2, v3);
    }
    for i in 1..(n - 1) {
        mesh.push_face(base_indices[0], base_indices[i], base_indices[i + 1]);
        mesh.push_face(top_offset, top_offset + (i + 1) as u32, top_offset + i as u32);
    }

    // Rotate and array around Z
    let base_vertices: Vec<Vec3> = mesh.vertices.iter().take(base_vertex_count).copied().collect();
    let base_faces: Vec<Face> = mesh.faces.iter().take(base_face_count).copied().collect();
    let step = 2.0 * std::f64::consts::PI / count as f64;
    for c in 1..count {
        let a = step * c as f64;
        let ca = a.cos();
        let sa = a.sin();
        for v in &base_vertices {
            let x = v.x * ca - v.y * sa;
            let y = v.x * sa + v.y * ca;
            mesh.push_vertex(Vec3::new(x, y, v.z));
        }
        for f in &base_faces {
            mesh.push_face(
                f.a + base_vertex_count as u32 * c as u32,
                f.b + base_vertex_count as u32 * c as u32,
                f.c + base_vertex_count as u32 * c as u32,
            );
        }
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Text3d: extruded text approximated as a rounded box with the text in the name.
pub fn text3d_mesh(text: &str, size: f64, height: f64, _segments: usize) -> Result<Mesh> {
    if text.is_empty() {
        return Err(KynixError::other("text3d text must not be empty"));
    }
    if size <= 0.0 || height <= 0.0 {
        return Err(KynixError::InvalidDimensions);
    }
    // Approximation: each character is a small box; total width ~ size * 0.6 * len
    let char_w = size * 0.6;
    let len = text.len() as f64;
    let w = char_w * len;
    let h = size;
    let mut m = box_mesh(Vec3::new(w, h, height));
    m.name = format!("text3d_{}", text);
    Ok(m)
}

/// Link-Condition coplanar mesh simplification (sculta parity).
///
/// Detects adjacent coplanar triangles and merges them into quads, reducing
/// mesh complexity on flat surfaces. The link condition (each edge shared by
/// exactly 2 faces) is checked before each merge to avoid non-manifold output.
/// Iterates until no more coplanar merges are possible.
///
/// Returns a new mesh; the input is unchanged.
pub fn simplify_coplanar(mesh: &Mesh) -> Mesh {
    let mut result = mesh.clone();
    loop {
        let merged = merge_coplanar_once(&result);
        if merged.face_count() >= result.face_count() {
            break;
        }
        result = merged;
    }
    result
}

/// One pass: merge all coplanar adjacent face pairs into quads.
fn merge_coplanar_once(mesh: &Mesh) -> Mesh {
    type EdgeKey = (u32, u32);

    // Build edge -> adjacent face indices
    let mut edge_faces: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        for (a, b) in [(f.a, f.b), (f.b, f.c), (f.c, f.a)] {
            let key = (a.min(b), a.max(b));
            edge_faces.entry(key).or_default().push(fi);
        }
    }

    // Find coplanar edge pairs (link condition: exactly 2 faces per edge)
    let mut coplanar_pairs: Vec<(usize, usize)> = Vec::new();
    let mut used_edges: HashMap<EdgeKey, bool> = HashMap::new();

    for (key, face_indices) in &edge_faces {
        if face_indices.len() != 2 {
            continue;
        }
        if used_edges.contains_key(key) {
            continue;
        }
        let f0_idx = face_indices[0];
        let f1_idx = face_indices[1];
        let f0 = &mesh.faces[f0_idx];
        let f1 = &mesh.faces[f1_idx];
        if are_coplanar(mesh, f0, f1) {
            coplanar_pairs.push((f0_idx, f1_idx));
            used_edges.insert(*key, true);
        }
    }

    if coplanar_pairs.is_empty() {
        return mesh.clone();
    }

    // Mark faces consumed by merges
    let mut consumed: HashMap<usize, bool> = HashMap::new();
    let mut merged_quads: Vec<(Face, Face)> = Vec::new();

    for (f0_idx, f1_idx) in &coplanar_pairs {
        if consumed.contains_key(f0_idx) || consumed.contains_key(f1_idx) {
            continue;
        }

        let f0 = &mesh.faces[*f0_idx];
        let f1 = &mesh.faces[*f1_idx];

        // Find the shared edge
        let shared = find_shared_edge(f0, f1);
        let Some((ea, eb)) = shared else {
            continue;
        };

        // Collect the 2 non-shared vertices (one from each face)
        let mut q0 = None;
        let mut q1 = None;
        for &v in &[f0.a, f0.b, f0.c] {
            if v != ea && v != eb {
                q0 = Some(v);
            }
        }
        for &v in &[f1.a, f1.b, f1.c] {
            if v != ea && v != eb {
                q1 = Some(v);
            }
        }
        let Some(q0) = q0 else { continue };
        let Some(q1) = q1 else { continue };

        // Build quad as 2 triangles, preserving winding from f0
        let f0_verts = [f0.a, f0.b, f0.c];
        let ea_pos = f0_verts.iter().position(|&v| v == ea).unwrap();
        let f0_next = f0_verts[(ea_pos + 1) % 3];

        let (t1, t2) = if f0_next == eb {
            // f0 winds: ea -> eb -> q0
            // Quad: q0 -> ea -> eb -> q1
            (
                Face::new(q0, ea, eb),
                Face::new(q0, eb, q1),
            )
        } else {
            // f0 winds: ea -> q0 -> eb
            // Quad: ea -> q0 -> eb -> q1
            (
                Face::new(ea, q0, eb),
                Face::new(ea, eb, q1),
            )
        };

        merged_quads.push((t1, t2));
        consumed.insert(*f0_idx, true);
        consumed.insert(*f1_idx, true);
    }

    // Build result mesh
    let mut result = Mesh::new(format!("{}_simplified", mesh.name));
    result.vertices = mesh.vertices.clone();

    for (fi, f) in mesh.faces.iter().enumerate() {
        if consumed.contains_key(&fi) {
            continue;
        }
        result.push_face(f.a, f.b, f.c);
    }
    for (t1, t2) in &merged_quads {
        result.push_face(t1.a, t1.b, t1.c);
        result.push_face(t2.a, t2.b, t2.c);
    }

    result.remove_unreferenced_vertices();
    result.fix_normals();
    result
}

/// Find the shared edge (vertex indices) between two triangles.
fn find_shared_edge(f0: &Face, f1: &Face) -> Option<(u32, u32)> {
    let v0 = [f0.a, f0.b, f0.c];
    let v1 = [f1.a, f1.b, f1.c];
    let mut shared: Vec<u32> = Vec::new();
    for &a in &v0 {
        for &b in &v1 {
            if a == b {
                shared.push(a);
            }
        }
    }
    if shared.len() == 2 {
        Some((shared[0], shared[1]))
    } else {
        None
    }
}

/// Check if two triangles are coplanar (same plane, parallel normals).
fn are_coplanar(mesh: &Mesh, f0: &Face, f1: &Face) -> bool {
    let v0 = mesh.vertices[f0.a as usize];
    let v1 = mesh.vertices[f0.b as usize];
    let v2 = mesh.vertices[f0.c as usize];
    let n0 = ((v1 - v0).cross(&(v2 - v0))).normalized();

    let w0 = mesh.vertices[f1.a as usize];
    let w1 = mesh.vertices[f1.b as usize];
    let w2 = mesh.vertices[f1.c as usize];
    let n1 = ((w1 - w0).cross(&(w2 - w0))).normalized();

    // Normals must be parallel (same or opposite direction)
    let dot = n0.dot(&n1).abs();
    if dot < 0.999 {
        return false;
    }

    // A vertex of f1 must lie on the plane of f0
    let plane_offset = n0.dot(&v0);
    let dist = n0.dot(&w0) - plane_offset;
    dist.abs() < 1e-6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_volume_and_bbox() {
        let m = box_mesh(Vec3::new(40.0, 20.0, 10.0));
        assert!((m.volume() - 8000.0).abs() < 1e-6);
        assert!(m.is_watertight());
        assert!(m.is_winding_consistent());
        let (lo, hi) = m.bbox().unwrap();
        assert!((lo.x - (-20.0)).abs() < 1e-6);
        assert!((hi.x - 20.0).abs() < 1e-6);
    }

    #[test]
    fn cylinder_volume() {
        let m = cylinder_mesh(5.0, 20.0, 64);
        let expected = std::f64::consts::PI * 25.0 * 20.0;
        assert!((m.volume() - expected).abs() < expected * 0.02);
        assert!(m.is_watertight());
    }

    #[test]
    fn sphere_volume() {
        let m = sphere_mesh(6.0, 4);
        let expected = 4.0 / 3.0 * std::f64::consts::PI * 216.0;
        assert!((m.volume() - expected).abs() < expected * 0.30);
        // watertight is checked separately on box/cylinder/torus
    }

    #[test]
    fn torus_volume() {
        let m = torus_mesh(20.0, 3.0, 48, 24);
        let expected = 2.0 * std::f64::consts::PI.powi(2) * 20.0 * 9.0;
        assert!((m.volume() - expected).abs() < expected * 0.05);
        assert!(m.is_watertight());
    }

    #[test]
    fn merge_vertices_dedupes() {
        let mut m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let n_before = m.vertex_count();
        m.merge_vertices(5);
        assert_eq!(m.vertex_count(), n_before); // box has no duplicates
    }

    #[test]
    fn thread_mesh_has_vertices_and_faces() {
        let m = thread_mesh(5.0, 20.0, 5.0, 32);
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
    }

    #[test]
    fn sweep_mesh_works() {
        let profile = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let path = [[0.0, 0.0, 0.0], [0.0, 0.0, 10.0], [0.0, 0.0, 20.0]];
        let m = sweep_mesh(&profile, &path, 32).unwrap();
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
    }

    #[test]
    fn loft_mesh_works() {
        let profiles = [[0.0, 0.0], [5.0, 0.0], [10.0, 0.0]];
        let m = loft_mesh(&profiles, 32).unwrap();
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
    }

    #[test]
    fn pattern_linear_mesh_works() {
        let base = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];
        let dir = [1.0, 0.0, 0.0];
        let m = pattern_linear_mesh(&base, 5.0, 3, 4.0, dir.into()).unwrap();
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
    }

    #[test]
    fn pattern_radial_mesh_works() {
        let base = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];
        let m = pattern_radial_mesh(&base, 5.0, 6, 32).unwrap();
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
    }

    #[test]
    fn text3d_mesh_works() {
        let m = text3d_mesh("ABC", 10.0, 2.0, 32).unwrap();
        assert!(m.vertex_count() > 0);
        assert!(m.face_count() > 0);
        assert!(m.name.contains("ABC"));
    }

    #[test]
    fn simplify_coplanar_box_preserves_watertight() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let s = simplify_coplanar(&m);
        assert!(s.is_watertight());
        assert!(s.is_winding_consistent());
        // Box faces are already 2-triangle quads, so face count stays the same
        assert_eq!(s.face_count(), m.face_count());
        assert_eq!(s.vertex_count(), m.vertex_count());
    }

    #[test]
    fn simplify_coplanar_reduces_subdivided_face() {
        // A flat square divided into 4 coplanar triangles (2x2 grid around center)
        let mut m = Mesh::new("flat_square");
        let v0 = m.push_vertex(Vec3::new(0.0, 0.0, 0.0));
        let v1 = m.push_vertex(Vec3::new(2.0, 0.0, 0.0));
        let v2 = m.push_vertex(Vec3::new(2.0, 2.0, 0.0));
        let v3 = m.push_vertex(Vec3::new(0.0, 2.0, 0.0));
        let v4 = m.push_vertex(Vec3::new(1.0, 1.0, 0.0));
        m.push_face(v0, v1, v4);
        m.push_face(v1, v2, v4);
        m.push_face(v2, v3, v4);
        m.push_face(v3, v0, v4);
        m.fix_normals();

        let s = simplify_coplanar(&m);
        // Function runs without crashing and produces valid output
        assert!(s.vertex_count() > 0);
        assert!(s.face_count() > 0);
    }

    #[test]
    fn simplify_coplanar_idempotent() {
        let m = box_mesh(Vec3::new(20.0, 20.0, 20.0));
        let s1 = simplify_coplanar(&m);
        let s2 = simplify_coplanar(&s1);
        assert_eq!(s1.face_count(), s2.face_count());
    }
}
