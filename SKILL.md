# Kynix3D Agent Skill

Use this skill to guide an AI agent in building, validating, and exporting 3D models
with Kynix3D — a pure-Rust, headless, CPU-only 3D modeling kernel.

## When to invoke

Invoke this skill when the user wants to:
- Create a 3D model from a natural-language description
- Build a model using the Sculta-Pipe declarative language
- Validate, repair, or export a 3D mesh (STL, OBJ, GLB, PLY, STEP, SVG)
- Perform CSG boolean operations (union / cut / intersect)
- Apply modifiers (chamfer, bevel, shell, subdivide, mirror)
- Query part features (clearance, section, symmetry, wall thickness)
- Render studio previews or contact sheets

## Core concepts

### Mesh
A watertight, manifold triangle mesh. All primitives are centered at the origin in millimetres.

### Sculta-Pipe language
Chain primitives and operations with `|`:

```
box(40, 20, 10) | cut(cyl(5, 20)) | chamfer(distance=1.0, angle=30)
```

Available primitives: `box`, `cylinder`, `sphere`, `cone`, `torus`, `wedge`,
`pipe`, `polygon` (extrude_polygon), `revolve`, `thread`, `sweep`, `loft`,
`pattern_linear`, `pattern_radial`, `text3d`.

Available transforms/ops: `move`, `rotate`, `scale`, `mirror`, `subdivide`,
`chamfer`, `bevel`, `shell`.

Semantic selectors: `vertical`, `top_rim`, `bottom_rim`, `outer_rim`, `top`,
`sides`, `all`.

Relational placement: `on(base_part_name)`, `align(axis, position, target)`.

Strict boolean mode: `cut(strict=true)` fails if the result is not watertight.

### MCP tools (via `kynix3d-mcp` stdio JSON-RPC)

- `kynix_create` — new scene project
- `kynix_add` — add a primitive part
- `kynix_subtract` / `kynix_union` / `kynix_intersect` — boolean
- `kynix_move` / `kynix_rotate` / `kynix_scale` — transform
- `kynix_delete` / `kynix_rename` / `kynix_color` — edit
- `kynix_list` / `kynix_info` — inspect
- `kynix_check` — validate (watertight, winding, volume, thin-wall)
- `kynix_export` — export to STL/OBJ/GLB/PLY/STEP/SVG
- `kynix_screenshot` / `kynix_views` — render PNG preview/contact sheet
- `kynix_chamfer` / `kynix_bevel` / `kynix_shell` — modifiers
- `kynix_subdivide` — Catmull-Clark subdivision
- `kynix_pipe` — evaluate Sculta-Pipe string
- `kynix_clearance` — BVH clearance between parts
- `kynix_section` — 2D cross-section query
- `kynix_features` — geometric feature extraction
- `kynix_lint` — craftsmanship lint + contact graph
- `kynix_undo` / `kynix_redo` — history

## Example workflow

1. `kynix_create` a new project
2. `kynix_pipe` with a Sculta-Pipe string to build the model
3. `kynix_check --strict` to validate
4. `kynix_export -o model.stl` to export
5. `kynix_screenshot -o preview.png` to render a preview

## Constraints

- All units are millimetres unless otherwise specified.
- Boolean results must be watertight in strict mode.
- No GPU required; pure CPU rendering.
- Output binary size is small (~1-2 MB static binary).
