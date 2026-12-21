//! BVH (Bounding Volume Hierarchy) for spatial queries.
//! Axis-aligned bounding box tree over mesh triangles.
//! Used for clearance computation and section queries.

use crate::math::Vec3;
use crate::mesh::{Face, Mesh};
use std::cmp::Ordering;

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn empty() -> Self {
        Self {
            min: Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    pub fn from_points(points: &[Vec3]) -> Option<Self> {
        if points.is_empty() {
            return None;
        }
        let mut min = points[0];
        let mut max = points[0];
        for p in points {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        Some(Self { min, max })
    }

    pub fn union(&self, other: &Aabb) -> Aabb {
        Aabb {
            min: Vec3::new(
                self.min.x.min(other.min.x),
                self.min.y.min(other.min.y),
                self.min.z.min(other.min.z),
            ),
            max: Vec3::new(
                self.max.x.max(other.max.x),
                self.max.y.max(other.max.y),
                self.max.z.max(other.max.z),
            ),
        }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// Check if a point is inside (with epsilon margin).
    pub fn contains(&self, p: Vec3, eps: f64) -> bool {
        p.x >= self.min.x - eps
            && p.x <= self.max.x + eps
            && p.y >= self.min.y - eps
            && p.y <= self.max.y + eps
            && p.z >= self.min.z - eps
            && p.z <= self.max.z + eps
    }

    /// Distance from point to box (0 if inside).
    pub fn distance_to_point(&self, p: Vec3) -> f64 {
        let dx = (self.min.x - p.x).max(0.0).max(p.x - self.max.x);
        let dy = (self.min.y - p.y).max(0.0).max(p.y - self.max.y);
        let dz = (self.min.z - p.z).max(0.0).max(p.z - self.max.z);
        (dx * dx + dy * dy + dz * dz).sqrt()
    }

    /// Surface area heuristic cost.
    pub fn surface_area(&self) -> f64 {
        let s = self.size();
        2.0 * (s.x * s.y + s.y * s.z + s.z * s.x)
    }
}

/// A BVH node.
#[derive(Debug, Clone)]
enum BvhNode {
    Leaf {
        aabb: Aabb,
        tri_indices: Vec<usize>,
    },
    Internal {
        aabb: Aabb,
        left: Box<BvhNode>,
        right: Box<BvhNode>,
        axis: usize,
    },
}

/// BVH over a mesh's triangles.
pub struct Bvh {
    root: Option<BvhNode>,
    triangles: Vec<(Vec3, Vec3, Vec3)>, // world-space triangles
}

impl Bvh {
    pub fn build(mesh: &Mesh) -> Self {
        let triangles: Vec<(Vec3, Vec3, Vec3)> = mesh
            .faces
            .iter()
            .map(|f| {
                (
                    mesh.vertices[f.a as usize],
                    mesh.vertices[f.b as usize],
                    mesh.vertices[f.c as usize],
                )
            })
            .collect();
        let mut indices: Vec<usize> = (0..triangles.len()).collect();
        let root = if triangles.is_empty() {
            None
        } else {
            Some(Self::build_rec(&triangles, &mut indices))
        };
        Self { root, triangles }
    }

    fn build_rec(tris: &[(Vec3, Vec3, Vec3)], indices: &mut Vec<usize>) -> BvhNode {
        if indices.len() <= 4 {
            let aabb = Aabb::from_points(
                &indices
                    .iter()
                    .map(|&i| {
                        let t = &tris[i];
                        vec![t.0, t.1, t.2]
                    })
                    .flatten()
                    .collect::<Vec<_>>(),
            )
            .unwrap_or(Aabb::empty());
            let tri_indices = std::mem::take(indices);
            BvhNode::Leaf { aabb, tri_indices }
        } else {
            // Compute centroid bounds and split on longest axis
            let mut cmin = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
            let mut cmax = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &i in indices.iter() {
                let t = &tris[i];
                let c = (t.0 + t.1 + t.2) / 3.0;
                cmin.x = cmin.x.min(c.x);
                cmin.y = cmin.y.min(c.y);
                cmin.z = cmin.z.min(c.z);
                cmax.x = cmax.x.max(c.x);
                cmax.y = cmax.y.max(c.y);
                cmax.z = cmax.z.max(c.z);
            }
            let size = cmax - cmin;
            let axis = if size.x >= size.y && size.x >= size.z {
                0
            } else if size.y >= size.z {
                1
            } else {
                2
            };
            let mid_val = (cmin[axis] + cmax[axis]) * 0.5;

            indices.sort_by(|&a, &b| {
                let ca = (tris[a].0 + tris[a].1 + tris[a].2) / 3.0;
                let cb = (tris[b].0 + tris[b].1 + tris[b].2) / 3.0;
                ca[axis].partial_cmp(&cb[axis]).unwrap_or(Ordering::Equal)
            });
            let mid = indices.len() / 2;
            let mut right = indices.split_off(mid);
            let left = std::mem::take(indices);

            let left_child = Self::build_rec(tris, &mut left.clone());
            let right_child = Self::build_rec(tris, &mut right.clone());

            let laabb = aabb_of_node(&left_child);
            let raabb = aabb_of_node(&right_child);
            let aabb = laabb.union(&raabb);
            BvhNode::Internal {
                aabb,
                left: Box::new(left_child),
                right: Box::new(right_child),
                axis,
            }
        }
    }

    /// Find all triangles whose AABB is within `max_dist` of point `p`.
    pub fn triangles_near_point(&self, p: Vec3, max_dist: f64) -> Vec<usize> {
        let mut result = Vec::new();
        if let Some(ref root) = self.root {
            self.triangles_near_point_rec(root, p, max_dist, &mut result);
        }
        result
    }

    fn triangles_near_point_rec(
        &self,
        node: &BvhNode,
        p: Vec3,
        max_dist: f64,
        out: &mut Vec<usize>,
    ) {
        match node {
            BvhNode::Leaf { aabb, tri_indices } => {
                if aabb.distance_to_point(p) > max_dist {
                    return;
                }
                for &ti in tri_indices {
                    let t = &self.triangles[ti];
                    // Point-to-triangle approximate distance: min distance to vertices + plane check
                    let d0 = (t.0 - p).norm();
                    let d1 = (t.1 - p).norm();
                    let d2 = (t.2 - p).norm();
                    if d0 <= max_dist || d1 <= max_dist || d2 <= max_dist {
                        out.push(ti);
                    }
                }
            }
            BvhNode::Internal {
                aabb, left, right, ..
            } => {
                if aabb.distance_to_point(p) > max_dist {
                    return;
                }
                self.triangles_near_point_rec(left, p, max_dist, out);
                self.triangles_near_point_rec(right, p, max_dist, out);
            }
        }
    }

    /// Root AABB of the whole mesh.
    pub fn root_aabb(&self) -> Option<Aabb> {
        match &self.root {
            Some(BvhNode::Leaf { aabb, .. }) => Some(*aabb),
            Some(BvhNode::Internal { aabb, .. }) => Some(*aabb),
            None => None,
        }
    }

    /// Get a triangle by index (for query module).
    pub fn triangle(&self, i: usize) -> Option<&(Vec3, Vec3, Vec3)> {
        self.triangles.get(i)
    }
}

fn aabb_of_node(node: &BvhNode) -> Aabb {
    match node {
        BvhNode::Leaf { aabb, .. } => *aabb,
        BvhNode::Internal { aabb, .. } => *aabb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::box_mesh;

    #[test]
    fn bvh_build_and_query() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let bvh = Bvh::build(&m);
        let root = bvh.root_aabb().unwrap();
        assert!((root.min.x - (-5.0)).abs() < 1e-6);
        assert!((root.max.x - 5.0).abs() < 1e-6);
        // Point at center should find triangles
        let near = bvh.triangles_near_point(Vec3::ZERO, 10.0);
        assert!(!near.is_empty());
        // Point far away should find none
        let far = bvh.triangles_near_point(Vec3::new(100.0, 100.0, 100.0), 1.0);
        assert!(far.is_empty());
    }
}
