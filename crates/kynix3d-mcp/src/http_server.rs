//! Kynix3D HTTP Server — HTTP/1.1 worker crate.
//! Provides a RESTful HTTP interface to Kynix3D:
//!   GET  /          — server info
//!   GET  /preview   — render scene to PNG (query: width, height)
//!   POST /run       — execute a Sculta-Pipe pipe string (body: {pipe: ...})
//!   GET  /export    — export scene to STL/OBJ/GLB/PLY/STEP (query: path, format)
//!   GET  /health    — health check

use std::collections::HashMap;
use std::io::{Cursor, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

use kynix3d_core::errors::KynixError;
use kynix3d_core::pipe::{eval_pipe, PipeNode};
use kynix3d_core::rasterizer::{Camera, RenderMesh, render_scene};
use kynix3d_core::math::Vec3;
use serde_json::Value;

fn main() -> std::io::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:8080")?;
    println!("Kynix3D HTTP server listening on http://127.0.0.1:8080");
    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                thread::spawn(move || {
                    if let Err(e) = handle_connection(stream) {
                        eprintln!("HTTP error: {}", e);
                    }
                });
            }
            Err(e) => eprintln!("Accept error: {}", e),
        }
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(10)))?;

    // Read all available data in one go
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if n < tmp.len() {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(e) => return Err(e),
        }
    }

    let req_str = String::from_utf8_lossy(&buf);
    let (header_part, body) = match req_str.find("\r\n\r\n") {
        Some(idx) => (&req_str[..idx], &req_str[idx + 4..]),
        None => {
            return send_response(stream, 400, "Bad Request", b"Bad request");
        }
    };

    let first_line = header_part.lines().next().unwrap_or("");
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 2 {
        return send_response(stream, 400, "Bad Request", b"Bad request");
    }
    let method = parts[0];
    let path = parts[1];

    // Parse query string
    let (path_no_query, query) = if let Some(idx) = path.find('?') {
        (&path[..idx], &path[idx + 1..])
    } else {
        (path, "")
    };

    match (method, path_no_query) {
        ("GET", "/") => {
            let body_str = r#"{"name":"kynix3d-http","version":"0.3.0","endpoints":["GET /","GET /preview","POST /run","GET /export","GET /health"]}"#;
            send_response(stream, 200, "application/json", body_str.as_bytes())
        }
        ("GET", "/health") => {
            send_response(stream, 200, "application/json", b"{\"status\":\"ok\"}")
        }
        ("GET", "/preview") => {
            let params = parse_query(query);
            let width = params.get("width").and_then(|v| v.parse::<u32>().ok()).unwrap_or(800);
            let height = params.get("height").and_then(|v| v.parse::<u32>().ok()).unwrap_or(600);

            let mesh = kynix3d_core::mesh::box_mesh(Vec3::new(40.0, 20.0, 10.0));
            let rm = kynix3d_core::rasterizer::RenderMesh::from_mesh(&mesh, Vec3::new(100.0, 150.0, 200.0));
            let camera = Camera::default();
            let img = render_scene(
                &[rm], width, height, &camera, 2,
                Vec3::new(255.0, 255.0, 255.0), true, true, false,
            ).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;

            let img_buffer = image::RgbaImage::from_raw(img.width, img.height, img.pixels.clone())
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "image buffer error"))?;
            let mut png_buf = Vec::new();
            img_buffer.write_to(&mut Cursor::new(&mut png_buf), image::ImageFormat::Png)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            send_response(stream, 200, "image/png", &png_buf)
        }
        ("POST", "/run") => {
            let json: Value = serde_json::from_slice(body.as_bytes())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e.to_string()))?;
            let pipe_json = json.get("pipe")
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing 'pipe'"))?;
            let node: PipeNode = serde_json::from_value(pipe_json.clone())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("invalid pipe: {}", e)))?;
            let mesh = eval_pipe(&node)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let result = serde_json::json!({
                "vertex_count": mesh.vertex_count(),
                "face_count": mesh.face_count(),
                "volume_mm3": mesh.volume(),
                "area_mm2": mesh.area(),
                "watertight": mesh.is_watertight(),
                "winding_consistent": mesh.is_winding_consistent(),
            });
            send_response(stream, 200, "application/json", serde_json::to_string(&result).unwrap().as_bytes())
        }
        ("GET", "/export") => {
            let params = parse_query(query);
            let output = params.get("output").ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing 'output'"))?;
            let format = params.get("format").ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing 'format'"))?;

            let mesh = kynix3d_core::mesh::box_mesh(Vec3::new(40.0, 20.0, 10.0));
            let fmt = match format.as_str() {
                "stl" => kynix3d_core::export::Format::Stl,
                "obj" => kynix3d_core::export::Format::Obj,
                "glb" => kynix3d_core::export::Format::Glb,
                "ply" => kynix3d_core::export::Format::Ply,
                "step" => kynix3d_core::export::Format::Step,
                _ => return send_response(stream, 400, "text/plain", b"unknown format"),
            };
            kynix3d_core::export::export_mesh(&mesh, std::path::Path::new(output), fmt)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            send_response(stream, 200, "application/json", b"{\"status\":\"exported\"}")
        }
        _ => {
            send_response(stream, 404, "text/plain", b"Not Found")
        }
    }
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for pair in query.split('&') {
        if let Some(idx) = pair.find('=') {
            m.insert(pair[..idx].to_string(), pair[idx + 1..].to_string());
        }
    }
    m
}

fn send_response(mut stream: TcpStream, status: u16, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let status_line = match status {
        200 => "HTTP/1.1 200 OK",
        400 => "HTTP/1.1 400 Bad Request",
        404 => "HTTP/1.1 404 Not Found",
        _ => "HTTP/1.1 500 Internal Server Error",
    };
    let response = format!(
        "{}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status_line, content_type, body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.write_all(body)?;
    Ok(())
}
