# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Project renamed **Doichi3D → Kynix3D**: package `kynix3d`, commands
  `kynix3d`/`kynix`, env vars `KYNIX3D_BACKEND` / `KYNIX3D_MCP_WORKSPACE`,
  workspace dir `kynix_projects`. (The GitHub repository URL is unchanged.
  `DoichiError` remains as a legacy alias of `KynixError`.)

### Added

- Agent-first MCP architecture (`kynix3d-mcp`, optional `[mcp]` extra):
  confined `AgentWorkspace` (relative paths only, traversal/symlink
  rejection, atomic writes, content etags with optimistic concurrency,
  exact-snippet edits, size caps) and 14 MCP tools — create/read/edit/
  list_files, check, get_info, measure, preview (dependency-aware render
  cache keyed by scene content hash), export, interference, section,
  mass_properties, print_report, clear_cache — all returning structured
  `{ok, error:{code,message}}` results. Works with MCP SDK v1 (FastMCP)
  and v2 (MCPServer); core imports/CLI need no `mcp` package.
- `kynix3d model …` namespace restoring the model.py workflow
  (`new/render/views/validate/info/build/export/doctor`).
- Scene persistence hardening: atomic `scene.json` saves, monotonic
  persisted `revision` (reported as `scene_revision` by `check --json` /
  `list --json`), and operation-log schema validation on load and save.
- `examples/lamborghini/model.py` wedge supercar test model (intentional
  overlap warnings; do not `repair` it blindly).
- Geometry: `wedge`, `pipe` and `revolve` (lathe) primitives, `mirror`,
  `array` and mesh `subdivide` modifiers (both backends where applicable),
  per-part PBR colors in GLB exports, and a `revolve` scene primitive.
- Agent tooling: semantic MCP scene editing (add/move/rotate/scale/delete/
  rename/color/boolean/undo/redo, transactional trial-build before save),
  `kynix_distance` clearance queries, and actionable `hint`s on validation
  issues.
- Animation: pose `keyframe` operations with linear interpolation,
  `kynix3d keyframe`, `screenshot --frame`, `kynix3d animate` GIF export with
  a fixed camera, MCP `kynix_keyframe` / `kynix_export_animation` /
  preview `frame=`.

### Fixed

- CPU rasterizer rendered blank frames: `render_scene` discarded the
  `_rasterize_triangles` result, barycentric u/v weights were swapped,
  back-face culling kept the wrong side, lights pointed away from the
  camera, and every triangle edge was outlined. Previews are now real,
  shaded, non-blank PNGs (covered by regression tests).
- Ground-grid lines streaked across models (now drawn before meshes);
  occluded-part edges could draw over visible faces (now depth-tested);
  top/bottom views used a degenerate up vector.
- Workspace project operations validate names and confine paths
  (delete/rename/duplicate included); viewer server rejects traversal in
  project names and missing-field POSTs return 400 instead of crashing.
- Duplicated scene-replay implementation removed (`commands._build_all`
  now delegates to `Scene.build_shapes`).

## [0.1.0] - 2026

### Added

- CLI (`kynix3d`) with subcommands:
  - `new` — scaffold a new model project (`model.py` + `README.md`)
  - `build` — build a `model.py`, print a summary, optionally export
  - `render` — render one headless PNG view
  - `views` — render a 3x3 contact sheet PNG
  - `validate` — check a model, with `--json` and `--strict` options
  - `export` — export a model to a file
  - `info` — print parts, dimensions and volumes (`--json` for agents)
  - `doctor` — print Python/backend/dependency diagnostics
- Two geometry backends, selectable with `--backend` (`auto`, `build123d`, `mesh`):
  - `build123d` (OpenCascade) backend for exact CAD solids, fillets/chamfers
    and STEP export, installed via the optional `[cad]` extra
  - `mesh` backend built on trimesh + manifold3d, requiring no CAD kernel
- Headless, CPU-only rendering to PNG (matplotlib Agg):
  - Named views and custom azimuth/elevation, shaded or wireframe mode
  - Clip/section previews (`--clip`), bounding-box overlay (`--bbox`)
  - 3x3 contact sheets via the `views` command
  - Per-part filtering and highlighting (`--only`, `--hide`, `--highlight`),
    plus `--focus`, `--zoom` and `--distance` camera controls
- Validation (`validate`): watertight and winding-consistency checks per
  part, zero-volume/degenerate/empty-solid errors, and thin-feature and
  part-overlap warnings; `--strict` treats warnings as failures
- Export to STL, STEP, GLB and OBJ, in assembly (default), `--fused`
  (union into one solid) or `--per-part` (one file per part) modes.
  STEP export requires the build123d backend; GLB assembly exports keep
  part names
- Five example models under `examples/`: `box_with_lid`, `bracket`,
  `hinge`, `screw_cap` and `sword_prop`
- Test suite under `tests/` (CLI, primitives and rendering) and a
  GitHub Actions CI workflow under `.github/workflows/`
