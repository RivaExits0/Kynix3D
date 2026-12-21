# Kynix3D

Pure-Rust headless 3D modeling toolkit for AI coding agents and humans — a compact,
dependency-light kernel with CPU z-buffer rendering, watertight manifold mesh booleans,
Sculta-Pipe declarative language, BVH spatial queries, SSAO rendering, and a stdio MCP server.
Inspired by [sculta](https://github.com/wrong-nebula/sculta).

## What it is

Kynix3D is a **headless, CPU-only** 3D modeling kernel written in pure Rust. No GPU,
no heavy C/C++ CAD bindings, no 953 MB desktop stack. It gives you:

- A watertight manifold triangle-mesh kernel (`box`, `cylinder`, `sphere`, `cone`,
  `torus`, `wedge`, `pipe`, `extrude_polygon`, `revolve`)
- **Sculta-Pipe declarative language**: chain primitives and ops with `\|`
  (`box(40,40,10) | cut(cyl(5,20))`)
- Constructive Solid Geometry booleans: **union / cut / intersect** (cut = exact manifold;
  union/intersect = watertight for simple overlaps)
- **BVH acceleration structure** for spatial queries
- **Clearance computation** between parts
- **2D section/cross-section queries**
- **Geometric feature extraction** (genus, wall thickness, symmetry, bores, bosses)
- **Craftsmanship lint** (sculta lint-style zero-token critique)
- **Mesh modification**: chamfer, bevel (fillet), shell/solidify, **Catmull-Clark subdivision**
- **CPU z-buffer rasterizer** with Phong-like shading, back-face culling, edge outlines
- **SSAO (Screen Space Ambient Occlusion)** for realistic depth perception
- **4/8-view studio contact sheet** render (front, back, left, right, top, bottom, iso, iso_back)
- Scene persistence via `scene.json` operation log with undo/redo
- Validation: watertight, winding, volume, thin-wall checks
- Export: **STL, OBJ, GLB, PLY, STEP** (binary/ASCII)
- **SVG technical blueprint** export (3-view orthographic with dimensions)
- **CLI** (`kynix3d`) and **MCP server** (`kynix3d-mcp`, stdio JSON-RPC)

## Quick start

### Build

```bash
cargo build --release
```

### CLI

```bash
# Create a new project
./target/release/kynix3d create my_part --backend mesh

cd my_part

# Add primitives
./target/release/kynix3d add box --name body --size 40 20 10 --at 0 0 0
./target/release/kynix3d add cylinder --name knob --radius 5 --height 6 --at 0 0 10.5

# List parts
./target/release/kynix3d list

# Validate
./target/release/kynix3d check

# Render a preview PNG (with optional SSAO)
./target/release/kynix3d screenshot -o preview.png --view iso --ssao

# Render 4/8-view studio contact sheet
./target/release/kynix3d views -o contact_sheet.png --ssao

# Chamfer edges
./target/release/kynix3d chamfer --distance 1.0 --angle 30

# Bevel (fillet) edges
./target/release/kynix3d bevel --radius 1.0 --angle 30 --segments 3

# Shell / solidify
./target/release/kynix3d shell --thickness 1.0

# Catmull-Clark subdivide
./target/release/kynix3d subdivide --iterations 2

# Export to STL/OBJ/GLB/PLY
./target/release/kynix3d export -o my_part.stl

# Undo / redo
./target/release/kynix3d undo
./target/release/kynix3d redo
```

### MCP server (stdio JSON-RPC)

```bash
# Start the server (stdio)
./target/release/kynix3d-mcp

# Example JSON-RPC session
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"kynix_add","arguments":{"name":"box1","primitive":"box","size":[10,10,10]}}}' \
  | ./target/release/kynix3d-mcp
```

Available tools: `kynix_create`, `kynix_add`, `kynix_subtract`, `kynix_union`,
`kynix_intersect`, `kynix_move`, `kynix_rotate`, `kynix_scale`, `kynix_delete`,
`kynix_rename`, `kynix_color`, `kynix_list`, `kynix_info`, `kynix_check`,
`kynix_export`, `kynix_preview`, `kynix_undo`, `kynix_redo`,
`kynix_pipe`, `kynix_clearance`, `kynix_section`, `kynix_features`, `kynix_lint`,
`kynix_chamfer`, `kynix_bevel`, `kynix_shell`.

## Project structure

```
Cargo.toml                      # Rust workspace (3 crates)
crates/kynix3d-core/            # Pure-Rust 3D kernel (mesh, boolean, rasterizer, validate, export, scene, pipe, bvh, query)
crates/kynix3d-cli/             # CLI binary (clap)
crates/kynix3d-mcp/             # MCP server binary (stdio JSON-RPC)
.github/workflows/ci.yml        # GitHub Actions CI (build + test + smoke tests)
```

## Testing

```bash
cargo test --release --workspace
```

## License

MIT — see `LICENSE`.
