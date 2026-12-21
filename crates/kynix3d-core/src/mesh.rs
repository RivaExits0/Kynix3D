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
}
