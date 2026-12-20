# Doichi3D — Progress Tracker

Status legend: `todo` | `doing` | `done` | `blocked`

## Phase 1 (P0): Render quality fix
- [x] Replace painter's algorithm with numpy z-buffer rasterizer
- [x] Shading: key light + fill + ambient; smooth normals on curved surfaces
- [x] Thin dark outlines on feature edges and silhouettes; no triangle grid
- [x] Subtle ground plane / grid + XYZ axis indicator (toggleable)
- [x] Anti-aliasing: render at 2x, downsample
- [x] Framing: whole model fits with margin in every view/size; extreme aspect ratio tests
- [x] Section view = real boolean cut with capped flat cut face
- [x] Highlight, transparency, wireframe, bbox all still work
- [x] Visual QA: render every example from 6+ angles, fix defects, commit previews
- [x] Tests: regression tests for render fixes

## Phase 2 (P0): Command-driven editor with persistent scene
- [x] scene.json format + Scene class with operation log (undo/redo)
- [x] CLI: doichi create/add/subtract/union/intersect/move/rotate/scale/rename/duplicate/delete/color/list/info
- [x] CLI: doichi screenshot/views/check/export/undo/redo/history/batch
- [x] Every command prints short result + clear one-line error with hint
- [x] Exit codes: 0 success, 1 validation failure, 2 usage error
- [x] --json output where helpful
- [x] Remove/demote model.py editing workflow

## Phase 3 (P0): Workspace, projects, live browser viewer
- [ ] doichi create/use/rename-project/duplicate-project/delete-project/projects
- [ ] Workspace directory with atomic writes + file lock
- [ ] doichi serve [--port|--host|--background|--stop|--status --json]
- [ ] Live sidebar (SSE/WebSocket): project_created/deleted/renamed/updated/active_changed
- [ ] Viewer UI: 3D view, parts tree, toggles, timeline, download buttons
- [ ] Vendor three.js offline, no CDN

## Phase 4 (P0): Full project audit
- [ ] Run full test suite, ruff, mypy; fix all findings
- [ ] Edge/bad-input testing for every command
- [ ] Both backends on every example (volume/bbox match)
- [ ] Reload exported STL/OBJ/GLB/STEP and verify
- [ ] Fix: --tolerance on mesh backend; rotation pivot; per-part export format; arbitrary axis >90°; doctor deps
- [ ] Cross-platform: Windows paths, spaces, non-ASCII, no display, Python 3.10-3.13
- [ ] Docs match code (README.md, README.tr.md, AGENTS.md, docs/ARCHITECTURE.md EN)
- [ ] Regression tests + visual tests (PNG not blank, expected size)

## Phase 5 (P1): Agent accuracy features
- [ ] Relative placement (place/align)
- [ ] Edge selection for fillet/chamfer
- [ ] Array/mirror patterns
- [ ] Hole/cut helpers
- [ ] Profile-based solids (revolve/sweep/loft) — roadmap if not clean
- [ ] Parts library — roadmap if not clean
- [ ] Named parameters — roadmap if not clean

## Phase 6 (P1): Printing and sharing tools
- [ ] Print checks in doichi check
- [ ] Clearance helper
- [ ] Split for print bed
- [ ] Turntable GIF / single-file HTML export
- [ ] STL import and repair — roadmap

## Phase 7 (P2): Integration
- [ ] MCP server — roadmap
- [ ] Packaging: .claude/ + .opencode/ configs, PyPI-ready pyproject
- [ ] Reference comparison — roadmap

## Agent instructions & docs
- [ ] Rewrite AGENTS.md (command workflow, screenshot after every change, check before export)
- [ ] Rewrite CLAUDE.md (points to AGENTS.md)
- [ ] Add .claude/ and .opencode/ slash commands / skills
- [ ] README.md: one-line pitch, demo image/GIF, 60-second quickstart, command reference, limitations, roadmap
- [ ] README.tr.md: Turkish translation

## Housekeeping
- [ ] .gitignore
- [ ] .github/workflows/tests.yml (Python 3.10-3.12)
- [ ] git init, clean commits per phase
- [ ] MIT license

## Done
- [x] Read all project files (README.md, README.tr.md, docs/*, AGENTS.md, CLAUDE.md, src/, tests/, examples/)
- [x] Created docs/PROGRESS.md
