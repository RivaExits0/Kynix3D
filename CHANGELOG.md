# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026

### Added

- CLI (`doichi3d`) with subcommands:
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
