//! Primitive constructors: box, cylinder, sphere, cone, torus, wedge, pipe,
//! extrude_polygon, revolve. All return a `Mesh` centered at the origin
//! (or at `at`), using double precision millimetres.

use crate::errors::{KynixError, Result};
use crate::math::{Axis, Vec3};
use crate::mesh::{
    box_mesh, cone_mesh, cylinder_mesh, extrude_polygon_mesh, loft_mesh, pipe_mesh, pattern_linear_mesh,
    pattern_radial_mesh, revolve_mesh, sphere_mesh, sweep_mesh, text3d_mesh, thread_mesh, torus_mesh,
    wedge_mesh, Mesh,
};

/// Primitive kind, for scene operation-log serialization.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Primitive {
    Box,
    Cylinder,
    Sphere,
    Cone,
    Torus,
    Wedge,
    Pipe,
    ExtrudePolygon,
    Revolve,
    Thread,
    Sweep,
    Loft,
    PatternLinear,
    PatternRadial,
    Text3d,
}

/// Parameters for building a primitive, serialized in scene.json ops.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PrimitiveParams {
    pub primitive: Primitive,
    /// Optional translation applied after construction.
    pub at: Option<Vec3>,
    /// Axis for cylinders/cones/pipes/revolve ("X", "Y", "Z" or 3-tuple as string).
    pub axis: Option<String>,
    pub size: Option<[f64; 3]>,        // box: [length, width, height]
    pub radius: Option<f64>,           // cylinder/sphere
    pub height: Option<f64>,           // cylinder/cone/pipe/extrude/wedge/revolve
    pub radius_bottom: Option<f64>,    // cone
    pub radius_top: Option<f64>,       // cone
    pub major_radius: Option<f64>,     // torus
    pub minor_radius: Option<f64>,     // torus
    pub outer_radius: Option<f64>,     // pipe
    pub inner_radius: Option<f64>,     // pipe
    pub segments: Option<usize>,       // cylinder/cone/torus/revolve
    pub subdivisions: Option<u32>,     // sphere
    pub length: Option<f64>,           // wedge
    pub width: Option<f64>,            // wedge
    pub points: Option<Vec<[f64; 2]>>, // extrude_polygon/revolve/profile
    pub angle: Option<f64>,            // revolve
    /// Thread: pitch (distance per turn)
    pub pitch: Option<f64>,
    /// Thread: thread profile height
    pub thread_height: Option<f64>,
    /// Sweep/Loft: profile points path
    pub profile: Option<Vec<[f64; 2]>>,
    /// Sweep/Loft: path points
    pub path: Option<Vec<[f64; 3]>>,
    /// Pattern: count
    pub count: Option<usize>,
    /// Pattern: spacing
    pub spacing: Option<f64>,
    /// Pattern: direction
    pub direction: Option<[f64; 3]>,
    /// Text3d: text string
    pub text: Option<String>,
    /// Text3d: font size
    pub font_size: Option<f64>,
}

impl PrimitiveParams {
    /// Build a `Mesh` from these parameters.
    pub fn build(&self) -> Result<Mesh> {
        match self.primitive {
            Primitive::Box => {
                let s = self.size.ok_or_else(|| KynixError::InvalidDimensions)?;
                if s.len() != 3 {
                    return Err(KynixError::InvalidDimensions);
                }
                let size = Vec3::new(s[0], s[1], s[2]);
                if size.x <= 0.0 || size.y <= 0.0 || size.z <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let mut m = box_mesh(size);
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("box_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Cylinder => {
                let r = self.radius.ok_or_else(|| KynixError::InvalidDimensions)?;
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                if r <= 0.0 || h <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let segs = self.segments.unwrap_or(64);
                let axis = self.axis.as_deref().unwrap_or("Z");
                let mut m = cylinder_mesh(r, h, segs);
                if let Some(axis) = Axis::from_str(axis).ok() {
                    let rot = match axis {
                        Axis::X => Mat4::rotation(Vec3::Y, -90.0),
                        Axis::Y => Mat4::rotation(Vec3::X, 90.0),
                        Axis::Z => Mat4::IDENTITY,
                        Axis::Custom(v) => Mat4::rotation(v, 0.0),
                    };
                    m.transform(&rot);
                }
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("cylinder_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Sphere => {
                let r = self.radius.ok_or_else(|| KynixError::InvalidDimensions)?;
                if r <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let subs = self.subdivisions.unwrap_or(3);
                let mut m = sphere_mesh(r, subs);
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("sphere_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Cone => {
                let rb = self.radius_bottom.unwrap_or(0.0);
                let rt = self
                    .radius_top
                    .ok_or_else(|| KynixError::InvalidDimensions)?;
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                if h <= 0.0 || rb < 0.0 || rt < 0.0 || (rb == 0.0 && rt == 0.0) {
                    return Err(KynixError::InvalidDimensions);
                }
                let segs = self.segments.unwrap_or(64);
                let axis = self.axis.as_deref().unwrap_or("Z");
                let mut m = cone_mesh(rb, rt, h, segs);
                if let Some(axis) = Axis::from_str(axis).ok() {
                    let rot = match axis {
                        Axis::X => Mat4::rotation(Vec3::Y, -90.0),
                        Axis::Y => Mat4::rotation(Vec3::X, 90.0),
                        Axis::Z => Mat4::IDENTITY,
                        Axis::Custom(v) => Mat4::rotation(v, 0.0),
                    };
                    m.transform(&rot);
                }
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("cone_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Torus => {
                let R = self
                    .major_radius
                    .ok_or_else(|| KynixError::InvalidDimensions)?;
                let r = self
                    .minor_radius
                    .ok_or_else(|| KynixError::InvalidDimensions)?;
                if R <= 0.0 || r <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let ms = self.segments.unwrap_or(48);
                let mns = self.segments.unwrap_or(24);
                let mut m = torus_mesh(R, r, ms, mns);
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("torus_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Wedge => {
                let l = self.length.ok_or_else(|| KynixError::InvalidDimensions)?;
                let w = self.width.ok_or_else(|| KynixError::InvalidDimensions)?;
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                if l <= 0.0 || w <= 0.0 || h <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let mut m = wedge_mesh(l, w, h);
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("wedge_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Pipe => {
                let R = self
                    .outer_radius
                    .ok_or_else(|| KynixError::InvalidDimensions)?;
                let r = self.inner_radius.unwrap_or(0.0);
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                if R <= 0.0 || h <= 0.0 || !(0.0 <= r && r < R) {
                    return Err(KynixError::InvalidDimensions);
                }
                let segs = self.segments.unwrap_or(64);
                let axis = self.axis.as_deref().unwrap_or("Z");
                let mut m = pipe_mesh(R, r, h, segs);
                if let Some(axis) = Axis::from_str(axis).ok() {
                    let rot = match axis {
                        Axis::X => Mat4::rotation(Vec3::Y, -90.0),
                        Axis::Y => Mat4::rotation(Vec3::X, 90.0),
                        Axis::Z => Mat4::IDENTITY,
                        Axis::Custom(v) => Mat4::rotation(v, 0.0),
                    };
                    m.transform(&rot);
                }
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("pipe_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::ExtrudePolygon => {
                let pts = self
                    .points
                    .as_ref()
                    .ok_or_else(|| KynixError::PolygonNeedsThreePoints)?;
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                if h <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let pts_f64: Vec<(f64, f64)> = pts.iter().map(|p| (p[0], p[1])).collect();
                let mut m = extrude_polygon_mesh(&pts_f64, h)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("extrude_polygon_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Revolve => {
                let pts = self
                    .points
                    .as_ref()
                    .ok_or_else(|| KynixError::RevolveNeedsThreePoints)?;
                let angle = self.angle.unwrap_or(360.0);
                let segs = self.segments.unwrap_or(64);
                let pts_f64: Vec<(f64, f64)> = pts.iter().map(|p| (p[0], p[1])).collect();
                let mut m = revolve_mesh(&pts_f64, angle, segs)?;
                if let Some(axis) = self.axis.as_deref() {
                    let rot = match Axis::from_str(axis).ok() {
                        Some(Axis::X) => Mat4::rotation(Vec3::Y, -90.0),
                        Some(Axis::Y) => Mat4::rotation(Vec3::X, 90.0),
                        Some(Axis::Z) => Mat4::IDENTITY,
                        Some(Axis::Custom(v)) => Mat4::rotation(v, 0.0),
                        None => Mat4::IDENTITY,
                    };
                    m.transform(&rot);
                }
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("revolve_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Thread => {
                let r = self.radius.ok_or_else(|| KynixError::InvalidDimensions)?;
                let h = self.height.ok_or_else(|| KynixError::InvalidDimensions)?;
                let pitch = self.pitch.unwrap_or(h / 4.0);
                let segs = self.segments.unwrap_or(64);
                if r <= 0.0 || h <= 0.0 || pitch <= 0.0 {
                    return Err(KynixError::InvalidDimensions);
                }
                let mut m = thread_mesh(r, h, pitch, segs);
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("thread_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Sweep => {
                let profile = self
                    .profile
                    .as_ref()
                    .ok_or_else(|| KynixError::SweepNeedsProfile)?;
                let path = self
                    .path
                    .as_ref()
                    .ok_or_else(|| KynixError::SweepNeedsPath)?;
                let segs = self.segments.unwrap_or(32);
                let profile: Vec<(f64, f64)> = profile.iter().map(|p| (p[0], p[1])).collect();
                let mut m = sweep_mesh(&profile, path, segs)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("sweep_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Loft => {
                let profiles = self
                    .profile
                    .as_ref()
                    .ok_or_else(|| KynixError::LoftNeedsProfiles)?;
                let segs = self.segments.unwrap_or(32);
                let mut m = loft_mesh(profiles, segs)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("loft_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::PatternLinear => {
                let base = self
                    .points
                    .as_ref()
                    .ok_or_else(|| KynixError::PatternNeedsBase)?;
                let count = self.count.unwrap_or(1);
                let spacing = self.spacing.unwrap_or(10.0);
                let dir = self.direction.unwrap_or([1.0, 0.0, 0.0]);
                let dir = Vec3::new(dir[0], dir[1], dir[2]).normalized();
                let pts_f64: Vec<(f64, f64)> = base.iter().map(|p| (p[0], p[1])).collect();
                let h = self.height.unwrap_or(10.0);
                let mut m = pattern_linear_mesh(&pts_f64, h, count, spacing, dir)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("pattern_linear_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::PatternRadial => {
                let base = self
                    .points
                    .as_ref()
                    .ok_or_else(|| KynixError::PatternNeedsBase)?;
                let count = self.count.unwrap_or(6);
                let segs = self.segments.unwrap_or(32);
                let pts_f64: Vec<(f64, f64)> = base.iter().map(|p| (p[0], p[1])).collect();
                let h = self.height.unwrap_or(10.0);
                let mut m = pattern_radial_mesh(&pts_f64, h, count, segs)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("pattern_radial_{}", m.vertex_count());
                Ok(m)
            }
            Primitive::Text3d => {
                let text = self
                    .text
                    .as_ref()
                    .ok_or_else(|| KynixError::Text3dNeedsText)?;
                let size = self.font_size.unwrap_or(10.0);
                let h = self.height.unwrap_or(2.0);
                let segs = self.segments.unwrap_or(32);
                let mut m = text3d_mesh(text, size, h, segs)?;
                if let Some(at) = self.at {
                    m.transform(&Mat4::translation(at));
                }
                m.name = format!("text3d_{}", m.vertex_count());
                Ok(m)
            }
        }
    }
}

use crate::math::Mat4;
