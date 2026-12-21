//! Kynix3D MCP (Model Context Protocol) server — stdio transport.
//!
//! Implements the minimal MCP surface: initialize, listTools, callTool.
//! One stdio connection = one in-memory Kynix3D scene session.
//!
//! Tools exposed (mirroring the CLI):
//!   kynix_create, kynix_add, kynix_subtract, kynix_union, kynix_intersect,
//!   kynix_move, kynix_rotate, kynix_scale, kynix_delete, kynix_rename,
//!   kynix_color, kynix_list, kynix_info, kynix_check, kynix_export,
//!   kynix_preview, kynix_undo, kynix_redo,
//!   kynix_pipe, kynix_clearance, kynix_section, kynix_features, kynix_lint

use kynix3d_core::errors::{KynixError, Result};
use kynix3d_core::export::{self, Format};
use kynix3d_core::math::Vec3;
use kynix3d_core::mesh::Mesh;
use kynix3d_core::pipe::{eval_pipe, PipeNode};
use kynix3d_core::primitives::{Primitive, PrimitiveParams};
use kynix3d_core::query::{clearance, features, lint, section, SectionSpec};
use kynix3d_core::scene::{Operation, Scene, SCENE_FILE};
use kynix3d_core::validate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, BufRead, Write};

// ── JSON-RPC envelope ───────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: String,
    id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

// ── MCP session state ───────────────────────────────────────────────────────

struct Session {
    scene: Option<Scene>,
    scene_path: Option<std::path::PathBuf>,
    working_dir: std::path::PathBuf,
}

impl Session {
    fn new() -> Self {
        Self {
            scene: None,
            scene_path: None,
            working_dir: std::env::current_dir().unwrap_or_default(),
        }
    }

    fn ensure_scene(&mut self) -> Result<&mut Scene> {
        if self.scene.is_none() {
            let mut scene = Scene::new("session", "mesh");
            scene.apply(Operation::Add {
                name: "ground".to_string(),
                primitive: "box".to_string(),
                params: serde_json::json!({"size": [1.0, 1.0, 0.01]}),
                color: None,
            });
            self.scene = Some(scene);
        }
        Ok(self.scene.as_mut().unwrap())
    }
}

// ── Tool result helpers ─────────────────────────────────────────────────────

fn ok_result(data: Value) -> Value {
    serde_json::json!({ "ok": true, "result": data })
}

fn err_result(code: &str, message: String) -> Value {
    serde_json::json!({ "ok": false, "error": { "code": code, "message": message } })
}

// ── Tool implementations ────────────────────────────────────────────────────

fn tool_create(args: &Value, sess: &mut Session) -> Result<Value> {
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("session");
    let backend = args
        .get("backend")
        .and_then(|v| v.as_str())
        .unwrap_or("mesh");
    let dir = args
        .get("dir")
        .and_then(|v| v.as_str())
        .map(|s| std::path::PathBuf::from(s))
        .unwrap_or_else(|| sess.working_dir.clone());

    let project_dir = dir.join(name);
    std::fs::create_dir_all(&project_dir)?;
    let scene_path = project_dir.join(SCENE_FILE);
    let mut scene = Scene::new(name, backend);
    scene.save(&scene_path)?;
    sess.scene = Some(scene);
    sess.scene_path = Some(scene_path.clone());

    Ok(ok_result(serde_json::json!({
        "name": name,
        "project_dir": project_dir.display().to_string(),
        "scene_file": scene_path.display().to_string(),
    })))
}

fn tool_add(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let primitive = args
        .get("primitive")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'primitive'"))?;
    let color = args
        .get("color")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let mut pp = PrimitiveParams {
        primitive: match primitive {
            "cube" | "box" => Primitive::Box,
            "cylinder" => Primitive::Cylinder,
            "sphere" => Primitive::Sphere,
            "cone" => Primitive::Cone,
            "torus" => Primitive::Torus,
            "wedge" => Primitive::Wedge,
            "pipe" => Primitive::Pipe,
            "polygon" | "extrude_polygon" => Primitive::ExtrudePolygon,
            "revolve" => Primitive::Revolve,
            _ => {
                return Err(KynixError::UnknownPrimitive {
                    primitive: primitive.to_string(),
                })
            }
        },
        at: args
            .get("at")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok())
            .map(Vec3::from),
        axis: args
            .get("axis")
            .and_then(|v| v.as_str().map(|s| s.to_string())),
        size: args
            .get("size")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok()),
        radius: args.get("radius").and_then(|v| v.as_f64()),
        height: args.get("height").and_then(|v| v.as_f64()),
        radius_bottom: args.get("radius_bottom").and_then(|v| v.as_f64()),
        radius_top: args.get("radius_top").and_then(|v| v.as_f64()),
        major_radius: args.get("major_radius").and_then(|v| v.as_f64()),
        minor_radius: args.get("minor_radius").and_then(|v| v.as_f64()),
        outer_radius: args.get("outer_radius").and_then(|v| v.as_f64()),
        inner_radius: args.get("inner_radius").and_then(|v| v.as_f64()),
        segments: args
            .get("segments")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize),
        subdivisions: args
            .get("subdivisions")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32),
        length: args.get("length").and_then(|v| v.as_f64()),
        width: args.get("width").and_then(|v| v.as_f64()),
        points: args
            .get("points")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok()),
        angle: args.get("angle").and_then(|v| v.as_f64()),
        pitch: args.get("pitch").and_then(|v| v.as_f64()),
        thread_height: args.get("thread_height").and_then(|v| v.as_f64()),
        profile: args
            .get("profile")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok()),
        path: args
            .get("path")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 3]>>(v.clone()).ok()),
        count: args.get("count").and_then(|v| v.as_u64()).map(|v| v as usize),
        spacing: args.get("spacing").and_then(|v| v.as_f64()),
        direction: args
            .get("direction")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok()),
        text: args.get("text").and_then(|v| v.as_str().map(|s| s.to_string())),
        font_size: args.get("font_size").and_then(|v| v.as_f64()),
    };

    let mesh = pp.build()?;
    scene.apply(Operation::Add {
        name: name.to_string(),
        primitive: primitive.to_string(),
        params: serde_json::to_value(&pp)?,
        color,
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(serde_json::json!({
        "name": name,
        "primitive": primitive,
        "vertex_count": mesh.vertex_count(),
        "face_count": mesh.face_count(),
    })))
}

fn tool_boolean(args: &Value, sess: &mut Session, op: &str) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let target = args
        .get("target")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'target'"))?;
    let tool = args
        .get("tool")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'tool'"))?;

    if !scene.has_part(target) || !scene.has_part(tool) {
        return Err(KynixError::UnknownPart {
            name: if !scene.has_part(target) {
                target.to_string()
            } else {
                tool.to_string()
            },
            available: scene.part_names().join(", "),
        });
    }

    // Build meshes for both parts
    let part_names = scene.part_names();
    let mut meshes = Vec::new();
    for pname in &part_names {
        let pd = &scene.parts[pname];
        let params: Value = pd.params.clone();
        let prim = pd.primitive.clone();
        let mesh = build_mesh_from_params(&prim, &params)?;
        meshes.push((pname.clone(), mesh));
    }

    let target_mesh = meshes.iter().find(|(n, _)| n == target).unwrap().1.clone();
    let tool_mesh = meshes.iter().find(|(n, _)| n == tool).unwrap().1.clone();

    let result_mesh = match op {
        "subtract" => kynix3d_core::boolean::cut(&target_mesh, &tool_mesh)?,
        "union" => kynix3d_core::boolean::union(&target_mesh, &tool_mesh)?,
        "intersect" => kynix3d_core::boolean::intersect(&target_mesh, &tool_mesh)?,
        _ => return Err(KynixError::other("unknown boolean op")),
    };

    let result_name = format!("{}_{}", target, op);
    scene.apply(Operation::Add {
        name: result_name.clone(),
        primitive: "boolean".to_string(),
        params: serde_json::json!({"op": op, "target": target, "tool": tool}),
        color: None,
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(serde_json::json!({
        "op": op,
        "target": target,
        "tool": tool,
        "result_name": result_name,
        "vertex_count": result_mesh.vertex_count(),
        "face_count": result_mesh.face_count(),
    })))
}

fn tool_move(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let by = args
        .get("by")
        .and_then(|v| Some(serde_json::from_value::<[f64; 3]>(v.clone()).ok()))
        .flatten()
        .ok_or_else(|| KynixError::other("missing or invalid 'by' [x,y,z]"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    scene.apply(Operation::Move {
        name: name.to_string(),
        by: [by[0], by[1], by[2]],
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(serde_json::json!({ "name": name, "by": by })))
}

fn tool_rotate(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let deg = args
        .get("deg")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| KynixError::other("missing 'deg'"))?;
    let axis_str = args
        .get("axis")
        .and_then(|v| v.as_str())
        .unwrap_or("Z")
        .to_string();

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    let axis_clone = axis_str.clone();
    scene.apply(Operation::Rotate {
        name: name.to_string(),
        deg,
        axis: Some(axis_str),
        pivot: None,
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(
        serde_json::json!({ "name": name, "deg": deg, "axis": axis_clone }),
    ))
}

fn tool_scale(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let factor = args
        .get("factor")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| KynixError::other("missing 'factor'"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    scene.apply(Operation::Scale {
        name: name.to_string(),
        factor,
        pivot: None,
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(
        serde_json::json!({ "name": name, "factor": factor }),
    ))
}

fn tool_delete(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    scene.apply(Operation::Delete {
        name: name.to_string(),
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(serde_json::json!({ "name": name })))
}

fn tool_rename(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let old = args
        .get("old")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'old'"))?;
    let new = args
        .get("new")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'new'"))?;

    scene.apply(Operation::Rename {
        old: old.to_string(),
        new: new.to_string(),
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(serde_json::json!({ "old": old, "new": new })))
}

fn tool_color(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let color = args
        .get("color")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'color'"))?;

    scene.apply(Operation::Color {
        name: name.to_string(),
        color: Some(color.to_string()),
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }

    Ok(ok_result(
        serde_json::json!({ "name": name, "color": color }),
    ))
}

fn tool_list(_args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let names = scene.part_names();
    Ok(ok_result(serde_json::json!({
        "parts": names,
        "scene_revision": scene.revision,
    })))
}

fn tool_info(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    let pd = &scene.parts[name];
    Ok(ok_result(serde_json::json!({
        "name": pd.name,
        "primitive": pd.primitive,
        "params": pd.params,
        "color": pd.color,
    })))
}

fn tool_check(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let strict = args
        .get("strict")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let meshes = build_all_scene_meshes(scene)?;
    let report = validate::validate_model(&scene.name, &meshes, strict);

    Ok(ok_result(serde_json::to_value(&report)?))
}

fn tool_export(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let output = args
        .get("output")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'output'"))?;
    let format = args
        .get("format")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let fused = args.get("fused").and_then(|v| v.as_bool()).unwrap_or(false);

    let meshes = build_all_scene_meshes(scene)?;
    let path = std::path::Path::new(output);

    let fmt = if let Some(f) = format {
        Format::from_str(&f).ok_or_else(|| KynixError::other(format!("unknown format: {}", f)))?
    } else {
        Format::from_path(path)
            .ok_or_else(|| KynixError::other("cannot determine format from extension"))?
    };

    if fused && meshes.len() > 1 {
        let mut combined = meshes[0].1.clone();
        for (_, m) in &meshes[1..] {
            combined = kynix3d_core::boolean::union(&combined, m)?;
        }
        export::export_assembly(&[("fused".to_string(), combined)], path, fmt)?;
    } else {
        export::export_assembly(&meshes, path, fmt)?;
    }

    let fmt_str = match fmt {
        Format::Stl => "stl",
        Format::Obj => "obj",
        Format::Glb => "glb",
        Format::Ply => "ply",
        Format::Step => "step",
        Format::Usdz => "usdz",
        Format::ThreeMf => "3mf",
        Format::Fbx => "fbx",
    };

    Ok(ok_result(serde_json::json!({
        "output": output,
        "format": fmt_str,
    })))
}

fn tool_preview(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let output = args
        .get("output")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'output'"))?;
    let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(800) as u32;
    let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(600) as u32;

    let meshes = build_all_scene_meshes(scene)?;
    if meshes.is_empty() {
        return Err(KynixError::NothingToRender);
    }

    use kynix3d_core::rasterizer::{self, Camera, RenderMesh};

    let rmeshes: Vec<RenderMesh> = meshes
        .iter()
        .map(|(name, m)| RenderMesh::from_mesh(m, Vec3::new(100.0, 150.0, 200.0)))
        .collect();

    let camera = Camera::default();
    let img = rasterizer::render_scene(
        &rmeshes,
        width,
        height,
        &camera,
        2,
        Vec3::new(255.0, 255.0, 255.0),
        true,
        true,
        false,
    )?;

    let img_buffer = image::RgbaImage::from_raw(img.width, img.height, img.pixels.clone())
        .ok_or_else(|| KynixError::other("failed to create image buffer"))?;
    img_buffer.save(output)?;

    Ok(ok_result(serde_json::json!({
        "output": output,
        "width": width,
        "height": height,
    })))
}

fn tool_undo(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    if scene.undo() {
        if let Some(path) = scene_path {
            scene.save(&path)?;
        }
        Ok(ok_result(serde_json::json!({ "undone": true })))
    } else {
        Ok(ok_result(
            serde_json::json!({ "undone": false, "message": "nothing to undo" }),
        ))
    }
}

fn tool_redo(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    if scene.redo() {
        if let Some(path) = scene_path {
            scene.save(&path)?;
        }
        Ok(ok_result(serde_json::json!({ "redone": true })))
    } else {
        Ok(ok_result(
            serde_json::json!({ "redone": false, "message": "nothing to redo" }),
        ))
    }
}

fn tool_chamfer(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let distance = args.get("distance").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let angle = args.get("angle").and_then(|v| v.as_f64()).unwrap_or(30.0);
    let count = scene.parts.len();
    scene.apply(Operation::Chamfer { distance, angle });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }
    Ok(ok_result(
        serde_json::json!({ "operation": "chamfer", "affected_parts": count, "distance": distance, "angle": angle }),
    ))
}

fn tool_bevel(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(1.0);
    let angle = args.get("angle").and_then(|v| v.as_f64()).unwrap_or(30.0);
    let segments = args.get("segments").and_then(|v| v.as_u64()).unwrap_or(3) as usize;
    let count = scene.parts.len();
    scene.apply(Operation::Bevel {
        radius,
        angle,
        segments,
    });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }
    Ok(ok_result(
        serde_json::json!({ "operation": "bevel", "affected_parts": count, "radius": radius, "angle": angle, "segments": segments }),
    ))
}

fn tool_shell(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let thickness = args
        .get("thickness")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let count = scene.parts.len();
    scene.apply(Operation::Shell { thickness });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }
    Ok(ok_result(
        serde_json::json!({ "operation": "shell", "affected_parts": count, "thickness": thickness }),
    ))
}

fn tool_subdivide(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene_path = sess.scene_path.clone();
    let scene = sess.ensure_scene()?;
    let iterations = args.get("iterations").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
    let count = scene.parts.len();
    scene.apply(Operation::Subdivide { iterations });
    if let Some(path) = scene_path {
        scene.save(&path)?;
    }
    Ok(ok_result(
        serde_json::json!({ "operation": "subdivide", "affected_parts": count, "iterations": iterations }),
    ))
}

fn tool_pipe(args: &Value, _sess: &mut Session) -> Result<Value> {
    let pipe_json = args
        .get("pipe")
        .ok_or_else(|| KynixError::other("missing 'pipe'"))?;
    let node: PipeNode = serde_json::from_value(pipe_json.clone())
        .map_err(|e| KynixError::other(format!("invalid pipe: {}", e)))?;
    let mesh = eval_pipe(&node)?;
    Ok(ok_result(serde_json::json!({
        "vertex_count": mesh.vertex_count(),
        "face_count": mesh.face_count(),
        "volume_mm3": mesh.volume(),
        "area_mm2": mesh.area(),
        "watertight": mesh.is_watertight(),
        "winding_consistent": mesh.is_winding_consistent(),
    })))
}

fn tool_clearance(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let part_a = args
        .get("part_a")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'part_a'"))?;
    let part_b = args
        .get("part_b")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'part_b'"))?;

    if !scene.has_part(part_a) || !scene.has_part(part_b) {
        return Err(KynixError::UnknownPart {
            name: if !scene.has_part(part_a) {
                part_a.to_string()
            } else {
                part_b.to_string()
            },
            available: scene.part_names().join(", "),
        });
    }

    let meshes = build_all_scene_meshes(scene)?;
    let mesh_a = meshes.iter().find(|(n, _)| n == part_a).unwrap().1.clone();
    let mesh_b = meshes.iter().find(|(n, _)| n == part_b).unwrap().1.clone();

    let report = clearance(&mesh_a, &mesh_b)?;
    Ok(ok_result(serde_json::to_value(&report)?))
}

fn tool_section(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;
    let axis = args.get("axis").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
    let value = args
        .get("value")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| KynixError::other("missing 'value'"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    let meshes = build_all_scene_meshes(scene)?;
    let mesh = meshes.iter().find(|(n, _)| n == name).unwrap().1.clone();

    let result = section(&mesh, SectionSpec { axis, value })?;
    Ok(ok_result(serde_json::to_value(&result)?))
}

fn tool_features(args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| KynixError::other("missing 'name'"))?;

    if !scene.has_part(name) {
        return Err(KynixError::UnknownPart {
            name: name.to_string(),
            available: scene.part_names().join(", "),
        });
    }

    let meshes = build_all_scene_meshes(scene)?;
    let mesh = meshes.iter().find(|(n, _)| n == name).unwrap().1.clone();

    let result = features(&mesh, name)?;
    Ok(ok_result(serde_json::to_value(&result)?))
}

fn tool_lint(_args: &Value, sess: &mut Session) -> Result<Value> {
    let scene = sess.ensure_scene()?;
    let meshes = build_all_scene_meshes(scene)?;
    let reports = lint(&meshes)?;
    Ok(ok_result(serde_json::to_value(&reports)?))
}

// ── Helpers ─────────────────────────────────────────────────────────────────

fn build_mesh_from_params(primitive: &str, params: &Value) -> Result<Mesh> {
    use kynix3d_core::primitives::{Primitive, PrimitiveParams};

    let prim = match primitive {
        "cube" | "box" => Primitive::Box,
        "cylinder" => Primitive::Cylinder,
        "sphere" => Primitive::Sphere,
        "cone" => Primitive::Cone,
        "torus" => Primitive::Torus,
        "wedge" => Primitive::Wedge,
        "pipe" => Primitive::Pipe,
        "polygon" | "extrude_polygon" => Primitive::ExtrudePolygon,
        "revolve" => Primitive::Revolve,
        _ => {
            return Err(KynixError::UnknownPrimitive {
                primitive: primitive.to_string(),
            })
        }
    };

    let pp = PrimitiveParams {
        primitive: prim,
        at: params
            .get("at")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok())
            .map(Vec3::from),
        axis: params
            .get("axis")
            .and_then(|v| v.as_str().map(|s| s.to_string())),
        size: params
            .get("size")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok()),
        radius: params.get("radius").and_then(|v| v.as_f64()),
        height: params.get("height").and_then(|v| v.as_f64()),
        radius_bottom: params.get("radius_bottom").and_then(|v| v.as_f64()),
        radius_top: params.get("radius_top").and_then(|v| v.as_f64()),
        major_radius: params.get("major_radius").and_then(|v| v.as_f64()),
        minor_radius: params.get("minor_radius").and_then(|v| v.as_f64()),
        outer_radius: params.get("outer_radius").and_then(|v| v.as_f64()),
        inner_radius: params.get("inner_radius").and_then(|v| v.as_f64()),
        segments: params
            .get("segments")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize),
        subdivisions: params
            .get("subdivisions")
            .and_then(|v| v.as_u64())
            .map(|v| v as u32),
        length: params.get("length").and_then(|v| v.as_f64()),
        width: params.get("width").and_then(|v| v.as_f64()),
        points: params
            .get("points")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok()),
        angle: params.get("angle").and_then(|v| v.as_f64()),
        pitch: params.get("pitch").and_then(|v| v.as_f64()),
        thread_height: params.get("thread_height").and_then(|v| v.as_f64()),
        profile: params
            .get("profile")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok()),
        path: params
            .get("path")
            .and_then(|v| serde_json::from_value::<Vec<[f64; 3]>>(v.clone()).ok()),
        count: params.get("count").and_then(|v| v.as_u64()).map(|v| v as usize),
        spacing: params.get("spacing").and_then(|v| v.as_f64()),
        direction: params
            .get("direction")
            .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok()),
        text: params.get("text").and_then(|v| v.as_str().map(|s| s.to_string())),
        font_size: params.get("font_size").and_then(|v| v.as_f64()),
    };

    pp.build()
}

fn build_all_scene_meshes(scene: &Scene) -> Result<Vec<(String, Mesh)>> {
    scene.build_meshes()
}

// ── JSON-RPC dispatch ───────────────────────────────────────────────────────

fn handle_request(line: &str, sess: &mut Session) -> Value {
    let req: JsonRpcRequest = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => return jsonrpc_error(None, -32700, format!("parse error: {}", e)),
    };

    let id = req.id.clone();
    let is_notification = id.is_none();

    let result = match req.method.as_str() {
        "initialize" => handle_initialize(&req.params),
        "initialized" => {
            if is_notification {
                return Value::Null;
            }
            ok_result(serde_json::json!({}))
        }
        "tools/list" => handle_tools_list(),
        "tools/call" => handle_tools_call(&req.params, sess),
        _ => jsonrpc_error(
            id.clone(),
            -32601,
            format!("method not found: {}", req.method),
        ),
    };

    if is_notification {
        Value::Null
    } else {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": result,
        })
    }
}

fn handle_initialize(_params: &Value) -> Value {
    serde_json::json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "kynix3d-mcp",
            "version": "0.3.0"
        }
    })
}

fn handle_tools_list() -> Value {
    serde_json::json!({
        "tools": [
            { "name": "kynix_create", "description": "Create a new Kynix3D scene project", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "backend": { "type": "string" }, "dir": { "type": "string" } }, "required": [] } },
            { "name": "kynix_add", "description": "Add a primitive part to the scene", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "primitive": { "type": "string" }, "size": { "type": "array" }, "at": { "type": "array" }, "radius": { "type": "number" }, "height": { "type": "number" }, "color": { "type": "string" } }, "required": ["name", "primitive"] } },
            { "name": "kynix_subtract", "description": "Boolean cut: target - tool", "inputSchema": { "type": "object", "properties": { "target": { "type": "string" }, "tool": { "type": "string" } }, "required": ["target", "tool"] } },
            { "name": "kynix_union", "description": "Boolean union: target + tool", "inputSchema": { "type": "object", "properties": { "target": { "type": "string" }, "tool": { "type": "string" } }, "required": ["target", "tool"] } },
            { "name": "kynix_intersect", "description": "Boolean intersect: target & tool", "inputSchema": { "type": "object", "properties": { "target": { "type": "string" }, "tool": { "type": "string" } }, "required": ["target", "tool"] } },
            { "name": "kynix_move", "description": "Move a part by [x,y,z]", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "by": { "type": "array" } }, "required": ["name", "by"] } },
            { "name": "kynix_rotate", "description": "Rotate a part around an axis", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "deg": { "type": "number" }, "axis": { "type": "string" } }, "required": ["name", "deg"] } },
            { "name": "kynix_scale", "description": "Scale a part by a factor", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "factor": { "type": "number" } }, "required": ["name", "factor"] } },
            { "name": "kynix_delete", "description": "Delete a part", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] } },
            { "name": "kynix_rename", "description": "Rename a part", "inputSchema": { "type": "object", "properties": { "old": { "type": "string" }, "new": { "type": "string" } }, "required": ["old", "new"] } },
            { "name": "kynix_color", "description": "Set part color", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "color": { "type": "string" } }, "required": ["name", "color"] } },
            { "name": "kynix_list", "description": "List parts in the scene", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "kynix_info", "description": "Show info for a part", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] } },
            { "name": "kynix_check", "description": "Validate the scene", "inputSchema": { "type": "object", "properties": { "strict": { "type": "boolean" } } } },
            { "name": "kynix_export", "description": "Export scene to STL/OBJ/GLB", "inputSchema": { "type": "object", "properties": { "output": { "type": "string" }, "format": { "type": "string" }, "fused": { "type": "boolean" } }, "required": ["output"] } },
            { "name": "kynix_preview", "description": "Render scene to PNG preview", "inputSchema": { "type": "object", "properties": { "output": { "type": "string" }, "width": { "type": "number" }, "height": { "type": "number" } }, "required": ["output"] } },
            { "name": "kynix_undo", "description": "Undo last operation", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "kynix_redo", "description": "Redo last undone operation", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "kynix_pipe", "description": "Evaluate a Sculta-Pipe expression", "inputSchema": { "type": "object", "properties": { "pipe": { "type": "object" } }, "required": ["pipe"] } },
            { "name": "kynix_clearance", "description": "Compute clearance between two parts", "inputSchema": { "type": "object", "properties": { "part_a": { "type": "string" }, "part_b": { "type": "string" } }, "required": ["part_a", "part_b"] } },
            { "name": "kynix_section", "description": "Compute 2D cross-section of a part", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" }, "axis": { "type": "number" }, "value": { "type": "number" } }, "required": ["name", "value"] } },
            { "name": "kynix_features", "description": "Extract geometric features of a part", "inputSchema": { "type": "object", "properties": { "name": { "type": "string" } }, "required": ["name"] } },
            { "name": "kynix_lint", "description": "Run craftsmanship lint on scene", "inputSchema": { "type": "object", "properties": {} } },
            { "name": "kynix_chamfer", "description": "Chamfer edges of parts", "inputSchema": { "type": "object", "properties": { "distance": { "type": "number" }, "angle": { "type": "number" } } } },
            { "name": "kynix_bevel", "description": "Bevel (fillet) edges of parts", "inputSchema": { "type": "object", "properties": { "radius": { "type": "number" }, "angle": { "type": "number" }, "segments": { "type": "number" } } } },
            { "name": "kynix_shell", "description": "Shell / solidify parts", "inputSchema": { "type": "object", "properties": { "thickness": { "type": "number" } } } },
            { "name": "kynix_subdivide", "description": "Catmull-Clark subdivide parts", "inputSchema": { "type": "object", "properties": { "iterations": { "type": "number" } } } },
        ]
    })
}

fn handle_tools_call(params: &Value, sess: &mut Session) -> Value {
    let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or(serde_json::json!({}));

    let result = match name {
        "kynix_create" => tool_create(&args, sess),
        "kynix_add" => tool_add(&args, sess),
        "kynix_subtract" => tool_boolean(&args, sess, "subtract"),
        "kynix_union" => tool_boolean(&args, sess, "union"),
        "kynix_intersect" => tool_boolean(&args, sess, "intersect"),
        "kynix_move" => tool_move(&args, sess),
        "kynix_rotate" => tool_rotate(&args, sess),
        "kynix_scale" => tool_scale(&args, sess),
        "kynix_delete" => tool_delete(&args, sess),
        "kynix_rename" => tool_rename(&args, sess),
        "kynix_color" => tool_color(&args, sess),
        "kynix_list" => tool_list(&args, sess),
        "kynix_info" => tool_info(&args, sess),
        "kynix_check" => tool_check(&args, sess),
        "kynix_export" => tool_export(&args, sess),
        "kynix_preview" => tool_preview(&args, sess),
        "kynix_undo" => tool_undo(&args, sess),
        "kynix_redo" => tool_redo(&args, sess),
        "kynix_pipe" => tool_pipe(&args, sess),
        "kynix_clearance" => tool_clearance(&args, sess),
        "kynix_section" => tool_section(&args, sess),
        "kynix_features" => tool_features(&args, sess),
        "kynix_lint" => tool_lint(&args, sess),
        "kynix_chamfer" => tool_chamfer(&args, sess),
        "kynix_bevel" => tool_bevel(&args, sess),
        "kynix_shell" => tool_shell(&args, sess),
        "kynix_subdivide" => tool_subdivide(&args, sess),
        _ => return jsonrpc_error(None, -32602, format!("unknown tool: {}", name)),
    };

    match result {
        Ok(v) => v,
        Err(e) => jsonrpc_error(None, -32603, e.to_string()),
    }
}

fn jsonrpc_error(id: Option<Value>, code: i32, message: String) -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

// ── Main ────────────────────────────────────────────────────────────────────

fn main() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut sess = Session::new();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let response = handle_request(trimmed, &mut sess);
        if response == Value::Null {
            continue;
        }
        writeln!(out, "{}", serde_json::to_string(&response)?)?;
        out.flush()?;
    }

    Ok(())
}
