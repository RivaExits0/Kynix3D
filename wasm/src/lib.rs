use kynix3d_core::export::Format;
use kynix3d_core::math::Vec3;
use kynix3d_core::mesh::{box_mesh, cone_mesh, cylinder_mesh, sphere_mesh, Mesh};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Debug, Deserialize)]
struct PrimitiveSpec {
    primitive: String,
    #[serde(default)]
    size: Option<[f64; 3]>,
    #[serde(default)]
    radius: Option<f64>,
    #[serde(default)]
    height: Option<f64>,
    #[serde(default)]
    segments: Option<usize>,
    #[serde(default)]
    subdivisions: Option<u32>,
    #[serde(default)]
    top_radius: Option<f64>,
}

#[derive(Serialize)]
struct ExportPayload {
    format: String,
    mesh: Mesh,
}

fn build(spec: PrimitiveSpec) -> Result<Mesh, String> {
    match spec.primitive.to_ascii_lowercase().as_str() {
        "box" | "cube" => {
            let s = spec.size.unwrap_or([1.0, 1.0, 1.0]);
            Ok(box_mesh(Vec3::new(s[0], s[1], s[2])))
        }
        "cylinder" => Ok(cylinder_mesh(
            spec.radius.unwrap_or(1.0),
            spec.height.unwrap_or(1.0),
            spec.segments.unwrap_or(32).max(3),
        )),
        "sphere" => Ok(sphere_mesh(
            spec.radius.unwrap_or(1.0),
            spec.subdivisions.unwrap_or(2),
        )),
        "cone" => Ok(cone_mesh(
            spec.radius.unwrap_or(1.0),
            spec.top_radius.unwrap_or(0.0),
            spec.height.unwrap_or(1.0),
            spec.segments.unwrap_or(32).max(3),
        )),
        other => Err(format!("unknown primitive: {other}")),
    }
}

/// Build a primitive from JSON and return the complete serialized mesh JSON.
#[wasm_bindgen]
pub fn build_mesh(spec_json: &str) -> Result<String, JsValue> {
    let spec: PrimitiveSpec =
        serde_json::from_str(spec_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let mesh = build(spec).map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&mesh).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Alias intended for UI primitive pickers.
#[wasm_bindgen]
pub fn primitive_mesh(spec_json: &str) -> Result<String, JsValue> {
    build_mesh(spec_json)
}

/// Validate and normalize a mesh JSON document, returning canonical JSON.
#[wasm_bindgen]
pub fn mesh_json(mesh_json: &str) -> Result<String, JsValue> {
    let mesh: Mesh =
        serde_json::from_str(mesh_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    serde_json::to_string(&mesh).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Produce a JSON export payload. The native core's file exporters can consume
/// the same Mesh; browsers can hand this payload to a Blob/download adapter.
#[wasm_bindgen]
pub fn export_mesh_json(mesh_json: &str, format: &str) -> Result<String, JsValue> {
    let mesh: Mesh =
        serde_json::from_str(mesh_json).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let _fmt =
        Format::from_str(format).ok_or_else(|| JsValue::from_str("unsupported export format"))?;
    let name = format.to_ascii_lowercase();
    serde_json::to_string(&ExportPayload { format: name, mesh })
        .map_err(|e| JsValue::from_str(&e.to_string()))
}
