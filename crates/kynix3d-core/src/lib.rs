//! Kynix3D core: pure-Rust headless 3D modeling kernel.
//!
//! Provides: mesh data structure, primitives, booleans, transforms,
//! z-buffer rasterizer, validation, and export (STL/GLB/OBJ).
//! Modeled after sculta's architecture: a compact declarative kernel
//! with no GPU, no heavy C dependencies, and a small static binary.

pub mod boolean;
pub mod bvh;
pub mod errors;
pub mod export;
pub mod math;
pub mod mesh;
pub mod modify;
pub mod pipe;
pub mod primitives;
pub mod query;
pub mod rasterizer;
pub mod scene;
pub mod transform;
pub mod units;
pub mod validate;
pub mod step_import;

pub use errors::KynixError;
pub use modify::{bevel, chamfer, shell, subdivide_catmull_clark};
pub use pipe::eval_pipe;
pub use query::{
    clearance, features, lint, section, ClearanceReport, LintReport, PartFeatures, SectionResult,
};
pub use rasterizer::{apply_ssao, contact_sheet, Camera, RenderMesh};
pub use step_import::{import_step_file, parse_step_points, step_points_to_mesh};
