//! User-facing errors: short, actionable messages agents can fix on their own.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum KynixError {
    #[error("no part named {name:?}; available parts: {available}")]
    UnknownPart { name: String, available: String },

    #[error("duplicate part name {name:?}; existing parts: {existing}")]
    DuplicatePart { name: String, existing: String },

    #[error("part name must not be empty")]
    EmptyPartName,

    #[error("expected a Shape, got {0:?}")]
    NotAShape(String),

    #[error("cannot combine {a} and {b} shapes; recreate both with the same backend")]
    BackendMismatch { a: String, b: String },

    #[error("mesh boolean '{op}' failed: {reason}")]
    BooleanFailed { op: String, reason: String },

    #[error("primitive dimensions must all be > 0")]
    InvalidDimensions,

    #[error("shape tessellated to zero faces; is it a valid solid?")]
    EmptyTessellation,

    #[error("degenerate size {0:?}; a dimension is zero")]
    DegenerateSize([f64; 3]),

    #[error("unknown primitive {primitive:?}")]
    UnknownPrimitive { primitive: String },

    #[error("unknown view {view:?}; use one of {available:?}")]
    UnknownView {
        view: String,
        available: Vec<String>,
    },

    #[error("scene file not found: {path}")]
    SceneNotFound { path: String },

    #[error("corrupted scene file {path}: {reason}")]
    CorruptedScene { path: String, reason: String },

    #[error("model has no parts to validate")]
    EmptyModel,

    #[error("nothing to render: --only/--hide filtered out every part")]
    NothingToRender,

    #[error("clip removes every face of the selected parts")]
    ClipRemovesAllFaces,

    #[error("unknown axis {axis:?}; use 'X', 'Y', 'Z' or a 3-tuple")]
    UnknownAxis { axis: String },

    #[error("fillet is not available (no CAD backend). Use mesh backend.")]
    FilletUnavailable,

    #[error("scale factor must be > 0, got {0}")]
    InvalidScaleFactor(f64),

    #[error("translate offset must have 3 components, got {0:?}")]
    InvalidTranslateOffset(Vec<f64>),

    #[error("extrude_polygon needs at least 3 points")]
    PolygonNeedsThreePoints,

    #[error("revolve profile needs at least 3 points")]
    RevolveNeedsThreePoints,

    #[error("sweep needs a profile")]
    SweepNeedsProfile,

    #[error("sweep needs a path")]
    SweepNeedsPath,

    #[error("loft needs profiles")]
    LoftNeedsProfiles,

    #[error("pattern needs a base profile")]
    PatternNeedsBase,

    #[error("text3d needs a text string")]
    Text3dNeedsText,

    #[error("clip parsing failed: use e.g. --clip z<12 or --clip x>=0")]
    ClipParseFailed,

    #[error("unknown backend {name:?}; expected 'auto', 'build123d' or 'mesh'")]
    UnknownBackend { name: String },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("{0}")]
    Other(String),
}

impl KynixError {
    pub fn other(msg: impl Into<String>) -> Self {
        KynixError::Other(msg.into())
    }
}

pub type Result<T> = std::result::Result<T, KynixError>;
