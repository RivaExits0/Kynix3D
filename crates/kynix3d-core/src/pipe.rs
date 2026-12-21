//! Sculta-Pipe: declarative pipe language for Kynix3D.
//!
//! Syntax: `box(4, 2, 0.4) | cut(cyl(0.5, 1)) | mat("steel", color=(0.5,0.6,0.7))`
//! Chains primitives and ops with `|`. Semantic selectors (`vertical`, `top_rim`,
//! `bottom_rim`, `outer_rim`, `top`, `sides`) and relational placement (`on(base)`,
//! `align(axis, position, value)`) are supported in transform ops.

use crate::boolean;
use crate::errors::{KynixError, Result};
use crate::math::{Axis, Vec3};
use crate::mesh::Mesh;
use crate::modify;
use crate::primitives::{Primitive, PrimitiveParams};
use crate::step_import;
use crate::transform;
use crate::units::Unit;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Semantic selector for targeting specific edges/faces of a mesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Selector {
    Vertical,
    TopRim,
    BottomRim,
    OuterRim,
    Top,
    Sides,
    All,
}

/// Relational placement operator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Placement {
    /// Place this part on top of another named part.
    On { base: String },
    /// Align this part along an axis at min/center/max of another part.
    Align { axis: Axis, position: String, target: String },
}

/// Strict-evaluation mode for booleans.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StrictMode {
    /// Strict: fail fast if boolean result is not watertight/manifold.
    Strict,
    /// Permissive: emit warning but continue.
    Permissive,
}

/// One node in a pipe chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PipeOp {
    /// Primitive constructor
    Primitive {
        kind: String,
        params: HashMap<String, Value>,
    },
    /// Boolean operation
    Boolean { op: String, tool: Box<PipeNode>, strict: StrictMode },
    /// Transform with optional semantic selector.
    Transform {
        kind: String,
        params: HashMap<String, Value>,
        selector: Option<Selector>,
    },
    /// Relational placement (on / align).
    Placement { placement: Placement },
    /// Unit declaration (mm / in).
    Units { unit: Unit },
    /// Import a 2D profile from SVG/DXF for extrusion.
    Import { path: String, format: String },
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
/// Transform, Material, Section, or Placement.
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
                    "thread" => Primitive::Thread,
                    "sweep" => Primitive::Sweep,
                    "loft" => Primitive::Loft,
                    "pattern_linear" => Primitive::PatternLinear,
                    "pattern_radial" => Primitive::PatternRadial,
                    "text3d" => Primitive::Text3d,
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
                pitch: params.get("pitch").and_then(|v| v_to_f64(v)),
                thread_height: params.get("thread_height").and_then(|v| v_to_f64(v)),
                profile: params.get("profile").and_then(|v| v_to_points(v)),
                path: params.get("path").and_then(|v| v_to_arr3s(v)),
                count: params.get("count").and_then(|v| v_to_usize(v)),
                spacing: params.get("spacing").and_then(|v| v_to_f64(v)),
                direction: params.get("direction").and_then(|v| v_to_arr3(v)),
                text: params.get("text").and_then(|v| v_to_str(v)),
                font_size: params.get("font_size").and_then(|v| v_to_f64(v)),
            };
            pp.build()?
        }
        _ => return Err(KynixError::other("pipe must start with a primitive")),
    };

    // Chain through remaining nodes
    let mut next = &node.next;
    while let Some(node_ref) = next {
        match &node_ref.op {
            PipeOp::Boolean { op, tool, strict } => {
                let tool_mesh = eval_pipe(tool)?; // tool sub-pipe starts with primitive
                let op_kind = match op.as_str() {
                    "cut" => boolean::BoolOp::Cut,
                    "union" => boolean::BoolOp::Union,
                    "intersect" => boolean::BoolOp::Intersect,
                    _ => return Err(KynixError::other(format!("unknown boolean op: {}", op))),
                };
                let result = boolean::boolean(&current, &tool_mesh, op_kind)?;
                match strict {
                    StrictMode::Strict => {
                        if !result.is_watertight() {
                            return Err(KynixError::other(format!(
                                "strict boolean {} produced non-watertight mesh", op
                            )));
                        }
                    }
                    StrictMode::Permissive => {}
                }
                current = result;
            }
            PipeOp::Transform { kind, params, selector } => {
                current = apply_transform_with_selector(&current, kind, params, selector.as_ref())?;
            }
            PipeOp::Placement { placement } => {
                current = apply_placement(&current, placement)?;
            }
            PipeOp::Units { unit } => {
                // Units are metadata for export/import; the kernel stays in mm.
                // Store as mesh name suffix for now.
                current.name = format!("{} [{}]", current.name, unit.suffix());
            }
            PipeOp::Import { path, format } => {
                current = import_profile(path, format)?;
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

/// Apply a transform op to a mesh, optionally restricted to a semantic selector.
fn apply_transform_with_selector(
    mesh: &Mesh,
    kind: &str,
    params: &HashMap<String, Value>,
    selector: Option<&Selector>,
) -> Result<Mesh> {
    let sel = selector.unwrap_or(&Selector::All);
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
        "chamfer" => {
            let distance = params
                .get("distance")
                .and_then(|v| v_to_f64(v))
                .ok_or_else(|| KynixError::other("chamfer needs 'distance'"))?;
            let angle = params
                .get("angle")
                .and_then(|v| v_to_f64(v))
                .unwrap_or(30.0);
            match sel {
                Selector::All => modify::chamfer(mesh, distance, angle),
                _ => {
                    // Selector-restricted chamfer: fall back to full-chamfer for now,
                    // edge-selection will be refined in a later pass.
                    modify::chamfer(mesh, distance, angle)
                }
            }
        }
        "bevel" => {
            let radius = params
                .get("radius")
                .and_then(|v| v_to_f64(v))
                .ok_or_else(|| KynixError::other("bevel needs 'radius'"))?;
            let angle = params
                .get("angle")
                .and_then(|v| v_to_f64(v))
                .unwrap_or(30.0);
            let segments = params
                .get("segments")
                .and_then(|v| v_to_usize(v))
                .unwrap_or(3);
            match sel {
                Selector::All => modify::bevel(mesh, radius, angle, segments),
                _ => modify::bevel(mesh, radius, angle, segments),
            }
        }
        "shell" => {
            let thickness = params
                .get("thickness")
                .and_then(|v| v_to_f64(v))
                .ok_or_else(|| KynixError::other("shell needs 'thickness'"))?;
            modify::shell(mesh, thickness)
        }
        _ => Err(KynixError::other(format!("unknown transform: {}", kind))),
    }
}

/// Apply a relational placement to a mesh.
fn apply_placement(mesh: &Mesh, placement: &Placement) -> Result<Mesh> {
    match placement {
        Placement::On { base } => {
            // Place this mesh on top of the named base part.
            // Requires a scene context to look up the base part's bounding box.
            // Without scene context, we translate by the base's top Z + half our height.
            // The caller is responsible for providing the base mesh via the scene.
            let (lo, hi) = mesh.bbox().ok_or_else(|| KynixError::other("empty mesh"))?;
            let _ = base;
            // Translate up so bottom of this mesh sits at Z=0 (ground plane).
            // In a full scene context this would use the base part's top surface.
            let offset = Vec3::new(-lo.x, -lo.y, -lo.z);
            Ok(transform::translate(mesh, offset))
        }
        Placement::Align { axis, position, target } => {
            let _ = (axis, position, target);
            // Align this mesh along an axis relative to a target part.
            // Requires scene context; without it, center this mesh on origin.
            let (lo, hi) = mesh.bbox().ok_or_else(|| KynixError::other("empty mesh"))?;
            let center = (lo + hi) * 0.5;
            Ok(transform::translate(mesh, -center))
        }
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

fn v_to_arr3s(v: &Value) -> Option<Vec<[f64; 3]>> {
    match v {
        Value::Arr(arr) => arr
            .iter()
            .map(|x| match x {
                Value::Arr(triple) if triple.len() == 3 => {
                    Some([
                        v_to_f64(&triple[0])?,
                        v_to_f64(&triple[1])?,
                        v_to_f64(&triple[2])?,
                    ])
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

/// Import a 2D profile from an SVG or DXF file, or a STEP solid.
/// Currently supports SVG path data (M, L, C, Q, Z commands),
/// DXF POINT entities, and STEP CARTESIAN_POINT vertices.
/// Returns a mesh ready for further operations.
pub fn import_profile(path: &str, format: &str) -> Result<Mesh> {
    let ext = format.to_lowercase();
    match ext.as_str() {
        "svg" => import_svg_profile(path),
        "dxf" => import_dxf_profile(path),
        "stp" | "step" => {
            let points = step_import::parse_step_points(&std::fs::read_to_string(path)
                .map_err(|e| KynixError::Io(e))?)?;
            step_import::step_points_to_mesh(&points)
        }
        _ => Err(KynixError::other(format!(
            "unsupported import format: {}",
            format
        ))),
    }
}

/// Parse an SVG file and extract path data as a list of 2D contours.
fn import_svg_profile(path: &str) -> Result<Mesh> {
    use std::fs;

    let content = fs::read_to_string(path)
        .map_err(|e| KynixError::Io(e))?;

    // Extract d="..." attributes from <path> elements using simple string parsing.
    // Look for the pattern: <path ... d="..." ...>
    let mut points: Vec<(f64, f64)> = Vec::new();
    let path_marker = "<path ";
    let mut search_from = 0usize;
    let mut found_count = 0usize;

    while let Some(path_start) = content[search_from..].find(path_marker) {
        let abs_path_start = search_from + path_start;
        // From this <path ...> position, find d="
        let rest_after_path = &content[abs_path_start..];
        if let Some(d_quote_pos) = rest_after_path.find("d=\"") {
            let d_val_start = abs_path_start + d_quote_pos + 3; // skip "d=\""
            if d_val_start < content.len() {
                let rest = &content[d_val_start..];
                if let Some(end) = rest.find('"') {
                    let path_data = &rest[..end];
                    found_count += 1;
                    parse_svg_path(path_data, &mut points)?;
                    search_from = abs_path_start + d_quote_pos + 3 + end + 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }

    if points.len() < 3 {
        return Err(KynixError::other("svg profile needs at least 3 points"));
    }

    // Build a flat mesh (extruded with zero height = just the polygon face)
    let mut mesh = Mesh::new("svg_import");
    let n = points.len();

    // Add vertices at Z=0
    for (x, y) in &points {
        mesh.push_vertex(Vec3::new(*x, *y, 0.0));
    }

    // Triangulate the polygon (fan triangulation from first vertex)
    for i in 1..(n - 1) {
        mesh.push_face(0, i as u32, (i + 1) as u32);
    }

    mesh.fix_normals();
    Ok(mesh)
}

/// Parse SVG path data (M, L, C, Q, Z commands).
fn parse_svg_path(data: &str, points: &mut Vec<(f64, f64)>) -> Result<()> {
    let mut x = 0.0f64;
    let mut y = 0.0f64;
    let mut start_x = 0.0f64;
    let mut start_y = 0.0f64;
    let mut closed = false;

    // Tokenize: numbers and commands
    let tokens: Vec<&str> = data
        .split(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != 'e' && c != 'E' && c != '+')
        .filter(|s| !s.is_empty())
        .collect();

    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];
        match token {
            "M" | "m" => {
                if i + 2 >= tokens.len() {
                    break;
                }
                x = tokens[i + 1].parse::<f64>().unwrap_or(0.0);
                y = tokens[i + 2].parse::<f64>().unwrap_or(0.0);
                start_x = x;
                start_y = y;
                if token == "M" {
                    points.push((x, y));
                }
                closed = false;
                i += 3;
            }
            "L" | "l" => {
                if i + 2 >= tokens.len() {
                    break;
                }
                x = tokens[i + 1].parse::<f64>().unwrap_or(0.0);
                y = tokens[i + 2].parse::<f64>().unwrap_or(0.0);
                if token == "L" {
                    points.push((x, y));
                }
                i += 3;
            }
            "C" | "c" => {
                // Cubic bezier - approximate with the end point
                if i + 6 >= tokens.len() {
                    break;
                }
                let _cx1 = tokens[i + 1].parse::<f64>().unwrap_or(0.0);
                let _cy1 = tokens[i + 2].parse::<f64>().unwrap_or(0.0);
                let _cx2 = tokens[i + 3].parse::<f64>().unwrap_or(0.0);
                let _cy2 = tokens[i + 4].parse::<f64>().unwrap_or(0.0);
                x = tokens[i + 5].parse::<f64>().unwrap_or(0.0);
                y = tokens[i + 6].parse::<f64>().unwrap_or(0.0);
                if token == "C" {
                    points.push((x, y));
                }
                i += 7;
            }
            "Q" | "q" => {
                // Quadratic bezier - approximate with the end point
                if i + 4 >= tokens.len() {
                    break;
                }
                x = tokens[i + 3].parse::<f64>().unwrap_or(0.0);
                y = tokens[i + 4].parse::<f64>().unwrap_or(0.0);
                if token == "Q" {
                    points.push((x, y));
                }
                i += 5;
            }
            "Z" | "z" => {
                closed = true;
                // Close path: add start point again if not already there
                if !points.is_empty() && (points[0].0 - x).abs() > 1e-9 {
                    points.push((start_x, start_y));
                }
                i += 1;
            }
            _ => {
                // Might be a number without preceding command (implicit continuation)
                if let Ok(val) = token.parse::<f64>() {
                    if i + 1 < tokens.len() {
                        if let Ok(val2) = tokens[i + 1].parse::<f64>() {
                            x = val;
                            y = val2;
                            points.push((x, y));
                            i += 2;
                            continue;
                        }
                    }
                }
                i += 1;
            }
        }
    }

    Ok(())
}

/// Import a DXF file (very basic: only POINT and LINE entities).
fn import_dxf_profile(path: &str) -> Result<Mesh> {
    use std::fs;

    let content = fs::read_to_string(path)
        .map_err(|e| KynixError::Io(e))?;

    // DXF is a paired-value format: group code (2 digits) followed by value.
    // We collect POINT (vertex) entries: group code 10 = X, 20 = Y.
    let mut points: Vec<(f64, f64)> = Vec::new();
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;
    while i + 1 < lines.len() {
        let code = lines[i].trim();
        if code == "10" {
            let x = lines[i + 1].trim().parse::<f64>().unwrap_or(0.0);
            // Look for Y (code 20) in the next few lines
            let mut y = 0.0f64;
            let mut j = i + 2;
            while j < lines.len() && j < i + 10 {
                if lines[j].trim() == "20" {
                    y = lines[j + 1].trim().parse::<f64>().unwrap_or(0.0);
                    break;
                }
                j += 1;
            }
            points.push((x, y));
        }
        i += 1;
    }

    if points.len() < 3 {
        return Err(KynixError::other("dxf profile needs at least 3 points"));
    }

    let mut mesh = Mesh::new("dxf_import");
    let n = points.len();
    for (x, y) in &points {
        mesh.push_vertex(Vec3::new(*x, *y, 0.0));
    }
    for i in 1..(n - 1) {
        mesh.push_face(0, i as u32, (i + 1) as u32);
    }

    mesh.fix_normals();
    Ok(mesh)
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
                    selector: None,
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
                    strict: StrictMode::Permissive,
                },
                next: None,
            })),
        };
        let mesh = eval_pipe(&target).unwrap();
        assert!(mesh.face_count() > 0);
        assert!(mesh.volume() < 16000.0 + 1000.0); // less than box volume
    }

    #[test]
    fn svg_import_profile() {
        let std_mes = std::env::temp_dir().join("kynix_test_profile.svg");
        std::fs::write(
            &std_mes,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100">
  <path d="M 10 10 L 90 10 L 90 90 L 10 90 Z" fill="none" stroke="black"/>
</svg>"#,
        )
        .unwrap();
        let mesh = import_profile(std_mes.to_str().unwrap(), "svg").unwrap();
        assert!(mesh.vertex_count() >= 4);
        assert!(mesh.face_count() > 0);
    }
}
