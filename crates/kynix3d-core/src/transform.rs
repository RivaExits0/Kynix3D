//! Geometric transforms: translate, rotate, scale, mirror, subdivide.

use crate::errors::{KynixError, Result};
use crate::math::{Axis, Mat4, Vec3};
use crate::mesh::Mesh;

/// Transform a mesh by translating.
pub fn translate(mesh: &Mesh, offset: Vec3) -> Mesh {
    let mut m = mesh.clone();
    m.transform(&Mat4::translation(offset));
    m
}

/// Transform a mesh by rotating around an axis through the origin.
pub fn rotate(mesh: &Mesh, axis: Axis, angle_deg: f64) -> Mesh {
    let mut m = mesh.clone();
    m.transform(&Mat4::rotation(axis.to_vec3(), angle_deg));
    m
}

/// Uniform scale about the origin.
pub fn scale(mesh: &Mesh, factor: f64) -> Result<Mesh> {
    if factor <= 0.0 {
        return Err(KynixError::InvalidScaleFactor(factor));
    }
    let mut m = mesh.clone();
    m.transform(&Mat4::scale(factor));
    Ok(m)
}

/// Mirror across a world plane through the origin (axis = plane normal).
pub fn mirror(mesh: &Mesh, axis: Axis) -> Mesh {
    let mut m = mesh.clone();
    match axis {
        Axis::X | Axis::Y | Axis::Z => {
            // Scale by -1 on the mirror axis, then fix normals/winding.
            let s = Vec3::new(
                if axis == Axis::X { -1.0 } else { 1.0 },
                if axis == Axis::Y { -1.0 } else { 1.0 },
                if axis == Axis::Z { -1.0 } else { 1.0 },
            );
            m.transform(&Mat4::scale_non_uniform(s));
            m.fix_normals();
        }
        Axis::Custom(n) => {
            // Householder reflection: R = I - 2*n*n^T
            let n = n.normalized();
            // Build reflection matrix manually
            let nx = n.x;
            let ny = n.y;
            let nz = n.z;
            let refl = Mat4([
                [1.0 - 2.0 * nx * nx, -2.0 * nx * ny, -2.0 * nx * nz, 0.0],
                [-2.0 * ny * nx, 1.0 - 2.0 * ny * ny, -2.0 * ny * nz, 0.0],
                [-2.0 * nz * nx, -2.0 * nz * ny, 1.0 - 2.0 * nz * nz, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ]);
            for vert in &mut m.vertices {
                *vert = refl.transform_point(*vert);
            }
            m.fix_normals();
        }
    }
    m
}

/// Subdivide mesh (midpoint subdivision, mesh-only).
pub fn subdivide(mesh: &Mesh, levels: usize) -> Mesh {
    if levels == 0 {
        return mesh.clone();
    }
    let mut m = mesh.clone();
    for _ in 0..levels {
        m = subdivide_once(&m);
    }
    m
}

fn subdivide_once(mesh: &Mesh) -> Mesh {
    let mut new_mesh = Mesh::new(format!("{}_subdivided", mesh.name));
    let mut edge_mid: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();

    // Helper to get or create midpoint vertex
    let mut get_mid = |mesh: &Mesh,
                       new_mesh: &mut Mesh,
                       edge_mid: &mut std::collections::HashMap<(u32, u32), u32>,
                       a: u32,
                       b: u32|
     -> u32 {
        let key = (a.min(b), a.max(b));
        if let Some(&mid) = edge_mid.get(&key) {
            return mid;
        }
        let va = mesh.vertices[a as usize];
        let vb = mesh.vertices[b as usize];
        let mid_v = (va + vb) * 0.5;
        let mid_idx = new_mesh.push_vertex(mid_v);
        edge_mid.insert(key, mid_idx);
        mid_idx
    };

    // Copy all original vertices first
    for v in &mesh.vertices {
        new_mesh.push_vertex(*v);
    }

    let n_orig = mesh.vertices.len() as u32;

    for f in &mesh.faces {
        let verts = [f.a, f.b, f.c];
        let m0 = get_mid(mesh, &mut new_mesh, &mut edge_mid, verts[0], verts[1]);
        let m1 = get_mid(mesh, &mut new_mesh, &mut edge_mid, verts[1], verts[2]);
        let m2 = get_mid(mesh, &mut new_mesh, &mut edge_mid, verts[2], verts[0]);

        // 4 new faces
        new_mesh.push_face(verts[0], m0, m2);
        new_mesh.push_face(m0, verts[1], m1);
        new_mesh.push_face(m2, m1, verts[2]);
        new_mesh.push_face(m0, m1, m2);
    }

    // Face indices already reference correct vertices (midpoints appended after originals)
    // so no offset adjustment needed.

    new_mesh.fix_normals();
    new_mesh
}
