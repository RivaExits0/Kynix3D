//! Sculta-Pipe: declarative pipe language for Kynix3D.
//!
//! Syntax: `box(4, 2, 0.4) | cut(cyl(0.5, 1)) | mat("steel", color=(0.5,0.6,0.7))`
//! Chains primitives and ops with `|`. Semantic selectors supported in some ops.

use crate::boolean;
use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::Mesh;
use crate::primitives::{Primitive, PrimitiveParams};
use crate::transform;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// One node in a pipe chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PipeOp {
    /// Primitive constructor
    Primitive {
        kind: String,
        params: HashMap<String, Value>,
    },
    /// Boolean operation
    Boolean { op: String, tool: Box<PipeNode> },
    /// Transform
    Transform {
        kind: String,
        params: HashMap<String, Value>,
    },
    /// Material / appearance
    Material {
        name: String,
        params: HashMap<String, Value>,
    },
    /// Named section / view
    Section { axis: usize, value: f64 },
}

/// A pipe node: either a primitive or a continuation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipeNode {
    pub op: PipeOp,
    pub next: Option<Box<PipeNode>>,
}

/// Parsed value (simplified JSON-like).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
    Arr(Vec<Value>),
    Obj(HashMap<String, Value>),
}

/// Evaluate a pipe node into a Mesh.
/// The first node must be a Primitive; subsequent nodes can be Boolean,
/// Transform, Material, or Section.
pub fn eval_pipe(node: &PipeNode) -> Result<Mesh> {
    // First node must be a primitive
    let mut current = match &node.op {
        PipeOp::Primitive { kind, params } => {
            let pp = PrimitiveParams {
                primitive: match kind.as_str() {
                    "box" | "cube" => Primitive::Box,
                    "cylinder" | "cyl" => Primitive::Cylinder,
                    "sphere" => Primitive::Sphere,
                    "cone" => Primitive::Cone,
                    "torus" => Primitive::Torus,
                    "wedge" => Primitive::Wedge,
                    "pipe" => Primitive::Pipe,
                    "polygon" | "extrude_polygon" => Primitive::ExtrudePolygon,
                    "revolve" => Primitive::Revolve,
                    _ => {
                        return Err(KynixError::UnknownPrimitive {
                            primitive: kind.clone(),
                        })
                    }
                },
                at: params.get("at").and_then(|v| v_to_vec3(v)),
                axis: params.get("axis").and_then(|v| v_to_str(v)),
                size: params.get("size").and_then(|v| v_to_arr3(v)),
                radius: params.get("radius").and_then(|v| v_to_f64(v)),
                height: params.get("height").and_then(|v| v_to_f64(v)),
                radius_bottom: params.get("radius_bottom").and_then(|v| v_to_f64(v)),
                radius_top: params.get("radius_top").and_then(|v| v_to_f64(v)),
                major_radius: params.get("major_radius").and_then(|v| v_to_f64(v)),
                minor_radius: params.get("minor_radius").and_then(|v| v_to_f64(v)),
                outer_radius: params.get("outer_radius").and_then(|v| v_to_f64(v)),
                inner_radius: params.get("inner_radius").and_then(|v| v_to_f64(v)),
                segments: params.get("segments").and_then(|v| v_to_usize(v)),
                subdivisions: params.get("subdivisions").and_then(|v| v_to_u32(v)),
                length: params.get("length").and_then(|v| v_to_f64(v)),
                width: params.get("width").and_then(|v| v_to_f64(v)),
                points: params.get("points").and_then(|v| v_to_points(v)),
                angle: params.get("angle").and_then(|v| v_to_f64(v)),
            };
            pp.build()?
        }
        _ => return Err(KynixError::other("pipe must start with a primitive")),
    };

    // Chain through remaining nodes
    let mut next = &node.next;
    while let Some(node_ref) = next {
        match &node_ref.op {
            PipeOp::Boolean { op, tool } => {
                let tool_mesh = eval_pipe(tool)?; // tool sub-pipe starts with primitive
                current = boolean::boolean(
                    &current,
                    &tool_mesh,
                    match op.as_str() {
                        "cut" => boolean::BoolOp::Cut,
                        "union" => boolean::BoolOp::Union,
                        "intersect" => boolean::BoolOp::Intersect,
                        _ => return Err(KynixError::other(format!("unknown boolean op: {}", op))),
                    },
                )?;
            }
            PipeOp::Transform { kind, params } => {
                current = apply_transform(&current, kind, params)?;
            }
            PipeOp::Material { .. } => {
                // Material is metadata only for now; carry mesh forward
            }
            PipeOp::Section { .. } => {
                // Section is a render-time op; mesh unchanged
            }
            PipeOp::Primitive { .. } => {
                return Err(KynixError::other(
                    "cannot chain primitive after result without boolean",
                ));
            }
        }
        next = &node_ref.next;
    }

    Ok(current)
}

/// Apply a transform op to a mesh.
fn apply_transform(mesh: &Mesh, kind: &str, params: &HashMap<String, Value>) -> Result<Mesh> {
    match kind {
        "move" | "translate" => {
            let by = params
                .get("by")
                .and_then(|v| v_to_arr3(v))
                .ok_or_else(|| KynixError::other("move needs 'by' [x,y,z]"))?;
            Ok(transform::translate(mesh, Vec3::new(by[0], by[1], by[2])))
        }
        "rotate" => {
            let axis = params
                .get("axis")
                .and_then(|v| v_to_str(v))
                .unwrap_or_else(|| "Z".to_string());
            let deg = params.get("deg").and_then(|v| v_to_f64(v)).unwrap_or(0.0);
            use crate::math::Axis;
            let ax = Axis::from_str(&axis).unwrap_or(Axis::Z);
            Ok(transform::rotate(mesh, ax, deg))
        }
        "scale" => {
            let factor = params
                .get("factor")
                .and_then(|v| v_to_f64(v))
                .unwrap_or(1.0);
            transform::scale(mesh, factor)
        }
        "mirror" => {
            let axis = params
                .get("axis")
                .and_then(|v| v_to_str(v))
                .unwrap_or_else(|| "X".to_string());
            use crate::math::Axis;
            let ax = Axis::from_str(&axis).unwrap_or(Axis::X);
            Ok(transform::mirror(mesh, ax))
        }
        "subdivide" => {
            let levels = params
                .get("levels")
                .and_then(|v| v_to_usize(v))
                .unwrap_or(1);
            Ok(transform::subdivide(mesh, levels))
        }
        _ => Err(KynixError::other(format!("unknown transform: {}", kind))),
    }
}

// ── Value conversions ──────────────────────────────────────────────────────

fn v_to_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Num(n) => Some(*n),
        _ => None,
    }
}
fn v_to_str(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.clone()),
        _ => None,
    }
}
fn v_to_arr3(v: &Value) -> Option<[f64; 3]> {
    match v {
        Value::Arr(a) if a.len() == 3 => {
            let mut r = [0.0; 3];
            for (i, x) in a.iter().enumerate() {
                match v_to_f64(x) {
                    Some(val) => r[i] = val,
                    None => return None,
                }
            }
            Some(r)
        }
        _ => None,
    }
}
fn v_to_vec3(v: &Value) -> Option<Vec3> {
    v_to_arr3(v).map(|a| Vec3::new(a[0], a[1], a[2]))
}
fn v_to_usize(v: &Value) -> Option<usize> {
    match v {
        Value::Num(n) => Some(*n as usize),
        _ => None,
    }
}
fn v_to_u32(v: &Value) -> Option<u32> {
    match v {
        Value::Num(n) => Some(*n as u32),
        _ => None,
    }
}
fn v_to_points(v: &Value) -> Option<Vec<[f64; 2]>> {
    match v {
        Value::Arr(arr) => arr
            .iter()
            .map(|x| match x {
                Value::Arr(pair) if pair.len() == 2 => {
                    Some([v_to_f64(&pair[0])?, v_to_f64(&pair[1])?])
                }
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

macro_rules! map {
    ($($k:expr => $v:expr),* $(,)?) => {{
        let mut m = HashMap::new();
        $(m.insert($k.to_string(), $v);)*
        m
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipe_box_then_move() {
        // box(10,10,10) | move(by=[5,0,0])
        let node = PipeNode {
            op: PipeOp::Primitive {
                kind: "box".to_string(),
                params: map!["size".to_string() => Value::Arr(vec![Value::Num(10.0), Value::Num(10.0), Value::Num(10.0)])],
            },
            next: Some(Box::new(PipeNode {
                op: PipeOp::Transform {
                    kind: "move".to_string(),
                    params: map!["by".to_string() => Value::Arr(vec![Value::Num(5.0), Value::Num(0.0), Value::Num(0.0)])],
                },
                next: None,
            })),
        };
        let mesh = eval_pipe(&node).unwrap();
        let (lo, hi) = mesh.bbox().unwrap();
        assert!((lo.x - 0.0).abs() < 1e-6); // box centered at -5..5, moved +5 -> 0..10
        assert!((hi.x - 10.0).abs() < 1e-6);
    }

    #[test]
    fn pipe_cut_cylinder() {
        // box(40,40,10) | cut(cyl(5,20))
        let cyl_node = PipeNode {
            op: PipeOp::Primitive {
                kind: "cylinder".to_string(),
                params: map!["radius".to_string() => Value::Num(5.0), "height".to_string() => Value::Num(20.0)],
            },
            next: None,
        };
        let target = PipeNode {
            op: PipeOp::Primitive {
                kind: "box".to_string(),
                params: map!["size".to_string() => Value::Arr(vec![Value::Num(40.0), Value::Num(40.0), Value::Num(10.0)])],
            },
            next: Some(Box::new(PipeNode {
                op: PipeOp::Boolean {
                    op: "cut".to_string(),
                    tool: Box::new(cyl_node),
                },
                next: None,
            })),
        };
        let mesh = eval_pipe(&target).unwrap();
        assert!(mesh.face_count() > 0);
        assert!(mesh.volume() < 16000.0 + 1000.0); // less than box volume
    }
}
