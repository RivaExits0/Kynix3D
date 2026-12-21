# Doichi3D

**Blender for agents, without the weight: a headless, CPU-only Python 3D modeling toolkit built around a create → render → validate → export loop that AI agents and scripts can drive entirely from the shell.**

A model is a Python file (`model.py`) whose `build()` returns a `Model` made of named parts, with all dimensions in millimetres. There is no GUI and no GPU requirement: you edit numbers in code, render a PNG screenshot to *see* the result, run validation, and export a mesh or CAD file.

![Sword prop example rendered with Doichi3D](examples/sword_prop/preview.png)

*The sword prop in [`examples/sword_prop/model.py`](examples/sword_prop/model.py) — blade, crossguard, grip and pommel — rendered headlessly to PNG. Display prop only; no mechanism of any kind.*

## Quickstart

Requires Python 3.10 or newer. From a checkout of this repository:

```sh
# Lightweight install (mesh backend: STL/GLB/OBJ, rendering, validation)
pip install -e .

# Full install (adds build123d/OpenCascade: exact CAD solids, STEP, fillets/chamfers)
# Downloads a few hundred MB — see "Honest limitations".
pip install -e ".[cad]"

# Check what is installed and which backend is active
doichi3d doctor
```

The lightweight install is the ~1-minute path. Scaffold a model and run the full loop:

```sh
doichi3d new my_box
cd my_box

doichi3d render model.py -o preview.png
doichi3d validate model.py
doichi3d build model.py
doichi3d export model.py -o my_box.stl
```

Or run a bundled example directly, without scaffolding anything:

```sh
doichi3d render examples/sword_prop/model.py -o preview.png
doichi3d views examples/sword_prop/model.py -o sheet.png
doichi3d validate examples/bracket/model.py
doichi3d export examples/box_with_lid/model.py -o box_with_lid.step   # needs the [cad] backend
```

## How a model works

`model.py` defines `build()` returning a `doichi3d.Model`. Parts are named solids built from primitives and boolean operations; part names are how the CLI refers back to geometry (`--only lid`, `--highlight knob:#ff0000`, per-part export, and so on).

```python
from doichi3d import Model, box, cylinder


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

- **Primitives:** `box`, `cylinder`, `sphere`, `cone`, `torus`, `extrude_polygon` — centered at the origin unless `at=` is given; cylinders and cones run along +Z unless `axis=` says otherwise.
- **Booleans:** `a + b` (union), `a - b` (cut), `a & b` (intersect), or the named methods `.union()`, `.cut()`, `.intersect()`. Operations return new shapes; the receiver is unchanged.
- **Transforms:** `.translate((x, y, z))` and `.rotate(axis, degrees)`.
- **CAD-only finishing:** `.fillet(radius)` and `.chamfer(length)` round/bevel edges on the build123d backend only (all edges; see limitations).
- **Units are always millimetres.** `Model` rejects any other unit setting.

## Command reference

All subcommands share these common options (accepted after the subcommand name):

| Flag | Meaning |
|---|---|
| `--backend auto\|build123d\|mesh` | Geometry backend. Default: `auto`, or `$DOICHI3D_BACKEND` if set. `auto` prefers build123d and falls back to the mesh backend when OpenCascade is unavailable. |
| `--tolerance FLOAT` | Mesh tessellation tolerance in mm (default `0.1`). Smaller = finer mesh, larger files. |
| `--verbose` | Show full tracebacks on error instead of a one-line message. |

User errors print a one-line `error: ...` message to stderr and exit with code `2`. Validation failures exit with code `1`.

| Command | Purpose | Key options and examples |
|---|---|---|
| `doichi3d new NAME [--dir DIR]` | Scaffold a new project: creates `NAME/model.py` (starter `build()`) plus a short `README.md`. | `doichi3d new my_box --dir projects` |
| `doichi3d build MODEL [-o OUT] [--format FMT]` | Load and build a model, print a summary (size, volume, per-part faces/watertight), exit `1` if invalid. `-o` also exports. | `doichi3d build model.py -o my_box.stl` |
| `doichi3d render MODEL -o PNG` | Render one headless PNG view. | `--view front\|back\|right\|left\|top\|bottom\|iso\|iso_back` (default `iso`); `--az/--el` camera angles override `--view`; `--size WIDTHxHEIGHT` (default `900x675`, minimum `50x50`); `--distance MM` or `--zoom FACTOR` (mutually exclusive); `--focus PART` |
| `doichi3d render` (part filters) | Show, hide, or highlight named parts; section and bounding-box previews. | `--only a,b` / `--hide c` (repeatable, comma-separated ok); `--highlight PART[:COLOR]`; `--wireframe`; `--clip z<12` (e.g. `z<12`, `x>=0`); `--bbox`; `--title TEXT` |
| `doichi3d views MODEL -o PNG` | Render a 3×3 contact-sheet PNG (multiple angles in one image). | `--size WIDTHxHEIGHT` (default `1500x1100`); `--only`, `--hide`, `--highlight` as above |
| `doichi3d validate MODEL` | Check the model is a real, closed solid: per-part watertight/winding, zero volume or degenerate size, empty parts, plus warnings for thin features (< 0.8 mm) and (best-effort) significant part overlaps. | `--json` for machine-readable output; `--strict` also fails on warnings |
| `doichi3d info MODEL` | Print model/part dimensions, volumes, face counts and watertight status — or emit JSON for agents. | `--json` |
| `doichi lint` | Validate an operation-log scene and fail on warnings. | `--json`; optional `--repair`, `--gap`, and `--max-moves` |
| `doichi3d export MODEL -o OUT` | Export the model. Format is inferred from the `-o` extension unless `--format` is given. | `--format stl\|step\|glb\|obj`; `--fused` (union all parts into one solid) or `--per-part` (one file per part into the `-o` directory) — mutually exclusive |
| `doichi3d doctor` | Print Python version, dependency versions, and the active backend; exits `1` if core dependencies are missing or the backend errors. | `--backend ...` to check a specific backend |

Example render with inspection flags:

```sh
doichi3d render model.py -o preview.png --view iso \
    --only body,lid --highlight knob:#ff0000 --bbox

doichi3d render model.py -o section.png --clip z<12 --wireframe
```

## Output formats

| Format | Produced by | Notes |
|---|---|---|
| PNG | `render`, `views` | Headless screenshots (matplotlib, CPU only) for visual inspection by humans or agents. |
| STL | `export`, `build -o` | Mesh format; works on both backends. Multi-part assemblies are merged into one mesh. |
| OBJ | `export`, `build -o` | Mesh format; works on both backends. |
| GLB | `export`, `build -o` | Mesh scene; keeps part names where the format allows. Works on both backends. |
| 3MF | `export`, `build -o` | 3D-printing archive format. Works on both backends. |
| STEP (`.step` / `.stp`) | `export`, `build -o` | Exact CAD solids. **build123d backend only** — fails with a clear message on the mesh backend. |

Export modes: assembly (default — parts stay separate where the format allows), `--fused` (union everything into one solid first), and `--per-part` (one file per named part).

## Backends

| Backend | Selected by | Provides |
|---|---|---|
| `build123d` | `--backend build123d`, `$DOICHI3D_BACKEND=build123d`, or `auto` when installed | Exact OpenCascade solids, STEP export, fillets/chamfers. Heavy: a few hundred MB install. |
| `mesh` | `--backend mesh`, `$DOICHI3D_BACKEND=mesh`, or `auto` fallback | Lightweight meshes via trimesh + manifold3d. STL/GLB/OBJ export, rendering, validation. No STEP, no fillets/chamfers. |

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

## Honest limitations

- **The CAD backend is big.** build123d/OpenCascade is a few hundred MB and CPU-heavy to install and run. On machines where it is unavailable (small CI runners, some ARM/Android environments), `auto` falls back to the mesh backend — which is the point of having two backends, but it means STEP and fillets may simply not be available where you run.
- **STEP, fillets and chamfers are CAD-backend-only.** The mesh backend (trimesh + manifold3d) exports STL/GLB/OBJ only, and `.fillet()` / `.chamfer()` raise an error there. In v0.1, fillet/chamfer apply to *all* edges of a shape — there is no per-edge selection yet.
- **Hard-surface mechanical parts are the sweet spot; organic shapes are not.** Doichi3D models from primitives, booleans and polygon extrusions, so brackets, enclosures, caps, hinges and similar mechanical parts work well. There is no sculpting, subdivision-surface, or freeform modeling workflow.
- **CPU-only, headless rendering.** Previews are matplotlib PNG screenshots intended for inspection, not photorealistic renders. `--clip` is a crude section preview (faces are filtered), not a true boolean section.
- **Mesh fidelity depends on `--tolerance`.** Tessellation is approximate; curved surfaces on the mesh backend (and in STL/GLB/OBJ exports from either backend) are faceted at the chosen tolerance (default 0.1 mm).
- **Validation is a sanity check, not a guarantee.** It catches open/non-watertight solids, zero volume, degenerate sizes, inconsistent winding, very thin features, and likely overlaps (best-effort, warning-level). It does not check clearances, tolerances, print orientation, or whether a part will actually fit another part.
- **One backend per model, millimetres only.** Shapes from different backends cannot be combined in one model, and units are fixed to mm throughout.

## Repository structure

```
.
├── src/doichi3d/
│   ├── cli.py               # doichi3d new|build|render|views|validate|export|info|doctor
│   ├── model.py             # Model / Part containers (named parts, mm)
│   ├── shapes.py            # Shape wrapper, primitives, booleans, transforms
│   ├── backends.py          # backend selection (auto / build123d / mesh, $DOICHI3D_BACKEND)
│   ├── backend_build123d.py # exact CAD solids, STEP, fillet/chamfer (OpenCascade)
│   ├── backend_mesh.py      # lightweight mesh backend (trimesh + manifold3d)
│   ├── render.py            # headless PNG renders and 3x3 contact sheets
│   ├── validate.py          # watertight / size / overlap checks, JSON report
│   ├── export.py            # STL / STEP / GLB / OBJ export (assembly, fused, per-part)
│   └── loader.py            # loads model.py and calls build()
├── examples/
│   ├── box_with_lid/  bracket/  hinge/  screw_cap/  sword_prop/
├── tests/                   # CLI, primitives and rendering tests (pytest)
├── pyproject.toml           # packaging; [cad] and [test] extras
└── LICENSE                  # MIT
```

Development: install the test extra with `pip install -e ".[test]"`, then run `python -m pytest`.

## Roadmap

Planned directions — **not implemented in v0.1**:

- **MCP server** — expose the model/render/validate/export loop as tools for MCP-compatible AI clients.
- **Browser viewer** — view models interactively in a browser, instead of only via rendered PNGs.

## License

MIT — see [LICENSE](LICENSE). Copyright © 2026 Doichi3D contributors.
