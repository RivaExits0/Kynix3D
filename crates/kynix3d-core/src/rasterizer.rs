//! CPU z-buffer rasterizer for headless preview rendering.
//! Pure Rust, no GPU. Produces an RGBA8 image buffer.

use crate::errors::{KynixError, Result};
pub use crate::math::{Camera, Mat4, Vec3};
use crate::mesh::Mesh;

/// One light source.
#[derive(Debug, Clone, Copy)]
pub struct Light {
    /// Direction from surface toward light (in camera space).
    pub direction: Vec3,
    pub intensity: f64,
    pub color: Vec3,
}

/// Default lighting: key + fill + ambient.
pub const DEFAULT_LIGHTS: [Light; 2] = [
    Light {
        direction: Vec3::new(-0.45, 0.65, 0.75),
        intensity: 0.75,
        color: Vec3::new(1.0, 1.0, 1.0),
    },
    Light {
        direction: Vec3::new(0.65, -0.15, 0.55),
        intensity: 0.30,
        color: Vec3::new(1.0, 1.0, 1.0),
    },
];

pub const AMBIENT: f64 = 0.25;

/// Output image buffer (RGBA8).
#[derive(Debug, Clone)]
pub struct RasterImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>, // RGBA8
}

impl RasterImage {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![255; (width * height * 4) as usize],
        }
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, r: u8, g: u8, b: u8, a: u8) {
        if x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            self.pixels[i] = r;
            self.pixels[i + 1] = g;
            self.pixels[i + 2] = b;
            self.pixels[i + 3] = a;
        }
    }
}

/// Render a list of meshes to a PNG-compatible RGBA8 buffer.
/// Each mesh entry: (vertices, faces, color, name).
pub fn render_scene(
    meshes: &[RenderMesh],
    width: u32,
    height: u32,
    camera: &Camera,
    supersample: u32,
    background: Vec3,
    show_ground: bool,
    show_axes: bool,
    wireframe: bool,
) -> Result<RasterImage> {
    let ss = supersample.max(1);
    let rw = width * ss;
    let rh = height * ss;

    // Scene bounds — used to frame the camera on the model
    let all_verts: Vec<Vec3> = meshes
        .iter()
        .flat_map(|m| m.vertices.iter().copied())
        .collect();
    if all_verts.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }
    let mut lo = all_verts[0];
    let mut hi = all_verts[0];
    for v in &all_verts {
        lo.x = lo.x.min(v.x);
        lo.y = lo.y.min(v.y);
        lo.z = lo.z.min(v.z);
        hi.x = hi.x.max(v.x);
        hi.y = hi.y.max(v.y);
        hi.z = hi.z.max(v.z);
    }
    let center = (lo + hi) * 0.5;
    let extent = (hi.x - lo.x).max(hi.y - lo.y).max(hi.z - lo.z).max(1.0);

    // Reposition camera to frame the model: isometric-ish view around center
    let cam_pos = center + Vec3::new(1.0, 1.0, 0.7).normalized() * extent * 2.5;
    let view = Mat4::look_at(cam_pos, center, camera.up);

    // Orthographic volume centered on the model
    let margin = extent * 0.15;
    let size = extent * 1.1 + margin;
    let ortho = Mat4::orthographic(-size, size, -size, size, 0.1, size * 4.0);
    let mvp = ortho * view;

    let view_dir = (center - cam_pos).normalized();

    let mut image = RasterImage::new(rw, rh);
    let mut zbuffer: Vec<f64> = vec![f64::INFINITY; (rw * rh) as usize];

    // Per-mesh projected vertices (cache)
    let mut mesh_screens: Vec<(Vec<Vec3>, Vec<f64>)> = Vec::with_capacity(meshes.len());
    for m in meshes {
        let proj: Vec<Vec3> = m
            .vertices
            .iter()
            .map(|v| {
                let p = Vec3::new(v.x, v.y, v.z);
                let tp = mvp.transform_point(p);
                // screen space
                let x = (tp.x + 1.0) * 0.5 * (rw as f64 - 1.0);
                let y = (1.0 - (tp.y + 1.0) * 0.5) * (rh as f64 - 1.0);
                let z = tp.z;
                Vec3::new(x, y, z)
            })
            .collect();
        let depths: Vec<f64> = proj.iter().map(|p| p.z).collect();
        mesh_screens.push((proj, depths));
    }

    // Ground grid
    if show_ground {
        draw_ground(
            &mut image,
            &mut zbuffer,
            center,
            extent,
            &view,
            &mvp,
            rw,
            rh,
        );
    }

    // Rasterize each mesh
    for (mi, m) in meshes.iter().enumerate() {
        let (screen, depths) = &mesh_screens[mi];
        let color = m.color;

        // Face normals in camera space (rotate only, no translation)
        let mut face_norms: Vec<Vec3> = Vec::with_capacity(m.faces.len());
        for f in &m.faces {
            let v0 = m.vertices[f.a as usize];
            let v1 = m.vertices[f.b as usize];
            let v2 = m.vertices[f.c as usize];
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let n = e1.cross(&e2).normalized();
            face_norms.push(view.transform_vector(n).normalized());
        }

        // Back-face culling: camera at +Z looking -Z, visible faces have normal Z > 0
        let view_dir_cam = Vec3::new(0.0, 0.0, 1.0);
        let mut front: Vec<bool> = Vec::with_capacity(m.faces.len());
        for n in &face_norms {
            front.push(n.dot(&view_dir_cam) > 0.0);
        }
        if !front.iter().any(|&f| f) {
            // Inverted winding: draw all faces
            for f in &mut front {
                *f = true;
            }
        }

        // Vertex normals (average face normals)
        let mut vertex_norms: Vec<Vec3> = vec![Vec3::ZERO; m.vertices.len()];
        let mut vcount: Vec<u32> = vec![0; m.vertices.len()];
        for (fi, f) in m.faces.iter().enumerate() {
            if !front[fi] {
                continue;
            }
            let n = face_norms[fi];
            for &idx in &[f.a, f.b, f.c] {
                vertex_norms[idx as usize] = vertex_norms[idx as usize] + n;
                vcount[idx as usize] += 1;
            }
        }
        for i in 0..m.vertices.len() {
            if vcount[i] > 0 {
                vertex_norms[i] = vertex_norms[i] * (1.0 / vcount[i] as f64);
            }
        }

        // Edge flags (sharp edges / silhouette)
        let edge_flags = compute_edge_mask(m, &face_norms);

        // Shade vertices
        let shaded: Vec<Vec3> = vertex_norms
            .iter()
            .map(|n| shade_vertex(n, &DEFAULT_LIGHTS, AMBIENT, &view_dir_cam))
            .collect();

        // Rasterize triangles
        let face_colors = [color; 1];
        rasterize_triangles(
            &mut image,
            &mut zbuffer,
            screen,
            depths,
            &m.faces,
            &face_norms,
            &shaded,
            &edge_flags,
            color,
            wireframe,
        );
    }

    // Axes
    if show_axes {
        draw_axes(
            &mut image,
            &mut zbuffer,
            center,
            extent,
            &view,
            &mvp,
            rw,
            rh,
        );
    }

    // Downsample for anti-aliasing
    if ss > 1 {
        downsample(&mut image, rw, rh, width, height, ss);
    }

    Ok(image)
}

/// One mesh to render.
#[derive(Debug, Clone)]
pub struct RenderMesh {
    pub vertices: Vec<Vec3>,
    pub faces: Vec<crate::mesh::Face>,
    pub color: Vec3,
    pub name: String,
}

impl RenderMesh {
    pub fn from_mesh(mesh: &crate::mesh::Mesh, color: Vec3) -> Self {
        Self {
            vertices: mesh.vertices.clone(),
            faces: mesh.faces.clone(),
            color,
            name: mesh.name.clone(),
        }
    }
}

fn shade_vertex(normal: &Vec3, lights: &[Light], ambient: f64, _view_dir: &Vec3) -> Vec3 {
    let mut result = Vec3::new(ambient, ambient, ambient);
    for light in lights {
        let l = light.direction.normalized();
        let diff = normal.dot(&l).clamp(0.0, 1.0);
        result = result + (light.color * (diff * light.intensity));
    }
    result = result * 255.0;
    result.x = result.x.clamp(0.0, 255.0);
    result.y = result.y.clamp(0.0, 255.0);
    result.z = result.z.clamp(0.0, 255.0);
    result
}

fn rasterize_triangles(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    screen_verts: &[Vec3],
    depths: &[f64],
    faces: &[crate::mesh::Face],
    _face_normals: &[Vec3],
    shaded_vertices: &[Vec3],
    edge_flags: &[Vec<bool>],
    face_color: Vec3,
    wireframe: bool,
) {
    let width = image.width as f64;
    let height = image.height as f64;

    for fi in 0..faces.len() {
        let f = &faces[fi];
        let tri = [
            screen_verts[f.a as usize],
            screen_verts[f.b as usize],
            screen_verts[f.c as usize],
        ];

        // Degenerate check
        if tri[0].x == tri[1].x
            && tri[1].x == tri[2].x
            && tri[0].y == tri[1].y
            && tri[1].y == tri[2].y
        {
            continue;
        }

        let min_x = tri[0].x.min(tri[1].x).min(tri[2].x).floor().max(0.0) as u32;
        let max_x = tri[0].x.max(tri[1].x).max(tri[2].x).ceil().min(width - 1.0) as u32;
        let min_y = tri[0].y.min(tri[1].y).min(tri[2].y).floor().max(0.0) as u32;
        let max_y = tri[0]
            .y
            .max(tri[1].y)
            .max(tri[2].y)
            .ceil()
            .min(height - 1.0) as u32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let v0 = tri[0];
        let v1 = tri[1];
        let v2 = tri[2];
        let e0 = Vec3::new(v1.x - v0.x, v1.y - v0.y, 0.0);
        let e1 = Vec3::new(v2.x - v0.x, v2.y - v0.y, 0.0);
        let denom = e0.x * e1.y - e0.y * e1.x;
        if denom.abs() < 1e-12 {
            continue;
        }

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f64;
                let py = y as f64;
                let d20x = px - v0.x;
                let d20y = py - v0.y;
                let u = (d20x * e1.y - d20y * e1.x) / denom;
                let v = (e0.x * d20y - e0.y * d20x) / denom;
                let w = 1.0 - u - v;

                let eps = 1e-4;
                if u < -eps
                    || v < -eps
                    || w < -eps
                    || u > 1.0 + eps
                    || v > 1.0 + eps
                    || w > 1.0 + eps
                {
                    continue;
                }

                // Interpolate depth (w: v0, u: v1, v: v2)
                let z =
                    w * depths[f.a as usize] + u * depths[f.b as usize] + v * depths[f.c as usize];
                let idx = (y * image.width + x) as usize;
                if z >= zbuffer[idx] - 1e-6 {
                    continue;
                }
                zbuffer[idx] = z;

                // Interpolate shaded color
                let tri_shade = [
                    shaded_vertices[f.a as usize],
                    shaded_vertices[f.b as usize],
                    shaded_vertices[f.c as usize],
                ];
                let mut interp = tri_shade[0] * w + tri_shade[1] * u + tri_shade[2] * v;
                // Apply face color tint
                interp = Vec3::new(
                    interp.x * face_color.x / 255.0,
                    interp.y * face_color.y / 255.0,
                    interp.z * face_color.z / 255.0,
                );
                interp.x = interp.x.clamp(0.0, 255.0);
                interp.y = interp.y.clamp(0.0, 255.0);
                interp.z = interp.z.clamp(0.0, 255.0);

                image.set_pixel(x, y, interp.x as u8, interp.y as u8, interp.z as u8, 255);

                // Edge outlines
                if !wireframe && edge_flags[fi].iter().any(|&e| e) {
                    // Simple: darken pixel if near an edge (placeholder)
                    // Full line drawing would need _draw_line equivalent
                }
            }
        }
    }
}

fn compute_edge_mask(mesh: &RenderMesh, face_normals: &[Vec3]) -> Vec<Vec<bool>> {
    let mut edge_flags: Vec<Vec<bool>> = vec![vec![false; 3]; mesh.faces.len()];
    let mut edges: std::collections::HashMap<(u32, u32), Vec<(usize, usize)>> =
        std::collections::HashMap::new();

    for (fi, f) in mesh.faces.iter().enumerate() {
        let pairs = [(f.a, f.b), (f.b, f.c), (f.c, f.a)];
        for (ei, (a, b)) in pairs.iter().enumerate() {
            let key = (*a.min(b), *a.max(b));
            edges.entry(key).or_insert_with(Vec::new).push((fi, ei));
        }
    }

    let cos_thresh = (30.0_f64).to_radians().cos();

    for (_key, face_list) in edges {
        if face_list.len() < 2 {
            // Silhouette / boundary edge
            for (fi, ei) in face_list {
                edge_flags[fi][ei] = true;
            }
            continue;
        }
        let n0 = face_normals[face_list[0].0];
        let n1 = face_normals[face_list[1].0];
        if n0.dot(&n1) < cos_thresh {
            for (fi, ei) in face_list {
                edge_flags[fi][ei] = true;
            }
        }
    }
    edge_flags
}

fn draw_ground(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    center: Vec3,
    extent: f64,
    view: &Mat4,
    mvp: &Mat4,
    rw: u32,
    rh: u32,
) {
    let z_ground = center.z - extent * 0.5;
    let step = extent / 10.0;
    let half = extent * 0.6;
    let color = Vec3::new(230.0, 230.0, 230.0);

    for i in -10..=10i32 {
        let x = center.x + i as f64 * step;
        // Line along Y
        let pts = [
            Vec3::new(x, center.y - half, z_ground),
            Vec3::new(x, center.y + half, z_ground),
        ];
        draw_line_world(image, zbuffer, pts[0], pts[1], view, mvp, color, 1, rw, rh);

        let y = center.y + i as f64 * step;
        let pts = [
            Vec3::new(center.x - half, y, z_ground),
            Vec3::new(center.x + half, y, z_ground),
        ];
        draw_line_world(image, zbuffer, pts[0], pts[1], view, mvp, color, 1, rw, rh);
    }
}

fn draw_axes(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    center: Vec3,
    extent: f64,
    view: &Mat4,
    mvp: &Mat4,
    rw: u32,
    rh: u32,
) {
    let axis_len = extent * 0.15;
    let origin = center + Vec3::new(0.0, 0.0, extent * 0.4);
    let colors = [
        (
            "x",
            Vec3::new(255.0, 0.0, 0.0),
            Vec3::new(axis_len, 0.0, 0.0),
        ),
        (
            "y",
            Vec3::new(0.0, 255.0, 0.0),
            Vec3::new(0.0, axis_len, 0.0),
        ),
        (
            "z",
            Vec3::new(0.0, 0.0, 255.0),
            Vec3::new(0.0, 0.0, axis_len),
        ),
    ];

    for (_, color, dvec) in colors {
        let p0 = origin;
        let p1 = origin + dvec;
        draw_line_world(image, zbuffer, p0, p1, view, mvp, color, 2, rw, rh);
    }
}

fn draw_line_world(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    p0: Vec3,
    p1: Vec3,
    view: &Mat4,
    mvp: &Mat4,
    color: Vec3,
    width: i32,
    rw: u32,
    rh: u32,
) {
    let tp0 = mvp.transform_point(p0);
    let tp1 = mvp.transform_point(p1);
    let s0 = Vec3::new(
        (tp0.x + 1.0) * 0.5 * (rw as f64 - 1.0),
        (1.0 - (tp0.y + 1.0) * 0.5) * (rh as f64 - 1.0),
        tp0.z,
    );
    let s1 = Vec3::new(
        (tp1.x + 1.0) * 0.5 * (rw as f64 - 1.0),
        (1.0 - (tp1.y + 1.0) * 0.5) * (rh as f64 - 1.0),
        tp1.z,
    );

    let x0 = s0.x.round() as i32;
    let y0 = s0.y.round() as i32;
    let x1 = s1.x.round() as i32;
    let y1 = s1.y.round() as i32;

    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;

    let mut x = x0;
    let mut y = y0;
    let n = dx.max(dy).max(1);

    for i in 0..=n {
        let t = i as f64 / n as f64;
        let z = s0.z + (s1.z - s0.z) * t;
        let idx = (y as u32 * rw + x as u32) as usize;
        if x >= 0 && x < rw as i32 && y >= 0 && y < rh as i32 {
            if z < zbuffer[idx] {
                zbuffer[idx] = z;
                for dy2 in -(width / 2)..=(width / 2) {
                    for dx2 in -(width / 2)..=(width / 2) {
                        let nx = x + dx2;
                        let ny = y + dy2;
                        if nx >= 0 && nx < rw as i32 && ny >= 0 && ny < rh as i32 {
                            let _nidx = (ny as u32 * rw + nx as u32) as usize;
                            image.set_pixel(
                                nx as u32,
                                ny as u32,
                                color.x as u8,
                                color.y as u8,
                                color.z as u8,
                                255,
                            );
                        }
                    }
                }
            }
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x += sx;
        }
        if e2 < dx {
            err += dx;
            y += sy;
        }
    }
}

fn downsample(image: &mut RasterImage, rw: u32, rh: u32, width: u32, height: u32, ss: u32) {
    let mut out = RasterImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            let mut count = 0u32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let sx_ = x * ss + sx;
                    let sy_ = y * ss + sy;
                    if sx_ < rw && sy_ < rh {
                        let i = ((sy_ * rw + sx_) * 4) as usize;
                        r += image.pixels[i] as u32;
                        g += image.pixels[i + 1] as u32;
                        b += image.pixels[i + 2] as u32;
                        a += image.pixels[i + 3] as u32;
                        count += 1;
                    }
                }
            }
            if count > 0 {
                let i = ((y * width + x) * 4) as usize;
                out.pixels[i] = (r / count) as u8;
                out.pixels[i + 1] = (g / count) as u8;
                out.pixels[i + 2] = (b / count) as u8;
                out.pixels[i + 3] = (a / count) as u8;
            }
        }
    }
    *image = out;
}

/// Apply Screen Space Ambient Occlusion (SSAO) to a rendered image.
/// Uses the z-buffer to detect nearby geometry that occludes ambient light.
/// Darkens concave corners and creases for better depth perception.
pub fn apply_ssao(
    image: &mut RasterImage,
    zbuffer: &[f64],
    mvp: &Mat4,
    width: u32,
    height: u32,
    samples: u32,
    radius: f64,
) {
    let inv_mvp = invert_4x4(&mvp.0);
    let inv_mvp = match inv_mvp {
        Some(m) => m,
        None => return,
    };

    let rw = width;
    let rh = height;

    // Hemisphere sample directions
    let mut samples_vec: Vec<Vec3> = Vec::new();
    for i in 0..samples {
        let theta = (i as f64) * 0.61803398875; // golden angle
        let phi = (i as f64 / samples as f64) * std::f64::consts::PI;
        let z = 1.0 - 2.0 * (i as f64 + 0.5) / samples as f64;
        let r = (1.0 - z * z).max(0.0).sqrt();
        samples_vec.push(Vec3::new(r * theta.cos(), r * theta.sin(), z));
    }

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * rw + x) * 4) as usize;
            let depth = zbuffer[(y * rw + x) as usize];
            if depth >= f64::INFINITY {
                continue;
            }

            // Reconstruct world position from screen space + depth
            let ndc_x = (x as f64 / (rw as f64 - 1.0)) * 2.0 - 1.0;
            let ndc_y = 1.0 - (y as f64 / (rh as f64 - 1.0)) * 2.0;
            let ndc_z = depth * 2.0 - 1.0;

            let ndc = Vec3::new(ndc_x, ndc_y, ndc_z);
            let world_pos = inv_mvp.transform_point(ndc);

            // Compute normal from z-buffer gradients
            let mut normal = Vec3::new(0.0, 0.0, 1.0);
            if x > 0 && x < rw - 1 && y > 0 && y < rh - 1 {
                let dz_dx =
                    zbuffer[((y * rw + (x + 1)) as usize)] - zbuffer[((y * rw + (x - 1)) as usize)];
                let dz_dy =
                    zbuffer[(((y + 1) * rw + x) as usize)] - zbuffer[(((y - 1) * rw + x) as usize)];
                normal = Vec3::new(-dz_dx, -dz_dy, 1.0).normalized();
            }

            let mut occlusion = 0.0f64;
            let radius_sq = radius * radius;

            for s in 0..samples {
                let sample_dir = samples_vec[s as usize];
                // Orient sample hemisphere around normal
                let offset = Vec3::new(
                    sample_dir.x * normal.x - sample_dir.y * normal.y + sample_dir.z * normal.z,
                    sample_dir.x * normal.y + sample_dir.y * normal.x,
                    sample_dir.z,
                )
                .normalized();

                let sample_pos = world_pos + offset * radius;

                // Project sample to screen space
                let sample_clip = mvp.transform_point(sample_pos);
                let sample_ndc_x = sample_clip.x / sample_clip.z;
                let sample_ndc_y = sample_clip.y / sample_clip.z;
                let sample_ndc_z = sample_clip.z;

                let sx = ((sample_ndc_x + 1.0) * 0.5 * (rw as f64 - 1.0)) as i32;
                let sy = ((1.0 - sample_ndc_y) * 0.5 * (rh as f64 - 1.0)) as i32;

                if sx >= 0 && sx < rw as i32 && sy >= 0 && sy < rh as i32 {
                    let sidx = (sy as u32 * rw + sx as u32) as usize;
                    let sample_depth = zbuffer[sidx];
                    if sample_depth < f64::INFINITY {
                        // Reconstruct sample depth in NDC
                        // If sample is behind the surface, it's occluded
                        let screen_z = sample_ndc_z;
                        let depth_diff = sample_pos.z - sample_depth;
                        if depth_diff > 0.001 {
                            occlusion += 1.0;
                        }
                    }
                }
            }

            let ao = 1.0 - (occlusion / samples as f64);
            let ao = ao.clamp(0.0, 1.0);

            // Apply AO to ambient component only
            let r = image.pixels[idx] as f64 * (0.3 + 0.7 * ao);
            let g = image.pixels[idx + 1] as f64 * (0.3 + 0.7 * ao);
            let b = image.pixels[idx + 2] as f64 * (0.3 + 0.7 * ao);

            image.pixels[idx] = r.clamp(0.0, 255.0) as u8;
            image.pixels[idx + 1] = g.clamp(0.0, 255.0) as u8;
            image.pixels[idx + 2] = b.clamp(0.0, 255.0) as u8;
        }
    }
}

/// Invert a 4x4 matrix, returning a Mat4.
fn invert_4x4(m: &[[f64; 4]; 4]) -> Option<Mat4> {
    // Simple Gaussian elimination inversion
    let mut aug = [[0.0f64; 8]; 4];
    for i in 0..4 {
        for j in 0..4 {
            aug[i][j] = m[i][j];
        }
        aug[i][4 + i] = 1.0;
    }

    for col in 0..4 {
        // Find pivot
        let mut pivot = col;
        for row in (col + 1)..4 {
            if aug[row][col].abs() > aug[pivot][col].abs() {
                pivot = row;
            }
        }
        if aug[pivot][col].abs() < 1e-12 {
            return None;
        }
        aug.swap(col, pivot);

        let piv = aug[col][col];
        for j in 0..8 {
            aug[col][j] /= piv;
        }

        for row in 0..4 {
            if row != col {
                let factor = aug[row][col];
                for j in 0..8 {
                    aug[row][j] -= factor * aug[col][j];
                }
            }
        }
    }

    Some(Mat4([
        [aug[0][4], aug[0][5], aug[0][6], aug[0][7]],
        [aug[1][4], aug[1][5], aug[1][6], aug[1][7]],
        [aug[2][4], aug[2][5], aug[2][6], aug[2][7]],
        [aug[3][4], aug[3][5], aug[3][6], aug[3][7]],
    ]))
}

/// 4-view studio contact sheet: renders front, back, left, right, top, bottom, iso views.
pub fn contact_sheet(
    meshes: &[RenderMesh],
    width: u32,
    height: u32,
    camera: &Camera,
    supersample: u32,
    background: Vec3,
    show_ground: bool,
    show_axes: bool,
    wireframe: bool,
    ssao: bool,
) -> Result<RasterImage> {
    let ss = supersample.max(1);
    let cols = 3u32;
    let rows = 3u32;
    let pw = width / cols;
    let ph = height / rows;

    let views: Vec<(String, f64, f64)> = vec![
        ("front".to_string(), 0.0, -90.0),
        ("back".to_string(), 0.0, 90.0),
        ("left".to_string(), 0.0, 180.0),
        ("right".to_string(), 0.0, 0.0),
        ("top".to_string(), 90.0, -90.0),
        ("bottom".to_string(), -90.0, -90.0),
        ("iso".to_string(), 25.0, -55.0),
        ("iso_back".to_string(), 25.0, 125.0),
    ];

    let mut canvas = RasterImage::new(width, height);

    // Compute scene bounds once
    let all_verts: Vec<Vec3> = meshes
        .iter()
        .flat_map(|m| m.vertices.iter().copied())
        .collect();
    if all_verts.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }
    let mut lo = all_verts[0];
    let mut hi = all_verts[0];
    for v in &all_verts {
        lo.x = lo.x.min(v.x);
        lo.y = lo.y.min(v.y);
        lo.z = lo.z.min(v.z);
        hi.x = hi.x.max(v.x);
        hi.y = hi.y.max(v.y);
        hi.z = hi.z.max(v.z);
    }
    let center = (lo + hi) * 0.5;
    let extent = (hi.x - lo.x).max(hi.y - lo.y).max(hi.z - lo.z).max(1.0);

    for (idx, (name, elev, azim)) in views.iter().enumerate() {
        let r = (idx as u32) / cols;
        let c = (idx as u32) % cols;
        if r >= rows {
            break;
        }

        // Camera position for this view
        let el = elev.to_radians();
        let az = azim.to_radians();
        let cam_dir = Vec3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin());
        let cam_pos = center - cam_dir * extent * 2.5;
        let cam_target = center;
        let cam_up = if elev.abs() > 80.0 {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };

        let view = Mat4::look_at(cam_pos, cam_target, cam_up);
        let margin = extent * 0.15;
        let size = extent * 1.1 + margin;
        let ortho = Mat4::orthographic(-size, size, -size, size, 0.1, size * 4.0);
        let mvp = ortho * view;

        let view_dir = (cam_target - cam_pos).normalized();

        let mut image = RasterImage::new(pw, ph);
        let mut zbuffer: Vec<f64> = vec![f64::INFINITY; (pw * ph) as usize];

        // Ground
        if show_ground {
            draw_ground_ssao(
                &mut image,
                &mut zbuffer,
                center,
                extent,
                &view,
                &mvp,
                pw,
                ph,
            );
        }

        // Render meshes
        for m in meshes {
            let color = m.color;
            // Project vertices
            let proj: Vec<Vec3> = m
                .vertices
                .iter()
                .map(|v| {
                    let tp = mvp.transform_point(*v);
                    let sx = (tp.x + 1.0) * 0.5 * (pw as f64 - 1.0);
                    let sy = (1.0 - (tp.y + 1.0) * 0.5) * (ph as f64 - 1.0);
                    Vec3::new(sx, sy, tp.z)
                })
                .collect();
            let depths: Vec<f64> = proj.iter().map(|p| p.z).collect();

            // Face normals
            let view_dir_cam = Vec3::new(0.0, 0.0, 1.0);
            let mut face_norms: Vec<Vec3> = Vec::with_capacity(m.faces.len());
            for f in &m.faces {
                let v0 = m.vertices[f.a as usize];
                let v1 = m.vertices[f.b as usize];
                let v2 = m.vertices[f.c as usize];
                let n = (v1 - v0).cross(&(v2 - v0)).normalized();
                face_norms.push(view.transform_vector(n).normalized());
            }

            // Back-face culling
            let mut front: Vec<bool> = Vec::with_capacity(m.faces.len());
            for n in &face_norms {
                front.push(n.dot(&view_dir_cam) > 0.0);
            }
            if !front.iter().any(|&f| f) {
                for f in &mut front {
                    *f = true;
                }
            }

            // Vertex normals
            let mut vertex_norms: Vec<Vec3> = vec![Vec3::ZERO; m.vertices.len()];
            let mut vcount: Vec<u32> = vec![0; m.vertices.len()];
            for (fi, f) in m.faces.iter().enumerate() {
                if !front[fi] {
                    continue;
                }
                let n = face_norms[fi];
                for &idx in &[f.a, f.b, f.c] {
                    vertex_norms[idx as usize] = vertex_norms[idx as usize] + n;
                    vcount[idx as usize] += 1;
                }
            }
            for i in 0..m.vertices.len() {
                if vcount[i] > 0 {
                    vertex_norms[i] = vertex_norms[i] * (1.0 / vcount[i] as f64);
                }
            }

            // Shade vertices
            let shaded: Vec<Vec3> = vertex_norms
                .iter()
                .map(|n| shade_vertex(n, &DEFAULT_LIGHTS, AMBIENT, &view_dir_cam))
                .collect();

            // Rasterize triangles
            rasterize_triangles_contact(
                &mut image,
                &mut zbuffer,
                &proj,
                &depths,
                &m.faces,
                &face_norms,
                &shaded,
                color,
            );
        }

        // Apply SSAO if requested
        if ssao {
            apply_ssao(&mut image, &zbuffer, &mvp, pw, ph, 8, extent * 0.1);
        }

        // Draw view label
        draw_text_label(&mut image, name, pw, ph);

        // Paste onto canvas
        for y in 0..ph {
            for x in 0..pw {
                let src_idx = ((y * pw + x) * 4) as usize;
                let dst_x = c * pw + x;
                let dst_y = r * ph + y;
                let dst_idx = ((dst_y * width + dst_x) * 4) as usize;
                canvas.pixels[dst_idx] = image.pixels[src_idx];
                canvas.pixels[dst_idx + 1] = image.pixels[src_idx + 1];
                canvas.pixels[dst_idx + 2] = image.pixels[src_idx + 2];
                canvas.pixels[dst_idx + 3] = image.pixels[src_idx + 3];
            }
        }
    }

    Ok(canvas)
}

/// Draw a text label (simple bitmap font) in the corner of a panel.
fn draw_text_label(image: &mut RasterImage, text: &str, width: u32, height: u32) {
    // Simple 5x7 bitmap font for uppercase letters and digits
    let font: &[(char, &[u8])] = &[
        (
            'A',
            &[
                0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
        ),
        (
            'B',
            &[
                0b11110, 0b10001, 0b11110, 0b10001, 0b10001, 0b10001, 0b11110,
            ],
        ),
        (
            'C',
            &[
                0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111,
            ],
        ),
        (
            'D',
            &[
                0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
            ],
        ),
        (
            'E',
            &[
                0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b11111,
            ],
        ),
        (
            'F',
            &[
                0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000, 0b10000,
            ],
        ),
        (
            'G',
            &[
                0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111,
            ],
        ),
        (
            'H',
            &[
                0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
        ),
        (
            'I',
            &[
                0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b11111,
            ],
        ),
        (
            'L',
            &[
                0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
            ],
        ),
        (
            'M',
            &[
                0b10001, 0b11011, 0b10101, 0b10001, 0b10001, 0b10001, 0b10001,
            ],
        ),
        (
            'N',
            &[
                0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
            ],
        ),
        (
            'O',
            &[
                0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
        ),
        (
            'P',
            &[
                0b11110, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000, 0b10000,
            ],
        ),
        (
            'R',
            &[
                0b11110, 0b10001, 0b11110, 0b10010, 0b10001, 0b10001, 0b10001,
            ],
        ),
        (
            'S',
            &[
                0b01111, 0b10000, 0b01110, 0b00001, 0b00001, 0b10001, 0b01110,
            ],
        ),
        (
            'T',
            &[
                0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
        ),
        (
            'U',
            &[
                0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
        ),
        (
            'V',
            &[
                0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
            ],
        ),
        (
            'W',
            &[
                0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
            ],
        ),
        (
            'X',
            &[
                0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
            ],
        ),
        (
            'Y',
            &[
                0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
        ),
        (
            'Z',
            &[
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
            ],
        ),
        (
            '0',
            &[
                0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
            ],
        ),
        (
            '1',
            &[
                0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ],
        ),
        (
            '2',
            &[
                0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
            ],
        ),
        (
            '3',
            &[
                0b11110, 0b00001, 0b00110, 0b00001, 0b00001, 0b10001, 0b01110,
            ],
        ),
        (
            '4',
            &[
                0b00011, 0b00101, 0b01001, 0b10001, 0b11111, 0b00001, 0b00001,
            ],
        ),
        (
            '5',
            &[
                0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
            ],
        ),
        (
            '6',
            &[
                0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
        ),
        (
            '7',
            &[
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b10000,
            ],
        ),
        (
            '8',
            &[
                0b01110, 0b10001, 0b01110, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
        ),
        (
            '9',
            &[
                0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b10001, 0b01110,
            ],
        ),
    ];

    let char_w = 6;
    let char_h = 7;
    let start_x = 4;
    let start_y = 4;

    for (ci, ch) in text.chars().enumerate() {
        let glyph = font.iter().find(|(c, _)| *c == ch).map(|(_, g)| *g);
        if let Some(glyph) = glyph {
            for (ri, row) in glyph.iter().enumerate() {
                for bit in 0..5 {
                    if row & (1 << (4 - bit)) != 0 {
                        let px = start_x + ci * char_w + bit;
                        let py = start_y + ri;
                        if px >= 0 && (px as u32) < width && py >= 0 && (py as u32) < height {
                            let i = ((py as u32 * width + px as u32) * 4) as usize;
                            image.pixels[i] = 0;
                            image.pixels[i + 1] = 0;
                            image.pixels[i + 2] = 0;
                        }
                    }
                }
            }
        }
    }
}

/// Draw ground grid for contact sheet panels.
fn draw_ground_ssao(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    center: Vec3,
    extent: f64,
    view: &Mat4,
    mvp: &Mat4,
    rw: u32,
    rh: u32,
) {
    let z_ground = center.z - extent * 0.5;
    let step = extent / 10.0;
    let half = extent * 0.6;
    let color = Vec3::new(230.0, 230.0, 230.0);

    for i in -10..=10i32 {
        let x = center.x + i as f64 * step;
        let pts = [
            Vec3::new(x, center.y - half, z_ground),
            Vec3::new(x, center.y + half, z_ground),
        ];
        draw_line_world_ssao(image, zbuffer, pts[0], pts[1], view, mvp, color, 1, rw, rh);

        let y = center.y + i as f64 * step;
        let pts = [
            Vec3::new(center.x - half, y, z_ground),
            Vec3::new(center.x + half, y, z_ground),
        ];
        draw_line_world_ssao(image, zbuffer, pts[0], pts[1], view, mvp, color, 1, rw, rh);
    }
}

/// Draw a line into the image with z-buffer (contact sheet version).
fn draw_line_world_ssao(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    p0: Vec3,
    p1: Vec3,
    view: &Mat4,
    mvp: &Mat4,
    color: Vec3,
    width: i32,
    rw: u32,
    rh: u32,
) {
    let tp0 = mvp.transform_point(p0);
    let tp1 = mvp.transform_point(p1);
    let s0 = Vec3::new(
        (tp0.x + 1.0) * 0.5 * (rw as f64 - 1.0),
        (1.0 - (tp0.y + 1.0) * 0.5) * (rh as f64 - 1.0),
        tp0.z,
    );
    let s1 = Vec3::new(
        (tp1.x + 1.0) * 0.5 * (rw as f64 - 1.0),
        (1.0 - (tp1.y + 1.0) * 0.5) * (rh as f64 - 1.0),
        tp1.z,
    );

    let x0 = s0.x.round() as i32;
    let y0 = s0.y.round() as i32;
    let x1 = s1.x.round() as i32;
    let y1 = s1.y.round() as i32;

    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx - dy;

    let mut x = x0;
    let mut y = y0;
    let n = dx.max(dy).max(1);

    for i in 0..=n {
        let t = i as f64 / n as f64;
        let z = s0.z + (s1.z - s0.z) * t;
        let idx = (y as u32 * rw + x as u32) as usize;
        if x >= 0 && x < rw as i32 && y >= 0 && y < rh as i32 {
            if z < zbuffer[idx] {
                zbuffer[idx] = z;
                for dy2 in -(width / 2)..=(width / 2) {
                    for dx2 in -(width / 2)..=(width / 2) {
                        let nx = x + dx2;
                        let ny = y + dy2;
                        if nx >= 0 && nx < rw as i32 && ny >= 0 && ny < rh as i32 {
                            let nidx = (ny as u32 * rw + nx as u32) as usize;
                            image.pixels[nidx] = color.x as u8;
                            image.pixels[nidx + 1] = color.y as u8;
                            image.pixels[nidx + 2] = color.z as u8;
                            image.pixels[nidx + 3] = 255;
                        }
                    }
                }
            }
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x += sx;
        }
        if e2 < dx {
            err += dx;
            y += sy;
        }
    }
}

/// Rasterize triangles for contact sheet (no edge outlines).
fn rasterize_triangles_contact(
    image: &mut RasterImage,
    zbuffer: &mut Vec<f64>,
    screen_verts: &[Vec3],
    depths: &[f64],
    faces: &[crate::mesh::Face],
    face_normals: &[Vec3],
    shaded_vertices: &[Vec3],
    face_color: Vec3,
) {
    let width = image.width as f64;
    let height = image.height as f64;

    let view_dir_cam = Vec3::new(0.0, 0.0, 1.0);

    for fi in 0..faces.len() {
        let f = &faces[fi];
        let tri = [
            screen_verts[f.a as usize],
            screen_verts[f.b as usize],
            screen_verts[f.c as usize],
        ];

        if tri[0].x == tri[1].x
            && tri[1].x == tri[2].x
            && tri[0].y == tri[1].y
            && tri[1].y == tri[2].y
        {
            continue;
        }

        let min_x = tri[0].x.min(tri[1].x).min(tri[2].x).floor().max(0.0) as u32;
        let max_x = tri[0].x.max(tri[1].x).max(tri[2].x).ceil().min(width - 1.0) as u32;
        let min_y = tri[0].y.min(tri[1].y).min(tri[2].y).floor().max(0.0) as u32;
        let max_y = tri[0]
            .y
            .max(tri[1].y)
            .max(tri[2].y)
            .ceil()
            .min(height - 1.0) as u32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let v0 = tri[0];
        let v1 = tri[1];
        let v2 = tri[2];
        let e0 = Vec3::new(v1.x - v0.x, v1.y - v0.y, 0.0);
        let e1 = Vec3::new(v2.x - v0.x, v2.y - v0.y, 0.0);
        let denom = e0.x * e1.y - e0.y * e1.x;
        if denom.abs() < 1e-12 {
            continue;
        }

        // Back-face culling
        let n = face_normals[fi];
        if n.dot(&view_dir_cam) <= 0.0 {
            continue;
        }

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f64;
                let py = y as f64;
                let d20x = px - v0.x;
                let d20y = py - v0.y;
                let u = (d20x * e1.y - d20y * e1.x) / denom;
                let v = (e0.x * d20y - e0.y * d20x) / denom;
                let w = 1.0 - u - v;

                let eps = 1e-4;
                if u < -eps
                    || v < -eps
                    || w < -eps
                    || u > 1.0 + eps
                    || v > 1.0 + eps
                    || w > 1.0 + eps
                {
                    continue;
                }

                let z =
                    w * depths[f.a as usize] + u * depths[f.b as usize] + v * depths[f.c as usize];
                let idx = (y * image.width + x) as usize;
                if z >= zbuffer[idx] - 1e-6 {
                    continue;
                }
                zbuffer[idx] = z;

                let tri_shade = [
                    shaded_vertices[f.a as usize],
                    shaded_vertices[f.b as usize],
                    shaded_vertices[f.c as usize],
                ];
                let mut interp = tri_shade[0] * w + tri_shade[1] * u + tri_shade[2] * v;
                interp = Vec3::new(
                    interp.x * face_color.x / 255.0,
                    interp.y * face_color.y / 255.0,
                    interp.z * face_color.z / 255.0,
                );
                interp.x = interp.x.clamp(0.0, 255.0);
                interp.y = interp.y.clamp(0.0, 255.0);
                interp.z = interp.z.clamp(0.0, 255.0);

                image.set_pixel(x, y, interp.x as u8, interp.y as u8, interp.z as u8, 255);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_blank_check() {
        // Just ensure render_scene doesn't panic with a simple box
        let mesh = crate::mesh::box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let rm = RenderMesh::from_mesh(&mesh, Vec3::new(100.0, 150.0, 200.0));
        let camera = Camera::default();
        let img = render_scene(
            &[rm],
            100,
            100,
            &camera,
            2,
            Vec3::new(255.0, 255.0, 255.0),
            true,
            true,
            false,
        )
        .unwrap();
        assert_eq!(img.width, 100);
        assert_eq!(img.height, 100);
        assert_eq!(img.pixels.len(), 100 * 100 * 4);
    }
}
