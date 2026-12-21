//! Small configurable HTTP/1.1 server for scene preview, pipe evaluation, and export.
use kynix3d_core::math::Vec3;
use kynix3d_core::pipe::{eval_pipe, PipeNode};
use kynix3d_core::rasterizer::{render_scene, Camera, RenderMesh};
use kynix3d_core::scene::Scene;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

#[derive(Clone)]
struct Config {
    port: u16,
    scene: Option<PathBuf>,
    pipe: Option<String>,
}

fn main() -> std::io::Result<()> {
    let mut cfg = Config {
        port: 8080,
        scene: None,
        pipe: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => cfg.port = args.next().and_then(|v| v.parse().ok()).unwrap_or(8080),
            "--scene" => cfg.scene = args.next().map(PathBuf::from),
            "--pipe" => cfg.pipe = args.next(),
            _ => {}
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", cfg.port))?;
    println!(
        "Kynix3D HTTP server listening on http://127.0.0.1:{}",
        cfg.port
    );
    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            let c = cfg.clone();
            thread::spawn(move || {
                if let Err(e) = handle_connection(stream, &c) {
                    eprintln!("HTTP error: {}", e);
                }
            });
        }
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream, cfg: &Config) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let header_end;
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return response(&mut stream, 400, "text/plain", b"Bad Request");
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(i) = find_header_end(&buf) {
            header_end = i;
            break;
        }
        if buf.len() > 1024 * 1024 {
            return response(&mut stream, 413, "text/plain", b"Request too large");
        }
    }
    let header = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header.lines();
    let first = lines.next().unwrap_or("");
    let mut fp = first.split_whitespace();
    let method = fp.next().unwrap_or("").to_string();
    let target = fp.next().unwrap_or("").to_string();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    if buf.len() < body_start + content_length {
        return response(&mut stream, 400, "text/plain", b"incomplete body");
    }
    let body = &buf[body_start..body_start + content_length];
    let (path, query) = target
        .split_once('?')
        .map(|(p, q)| (p.to_string(), q.to_string()))
        .unwrap_or((target, String::new()));
    let q = parse_query(&query);
    match (method.as_str(), path.as_str()) {
        ("GET", "/") => response(
            &mut stream,
            200,
            "application/json",
            br#"{"name":"kynix3d-http","version":"0.3.0","endpoints":["GET /","GET /preview","POST /run","GET /export","GET /health"]}"#,
        ),
        ("GET", "/health") => response(&mut stream, 200, "application/json", br#"{"status":"ok"}"#),
        ("GET", "/preview") => preview(&mut stream, cfg, &q),
        ("POST", "/run") => run_pipe(&mut stream, cfg, body),
        ("GET", "/export") => export_scene(&mut stream, cfg, &q),
        ("GET", _) => response(&mut stream, 404, "text/plain", b"Not Found"),
        ("POST", _) => response(&mut stream, 404, "text/plain", b"Not Found"),
        _ => response(&mut stream, 405, "text/plain", b"Method Not Allowed"),
    }
}
fn find_header_end(b: &[u8]) -> Option<usize> {
    b.windows(4).position(|w| w == b"\r\n\r\n")
}
fn parse_query(s: &str) -> HashMap<String, String> {
    s.split('&')
        .filter_map(|p| p.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}
fn scene(cfg: &Config) -> Option<Scene> {
    cfg.scene.as_deref().and_then(|p| Scene::load(p).ok())
}
fn meshes(cfg: &Config) -> kynix3d_core::errors::Result<Vec<(String, kynix3d_core::mesh::Mesh)>> {
    if let Some(s) = scene(cfg) {
        s.build_meshes()
    } else {
        Ok(vec![(
            "preview".into(),
            kynix3d_core::mesh::box_mesh(Vec3::new(40.0, 20.0, 10.0)),
        )])
    }
}
fn preview(
    stream: &mut TcpStream,
    cfg: &Config,
    q: &HashMap<String, String>,
) -> std::io::Result<()> {
    let width = q.get("width").and_then(|v| v.parse().ok()).unwrap_or(800);
    let height = q.get("height").and_then(|v| v.parse().ok()).unwrap_or(600);
    let ms = meshes(cfg).map_err(ioerr)?;
    let rms: Vec<_> = ms
        .iter()
        .map(|(_, m)| RenderMesh::from_mesh(m, Vec3::new(100.0, 150.0, 200.0)))
        .collect();
    let img = render_scene(
        &rms,
        width,
        height,
        &Camera::default(),
        2,
        Vec3::new(255.0, 255.0, 255.0),
        true,
        true,
        false,
    )
    .map_err(ioerr)?;
    let image = image::RgbaImage::from_raw(img.width, img.height, img.pixels)
        .ok_or_else(|| ioerr("image"))?;
    let mut out = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(ioerr)?;
    response(stream, 200, "image/png", &out)
}
fn run_pipe(stream: &mut TcpStream, cfg: &Config, body: &[u8]) -> std::io::Result<()> {
    let val: Value = if body.is_empty() {
        cfg.pipe
            .as_ref()
            .map(|p| serde_json::json!({"pipe":p}))
            .unwrap_or(Value::Null)
    } else {
        serde_json::from_slice(body).map_err(|_| ioerr("invalid JSON"))?
    };
    let p = val.get("pipe").ok_or_else(|| ioerr("missing pipe"))?;
    let node: PipeNode = serde_json::from_value(p.clone()).map_err(|_| ioerr("invalid pipe"))?;
    let m = eval_pipe(&node).map_err(ioerr)?;
    let out = serde_json::to_vec(&serde_json::json!({
        "vertex_count": m.vertex_count(),
        "face_count": m.face_count(),
        "volume_mm3": m.volume(),
        "area_mm2": m.area(),
        "watertight": m.is_watertight(),
    }))
    .unwrap();
    response(stream, 200, "application/json", &out)
}
fn export_scene(
    stream: &mut TcpStream,
    cfg: &Config,
    q: &HashMap<String, String>,
) -> std::io::Result<()> {
    let output = q.get("output").ok_or_else(|| ioerr("missing output"))?;
    let fmt = q
        .get("format")
        .and_then(|v| kynix3d_core::export::Format::from_str(v))
        .or_else(|| kynix3d_core::export::Format::from_path(Path::new(output)))
        .ok_or_else(|| ioerr("unknown format"))?;
    let ms = meshes(cfg).map_err(ioerr)?;
    kynix3d_core::export::export_assembly(&ms, Path::new(output), fmt).map_err(ioerr)?;
    response(stream, 200, "application/json", br#"{"status":"exported"}"#)
}
fn ioerr<E: ToString>(e: E) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Other, e.to_string())
}
fn response(stream: &mut TcpStream, status: u16, ct: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    };
    write!(
        stream,
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        reason,
        ct,
        body.len()
    )?;
    stream.write_all(body)
}
