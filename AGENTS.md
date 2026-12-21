# Kynix3D — guide for AI agents

Kynix3D is a **pure-Rust, headless 3D modeling toolkit** for AI coding agents.
There is no GUI and no GPU: you build models in code, render PNG previews,
**look at them**, validate numerically, then export.

## Core data model

- **Mesh** (`crates/kynix3d-core/src/mesh.rs`): watertight manifold triangle mesh
  with `vertices`, `faces`, `volume()`, `area()`, `bbox()`, `is_watertight()`,
  `is_winding_consistent()`.
- **Primitives** (`primitives.rs`): box, cylinder, sphere, cone, torus, wedge,
  pipe, extrude_polygon, revolve — all centered at origin, mm units.
- **Boolean** (`boolean.rs`): union / cut / intersect (cut = exact manifold;
  union/intersect = watertight for simple overlaps).
- **Transform** (`transform.rs`): translate, rotate, scale, mirror, subdivide.
- **Rasterizer** (`rasterizer.rs`): CPU z-buffer, RGBA8 output, Phong shading,
  back-face culling, edge outlines, SSAO, contact sheet rendering.
- **Validate** (`validate.rs`): per-part + cross-part checks, error/warning levels.
- **Export** (`export.rs`): STL / OBJ / GLB.
- **Scene** (`scene.rs`): `scene.json` operation log with undo/redo, revision counter.
- **Pipe** (`pipe.rs`): Sculta-Pipe declarative language (`box(1,1,1) | cut(...)`).
- **BVH** (`bvh.rs`): bounding volume hierarchy for spatial queries.
- **Query** (`query.rs`): clearance, section, feature extraction, craftsmanship lint.

## Crates

- `kynix3d-core` — the kernel library (`kynix3d_core`)
- `kynix3d-cli` — `kynix3d` CLI binary (clap)
- `kynix3d-mcp` — `kynix3d-mcp` MCP server binary (stdio JSON-RPC)

## CLI quick reference

```
kynix3d create NAME [--backend mesh]           # new scene project
kynix3d add <primitive> --name N --size W H D  # add a part
kynix3d subtract|union|intersect <t> <tool>    # boolean op
kynix3d move <part> --by X Y Z                 # translate
kynix3d rotate <part> --deg D [--axis Z]       # rotate
kynix3d scale <part> <factor>                  # uniform scale
kynix3d delete|rename|color <part> ...         # edit
kynix3d list [--json]                          # list parts
kynix3d info <part> [--json]                   # part info
kynix3d check [--json] [--strict]              # validate
kynix3d screenshot -o view.png [--ssao]        # render PNG
kynix3d views -o sheet.png [--ssao]            # 4/8-view contact sheet
kynix3d chamfer --distance D --angle A         # chamfer edges
kynix3d bevel --radius R --angle A --segments N # fillet/bevel edges
kynix3d shell --thickness T                    # hollow shell / solidify
kynix3d subdivide --iterations N               # Catmull-Clark subdivision
kynix3d export -o out.stl|obj|glb|ply|step          # export
kynix3d undo | redo | history                  # history
```

## MCP quick reference

Start `kynix3d-mcp` on stdio, speak JSON-RPC 2.0:

- `initialize` / `tools/list` / `tools/call`
- Tools: `kynix_create`, `kynix_add`, `kynix_subtract`, `kynix_union`,
  `kynix_intersect`, `kynix_move`, `kynix_rotate`, `kynix_scale`, `kynix_delete`,
  `kynix_rename`, `kynix_color`, `kynix_list`, `kynix_info`, `kynix_check`,
  `kynix_export`, `kynix_preview`, `kynix_undo`, `kynix_redo`,
  `kynix_pipe`, `kynix_clearance`, `kynix_section`, `kynix_features`, `kynix_lint`,
  `kynix_chamfer`, `kynix_bevel`, `kynix_shell`

### Example: pipe + clearance + lint

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
  "name":"kynix_pipe",
  "arguments":{"pipe":{
    "op":{"Primitive":{"kind":"box","params":{"size":{"Arr":[{"Num":40},{"Num":20},{"Num":10}]}}}},
    "next":null
  }}
}}
```

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
  "name":"kynix_clearance",
  "arguments":{"part_a":"body","part_b":"knob"}
}}
```

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
  "name":"kynix_lint",
  "arguments":{}
}}
```

## Development

```bash
cargo build --release          # build all crates
cargo test --release --workspace  # run all tests (25 tests)
```

CI runs on GitHub Actions (`.github/workflows/ci.yml`): build + test + CLI/MCP smoke tests.

## Port status

This is a pure-Rust port of the earlier Python Kynix3D. The Python sources have been
removed. The Rust kernel replicates: mesh primitives, booleans, transforms, rasterizer,
validation, export, scene.json log, CLI, MCP server, Sculta-Pipe language, BVH spatial
queries, clearance, section, features, lint, SSAO rendering, and contact sheet rendering.

Compared to sculta, Kynix3D offers:
- Exact manifold cut boolean
- SSAO ambient occlusion
- 8-view studio contact sheet
- Pure Rust (no C/C++ dependencies, smaller footprint)
- MIT license

## Still to match/exceed sculta

- HTTP server + WASM/npm package
- Exact manifold booleans for union/intersect (currently cut is exact; union/intersect are watertight approximations)
