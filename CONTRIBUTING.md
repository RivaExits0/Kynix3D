# Contributing to Kynix3D

Thanks for helping improve Kynix3D — a lightweight, headless 3D modeling
toolkit for AI coding agents and humans. This guide covers the development
setup, tests, example previews, code style, and the branch/PR flow.

## Development environment

Requirements: Python **3.10+**. Kynix3D is headless and CPU-only; no GPU,
display, or GUI tooling is needed. Units are millimetres everywhere.

```sh
git clone https://github.com/RivaExits0/Doichi3D.git
cd Kynix3D

python3 -m venv .venv
source .venv/bin/activate        # Windows: .venv\Scripts\activate

# Editable install with tests and the CAD backend:
pip install -e ".[test,cad]"
```

Notes:

- The `[cad]` extra pulls in build123d/OpenCascade (a few hundred MB) for
  exact CAD solids, fillets/chamfers, and STEP export. It is optional: a
  mesh-only install (`pip install -e ".[test]"`) works on ARM boards,
  Android/Termux, and small CI runners — CAD tests simply skip, and the
  `auto` backend falls back to `mesh`.
- Sanity-check the install with `kynix3d model doctor`; it prints the active
  backend and whether the core dependencies are present.
- Force a backend per shell with `KYNIX3D_BACKEND=mesh` or
  `KYNIX3D_BACKEND=build123d`, or per command with `--backend`.

## Running the tests

```sh
python -m pytest -q
```

Useful variants:

```sh
# A single file / a single test
python -m pytest -q tests/test_cli.py
python -m pytest -q tests/test_primitives.py::test_mesh_booleans

# CAD-only subset (mirrors the CI "cad" job; needs the [cad] extra)
python -m pytest -q -k "test_cad or test_mixed_backend or test_example_models_validate_on_cad_backend"
```

Tests live in `tests/` (`test_cli.py`, `test_primitives.py`,
`test_render.py`). `tests/conftest.py` puts `src/` on `sys.path` for running
from a bare checkout, but the editable install above is the supported path.

Before opening a PR, also smoke-test an example on the mesh backend —
this is what CI does:

```sh
export KYNIX3D_BACKEND=mesh
kynix3d model info examples/box_with_lid/model.py
kynix3d model validate examples/box_with_lid/model.py
kynix3d model render examples/box_with_lid/model.py -o preview.png
test -s preview.png
```

## Rendering examples and updating previews

Each example under `examples/<name>/` has a committed `preview.png`
(previews are committed on purpose; generated exports like `*.stl`,
`*.step`, `*.glb`, `*.obj` are git-ignored — do not commit those).

After changing an example model (or the renderer), regenerate its preview
and eyeball the result:

```sh
kynix3d model render examples/<name>/model.py -o examples/<name>/preview.png

# Regenerate every example preview:
for model in examples/*/model.py; do
  kynix3d model render "$model" -o "$(dirname "$model")/preview.png"
done

# A 3x3 contact sheet while iterating:
kynix3d model views examples/<name>/model.py -o sheet.png
```

Open the PNG before committing — a render that "succeeded" but shows
overlapping or missing parts is a failed example. Mention changed previews
in the PR description so reviewers know the diff is intentional.

## Code style

Match the surrounding code; there is no formatter/linter config in
`pyproject.toml`, so keep diffs small and avoid reformatting unrelated lines.

- Start modules with `from __future__ import annotations` and a short
  module docstring stating the file's job and invariants (units, backend
  assumptions).
- Type-hint public functions and methods (`def build() -> Model:`). Keep
  docstrings short — one or two lines; extend only where the *why* is not
  obvious.
- State units explicitly in names and comments (`tolerance` is mm,
  `volume_mm3`, `size_mm`).
- Raise `KynixError` with actionable messages instead of bare exceptions:
  the CLI prints `error: ...` and exits 2, and agents/users act on the
  message. Validation failures exit 1.
- Keep the CLI agent-friendly: short predictable subcommands, repeatable
  `--only/--hide/--highlight` flags, and stable JSON keys for
  `info`/`validate`.
- No new core dependencies. Heavy/optional functionality belongs behind an
  extra (like `[cad]`); the core must stay usable headless on small machines.
- Preserve the two-backend contract: shapes from different backends cannot
  be combined; exact CAD solids may tessellate into the mesh backend, never
  the reverse. If a feature is backend-specific (e.g. fillet), fail with a
  clear `KynixError` on the other backend instead of silently approximating.
- Add or update tests with behavior changes: primitives/booleans in
  `tests/test_primitives.py`, CLI behavior in `tests/test_cli.py`, rendering
  in `tests/test_render.py`.

## Commit messages

Write short, imperative summaries, optionally prefixed by area:

```text
render: honour --clip when combined with --wireframe
validate: report thin features below 0.8 mm as warnings
docs: add bracket example
fix(export): reject --fused together with --per-part
test: cover mixed-backend model errors
```

One logical change per commit; keep generated files (`*.stl`, scratches)
out of commits.

## Branch and PR flow

1. Branch from the default branch (`main`): `feat/<topic>`, `fix/<topic>`,
   `docs/<topic>`, or `test/<topic>`.
2. Keep the PR focused. In the description say *what* changed and *why*,
   and list the commands you ran (`python -m pytest -q`, example
   validate/render smoke tests, `kynix3d model doctor` if you touched backends).
3. If you changed an example or the renderer, regenerate and commit the
   affected `preview.png` files and note them in the PR.
4. CI runs a mesh job (Python 3.11/3.12, full suite + smoke test) and a
   CAD job (Python 3.12, CAD subset with `[test,cad]`). Green CI on both
   where applicable before requesting review.

For bug reports, please include: `kynix3d model doctor` output, the exact
command and backend (`--backend` / `KYNIX3D_BACKEND`), and a minimal
`model.py` that reproduces the problem.

## Adding a new example

1. Create `examples/<name>/model.py` (snake_case), starting from
   `kynix3d model new <name>` or copying `examples/box_with_lid/model.py`.
   The file must define `build()` returning a `Model`; open with a short
   docstring (what it is, units, key dimensions).
2. Give every part a descriptive, unique name — names are how users and
   agents address geometry in `render`/`validate`/`export`. Prefer fused,
   watertight parts over accidental overlaps.
3. Validate on the mesh backend, and on CAD if you have the extra:

   ```sh
   kynix3d model validate examples/<name>/model.py --backend mesh
   kynix3d model info examples/<name>/model.py --json
   ```

4. Render the committed preview and inspect it, then check a contact sheet
   for orientation mistakes:

   ```sh
   kynix3d model render examples/<name>/model.py -o examples/<name>/preview.png
   kynix3d model views examples/<name>/model.py -o sheet.png
   ```

5. No registration needed: `tests/test_cli.py` discovers `examples/*/model.py`
   automatically and parametrizes validation on both backends. Add a
   dedicated test only if the example exercises a new primitive or behavior.
6. Optionally smoke-test an export (`kynix3d model export ... -o /tmp/<name>.stl`)
   but do not commit the generated file.
7. If the example is user-facing, list it in `README.md` / `README.tr.md`.
