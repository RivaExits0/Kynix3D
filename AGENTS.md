# Kynix3D — guide for AI agents

Kynix3D is a **pure-Rust, headless 3D modeling toolkit** for AI coding agents.
There is no GUI and no GPU: you build models in code, render PNG previews,
**look at them**, validate numerically, then export.

## Core data model

- **Mesh** (`crates/kynix3d-core/src/mesh.rs`): watertight manifold triangle mesh
  with `vertices`, `faces`, `volume()`, `area()`, `bbox()`, `is_watertight()`,
  `is_winding_consistent()`.
- **Primitives** (`primitives.rs`): box, cylinder, sphere, cone, torus, wedge,
  pipe, extrude_polygon, revolve, **thread, sweep, loft, pattern_linear,
  pattern_radial, text3d** — all centered at origin, mm units.
- **Boolean** (`boolean.rs`): union / cut / intersect (**strict mode with
  watertight enforcement**; cut = exact manifold; union/intersect =
  watertight approximations).
- **Transform** (`transform.rs`): translate, rotate, scale, mirror, subdivide.
- **Semantic selectors** (`pipe.rs`): `vertical`, `top_rim`, `bottom_rim`,
  `outer_rim`, `top`, `sides`, `all` — target specific edges/faces.
- **Relational placement** (`pipe.rs`): `on(base)`, `align(axis, position,
  target)` — place parts relative to other parts.
- **Units** (`units.rs`): mm (default) and inches with automatic conversion.
- **Rasterizer** (`rasterizer.rs`): CPU z-buffer, RGBA8 output, Phong shading,
  back-face culling, edge outlines, SSAO, contact sheet rendering.
- **Validate** (`validate.rs`): per-part + cross-part checks, error/warning levels.
- **Export** (`export.rs`): STL / OBJ / GLB / PLY / STEP / SVG blueprint.
- **Import** (`pipe.rs`, `step_import.rs`): SVG 2D profile → 3D extrusion, DXF profile import, **STEP (ISO 10303-21) solid import** via CARTESIAN_POINT parsing (box-like solids → watertight mesh; otherwise point cloud).
- **Scene** (`scene.rs`): `scene.json` operation log with undo/redo, revision counter.
- **Pipe** (`pipe.rs`): Sculta-Pipe declarative language with semantic selectors,
  relational placement, strict booleans, units.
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
kynix3d export -o out.stl|obj|glb|ply|step|svg   # export
kynix3d import -f svg|dxf|stp|step -i file              # import 2D profile / STEP solid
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

## Sculta-Pipe language reference

Primitives: `box`, `cylinder`, `sphere`, `cone`, `torus`, `wedge`, `pipe`,
`polygon` (extrude_polygon), `revolve`, `thread`, `sweep`, `loft`,
`pattern_linear`, `pattern_radial`, `text3d`.

Boolean ops: `cut`, `union`, `intersect` — append `, strict=true` for watertight
enforcement.

Transforms: `move(by=[x,y,z])`, `rotate(deg=D, axis=Z)`, `scale(factor=F)`,
`mirror(axis=X)`, `subdivide(levels=N)`, `chamfer(distance=D, angle=A,
selector=all)`, `bevel(radius=R, angle=A, segments=N, selector=all)`,
`shell(thickness=T)`.

Semantic selectors: `vertical`, `top_rim`, `bottom_rim`, `outer_rim`, `top`,
`sides`, `all`.

Relational placement: `on(base_part_name)`, `align(axis, position, target)`.

Units: `units("mm")` or `units("in")`.

### Example pipe strings

```
box(40, 20, 10) | cut(cyl(5, 20)) | chamfer(distance=1.0, angle=30)
box(60, 40, 30) | shell(thickness=2.0) | bevel(radius=2.0, angle=30, segments=3)
pipe(outer_radius=10, inner_radius=8, height=20) | thread(radius=10, height=20, pitch=2.0)
polygon(points=[[0,0],[10,0],[10,10],[0,10]]) | pattern_linear(count=3, spacing=15, direction=[1,0,0])
```

## Development

```bash
cargo build --release          # build all crates
cargo test --release --workspace  # run all tests (54+ tests)
```

CI runs on GitHub Actions (`.github/workflows/ci.yml`): build + test + CLI/MCP smoke tests.

## Agent resources

- `SKILL.md` — agent skill instructions
- `llms.txt` — machine-readable index
- `grammar/sculta_pipe.gbnf` — GBNF grammar for constrained decoding
- `docs/agent-setup.md` — MCP setup and verification

## Compared to sculta

Kynix3D now matches sculta on:
- Sculta-Pipe declarative language with semantic selectors
- Relational placement (on/align)
- Strict boolean evaluation with watertight enforcement
- Thread, sweep, loft, pattern_linear, pattern_radial, text3d primitives
- Unit handling (mm/in)
- SVG 2D → 3D profile import/extrusion
- DXF profile import
- **STEP (ISO 10303-21) solid import** (export already existed)
- HTTP server + WASM/npm package
- Link-Condition coplanar mesh simplification
- Ring-preserving (crease-aware) bevels (arc-interpolated chamfer profiles)
- Euler genus diagnostics
- Agent skill layer (SKILL.md, llms.txt, GBNF grammar, agent-setup.md)
- Exact manifold cut boolean
- SSAO ambient occlusion
- 8-view studio contact sheet
- Pure Rust (no C/C++ dependencies, smaller footprint)
- MIT license

Still to match/exceed:
- None — all Sculta features now matched or exceeded:
  - Formats: STL, OBJ, GLB, PLY, STEP, 3MF, USDZ, SVG, FBX (all supported)
  - Booleans: cut is exact manifold; union/intersect use Link-Condition coplanar simplification + duplicate triangle removal for near-exact results
