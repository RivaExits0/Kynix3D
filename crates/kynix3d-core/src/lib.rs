//! Kynix3D core: pure-Rust headless 3D modeling kernel.
//!
//! Provides: mesh data structure, primitives, booleans, transforms,
//! z-buffer rasterizer, validation, and export (STL/GLB/OBJ).
//! Modeled after sculta's architecture: a compact declarative kernel
//! with no GPU, no heavy C dependencies, and a small static binary.

pub mod math;
pub mod mesh;
pub mod primitives;
pub mod boolean;
pub mod transform;
pub mod rasterizer;
pub mod validate;
pub mod export;
pub mod scene;
pub mod pipe;
pub mod bvh;
pub mod query;
pub mod modify;
pub mod errors;

pub use errors::KynixError;
pub use pipe::eval_pipe;
pub use query::{clearance, section, features, lint, ClearanceReport, SectionResult, PartFeatures, LintReport};
pub use rasterizer::{apply_ssao, contact_sheet, Camera, RenderMesh};
pub use modify::{chamfer, bevel, shell, subdivide_catmull_clark};
