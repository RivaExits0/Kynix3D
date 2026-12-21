//! Scene persistence: scene.json with an operation log for undo/redo.
//! The scene is the single source of truth. Every command reads scene.json,
//! applies a change, and writes it back.

use crate::errors::{KynixError, Result};
use crate::math::{Axis, Vec3};
use crate::mesh::Mesh;
use crate::primitives::{Primitive, PrimitiveParams};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const SCENE_VERSION: &str = "0.3.0";
pub const UNITS: &str = "mm";
pub const SCENE_FILE: &str = "scene.json";

/// Operation kinds in the scene log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum Operation {
    Add {
        name: String,
        primitive: String,
        params: serde_json::Value,
        color: Option<String>,
    },
    Subtract {
        target: String,
        tool: String,
    },
    Union {
        target: String,
        tool: String,
    },
    Intersect {
        target: String,
        tool: String,
    },
    Move {
        name: String,
        by: [f64; 3],
    },
    Rotate {
        name: String,
        deg: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        axis: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pivot: Option<[f64; 3]>,
    },
    Scale {
        name: String,
        factor: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        pivot: Option<[f64; 3]>,
    },
    Rename {
        old: String,
        new: String,
    },
    Duplicate {
        old: String,
        new: String,
    },
    Delete {
        name: String,
    },
    Color {
        name: String,
        color: Option<String>,
    },
    Keyframe {
        name: String,
        frame: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        loc: Option<[f64; 3]>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rot: Option<KeyframeRot>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scale: Option<f64>,
    },
    Chamfer {
        distance: f64,
        angle: f64,
    },
    Bevel {
        radius: f64,
        angle: f64,
        segments: usize,
    },
    Shell {
        thickness: f64,
    },
    Subdivide {
        iterations: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyframeRot {
    pub axis: String,
    pub deg: f64,
}

/// Stored description of one named part.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartDef {
    pub name: String,
    #[serde(default)]
    pub primitive: String,
    #[serde(default)]
    pub params: serde_json::Value,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub backend: Option<String>,
}

/// A scene project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub units: String,
    pub backend: String,
    pub version: String,
    pub revision: u32,
    pub parts: HashMap<String, PartDef>,
    pub operations: Vec<Operation>,
    pub history_index: usize,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            name: "project".to_string(),
            units: UNITS.to_string(),
            backend: "auto".to_string(),
            version: SCENE_VERSION.to_string(),
            revision: 0,
            parts: HashMap::new(),
            operations: Vec::new(),
            history_index: 0,
        }
    }
}

impl Scene {
    pub fn new(name: impl Into<String>, backend: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            backend: backend.into(),
            ..Default::default()
        }
    }

    /// Load a scene from a JSON file.
    pub fn load(path: &Path) -> Result<Scene> {
        if !path.is_file() {
            return Err(KynixError::SceneNotFound {
                path: path.display().to_string(),
            });
        }
        let content = std::fs::read_to_string(path)?;
        let mut scene: Scene =
            serde_json::from_str(&content).map_err(|e| KynixError::CorruptedScene {
                path: path.display().to_string(),
                reason: e.to_string(),
            })?;
        scene.history_index = scene.history_index.min(scene.operations.len());
        scene.rebuild_parts();
        Ok(scene)
    }

    /// Save a scene atomically (temp file + rename).
    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.rebuild_parts();
        self.revision += 1;
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, &json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Rebuild the parts dictionary from the operation log.
    pub fn rebuild_parts(&mut self) {
        let mut parts: HashMap<String, PartDef> = HashMap::new();
        for op in self.operations.iter().take(self.history_index) {
            match op {
                Operation::Add {
                    name,
                    primitive,
                    params,
                    color,
                } => {
                    parts.insert(
                        name.clone(),
                        PartDef {
                            name: name.clone(),
                            primitive: primitive.clone(),
                            params: params.clone(),
                            color: color.clone(),
                            backend: Some(self.backend.clone()),
                        },
                    );
                }
                Operation::Duplicate { old, new } => {
                    if let Some(pd) = parts.get(old) {
                        let mut np = pd.clone();
                        np.name = new.clone();
                        parts.insert(new.clone(), np);
                    }
                }
                Operation::Rename { old, new } => {
                    if let Some(mut pd) = parts.remove(old) {
                        pd.name = new.clone();
                        parts.insert(new.clone(), pd);
                    }
                }
                Operation::Delete { name } => {
                    parts.remove(name);
                }
                Operation::Color { name, color } => {
                    if let Some(pd) = parts.get_mut(name) {
                        pd.color = color.clone();
                    }
                }
                Operation::Subtract { tool, .. }
                | Operation::Union { tool, .. }
                | Operation::Intersect { tool, .. } => {
                    parts.remove(tool);
                }
                _ => {}
            }
        }
        self.parts = parts;
    }

    pub fn part_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.parts.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn has_part(&self, name: &str) -> bool {
        self.parts.contains_key(name)
    }

    /// Apply a new operation to the scene (truncates redo history).
    pub fn apply(&mut self, op: Operation) {
        // Truncate any redo history
        self.operations.truncate(self.history_index);
        self.operations.push(op);
        self.history_index += 1;
        self.rebuild_parts();
    }

    pub fn undo(&mut self) -> bool {
        if self.history_index > 0 {
            self.history_index -= 1;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.history_index < self.operations.len() {
            self.history_index += 1;
            true
        } else {
            false
        }
    }

    /// Build all active parametric parts and replay the operation log.
    pub fn build_meshes(&self) -> Result<Vec<(String, Mesh)>> {
        let mut meshes: HashMap<String, Mesh> = HashMap::new();
        for (name, pd) in &self.parts {
            let primitive = match pd.primitive.as_str() {
                "cube" | "box" => Primitive::Box,
                "cylinder" => Primitive::Cylinder,
                "sphere" => Primitive::Sphere,
                "cone" => Primitive::Cone,
                "torus" => Primitive::Torus,
                "wedge" => Primitive::Wedge,
                "pipe" => Primitive::Pipe,
                "polygon" | "extrude_polygon" => Primitive::ExtrudePolygon,
                "revolve" => Primitive::Revolve,
                other => {
                    return Err(KynixError::UnknownPrimitive {
                        primitive: other.to_string(),
                    })
                }
            };
            let mut raw_params = pd.params.clone();
            if let Some(obj) = raw_params.as_object_mut() {
                obj.insert("primitive".to_string(), serde_json::to_value(&primitive)?);
            }
            let params: PrimitiveParams = serde_json::from_value(raw_params)
                .map_err(|e| KynixError::other(format!("invalid params for {}: {}", name, e)))?;
            let mut mesh = params.build()?;
            mesh.name = name.clone();
            meshes.insert(name.clone(), mesh);
        }
        for op in self.operations.iter().take(self.history_index) {
            match op {
                Operation::Move { name, by } => {
                    if let Some(m) = meshes.get_mut(name) {
                        *m = crate::transform::translate(m, Vec3::from_array(*by));
                    }
                }
                Operation::Rotate {
                    name, deg, axis, ..
                } => {
                    if let Some(m) = meshes.get_mut(name) {
                        let a = axis
                            .as_deref()
                            .and_then(|s| Axis::from_str(s).ok())
                            .unwrap_or(Axis::Z);
                        *m = crate::transform::rotate(m, a, *deg);
                    }
                }
                Operation::Scale { name, factor, .. } => {
                    if let Some(m) = meshes.get_mut(name) {
                        *m = crate::transform::scale(m, *factor)?;
                    }
                }
                Operation::Chamfer { distance, angle } => {
                    for m in meshes.values_mut() {
                        *m = crate::modify::chamfer(m, *distance, *angle)?;
                    }
                }
                Operation::Bevel {
                    radius,
                    angle,
                    segments,
                } => {
                    for m in meshes.values_mut() {
                        *m = crate::modify::bevel(m, *radius, *angle, *segments)?;
                    }
                }
                Operation::Shell { thickness } => {
                    for m in meshes.values_mut() {
                        *m = crate::modify::shell(m, *thickness)?;
                    }
                }
                Operation::Subdivide { iterations } => {
                    for m in meshes.values_mut() {
                        *m = crate::modify::subdivide_catmull_clark(m, *iterations)?;
                    }
                }
                _ => {}
            }
        }
        let mut out: Vec<_> = meshes.into_iter().collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    #[test]
    fn scene_roundtrip() {
        let mut scene = Scene::new("test", "mesh");
        scene.apply(Operation::Add {
            name: "body".to_string(),
            primitive: "cube".to_string(),
            params: serde_json::json!({"size": [10.0, 10.0, 10.0]}),
            color: None,
        });
        assert_eq!(scene.history_index, 1);
        assert!(scene.has_part("body"));

        let tmp = NamedTempFile::with_suffix(".json").unwrap();
        scene.save(tmp.path()).unwrap();
        let loaded = Scene::load(tmp.path()).unwrap();
        assert_eq!(loaded.name, "test");
        assert!(loaded.has_part("body"));
        assert_eq!(loaded.revision, 1);
    }

    #[test]
    fn undo_redo() {
        let mut scene = Scene::new("test", "mesh");
        scene.apply(Operation::Add {
            name: "a".to_string(),
            primitive: "cube".to_string(),
            params: serde_json::json!({"size": [5.0, 5.0, 5.0]}),
            color: None,
        });
        scene.apply(Operation::Add {
            name: "b".to_string(),
            primitive: "cube".to_string(),
            params: serde_json::json!({"size": [10.0, 10.0, 10.0]}),
            color: None,
        });
        assert_eq!(scene.history_index, 2);
        assert!(scene.undo());
        assert_eq!(scene.history_index, 1);
        assert!(scene.redo());
        assert_eq!(scene.history_index, 2);
    }
}
