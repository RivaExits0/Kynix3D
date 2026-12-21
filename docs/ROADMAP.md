# Roadmap

Status as of v0.1.0 (2026). Anything not listed under "v0.1 — done" below
should be treated as not yet implemented.

## v0.1 — done

The create -> inspect -> validate -> export loop:

- [x] Create: `kynix3d model new` scaffolds a `model.py` project; models are
      Python `build()` functions (units: mm) made of primitives combined
      with booleans
- [x] Backends: `build123d` (OpenCascade, exact CAD) and `mesh`
      (trimesh + manifold3d) backends, selectable via `--backend`
- [x] Inspect: headless PNG rendering — shaded/wireframe views, clip
      sections, bounding-box overlay, 3x3 contact sheets, and per-part
      `--only`/`--hide`/`--highlight` filtering; `info` for dimensions
      and volumes (text or JSON)
- [x] Validate: watertight/winding checks, zero-volume and degenerate
      solids are errors; thin features and overlaps warn (`--strict`
      fails on warnings); `--json` output for agents
- [x] Export: STL/STEP/GLB/OBJ in assembly, `--fused` or `--per-part`
      modes (STEP requires the build123d `[cad]` backend)
- [x] Diagnostics (`doctor`), five example models, tests and CI

Known v0.1 limits: fillets/chamfers apply to all edges and need the
build123d backend; the mesh backend has no fillet or STEP support.

## Planned — not yet implemented

The following are ideas only. None of them exist in v0.1; do not rely on
them:

- MCP server for agent tooling — planned, not implemented
- Interactive/browser viewer — planned, not implemented (v0.1 rendering
  is headless PNG only)
- Edge-selective fillet/chamfer (choosing which edges to round) —
  planned; v0.1 fillets all edges
- Named STEP assembly structure (preserving part names/structure in
  STEP exports) — planned; GLB exports already keep part names, STEP
  name preservation is not there yet
- Organic/freeform shape support beyond primitives + booleans —
  planned, not implemented
