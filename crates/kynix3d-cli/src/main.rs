//! Kynix3D CLI — pure-Rust headless 3D modeling toolkit.
//!
//! Usage:
//!   kynix3d create NAME [--backend B]
//!   kynix3d add <primitive> --name N --size W H D [--at X Y Z]
//!   kynix3d subtract <target> <tool>
//!   kynix3d union <target> <tool>
//!   kynix3d intersect <target> <tool>
//!   kynix3d move <part> --by X Y Z
//!   kynix3d rotate <part> --axis x|y|z --deg D [--pivot X Y Z]
//!   kynix3d scale <part> <factor>
//!   kynix3d delete <name>
//!   kynix3d rename <old> <new>
//!   kynix3d color <part> <color>
//!   kynix3d list [--json]
//!   kynix3d info <part> [--json]
//!   kynix3d screenshot -o view.png [--view ...]
//!   kynix3d check [--json] [--strict]
//!   kynix3d export -o out.stl|obj|glb [--format F]
//!   kynix3d undo | redo | history
//!   kynix3d render <model_file> -o out.png
//!   kynix3d validate <model_file> [--json] [--strict]

use clap::{Parser, Subcommand};
use kynix3d_core::errors::{KynixError, Result};
use kynix3d_core::export::{self, Format};
use kynix3d_core::math::Vec3;
use kynix3d_core::mesh::{self, Mesh};
use kynix3d_core::scene::{Operation, Scene, SCENE_FILE};
use kynix3d_core::validate;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "kynix3d",
    version,
    about = "Pure-Rust headless 3D modeling toolkit"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new scene project
    Create {
        name: String,
        #[arg(long, default_value = "mesh")]
        backend: String,
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Add a primitive part
    Add {
        primitive: String,
        #[arg(long)]
        name: String,
        #[arg(long, num_args = 3)]
        size: Option<Vec<f64>>,
        #[arg(long, num_args = 3)]
        at: Option<Vec<f64>>,
        #[arg(long)]
        radius: Option<f64>,
        #[arg(long)]
        height: Option<f64>,
        #[arg(long)]
        color: Option<String>,
    },
    /// Subtract (cut) tool from target
    Subtract { target: String, tool: String },
    /// Union target with tool
    Union { target: String, tool: String },
    /// Intersect target with tool
    Intersect { target: String, tool: String },
    /// Move a part
    Move {
        part: String,
        #[arg(long, num_args = 3)]
        by: Vec<f64>,
    },
    /// Rotate a part
    Rotate {
        part: String,
        #[arg(long, default_value = "Z")]
        axis: String,
        #[arg(long)]
        deg: f64,
    },
    /// Scale a part
    Scale { part: String, factor: f64 },
    /// Delete a part
    Delete { name: String },
    /// Rename a part
    Rename { old: String, new: String },
    /// Set part color
    Color { part: String, color: String },
    /// List parts
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show part info
    Info {
        part: String,
        #[arg(long)]
        json: bool,
    },
    /// Render a screenshot
    Screenshot {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "iso")]
        view: String,
        #[arg(long)]
        only: Option<String>,
        #[arg(long)]
        hide: Option<String>,
        #[arg(long)]
        ssao: bool,
    },
    /// Render 4-view contact sheet studio render
    Views {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        ssao: bool,
    },
    /// Validate the scene
    Check {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        strict: bool,
    },
    /// Export the scene
    Export {
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long)]
        format: Option<String>,
        #[arg(long)]
        fused: bool,
        #[arg(long)]
        per_part: bool,
    },
    /// Undo last operation
    Undo,
    /// Redo last undone operation
    Redo,
    /// Show operation history
    History,
    /// Render a model file (STL/OBJ) to PNG
    Render {
        model: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "iso")]
        view: String,
    },
    /// Validate a model file
    Validate {
        model: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        strict: bool,
    },
    /// Chamfer edges of all parts in the scene
    Chamfer {
        #[arg(long)]
        distance: f64,
        #[arg(long, default_value = "30")]
        angle: f64,
    },
    /// Bevel (fillet) edges of all parts in the scene
    Bevel {
        #[arg(long)]
        radius: f64,
        #[arg(long, default_value = "30")]
        angle: f64,
        #[arg(long, default_value = "3")]
        segments: usize,
    },
    /// Shell / solidify all parts in the scene
    Shell {
        #[arg(long)]
        thickness: f64,
    },
    /// Catmull-Clark subdivision all parts in the scene
    Subdivide {
        #[arg(long, default_value = "1")]
        iterations: usize,
    },
    /// Start HTTP server
    Serve {
        #[arg(long, default_value = "8080")]
        port: u16,
    },
}

fn main() {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("error: {}", e);
            std::process::exit(2);
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    match cli.command {
        Commands::Create { name, backend, dir } => cmd_create(&name, &backend, dir.as_deref()),
        Commands::Add {
            primitive,
            name,
            size,
            at,
            radius,
            height,
            color,
        } => cmd_add(&primitive, &name, size, at, radius, height, color),
        Commands::Subtract { target, tool } => cmd_boolean(&target, &tool, "subtract"),
        Commands::Union { target, tool } => cmd_boolean(&target, &tool, "union"),
        Commands::Intersect { target, tool } => cmd_boolean(&target, &tool, "intersect"),
        Commands::Move { part, by } => cmd_move(&part, &by),
        Commands::Rotate { part, axis, deg } => cmd_rotate(&part, &axis, deg),
        Commands::Scale { part, factor } => cmd_scale(&part, factor),
        Commands::Delete { name } => cmd_delete(&name),
        Commands::Rename { old, new } => cmd_rename(&old, &new),
        Commands::Color { part, color } => cmd_color(&part, &color),
        Commands::List { json } => cmd_list(json),
        Commands::Info { part, json } => cmd_info(&part, json),
        Commands::Screenshot {
            output,
            view,
            only,
            hide,
            ssao,
        } => cmd_screenshot(&output, &view, only, hide, ssao),
        Commands::Views { output, ssao } => cmd_views(&output, ssao),
        Commands::Check { json, strict } => cmd_check(json, strict),
        Commands::Export {
            output,
            format,
            fused,
            per_part,
        } => cmd_export(&output, format, fused, per_part),
        Commands::Undo => cmd_undo(),
        Commands::Redo => cmd_redo(),
        Commands::History => cmd_history(),
        Commands::Render {
            model,
            output,
            view,
        } => cmd_render(&model, &output, &view),
        Commands::Validate {
            model,
            json,
            strict,
        } => cmd_validate_file(&model, json, strict),
        Commands::Chamfer { distance, angle } => cmd_chamfer(distance, angle),
        Commands::Bevel {
            radius,
            angle,
            segments,
        } => cmd_bevel(radius, angle, segments),
        Commands::Shell { thickness } => cmd_shell(thickness),
        Commands::Subdivide { iterations } => cmd_subdivide(iterations),
        Commands::Serve { port } => cmd_serve(port),
    }
}

fn find_scene() -> Result<PathBuf> {
    let cwd_scene = Path::new(SCENE_FILE);
    if cwd_scene.is_file() {
        return Ok(cwd_scene.to_path_buf());
    }
    // Check parent directories
    let mut dir = std::env::current_dir()?;
    loop {
        let Some(parent) = dir.parent() else {
            return Err(KynixError::SceneNotFound {
                path: SCENE_FILE.to_string(),
            });
        };
        dir = parent.to_path_buf();
        let candidate = dir.join(SCENE_FILE);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
}

fn load_scene() -> Result<(Scene, PathBuf)> {
    let path = find_scene()?;
    let scene = Scene::load(&path)?;
    Ok((scene, path))
}

fn cmd_create(name: &str, backend: &str, dir: Option<&Path>) -> Result<i32> {
    let dir = dir.unwrap_or(Path::new("."));
    let project_dir = dir.join(name);
    std::fs::create_dir_all(&project_dir)?;
    let scene_path = project_dir.join(SCENE_FILE);
    let mut scene = Scene::new(name, backend);
    scene.save(&scene_path)?;
    println!("created project {} at {}", name, project_dir.display());
    Ok(0)
}

fn cmd_add(
    primitive: &str,
    name: &str,
    size: Option<Vec<f64>>,
    at: Option<Vec<f64>>,
    radius: Option<f64>,
    height: Option<f64>,
    color: Option<String>,
) -> Result<i32> {
    let (mut scene, path) = load_scene()?;

    let params = serde_json::json!({
        "primitive": primitive,
        "size": size,
        "at": at,
        "radius": radius,
        "height": height,
    });

    scene.apply(Operation::Add {
        name: name.to_string(),
        primitive: primitive.to_string(),
        params,
        color,
    });
    scene.save(&path)?;
    println!("added part '{}'", name);
    Ok(0)
}

fn cmd_boolean(target: &str, tool: &str, op: &str) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    let operation = match op {
        "subtract" => Operation::Subtract {
            target: target.to_string(),
            tool: tool.to_string(),
        },
        "union" => Operation::Union {
            target: target.to_string(),
            tool: tool.to_string(),
        },
        "intersect" => Operation::Intersect {
            target: target.to_string(),
            tool: tool.to_string(),
        },
        _ => return Err(KynixError::other("unknown boolean operation")),
    };
    scene.apply(operation);
    scene.save(&path)?;
    println!("{} {} {}", op, target, tool);
    Ok(0)
}

fn cmd_move(part: &str, by: &[f64]) -> Result<i32> {
    if by.len() != 3 {
        return Err(KynixError::InvalidTranslateOffset(by.to_vec()));
    }
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Move {
        name: part.to_string(),
        by: [by[0], by[1], by[2]],
    });
    scene.save(&path)?;
    println!("moved {}", part);
    Ok(0)
}

fn cmd_rotate(part: &str, axis: &str, deg: f64) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Rotate {
        name: part.to_string(),
        deg,
        axis: Some(axis.to_string()),
        pivot: None,
    });
    scene.save(&path)?;
    println!("rotated {} {} deg about {}", part, deg, axis);
    Ok(0)
}

fn cmd_scale(part: &str, factor: f64) -> Result<i32> {
    if factor <= 0.0 {
        return Err(KynixError::InvalidScaleFactor(factor));
    }
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Scale {
        name: part.to_string(),
        factor,
        pivot: None,
    });
    scene.save(&path)?;
    println!("scaled {} by {}", part, factor);
    Ok(0)
}

fn cmd_delete(name: &str) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Delete {
        name: name.to_string(),
    });
    scene.save(&path)?;
    println!("deleted {}", name);
    Ok(0)
}

fn cmd_rename(old: &str, new: &str) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Rename {
        old: old.to_string(),
        new: new.to_string(),
    });
    scene.save(&path)?;
    println!("renamed {} -> {}", old, new);
    Ok(0)
}

fn cmd_color(part: &str, color: &str) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Color {
        name: part.to_string(),
        color: Some(color.to_string()),
    });
    scene.save(&path)?;
    println!("colored {} {}", part, color);
    Ok(0)
}

fn cmd_list(json: bool) -> Result<i32> {
    let (scene, _) = load_scene()?;
    let names = scene.part_names();
    if json {
        let out = serde_json::json!({
            "parts": names,
            "scene_revision": scene.revision,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        for name in &names {
            println!("{}", name);
        }
    }
    Ok(0)
}

fn cmd_info(part: &str, json: bool) -> Result<i32> {
    let (scene, _) = load_scene()?;
    if !scene.has_part(part) {
        return Err(KynixError::UnknownPart {
            name: part.to_string(),
            available: scene.part_names().join(", "),
        });
    }
    let pd = &scene.parts[part];
    if json {
        println!("{}", serde_json::to_string_pretty(pd)?);
    } else {
        println!("name: {}", pd.name);
        println!("primitive: {}", pd.primitive);
        if let Some(color) = &pd.color {
            println!("color: {}", color);
        }
    }
    Ok(0)
}

fn cmd_screenshot(
    output: &Path,
    view: &str,
    _only: Option<String>,
    _hide: Option<String>,
    ssao: bool,
) -> Result<i32> {
    let (scene, _) = load_scene()?;
    // Build meshes from scene and render
    let meshes = build_scene_meshes(&scene)?;
    if meshes.is_empty() {
        return Err(KynixError::NothingToRender);
    }

    use kynix3d_core::rasterizer::{self, Camera, RenderMesh};

    let rmeshes: Vec<RenderMesh> = meshes
        .iter()
        .map(|(name, m)| {
            let color = scene
                .parts
                .get(name)
                .and_then(|p| p.color.as_deref())
                .map(parse_hex_color)
                .unwrap_or(Vec3::new(100.0, 150.0, 200.0));
            RenderMesh::from_mesh(m, color)
        })
        .collect();

    let camera = Camera::default();
    let mut img = rasterizer::render_scene(
        &rmeshes,
        800,
        600,
        &camera,
        2,
        Vec3::new(255.0, 255.0, 255.0),
        true,
        true,
        false,
    )?;

    // Apply SSAO if requested
    if ssao {
        // We need zbuffer and mvp for SSAO, but render_scene doesn't return them.
        // For now, just save without SSAO (the CLI can be extended later).
        eprintln!("SSAO not yet available in CLI screenshot (requires zbuffer access)");
    }

    // Save as PNG
    let img_buffer = image::RgbaImage::from_raw(img.width, img.height, img.pixels.clone())
        .ok_or_else(|| KynixError::other("failed to create image buffer"))?;
    img_buffer.save(output)?;
    println!("rendered to {}", output.display());
    Ok(0)
}

fn cmd_views(output: &Path, ssao: bool) -> Result<i32> {
    let (scene, _) = load_scene()?;
    let meshes = scene.build_meshes()?;
    if meshes.is_empty() {
        return Err(KynixError::NothingToRender);
    }

    use kynix3d_core::rasterizer::{self, Camera, RenderMesh};

    let rmeshes: Vec<RenderMesh> = meshes
        .iter()
        .map(|(name, m)| {
            let color = scene
                .parts
                .get(name)
                .and_then(|p| p.color.as_deref())
                .map(parse_hex_color)
                .unwrap_or(Vec3::new(100.0, 150.0, 200.0));
            RenderMesh::from_mesh(m, color)
        })
        .collect();

    let camera = Camera::default();
    let img = rasterizer::contact_sheet(
        &rmeshes,
        1200,
        900,
        &camera,
        2,
        Vec3::new(255.0, 255.0, 255.0),
        true,
        true,
        false,
        ssao,
    )?;

    let img_buffer = image::RgbaImage::from_raw(img.width, img.height, img.pixels.clone())
        .ok_or_else(|| KynixError::other("failed to create image buffer"))?;
    img_buffer.save(output)?;
    println!("contact sheet saved to {}", output.display());
    Ok(0)
}

fn cmd_check(json: bool, strict: bool) -> Result<i32> {
    let (scene, _) = load_scene()?;
    let meshes = scene.build_meshes()?;
    let mesh_list: Vec<(String, Mesh)> = meshes.into_iter().collect();
    let report = validate::validate_model(&scene.name, &mesh_list, strict);

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("ok: {}", report.ok);
        for issue in &report.issues {
            println!(
                "[{}] {}: {}",
                issue.level,
                issue.part.as_deref().unwrap_or("scene"),
                issue.message
            );
        }
    }
    Ok(if report.ok { 0 } else { 1 })
}

fn cmd_chamfer(distance: f64, angle: f64) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Chamfer { distance, angle });
    scene.save(&path)?;
    println!("chamfered {} parts", scene.parts.len());
    Ok(0)
}

fn cmd_bevel(radius: f64, angle: f64, segments: usize) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Bevel {
        radius,
        angle,
        segments,
    });
    scene.save(&path)?;
    println!("beveled {} parts", scene.parts.len());
    Ok(0)
}

fn cmd_shell(thickness: f64) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Shell { thickness });
    scene.save(&path)?;
    println!("shelled {} parts", scene.parts.len());
    Ok(0)
}

fn cmd_subdivide(iterations: usize) -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    scene.apply(Operation::Subdivide { iterations });
    scene.save(&path)?;
    println!("subdivided {} parts", scene.parts.len());
    Ok(0)
}

fn cmd_export(output: &Path, format: Option<String>, fused: bool, _per_part: bool) -> Result<i32> {
    let (scene, _) = load_scene()?;
    let meshes = scene.build_meshes()?;
    let mesh_list: Vec<(String, Mesh)> = meshes.into_iter().collect();

    let fmt = if let Some(f) = format {
        Format::from_str(&f).ok_or_else(|| KynixError::other(format!("unknown format: {}", f)))?
    } else {
        Format::from_path(output).ok_or_else(|| {
            KynixError::other("cannot determine format from extension; use --format")
        })?
    };

    if fused && mesh_list.len() > 1 {
        // Union all parts
        let mut combined = mesh_list[0].1.clone();
        for (_, m) in &mesh_list[1..] {
            combined = kynix3d_core::boolean::union(&combined, m)?;
        }
        let single = vec![("fused".to_string(), combined)];
        export::export_assembly(&single, output, fmt)?;
    } else {
        export::export_assembly(&mesh_list, output, fmt)?;
    }

    println!("exported to {}", output.display());
    Ok(0)
}

fn cmd_undo() -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    if scene.undo() {
        scene.save(&path)?;
        println!("undone");
        Ok(0)
    } else {
        eprintln!("nothing to undo");
        Ok(2)
    }
}

fn cmd_redo() -> Result<i32> {
    let (mut scene, path) = load_scene()?;
    if scene.redo() {
        scene.save(&path)?;
        println!("redone");
        Ok(0)
    } else {
        eprintln!("nothing to redo");
        Ok(2)
    }
}

fn cmd_history() -> Result<i32> {
    let (scene, _) = load_scene()?;
    for (i, op) in scene.operations.iter().enumerate() {
        let applied = if i < scene.history_index { "*" } else { " " };
        println!("{} {}: {:?}", applied, i + 1, op);
    }
    Ok(0)
}

fn cmd_render(model: &Path, output: &Path, _view: &str) -> Result<i32> {
    // Load STL or OBJ and render
    let mesh = load_model_file(model)?;
    let rmesh =
        kynix3d_core::rasterizer::RenderMesh::from_mesh(&mesh, Vec3::new(100.0, 150.0, 200.0));
    let camera = kynix3d_core::rasterizer::Camera::default();
    let img = kynix3d_core::rasterizer::render_scene(
        &[rmesh],
        800,
        600,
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
    println!("rendered to {}", output.display());
    Ok(0)
}

fn cmd_validate_file(model: &Path, json: bool, strict: bool) -> Result<i32> {
    let mesh = load_model_file(model)?;
    let report = validate::validate_model("model", &[("model".to_string(), mesh)], strict);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("ok: {}", report.ok);
        for issue in &report.issues {
            println!(
                "[{}] {}: {}",
                issue.level,
                issue.part.as_deref().unwrap_or("model"),
                issue.message
            );
        }
    }
    Ok(if report.ok { 0 } else { 1 })
}

fn load_model_file(path: &Path) -> Result<Mesh> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext {
        "stl" => load_stl(path),
        "obj" => load_obj(path),
        _ => Err(KynixError::other(format!(
            "unsupported model format: {}",
            ext
        ))),
    }
}

fn load_stl(path: &Path) -> Result<Mesh> {
    let data = std::fs::read(path)?;
    let mut mesh = Mesh::new("stl_model");
    if data.len() < 84 {
        return Err(KynixError::other("invalid STL file"));
    }
    let num_triangles = u32::from_le_bytes(data[80..84].try_into().unwrap()) as usize;
    for i in 0..num_triangles {
        let offset = 84 + i * 50;
        if offset + 50 > data.len() {
            break;
        }
        let mut verts = [[0f32; 3]; 3];
        for v in 0..3 {
            let voff = offset + 12 + v * 12;
            verts[v][0] = f32::from_le_bytes(data[voff..voff + 4].try_into().unwrap());
            verts[v][1] = f32::from_le_bytes(data[voff + 4..voff + 8].try_into().unwrap());
            verts[v][2] = f32::from_le_bytes(data[voff + 8..voff + 12].try_into().unwrap());
        }
        let a = mesh.push_vertex(Vec3::new(
            verts[0][0] as f64,
            verts[0][1] as f64,
            verts[0][2] as f64,
        ));
        let b = mesh.push_vertex(Vec3::new(
            verts[1][0] as f64,
            verts[1][1] as f64,
            verts[1][2] as f64,
        ));
        let c = mesh.push_vertex(Vec3::new(
            verts[2][0] as f64,
            verts[2][1] as f64,
            verts[2][2] as f64,
        ));
        mesh.push_face(a, b, c);
    }
    mesh.fix_normals();
    Ok(mesh)
}

fn load_obj(path: &Path) -> Result<Mesh> {
    let content = std::fs::read_to_string(path)?;
    let mut mesh = Mesh::new("obj_model");
    let mut vertices: Vec<Vec3> = Vec::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        match parts[0] {
            "v" if parts.len() >= 4 => {
                vertices.push(Vec3::new(
                    parts[1].parse().unwrap_or(0.0),
                    parts[2].parse().unwrap_or(0.0),
                    parts[3].parse().unwrap_or(0.0),
                ));
            }
            "f" if parts.len() >= 4 => {
                let mut indices = Vec::new();
                for p in &parts[1..4] {
                    let idx: usize = p.parse().unwrap_or(1);
                    // OBJ is 1-based
                    let vidx = if idx > 0 { idx - 1 } else { 0 };
                    if vidx < vertices.len() {
                        let v = vertices[vidx];
                        let vi = mesh.push_vertex(v);
                        indices.push(vi);
                    }
                }
                if indices.len() == 3 {
                    mesh.push_face(indices[0], indices[1], indices[2]);
                }
            }
            _ => {}
        }
    }
    mesh.fix_normals();
    Ok(mesh)
}

fn build_scene_meshes(scene: &Scene) -> Result<Vec<(String, Mesh)>> {
    scene.build_meshes()
}

fn build_primitive_from_scene(primitive: &str, params: &serde_json::Value) -> Result<Mesh> {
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

    let size = params
        .get("size")
        .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok());
    let at = params
        .get("at")
        .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok())
        .map(Vec3::from);
    let radius = params.get("radius").and_then(|v| v.as_f64());
    let height = params.get("height").and_then(|v| v.as_f64());
    let radius_bottom = params.get("radius_bottom").and_then(|v| v.as_f64());
    let radius_top = params.get("radius_top").and_then(|v| v.as_f64());
    let major_radius = params.get("major_radius").and_then(|v| v.as_f64());
    let minor_radius = params.get("minor_radius").and_then(|v| v.as_f64());
    let outer_radius = params.get("outer_radius").and_then(|v| v.as_f64());
    let inner_radius = params.get("inner_radius").and_then(|v| v.as_f64());
    let segments = params
        .get("segments")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize);
    let subdivisions = params
        .get("subdivisions")
        .and_then(|v| v.as_u64())
        .map(|v| v as u32);
    let length = params.get("length").and_then(|v| v.as_f64());
    let width = params.get("width").and_then(|v| v.as_f64());
    let points = params
        .get("points")
        .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok());
    let angle = params.get("angle").and_then(|v| v.as_f64());
    let pitch = params.get("pitch").and_then(|v| v.as_f64());
    let thread_height = params.get("thread_height").and_then(|v| v.as_f64());
    let profile = params
        .get("profile")
        .and_then(|v| serde_json::from_value::<Vec<[f64; 2]>>(v.clone()).ok());
    let path = params
        .get("path")
        .and_then(|v| serde_json::from_value::<Vec<[f64; 3]>>(v.clone()).ok());
    let count = params.get("count").and_then(|v| v.as_u64()).map(|v| v as usize);
    let spacing = params.get("spacing").and_then(|v| v.as_f64());
    let direction = params
        .get("direction")
        .and_then(|v| serde_json::from_value::<[f64; 3]>(v.clone()).ok());
    let text = params.get("text").and_then(|v| v.as_str().map(|s| s.to_string()));
    let font_size = params.get("font_size").and_then(|v| v.as_f64());
    let axis = params
        .get("axis")
        .and_then(|v| v.as_str().map(|s| s.to_string()));

    let pp = PrimitiveParams {
        primitive: prim,
        at,
        axis,
        size,
        radius,
        height,
        radius_bottom,
        radius_top,
        major_radius,
        minor_radius,
        outer_radius,
        inner_radius,
        segments,
        subdivisions,
        length,
        width,
        points,
        angle,
        pitch,
        thread_height,
        profile,
        path,
        count,
        spacing,
        direction,
        text,
        font_size,
    };

    pp.build()
}

fn parse_hex_color(value: &str) -> Vec3 {
    let raw = value.trim().trim_start_matches('#');
    if raw.len() == 6 {
        if let Ok(rgb) = u32::from_str_radix(raw, 16) {
            return Vec3::new(
                ((rgb >> 16) & 0xff) as f64,
                ((rgb >> 8) & 0xff) as f64,
                (rgb & 0xff) as f64,
            );
        }
    }
    Vec3::new(100.0, 150.0, 200.0)
}

fn cmd_serve(port: u16) -> Result<i32> {
    let addr = format!("127.0.0.1:{}", port);
    println!("Starting Kynix3D HTTP server on http://{}", addr);
    std::process::Command::new("kynix3d-http")
        .arg("--port")
        .arg(port.to_string())
        .arg("--scene")
        .arg(find_scene().unwrap_or_else(|_| PathBuf::from(SCENE_FILE)))
        .spawn()
        .map_err(|e| KynixError::other(format!("failed to start kynix3d-http: {}", e)))?;
    println!("HTTP server started on http://{}", addr);
    Ok(0)
}
