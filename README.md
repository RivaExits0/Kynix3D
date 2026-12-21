# Kynix3D

**Blender for agents, without the weight: a headless, CPU-only Python 3D modeling toolkit built around a create → render → validate → export loop that AI agents and scripts can drive entirely from the shell.**

A model is a Python file (`model.py`) whose `build()` returns a `Model` made of named parts, with all dimensions in millimetres. There is no GUI and no GPU requirement: you edit numbers in code, render a PNG screenshot to *see* the result, run validation, and export a mesh or CAD file.

![Sword prop example rendered with Kynix3D](examples/sword_prop/preview.png)

*The sword prop in [`examples/sword_prop/model.py`](examples/sword_prop/model.py) — blade, crossguard, grip and pommel — rendered headlessly to PNG. Display prop only; no mechanism of any kind.*

## Quickstart

Requires Python 3.10 or newer. From a checkout of this repository:

```sh
# Lightweight install (mesh backend: STL/GLB/OBJ, rendering, validation)
pip install -e .

# Full install (adds build123d/OpenCascade: exact CAD solids, STEP, fillets/chamfers)
# Downloads a few hundred MB — see "Honest limitations".
pip install -e ".[cad]"

# Agent/MCP integration (optional; core CLI works without it)
pip install -e ".[mcp]"

# Check what is installed and which backend is active
kynix3d model doctor
```

The lightweight install is the ~1-minute path. Two equivalent surfaces drive the same loop —
**scene projects** (a `scene.json` operation log you edit with commands) and
**`model.py` scripts** (`build() -> Model`, the format of every example):

```sh
# Scene-editor surface
kynix3d create my_box && cd my_box
kynix3d add cube --name body --size 40 20 12 --at 0 0 6
kynix3d screenshot -o preview.png
kynix3d check
kynix3d export -o my_box.stl

# model.py surface
kynix3d model new my_box2
kynix3d model render my_box2/model.py -o preview.png
kynix3d model validate my_box2/model.py
kynix3d model export my_box2/model.py -o my_box2.stl
```

Or run a bundled example directly, without scaffolding anything:

```sh
kynix3d model render examples/sword_prop/model.py -o preview.png
kynix3d model views examples/sword_prop/model.py -o sheet.png
kynix3d model validate examples/bracket/model.py
kynix3d model export examples/box_with_lid/model.py -o box_with_lid.step   # needs the [cad] backend
```

## How a model works

`model.py` defines `build()` returning a `kynix3d.Model`. Parts are named solids built from primitives and boolean operations; part names are how the CLI refers back to geometry (`--only lid`, `--highlight knob:#ff0000`, per-part export, and so on).

```python
from kynix3d import Model, box, cylinder


def build() -> Model:
    m = Model("my_box")

    # Hollow body: outer box minus an inner cavity (open at the top).
    body = box(40, 20, 12) - box(34, 14, 10, at=(0, 0, 2))
    m.add("body", body)

    # Lid sitting on the body's top face.
    lid = box(42, 22, 3, at=(0, 0, 7.5))
    m.add("lid", lid)

    # Knob on the lid (cylinders run along Z by default).
    knob = cylinder(4, 4, at=(0, 0, 11))
    m.add("knob", knob)

    return m


if __name__ == "__main__":
    model = build()
    print("parts:", ", ".join(model.names))
```

Building blocks:

- **Primitives:** `box`, `cylinder`, `sphere`, `cone`, `torus`, `extrude_polygon`, `wedge`, `pipe`, `revolve` (lathe a closed `(radius, z)` profile around Z — Blender's "spin") — centered at the origin unless `at=` is given; cylinders and cones run along +Z unless `axis=` says otherwise.
- **Modifiers:** `shape.mirror(axis)` (Blender mirror), `array(shape, offset, count)` (array modifier, unioned copies), `shape.subdivide(levels)` (mesh backend; finer facets). Per-part colors ride along into GLB exports as PBR materials.
- **Booleans:** `a + b` (union), `a - b` (cut), `a & b` (intersect), or the named methods `.union()`, `.cut()`, `.intersect()`. Operations return new shapes; the receiver is unchanged.
- **Transforms:** `.translate((x, y, z))` and `.rotate(axis, degrees)`.
- **CAD-only finishing:** `.fillet(radius)` and `.chamfer(length)` round/bevel edges on the build123d backend only (all edges; see limitations).
- **Units are always millimetres.** `Model` rejects any other unit setting.

## Command reference

All subcommands share these common options (accepted after the subcommand name):

| Flag | Meaning |
|---|---|
| `--backend auto\|build123d\|mesh` | Geometry backend. Default: `auto`, or `$KYNIX3D_BACKEND` if set. `auto` prefers build123d and falls back to the mesh backend when OpenCascade is unavailable. |
| `--tolerance FLOAT` | Mesh tessellation tolerance in mm (default `0.1`). Smaller = finer mesh, larger files. |
| `--verbose` | Show full tracebacks on error instead of a one-line message. |

User errors print a one-line `error: ...` message to stderr and exit with code `2`. Validation failures exit with code `1`.

Two CLI surfaces share the same geometry/render/validate/export core. Run
`kynix3d <command> --help` for exact flags.

**Scene editor** (operates on the `scene.json` in the current directory, or `--project DIR`):

| Command | Purpose |
|---|---|
| `kynix3d create NAME [--backend B]` | New scene project (`NAME/scene.json`, atomic saves, monotonic `revision`). |
| `kynix3d add cube\|cylinder\|sphere\|cone\|torus\|polygon\|wedge\|pipe --name N …` | Add a primitive part. |
| `kynix3d subtract\|union\|intersect TARGET TOOL` | Boolean ops (tool part is consumed). |
| `kynix3d move\|rotate\|scale\|rename\|duplicate\|delete\|color …` | Edit parts; every edit is appended to the operation log (undo/redo). |
| `kynix3d list [--json]` / `kynix3d info PART [--json]` | Parts summary / one part's dimensions (JSON includes `scene_revision`). |
| `kynix3d screenshot -o PNG` / `kynix3d views -o PNG` | One PNG view / 3×3 contact sheet, with `--view`, `--only`, `--hide`, `--highlight`, `--section z<12`, `--wireframe`, `--bbox`, `--focus`, `--zoom/--distance`. |
| `kynix3d check [--json] [--strict]` / `kynix3d lint` | Validate the scene (watertight, volume, thin features, overlaps). JSON output includes `scene_revision`. |
| `kynix3d repair` | Separate genuinely intersecting parts (recorded in history; never run blindly on intentional-overlap models). |
| `kynix3d export -o OUT [--format F] [--fused\|--per-part]` | Export STL/STEP/GLB/OBJ/3MF. |
| `kynix3d undo\|redo\|history`, `kynix3d batch FILE` | Operation-log history and scripted command files. |
| `kynix3d keyframe PART --frame N [--loc X Y Z] [--rotate-axis A --rotate-deg D] [--scale F]` | Record an animation pose keyframe (interpolated; undoable). |
| `kynix3d animate -o OUT.gif --frames 0:24 [--view V] [--size WxH]` | Render keyframed motion to a GIF with a fixed camera. `screenshot --frame N` renders one animated pose. |
| `kynix3d projects\|use\|rename-project\|duplicate-project\|delete-project` | Workspace project management. |
| `kynix3d serve` | Browser viewer server (live project sidebar + 3D view). |

**model.py scripts** (`kynix3d model …`, for files defining `build() -> Model`):

| Command | Purpose |
|---|---|
| `kynix3d model new NAME` | Scaffold `NAME/model.py` + `README.md`. |
| `kynix3d model render MODEL -o PNG` | One headless PNG (`--view`, `--az/--el`, `--size`, `--only/--hide/--highlight`, `--clip`, `--wireframe`, `--bbox`, `--focus`, `--zoom/--distance`). **Open the PNG and look at it.** |
| `kynix3d model views MODEL -o PNG` | 3×3 contact sheet. |
| `kynix3d model validate MODEL [--json] [--strict]` | Watertight/winding/volume/size errors + thin-feature and overlap warnings; exit `1` on failure. |
| `kynix3d model info MODEL [--json]` | Per-part dimensions, volumes, faces, watertight. |
| `kynix3d model build MODEL [-o OUT]` | Summary + validity, optionally export. |
| `kynix3d model export MODEL -o OUT [--format F] [--fused\|--per-part]` | Export; format inferred from `-o`. |
| `kynix3d model doctor [--json]` | Python/dependency versions + active backend; exit `1` if core deps are broken. |

Example render with inspection flags:

```sh
kynix3d model render model.py -o preview.png --view iso \
    --only body,lid --highlight knob:#ff0000 --bbox

kynix3d model render model.py -o section.png --clip z<12 --wireframe
```

## MCP server (agent-first)

Kynix3D ships an MCP (Model Context Protocol) server so AI agents can drive
the whole loop — create/edit files with etag-checked exact edits, validate,
**render and inspect PNGs**, measure, and export — inside one confined
workspace directory. The `mcp` package is an *optional* extra: plain
`import kynix3d` and the CLI work without it.

```sh
pip install -e ".[mcp]"
kynix3d-mcp --workspace ./my_project        # or set KYNIX3D_MCP_WORKSPACE
```

MCP client configuration (stdio):

```json
{
  "mcpServers": {
    "kynix3d": {
      "command": "kynix3d-mcp",
      "args": ["--workspace", "./my_project"]
    }
  }
}
```

Workspace safety: only relative paths are accepted, nothing can escape the
workspace root (traversal/symlink escapes are rejected), writes are atomic,
and edits use exact-snippet replacement with `expected_etag` optimistic
concurrency. Geometry tools accept a `scene.json` file or its project
directory. Preview renders are cached by scene *content hash* + render
parameters (`.kynix_cache/renders/`), so any edit invalidates stale images;
`kynix_clear_cache` empties the cache. All tools return structured
`{ok, error: {code, message}, …}` results.

| Tool | Purpose |
|---|---|
| `kynix_create` / `kynix_read` / `kynix_edit` / `kynix_list_files` | Confined, atomic file access with etags. |
| `kynix_check` | Validate a scene (structured diagnostics). |
| `kynix_get_info` / `kynix_measure` | Scene metadata; per-part bbox/size/volume/area. |
| `kynix_preview` | Real non-blank PNG render (view/size/part filters/clip), cache-aware. |
| `kynix_export` | STL/STEP/GLB/OBJ/3MF export. |
| `kynix_interference` | Pairwise solid-interference volumes. |
| `kynix_section` | Real section cut: kept/removed volume per part (+ optional clipped PNG). |
| `kynix_mass_properties` | Volume/area/centroid, mass at a given density. |
| `kynix_print_report` | Printability: validation, thin walls, steep overhangs, bed fit, estimated mass. |
| `kynix_clear_cache` | Clear the render cache. |
| `kynix_add_part` / `kynix_move_part` / `kynix_rotate_part` / `kynix_scale_part` / `kynix_delete_part` / `kynix_rename_part` / `kynix_set_color` / `kynix_boolean` | Semantic scene editing — trial-built, then saved atomically with a new `scene_revision`; failed edits never touch the file. |
| `kynix_undo` / `kynix_redo` | Walk the operation log. |
| `kynix_distance` | Part clearance: intersection volume, exact bbox gap, approximate vertex distance. |
| `kynix_keyframe` / `kynix_export_animation` | Pose keyframes + animated GIF export (preview also accepts `frame=`). |

Validation issues (`kynix_check` / `--json`) carry agent-actionable `hint`s
(how to fix thin walls, overlaps, open meshes, bed overflow, …).

## Output formats

| Format | Produced by | Notes |
|---|---|---|
| PNG | `render`, `views`, `screenshot`, MCP `kynix_preview` | Headless screenshots (CPU z-buffer rasterizer) for visual inspection by humans or agents. |
| STL | `export`, `build -o` | Mesh format; works on both backends. Multi-part assemblies are merged into one mesh. |
| OBJ | `export`, `build -o` | Mesh format; works on both backends. |
| GLB | `export`, `build -o` | Mesh scene; keeps part names where the format allows. Works on both backends. |
| 3MF | `export`, `build -o` | 3D-printing archive format. Works on both backends. |
| STEP (`.step` / `.stp`) | `export`, `build -o` | Exact CAD solids. **build123d backend only** — fails with a clear message on the mesh backend. |

Export modes: assembly (default — parts stay separate where the format allows), `--fused` (union everything into one solid first), and `--per-part` (one file per named part).

## Backends

| Backend | Selected by | Provides |
|---|---|---|
| `build123d` | `--backend build123d`, `$KYNIX3D_BACKEND=build123d`, or `auto` when installed | Exact OpenCascade solids, STEP export, fillets/chamfers. Heavy: a few hundred MB install. |
| `mesh` | `--backend mesh`, `$KYNIX3D_BACKEND=mesh`, or `auto` fallback | Lightweight meshes via trimesh + manifold3d. STL/GLB/OBJ export, rendering, validation. No STEP, no fillets/chamfers. |

All shapes in one model must come from the same backend; the loader and `Shape` operations raise a clear error if you try to mix them.

## Examples

Each example is a single `model.py` you can render, validate, and export:

| Example | What it shows |
|---|---|
| `examples/box_with_lid/` | Hollow box with lid, knob and feet (boolean cut, fused sub-parts). |
| `examples/bracket/` | L-bracket with gusset ribs and holes; filleted on the CAD backend, sharp-edged on the mesh backend. |
| `examples/hinge/` | Assembled butt hinge: two leaves, bored knuckles, pin and caps — separate parts with clearance instead of overlaps. |
| `examples/screw_cap/` | Hollow screw cap with rotated grip ridges around the outside. |
| `examples/sword_prop/` | Display sword prop: extruded blade profile with a groove, crossguard, wrapped grip and pommel. |
| `examples/lamborghini/` | Low wedge supercar test model (extruded side profiles, embedded wheels/wing). Intentional overlap warnings — do not `repair` it blindly. |
| `examples/simple_car/` / `examples/phone_stand/` | Simple multi-part car; phone stand. |

## Honest limitations

- **The CAD backend is big.** build123d/OpenCascade is a few hundred MB and CPU-heavy to install and run. On machines where it is unavailable (small CI runners, some ARM/Android environments), `auto` falls back to the mesh backend — which is the point of having two backends, but it means STEP and fillets may simply not be available where you run.
- **STEP, fillets and chamfers are CAD-backend-only.** The mesh backend (trimesh + manifold3d) exports STL/GLB/OBJ only, and `.fillet()` / `.chamfer()` raise an error there. In v0.1, fillet/chamfer apply to *all* edges of a shape — there is no per-edge selection yet.
- **Hard-surface mechanical parts are the sweet spot; organic shapes are not.** Kynix3D models from primitives, booleans and polygon extrusions, so brackets, enclosures, caps, hinges and similar mechanical parts work well. There is no sculpting, subdivision-surface, or freeform modeling workflow.
- **CPU-only, headless rendering.** Previews are z-buffer PNG screenshots intended for inspection, not photorealistic renders. `--clip`/section previews use a real capped plane slice of the mesh; there is no PBR material/light simulation.
- **Not a Blender replacement for GUI workflows.** Kynix3D deliberately targets the agent/scriptable hard-surface CAD-mesh loop (scene projects, MCP tools, CLI, browser viewer). It has no sculpting, subdivision-surface, animation/rigging, simulation, or node/material editor — for those, use Blender itself.
- **Mesh fidelity depends on `--tolerance`.** Tessellation is approximate; curved surfaces on the mesh backend (and in STL/GLB/OBJ exports from either backend) are faceted at the chosen tolerance (default 0.1 mm).
- **Validation is a sanity check, not a guarantee.** It catches open/non-watertight solids, zero volume, degenerate sizes, inconsistent winding, very thin features, and likely overlaps (best-effort, warning-level). The MCP `kynix_interference` / `kynix_mass_properties` / `kynix_print_report` tools add exact interference volumes, centroids/mass and bed-fit/overhang estimates, but none of this replaces tolerance/clearance engineering for a real assembly.
- **One backend per model, millimetres only.** Shapes from different backends cannot be combined in one model, and units are fixed to mm throughout.

## Repository structure

```
.
├── src/kynix3d/
│   ├── cli.py               # scene-editor CLI (create/add/check/screenshot/export/…)
│   ├── model_cli.py         # `kynix model …` commands for model.py scripts
│   ├── commands.py          # scene command implementations (operation log)
│   ├── scene.py             # scene.json: atomic saves, revision, op-log schema, replay
│   ├── workspace.py         # workspace projects (confined, validated names)
│   ├── agent_workspace.py   # confined agent file access: etags, atomic writes, exact edits
│   ├── mcp_server.py        # MCP tools + dependency-aware render cache (optional [mcp] extra)
│   ├── model.py             # Model / Part containers (named parts, mm)
│   ├── shapes.py            # Shape wrapper, primitives, booleans, transforms
│   ├── backends.py          # backend selection (auto / build123d / mesh, $KYNIX3D_BACKEND)
│   ├── backend_build123d.py # exact CAD solids, STEP, fillet/chamfer (OpenCascade)
│   ├── backend_mesh.py      # lightweight mesh backend (trimesh + manifold3d)
│   ├── rasterizer.py        # CPU z-buffer rasterizer (shaded PNG previews)
│   ├── render.py            # headless PNG renders and 3x3 contact sheets
│   ├── validate.py          # watertight / size / overlap checks, JSON report
│   ├── export.py            # STL / STEP / GLB / OBJ / 3MF export (assembly, fused, per-part)
│   ├── loader.py            # loads model.py and calls build()
│   ├── server.py            # browser viewer server (SSE + project API)
│   └── viewer/              # single-page browser viewer
├── examples/
│   ├── box_with_lid/  bracket/  hinge/  screw_cap/  sword_prop/
│   ├── lamborghini/  simple_car/  phone_stand/
├── tests/                   # CLI, primitives, rendering, scene, agent-workspace, MCP tests
├── pyproject.toml           # packaging; [cad], [mcp] and [test] extras
└── LICENSE                  # MIT
```

Development: install the extras with `pip install -e ".[test,mcp]"`, then run `python -m pytest -q`.

## Roadmap

Implemented: scene editor + operation log, model.py workflow, browser viewer, MCP server with render cache.

Planned directions — **not implemented**:

- Per-edge fillet/chamfer selection (v0.x fillets apply to all edges).
- Richer materials beyond base color (roughness/metalness/texture maps) in exports and previews.
- Sculpting/freeform modeling (see "Honest limitations" — use Blender for that).

## License

MIT — see [LICENSE](LICENSE). Copyright © 2026 Kynix3D contributors.
