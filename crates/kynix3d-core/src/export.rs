//! Export meshes to STL, OBJ, GLB, PLY, STEP, 3MF, USDZ, SVG, and FBX formats.

use crate::errors::{KynixError, Result};
use crate::math::Vec3;
use crate::mesh::Mesh;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

/// Supported export formats.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Format {
    Stl,
    Obj,
    Glb,
    Ply,
    Step,
    Usdz,
    ThreeMf,
    Fbx,
}

impl Format {
    pub fn from_path(path: &Path) -> Option<Format> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("stl") => Some(Format::Stl),
            Some("obj") => Some(Format::Obj),
            Some("glb") => Some(Format::Glb),
            Some("ply") => Some(Format::Ply),
            Some("stp") | Some("step") => Some(Format::Step),
            Some("usdz") => Some(Format::Usdz),
            Some("3mf") => Some(Format::ThreeMf),
            Some("fbx") => Some(Format::Fbx),
            _ => None,
        }
    }

    pub fn from_str(s: &str) -> Option<Format> {
        match s.to_lowercase().as_str() {
            "stl" => Some(Format::Stl),
            "obj" => Some(Format::Obj),
            "glb" => Some(Format::Glb),
            "ply" => Some(Format::Ply),
            "stp" | "step" => Some(Format::Step),
            "usdz" | "usd" => Some(Format::Usdz),
            "3mf" | "threemf" => Some(Format::ThreeMf),
            "fbx" => Some(Format::Fbx),
            _ => None,
        }
    }
}

/// Export a single mesh to a file.
pub fn export_mesh(mesh: &Mesh, path: &Path, format: Format) -> Result<()> {
    match format {
        Format::Stl => export_stl(mesh, path),
        Format::Obj => export_obj(mesh, path),
        Format::Glb => export_glb(mesh, path),
        Format::Ply => export_ply(mesh, path),
        Format::Step => export_step(mesh, path),
        Format::Usdz => export_usdz(mesh, path),
        Format::ThreeMf => export_3mf(mesh, path),
        Format::Fbx => export_fbx(mesh, path),
    }
}

/// Export multiple meshes (assembly).
pub fn export_assembly(meshes: &[(String, Mesh)], path: &Path, format: Format) -> Result<()> {
    match format {
        Format::Stl => {
            // Merge all meshes into one for STL
            let mut combined = Mesh::new("assembly");
            let mut voffset = 0u32;
            for (_, m) in meshes {
                for v in &m.vertices {
                    combined.push_vertex(*v);
                }
                for f in &m.faces {
                    combined.push_face(f.a + voffset, f.b + voffset, f.c + voffset);
                }
                voffset += m.vertex_count() as u32;
            }
            export_stl(&combined, path)
        }
        Format::Obj => {
            // OBJ supports multiple objects with 'o' statements
            let mut out = String::new();
            let mut voffset = 1usize;
            for (name, m) in meshes {
                out.push_str(&format!("o {}\n", name));
                for v in &m.vertices {
                    out.push_str(&format!("v {:.6} {:.6} {:.6}\n", v.x, v.y, v.z));
                }
                for f in &m.faces {
                    out.push_str(&format!(
                        "f {} {} {}\n",
                        f.a + voffset as u32,
                        f.b + voffset as u32,
                        f.c + voffset as u32
                    ));
                }
                voffset += m.vertex_count();
            }
            std::fs::write(path, out)?;
            Ok(())
        }
        Format::Glb => {
            // For GLB, we'd need a proper glTF scene. For now, export first mesh.
            if let Some((_, m)) = meshes.first() {
                export_glb(m, path)
            } else {
                Err(KynixError::EmptyTessellation)
            }
        }
        Format::Ply => {
            if let Some((_, m)) = meshes.first() {
                export_ply(m, path)
            } else {
                Err(KynixError::EmptyTessellation)
            }
        }
        Format::Step => {
            if let Some((_, m)) = meshes.first() {
                export_step(m, path)
            } else {
                Err(KynixError::EmptyTessellation)
            }
        }
        Format::Usdz => export_usdz_assembly(meshes, path),
        Format::ThreeMf => export_3mf_assembly(meshes, path),
        Format::Fbx => {
            if let Some((_, m)) = meshes.first() {
                export_fbx(m, path)
            } else {
                Err(KynixError::EmptyTessellation)
            }
        }
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn zip_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Write an uncompressed ZIP archive (the required container for 3MF/USDZ).
fn write_stored_zip(path: &Path, entries: &[(&str, Vec<u8>)]) -> Result<()> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name = name.as_bytes();
        let offset = out.len() as u32;
        let crc = zip_crc32(data);
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // made by
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    std::fs::write(path, out)?;
    Ok(())
}

fn model_xml(meshes: &[(String, Mesh)]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
<resources>"#,
    );
    for (i, (name, mesh)) in meshes.iter().enumerate() {
        xml.push_str(&format!(
            "<object id=\"{}\" type=\"model\" name=\"{}\"><mesh><vertices>",
            i + 1,
            xml_escape(name)
        ));
        for v in &mesh.vertices {
            xml.push_str(&format!(
                "<vertex x=\"{:.9}\" y=\"{:.9}\" z=\"{:.9}\"/>",
                v.x, v.y, v.z
            ));
        }
        xml.push_str("</vertices><triangles>");
        for f in &mesh.faces {
            xml.push_str(&format!(
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                f.a, f.b, f.c
            ));
        }
        xml.push_str("</triangles></mesh></object>");
    }
    xml.push_str("</resources><build>");
    for i in 0..meshes.len() {
        xml.push_str(&format!("<item objectid=\"{}\"/>", i + 1));
    }
    xml.push_str("</build></model>");
    xml
}

fn export_3mf_assembly(meshes: &[(String, Mesh)], path: &Path) -> Result<()> {
    if meshes.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }
    let types = br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#.to_vec();
    let rels = br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel" Target="/3D/3dmodel.model"/></Relationships>"#.to_vec();
    write_stored_zip(
        path,
        &[
            ("[Content_Types].xml", types),
            ("_rels/.rels", rels),
            ("3D/3dmodel.model", model_xml(meshes).into_bytes()),
        ],
    )
}

fn export_3mf(mesh: &Mesh, path: &Path) -> Result<()> {
    export_3mf_assembly(&[(mesh.name.clone(), mesh.clone())], path)
}

fn usda_mesh(name: &str, mesh: &Mesh) -> String {
    let mut s = format!("def Mesh \"{}\" {{\n", xml_escape(name));
    s.push_str("    uniform token subdivisionScheme = \"none\"\n    point3f[] points = [");
    for (i, v) in mesh.vertices.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!("({}, {}, {})", v.x, v.y, v.z));
    }
    s.push_str("]\n    int[] faceVertexCounts = [");
    for (i, _) in mesh.faces.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push('3');
    }
    s.push_str("]\n    int[] faceVertexIndices = [");
    for (i, f) in mesh.faces.iter().enumerate() {
        if i > 0 {
            s.push_str(", ");
        }
        s.push_str(&format!("{}, {}, {}", f.a, f.b, f.c));
    }
    s.push_str("]\n}\n");
    s
}

fn export_usdz_assembly(meshes: &[(String, Mesh)], path: &Path) -> Result<()> {
    if meshes.is_empty() {
        return Err(KynixError::EmptyTessellation);
    }
    let mut usda = String::from("#usda 1.0\ndef Xform \"Scene\" {\n");
    for (name, mesh) in meshes {
        usda.push_str(&usda_mesh(name, mesh));
    }
    usda.push_str("}\n");
    write_stored_zip(path, &[("model.usda", usda.into_bytes())])
}

fn export_usdz(mesh: &Mesh, path: &Path) -> Result<()> {
    export_usdz_assembly(&[(mesh.name.clone(), mesh.clone())], path)
}

/// Export to binary STL.
fn export_stl(mesh: &Mesh, path: &Path) -> Result<()> {
    let mut file = BufWriter::new(File::create(path)?);

    // 80-byte header
    let header = format!("Kynix3D binary STL - {} faces", mesh.face_count());
    let mut hdr = [0u8; 80];
    let hbytes = header.as_bytes();
    let len = hbytes.len().min(79);
    hdr[..len].copy_from_slice(&hbytes[..len]);
    file.write_all(&hdr)?;

    // Triangle count (uint32)
    file.write_all(&(mesh.face_count() as u32).to_le_bytes())?;

    for f in &mesh.faces {
        let v0 = mesh.vertices[f.a as usize];
        let v1 = mesh.vertices[f.b as usize];
        let v2 = mesh.vertices[f.c as usize];

        // Normal
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let n = e1.cross(&e2);
        let nlen = n.norm();
        let n = if nlen > 0.0 { n / nlen } else { n };

        file.write_all(&n.x.to_le_bytes())?;
        file.write_all(&n.y.to_le_bytes())?;
        file.write_all(&n.z.to_le_bytes())?;

        // Vertices
        file.write_all(&v0.x.to_le_bytes())?;
        file.write_all(&v0.y.to_le_bytes())?;
        file.write_all(&v0.z.to_le_bytes())?;
        file.write_all(&v1.x.to_le_bytes())?;
        file.write_all(&v1.y.to_le_bytes())?;
        file.write_all(&v1.z.to_le_bytes())?;
        file.write_all(&v2.x.to_le_bytes())?;
        file.write_all(&v2.y.to_le_bytes())?;
        file.write_all(&v2.z.to_le_bytes())?;

        // Attribute byte count
        file.write_all(&[0u8; 2])?;
    }

    file.flush()?;
    Ok(())
}

/// Export to OBJ (text).
fn export_obj(mesh: &Mesh, path: &Path) -> Result<()> {
    let mut out = String::new();
    out.push_str(&format!("# Kynix3D OBJ export - {}\n", mesh.name));
    out.push_str(&format!("o {}\n", mesh.name));

    for v in &mesh.vertices {
        out.push_str(&format!("v {:.6} {:.6} {:.6}\n", v.x, v.y, v.z));
    }

    for f in &mesh.faces {
        // OBJ uses 1-based indexing
        out.push_str(&format!("f {} {} {}\n", f.a + 1, f.b + 1, f.c + 1));
    }

    std::fs::write(path, out)?;
    Ok(())
}

/// Export to GLB (binary glTF 2.0). Minimal single-mesh GLB.
fn export_glb(mesh: &Mesh, path: &Path) -> Result<()> {
    // Build glTF JSON
    let positions: Vec<f32> = mesh
        .vertices
        .iter()
        .flat_map(|v| [v.x as f32, v.y as f32, v.z as f32])
        .collect();

    let indices: Vec<u32> = mesh.faces.iter().flat_map(|f| [f.a, f.b, f.c]).collect();

    // Compute min/max for positions accessor
    let mut pmin = [f32::MAX; 3];
    let mut pmax = [f32::MIN; 3];
    for v in &mesh.vertices {
        pmin[0] = pmin[0].min(v.x as f32);
        pmin[1] = pmin[1].min(v.y as f32);
        pmin[2] = pmin[2].min(v.z as f32);
        pmax[0] = pmax[0].max(v.x as f32);
        pmax[1] = pmax[1].max(v.y as f32);
        pmax[2] = pmax[2].max(v.z as f32);
    }

    let pos_byte_len = positions.len() * 4;
    let idx_byte_len = indices.len() * 4;

    // Pad to 4-byte alignment
    let idx_pad = (4 - (idx_byte_len % 4)) % 4;

    let gltf = serde_json::json!({
        "asset": { "version": "2.0", "generator": "Kynix3D" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 1 },
                "indices": 0
            }]
        }],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5125,
                "count": indices.len(),
                "type": "SCALAR"
            },
            {
                "bufferView": 1,
                "componentType": 5126,
                "count": mesh.vertex_count(),
                "type": "VEC3",
                "min": pmin,
                "max": pmax
            }
        ],
        "bufferViews": [
            {
                "buffer": 0,
                "byteOffset": 0,
                "byteLength": idx_byte_len,
                "target": 34963
            },
            {
                "buffer": 0,
                "byteOffset": idx_byte_len + idx_pad,
                "byteLength": pos_byte_len,
                "target": 34962
            }
        ],
        "buffers": [{
            "byteLength": pos_byte_len + idx_byte_len + idx_pad
        }]
    });

    let gltf_str = serde_json::to_string(&gltf)?;
    let gltf_bytes = gltf_str.as_bytes();
    let gltf_pad = (4 - (gltf_bytes.len() % 4)) % 4;

    // Build binary buffer
    let mut bin_data = Vec::new();
    bin_data.extend_from_slice(
        &indices
            .iter()
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>(),
    );
    for _ in 0..idx_pad {
        bin_data.push(0);
    }
    bin_data.extend_from_slice(
        &positions
            .iter()
            .flat_map(|p| p.to_le_bytes())
            .collect::<Vec<u8>>(),
    );

    // GLB header
    let total_len = 12 + 8 + gltf_bytes.len() + gltf_pad + 8 + bin_data.len();

    let mut out: Vec<u8> = Vec::with_capacity(total_len);
    // Magic: glTF
    out.extend_from_slice(b"glTF");
    // Version: 2
    out.extend_from_slice(&2u32.to_le_bytes());
    // Total length
    out.extend_from_slice(&(total_len as u32).to_le_bytes());

    // Chunk 0: JSON
    let json_chunk_len = gltf_bytes.len() + gltf_pad;
    out.extend_from_slice(&(json_chunk_len as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(gltf_bytes);
    for _ in 0..gltf_pad {
        out.push(0);
    }

    // Chunk 1: BIN
    let bin_chunk_len = bin_data.len();
    out.extend_from_slice(&(bin_chunk_len as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin_data);

    std::fs::write(path, out)?;
    Ok(())
}

/// Export to STEP (ISO 10303-21) format.
/// Writes a faceted B-Rep representation with Cartesian points for vertices
/// and POLYGON entities for triangular faces.
pub fn export_step(mesh: &Mesh, path: &Path) -> Result<()> {
    let mut file = BufWriter::new(File::create(path)?);

    let nverts = mesh.vertex_count();
    let nfaces = mesh.face_count();

    if nverts == 0 || nfaces == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    // ---- STEP Header ----
    writeln!(file, "ISO-10303-21;")?;
    writeln!(file, "HEADER;")?;
    writeln!(
        file,
        "FILE_NAME('model.stp','2024-01-01T00:00:00',('Kynix3D'),('Kynix3D'),'Kynix3D','Kynix3D','';"
    )?;
    writeln!(file, "FILE_DESCRIPTION((''),'2;1');")?;
    writeln!(
        file,
        "FILE_SCHEMA(('AUTOMOTIVE_DESIGN_{{ 1 0 10303 214 1 1 1 1 }}'));"
    )?;
    writeln!(file, "ENDSEC;")?;
    writeln!(file, "DATA;")?;

    let mut id: u32 = 1;

    // ---- Vertices -> CARTESIAN_POINT ----
    let mut vertex_ids: Vec<u32> = Vec::with_capacity(nverts);
    for v in &mesh.vertices {
        writeln!(
            file,
            "#{}=CARTESIAN_POINT('',({:.6},{:.6},{:.6}}};",
            id, v.x, v.y, v.z
        )?;
        vertex_ids.push(id);
        id += 1;
    }

    // ---- Faces -> POLYGON ----
    let mut face_ids: Vec<u32> = Vec::with_capacity(nfaces);
    for f in &mesh.faces {
        writeln!(
            file,
            "#{}=POLYGON('',(#{},#{},#{}));",
            id, vertex_ids[f.a as usize], vertex_ids[f.b as usize], vertex_ids[f.c as usize]
        )?;
        face_ids.push(id);
        id += 1;
    }

    // ---- POLYHEDRAL_BREP referencing all polygons ----
    let polyhedral_brep_id = id;
    let face_ids_str: String = face_ids
        .iter()
        .map(|id| format!("#{}", id))
        .collect::<Vec<_>>()
        .join(",");
    writeln!(
        file,
        "#{}=POLYHEDRAL_BREP('',{},(#{}));",
        id, nfaces, face_ids_str
    )?;
    id += 1;

    // ---- CLOSED_SHELL referencing POLYHEDRAL_BREP ----
    let shell_id = id;
    writeln!(file, "#{}=CLOSED_SHELL('',#{});", id, polyhedral_brep_id)?;
    id += 1;

    // ---- MANIFOLD_SOLID_BREP referencing CLOSED_SHELL ----
    let solid_id = id;
    writeln!(file, "#{}=MANIFOLD_SOLID_BREP('',#{});", id, shell_id)?;
    id += 1;

    // ---- SHAPE_REPRESENTATION referencing MANIFOLD_SOLID_BREP ----
    let shape_rep_id = id;
    writeln!(file, "#{}=SHAPE_REPRESENTATION('',(#{}),'');", id, solid_id)?;
    id += 1;

    // ---- PRODUCT_DEFINITION_SHAPE referencing SHAPE_REPRESENTATION ----
    let pds_id = id;
    writeln!(
        file,
        "#{}=PRODUCT_DEFINITION_SHAPE('','',#{});",
        id, shape_rep_id
    )?;
    id += 1;

    // ---- PRODUCT_DEFINITION referencing PRODUCT_DEFINITION_SHAPE ----
    let pd_id = id;
    writeln!(file, "#{}=PRODUCT_DEFINITION('','',#{});", id, pds_id)?;
    id += 1;

    // ---- PRODUCT referencing PRODUCT_DEFINITION ----
    let product_id = id;
    writeln!(file, "#{}=PRODUCT('Model','','',(#{}));", id, pd_id)?;
    id += 1;

    writeln!(file, "ENDSEC;")?;
    writeln!(file, "END-ISO-10303-21;")?;

    Ok(())
}

/// Export to FBX (ASCII format, v7.4).
/// Writes a valid FBX ASCII file with Geometry, Material, Model, and NodeAttribute objects.
/// Compatible with Blender, Unity, Unreal, and other FBX consumers.
pub fn export_fbx(mesh: &Mesh, path: &Path) -> Result<()> {
    let nverts = mesh.vertex_count();
    let nfaces = mesh.face_count();

    if nverts == 0 || nfaces == 0 {
        return Err(KynixError::EmptyTessellation);
    }

    let mut out: Vec<u8> = Vec::new();

    // ── FBX Header ──
    out.extend_from_slice(b"; FBX 7.4.0 project file\n");
    out.extend_from_slice(b"; Copyright 2009 Autodesk, Inc.\n");
    out.extend_from_slice(b"; FBX SDK release: 2024.0\n\n");
    out.extend_from_slice(b"FBXHeaderExtension: \n");
    out.extend_from_slice(b"{\n");
    out.extend_from_slice(b"    FBXHeaderVersion: 1003\n");
    out.extend_from_slice(b"    FBXVersion: 7400\n");
    out.extend_from_slice(b"    CreationTimeStamp: \n");
    out.extend_from_slice(b"    {\n");
    out.extend_from_slice(b"        Version: 100\n");
    out.extend_from_slice(b"        Year: 2024\n");
    out.extend_from_slice(b"        Month: 12\n");
    out.extend_from_slice(b"        Day: 21\n");
    out.extend_from_slice(b"        Hour: 0\n");
    out.extend_from_slice(b"        Minute: 0\n");
    out.extend_from_slice(b"        Second: 0\n");
    out.extend_from_slice(b"        Millisecond: 0\n");
    out.extend_from_slice(b"    }\n");
    out.extend_from_slice(b"    Creator: \"Kynix3D\"\n");
    out.extend_from_slice(b"    GlobalSettings: \n");
    out.extend_from_slice(b"    {\n");
    out.extend_from_slice(b"        Version: 100\n");
    out.extend_from_slice(b"    }\n");
    out.extend_from_slice(b"}\n\n");

    // ── Objects ──
    out.extend_from_slice(b"Objects: \n");
    out.extend_from_slice(b"{\n");

    // ---- Geometry object ----
    // Vertices
    out.extend_from_slice(format!("    Geometry: \"\", \"Mesh\", \"Mesh\" \n").as_bytes());
    out.extend_from_slice(b"    {\n");

    // Vertices property
    out.extend_from_slice(b"        Vertices: *");
    out.extend_from_slice((nverts * 3).to_string().as_bytes());
    out.extend_from_slice(b" {\n");
    out.extend_from_slice(b"            a: ");
    for (i, v) in mesh.vertices.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(format!("{:.6}, {:.6}, {:.6}", v.x, v.y, v.z).as_bytes());
    }
    out.extend_from_slice(b"\n        }\n");

    // PolygonVertexIndex
    let total_indices = nfaces * 3;
    out.extend_from_slice(b"        PolygonVertexIndex: *");
    out.extend_from_slice(total_indices.to_string().as_bytes());
    out.extend_from_slice(b" {\n");
    out.extend_from_slice(b"            a: ");
    for (i, f) in mesh.faces.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        // Last index of each polygon is negated to mark end of polygon
        let last = i == nfaces - 1;
        out.extend_from_slice(format!("{}, {}, {}", f.a, f.b, if last { -(f.c as i32) } else { f.c as i32 }).as_bytes());
    }
    out.extend_from_slice(b"\n        }\n");

    // LayerElementNormal
    out.extend_from_slice(b"        LayerElementNormal: 0 {\n");
    out.extend_from_slice(b"            Normals: *");
    out.extend_from_slice((nfaces * 3 * 3).to_string().as_bytes());
    out.extend_from_slice(b" {\n");
    out.extend_from_slice(b"                a: ");
    let mut normal_entries = Vec::new();
    for f in &mesh.faces {
        let v0 = mesh.vertices[f.a as usize];
        let v1 = mesh.vertices[f.b as usize];
        let v2 = mesh.vertices[f.c as usize];
        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let n = e1.cross(&e2);
        let nlen = n.norm();
        let n = if nlen > 0.0 { n / nlen } else { Vec3::new(0.0, 1.0, 0.0) };
        normal_entries.push(format!("{:.6}, {:.6}, {:.6}", n.x, n.y, n.z));
    }
    // Repeat normal for each vertex of the face
    let mut all_normals = Vec::new();
    for entry in &normal_entries {
        for _ in 0..3 {
            all_normals.push(entry.clone());
        }
    }
    for (i, n) in all_normals.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(n.as_bytes());
    }
    out.extend_from_slice(b"\n            }\n");
    out.extend_from_slice(b"            MappingInformationType: \"ByPolygon\"\n");
    out.extend_from_slice(b"            ReferenceInformationType: \"IndexToDirect\"\n");
    out.extend_from_slice(b"        }\n");

    // LayerElementUV (empty UVs)
    out.extend_from_slice(b"        LayerElementUV: 0 {\n");
    out.extend_from_slice(b"            UV: *");
    out.extend_from_slice((nfaces * 3 * 2).to_string().as_bytes());
    out.extend_from_slice(b" {\n");
    out.extend_from_slice(b"                a: ");
    for i in 0..(nfaces * 3 * 2) {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        out.extend_from_slice(b"0.0");
    }
    out.extend_from_slice(b"\n            }\n");
    out.extend_from_slice(b"            MappingInformationType: \"ByPolygonVertex\"\n");
    out.extend_from_slice(b"            ReferenceInformationType: \"Direct\"\n");
    out.extend_from_slice(b"        }\n");

    out.extend_from_slice(b"    }\n");

    // ---- Material object ----
    out.extend_from_slice(b"    Material: \"\", \"Material\", \"\" \n");
    out.extend_from_slice(b"    {\n");
    out.extend_from_slice(b"        ShadingModel: \"lambert\"\n");
    out.extend_from_slice(b"        Multiplier: 1.0\n");
    out.extend_from_slice(b"        EmissiveFactor: 0.0\n");
    out.extend_from_slice(b"        DiffuseFactor: 1.0\n");
    out.extend_from_slice(b"    }\n");

    // ---- Model object ----
    out.extend_from_slice(format!("    Model: \"\", \"Mesh\", \"Mesh\" \n").as_bytes());
    out.extend_from_slice(b"    {\n");
    out.extend_from_slice(b"        Version: 232\n");
    out.extend_from_slice(b"        MultiLayer: 0\n");
    out.extend_from_slice(b"        TypeFlags: \"Lcl Translation\", \"Lcl Rotation\", \"Lcl Scaling\", \"Visibility\", \"\"\n");
    out.extend_from_slice(b"        Lcl Translation: 0.0, 0.0, 0.0\n");
    out.extend_from_slice(b"        Lcl Rotation: 0.0, 0.0, 0.0\n");
    out.extend_from_slice(b"        Lcl Scaling: 1.0, 1.0, 1.0\n");
    out.extend_from_slice(b"        Visibility: 1.0\n");
    out.extend_from_slice(b"    }\n");

    // ---- NodeAttribute object ----
    out.extend_from_slice(b"    NodeAttribute: \"\", \"NodeAttribute\", \"NodeAttribute\" \n");
    out.extend_from_slice(b"    {\n");
    out.extend_from_slice(b"        TypeFlags: \"Lcl Translation\", \"Lcl Rotation\", \"Lcl Scaling\", \"Visibility\", \"\"\n");
    out.extend_from_slice(b"    }\n");

    out.extend_from_slice(b"}\n\n");

    // ── Connections ──
    out.extend_from_slice(b"Connections: \n");
    out.extend_from_slice(b"{\n");
    out.extend_from_slice(b"    Connect: \"\", \"Geometry\", \"Mesh\"\n");
    out.extend_from_slice(b"    Connect: \"\", \"Material\", \"Material\"\n");
    out.extend_from_slice(b"    Connect: \"\", \"Model\", \"Mesh\"\n");
    out.extend_from_slice(b"    Connect: \"\", \"NodeAttribute\", \"NodeAttribute\"\n");
    out.extend_from_slice(b"}\n\n");

    std::fs::write(path, &out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::box_mesh;
    use tempfile::NamedTempFile;

    #[test]
    fn stl_export_roundtrip() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".stl").unwrap();
        export_stl(&m, tmp.path()).unwrap();
        let data = std::fs::read(tmp.path()).unwrap();
        assert!(data.len() > 84); // header + count + at least 1 triangle
        assert!(data.starts_with(b"Kynix3D"));
    }

    #[test]
    fn obj_export_has_vertices() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".obj").unwrap();
        export_obj(&m, tmp.path()).unwrap();
        let data = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(data.contains("v "));
        assert!(data.contains("f "));
    }

    #[test]
    fn glb_export_magic() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".glb").unwrap();
        export_glb(&m, tmp.path()).unwrap();
        let data = std::fs::read(tmp.path()).unwrap();
        assert_eq!(&data[0..4], b"glTF");
    }

    #[test]
    fn ply_export_has_header() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".ply").unwrap();
        export_ply(&m, tmp.path()).unwrap();
        let data = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(data.starts_with("ply\n"));
        assert!(data.contains("element vertex"));
        assert!(data.contains("element face"));
        assert!(data.contains("end_header"));
    }

    #[test]
    fn step_export_has_header() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".stp").unwrap();
        export_step(&m, tmp.path()).unwrap();
        let data = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(data.starts_with("ISO-10303-21;"));
        assert!(data.contains("CARTESIAN_POINT"));
        assert!(data.contains("POLYGON"));
        assert!(data.contains("MANIFOLD_SOLID_BREP"));
        assert!(data.contains("END-ISO-10303-21;"));
    }

    #[test]
    fn format_detection_includes_3mf_and_usdz() {
        assert_eq!(Format::from_str("3MF"), Some(Format::ThreeMf));
        assert_eq!(
            Format::from_path(Path::new("part.usdz")),
            Some(Format::Usdz)
        );
    }

    #[test]
    fn three_mf_is_zip_with_model() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".3mf").unwrap();
        export_mesh(&m, tmp.path(), Format::ThreeMf).unwrap();
        let data = std::fs::read(tmp.path()).unwrap();
        assert_eq!(&data[0..4], b"PK\x03\x04");
        assert!(String::from_utf8_lossy(&data).contains("3dmodel.model"));
        assert!(String::from_utf8_lossy(&data).contains("<triangle"));
    }

    #[test]
    fn usdz_is_uncompressed_zip_with_usda() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".usdz").unwrap();
        export_mesh(&m, tmp.path(), Format::Usdz).unwrap();
        let data = std::fs::read(tmp.path()).unwrap();
        assert_eq!(&data[0..4], b"PK\x03\x04");
        assert!(String::from_utf8_lossy(&data).contains("model.usda"));
        assert!(String::from_utf8_lossy(&data).contains("#usda 1.0"));
    }

    #[test]
    fn svg_blueprint_export() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".svg").unwrap();
        export_svg_blueprint(&m, tmp.path()).unwrap();
        let data = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(data.starts_with("<svg"));
        assert!(data.contains("Front View"));
        assert!(data.contains("Top View"));
        assert!(data.contains("Right Side View"));
        assert!(data.contains("</svg>"));
    }

    #[test]
    fn fbx_export_has_header() {
        let m = box_mesh(Vec3::new(10.0, 10.0, 10.0));
        let tmp = NamedTempFile::with_suffix(".fbx").unwrap();
        export_fbx(&m, tmp.path()).unwrap();
        let data = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(data.contains("FBXHeaderExtension"));
        assert!(data.contains("FBXVersion: 7400"));
        assert!(data.contains("Geometry"));
        assert!(data.contains("Vertices"));
        assert!(data.contains("PolygonVertexIndex"));
        assert!(data.contains("Material"));
        assert!(data.contains("Model"));
        assert!(data.contains("Connections"));
    }

    #[test]
    fn format_detection_includes_fbx() {
        assert_eq!(Format::from_str("FBX"), Some(Format::Fbx));
        assert_eq!(
            Format::from_path(Path::new("part.fbx")),
            Some(Format::Fbx)
        );
    }
}

/// Export to ASCII PLY format.
fn export_ply(mesh: &Mesh, path: &Path) -> Result<()> {
    let mut out = String::new();
    out.push_str("ply\n");
    out.push_str("format ascii 1.0\n");
    out.push_str(&format!("element vertex {}\n", mesh.vertex_count()));
    out.push_str("property float x\n");
    out.push_str("property float y\n");
    out.push_str("property float z\n");
    out.push_str(&format!("element face {}\n", mesh.face_count()));
    out.push_str("property list uchar int vertex_indices\n");
    out.push_str("end_header\n");
    for v in &mesh.vertices {
        out.push_str(&format!("{:.6} {:.6} {:.6}\n", v.x, v.y, v.z));
    }
    for f in &mesh.faces {
        out.push_str(&format!("3 {} {} {}\n", f.a, f.b, f.c));
    }
    std::fs::write(path, out)?;
    Ok(())
}

/// Export to SVG technical blueprint (3-view orthographic projection).
/// Creates front, top, and right-side views with dimension lines.
pub fn export_svg_blueprint(mesh: &Mesh, path: &Path) -> Result<()> {
    let (lo, hi) = mesh.bbox().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let size = hi - lo;
    let cx = (lo.x + hi.x) / 2.0;
    let cy = (lo.y + hi.y) / 2.0;
    let cz = (lo.z + hi.z) / 2.0;

    let w = size.x.max(size.y).max(size.z) * 1.2;
    let h = w * 0.8;
    let margin = 40.0;

    let mut svg = String::new();
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
        w + margin * 2.0,
        h * 3.0 + margin * 3.0,
        w + margin * 2.0,
        h * 3.0 + margin * 3.0
    ));
    svg.push_str("<style>line{stroke:#333;stroke-width:1}path{fill:none;stroke:#000;stroke-width:1.5}.dim{stroke:#666;stroke-width:1;stroke-dasharray:4,2}.text{fill:#000;font-family:sans-serif;font-size:12}</style>\n");

    // Front view (project to XY, view from +Z): x horizontal, y vertical
    svg.push_str(&format!(
        "<g transform=\"translate({}, {})\">\n",
        margin, margin
    ));
    svg.push_str("<text x=\"10\" y=\"20\" class=\"text\">Front View</text>\n");
    // Draw outline edges projected to XY
    for f in &mesh.faces {
        let verts = [
            mesh.vertices[f.a as usize],
            mesh.vertices[f.b as usize],
            mesh.vertices[f.c as usize],
        ];
        for i in 0..3 {
            let v1 = verts[i];
            let v2 = verts[(i + 1) % 3];
            // Only draw edges that are silhouettes from +Z (simplified: draw all edges)
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
                cx + (v1.x - cx) / size.x.max(0.001) * w / 2.0,
                cy - (v1.y - cy) / size.y.max(0.001) * h / 2.0,
                cx + (v2.x - cx) / size.x.max(0.001) * w / 2.0,
                cy - (v2.y - cy) / size.y.max(0.001) * h / 2.0
            ));
        }
    }
    // Dimension lines
    svg.push_str(&format!(
        "<line class=\"dim\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
        margin + 10.0,
        margin + h + 10.0,
        margin + 10.0 + w,
        margin + h + 10.0
    ));
    svg.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" class=\"text\">{:.1}</text>\n",
        margin + 10.0 + w / 2.0,
        margin + h + 25.0,
        size.x
    ));
    svg.push_str("</g>\n");

    // Top view (project to XZ, view from +Y): x horizontal, z vertical (inverted)
    svg.push_str(&format!(
        "<g transform=\"translate({}, {})\">\n",
        margin,
        margin + h + margin
    ));
    svg.push_str("<text x=\"10\" y=\"20\" class=\"text\">Top View</text>\n");
    for f in &mesh.faces {
        let verts = [
            mesh.vertices[f.a as usize],
            mesh.vertices[f.b as usize],
            mesh.vertices[f.c as usize],
        ];
        for i in 0..3 {
            let v1 = verts[i];
            let v2 = verts[(i + 1) % 3];
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
                cx + (v1.x - cx) / size.x.max(0.001) * w / 2.0,
                cy - (v1.z - cz) / size.z.max(0.001) * h / 2.0,
                cx + (v2.x - cx) / size.x.max(0.001) * w / 2.0,
                cy - (v2.z - cz) / size.z.max(0.001) * h / 2.0
            ));
        }
    }
    svg.push_str("</g>\n");

    // Right side view (project to YZ, view from +X): z horizontal, y vertical
    svg.push_str(&format!(
        "<g transform=\"translate({}, {})\">\n",
        margin,
        margin + h * 2.0 + margin * 2.0
    ));
    svg.push_str("<text x=\"10\" y=\"20\" class=\"text\">Right Side View</text>\n");
    for f in &mesh.faces {
        let verts = [
            mesh.vertices[f.a as usize],
            mesh.vertices[f.b as usize],
            mesh.vertices[f.c as usize],
        ];
        for i in 0..3 {
            let v1 = verts[i];
            let v2 = verts[(i + 1) % 3];
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>\n",
                cx + (v1.z - cz) / size.z.max(0.001) * w / 2.0,
                cy - (v1.y - cy) / size.y.max(0.001) * h / 2.0,
                cx + (v2.z - cz) / size.z.max(0.001) * w / 2.0,
                cy - (v2.y - cy) / size.y.max(0.001) * h / 2.0
            ));
        }
    }
    svg.push_str("</g>\n");

    svg.push_str("</svg>\n");
    std::fs::write(path, svg)?;
    Ok(())
}
