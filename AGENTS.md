# Doichi3D — guide for AI agents

Doichi3D is a **headless** Python 3.10+ 3D-modeling toolkit. There is no GUI
and no GPU: you build a model in code, render PNG screenshots, **look at
them**, validate numerically, then export. If this guide and the code ever
disagree, trust `doichi3d <command> --help` and `src/doichi3d/` (start with
`cli.py`, `shapes.py`, `render.py`).

## 1. The golden loop (non-negotiable)

```
create/edit model.py  ->  render  ->  LOOK AT THE IMAGE  ->  validate  ->  fix  ->  export
```

1. Scaffold or edit: `doichi3d new my_box`, then edit `my_box/model.py`.
2. Render: `doichi3d render model.py -o preview.png` (one view), or
   `doichi3d views model.py -o sheet.png` (3x3 contact sheet, see §3).
3. **Open the PNG and actually look at it** — with your image/vision tool,
   the way a human would look at a screenshot. Do not decide from exit codes,
   code, or volumes alone. Check: overall proportions vs the intended mm,
   orientation/axes, parts missing/floating/intersecting, holes going
   through, interior/hidden features (use `--clip`/`--hide`, §4).
4. Validate: `doichi3d validate model.py` (exit 1 = fail, §6).
5. Fix the *smallest* thing the render/validator flagged, then repeat 2–4.
6. Export only after a render you have inspected **and** a passing validate.

**After every meaningful change, re-render and look again** — moving a lid
2 mm, changing a hole axis, or adding a fillet all count. Never batch several
blind edits and render once at the end; one visible change per render is how
you find which edit broke the geometry. The render is your eyes; a green
exit code only means "it didn't crash".

At milestones use the contact sheet (`views`): one image shows
iso/front/top, right/back/left, iso wireframe, iso clipped at mid-Z, and
iso+bbox — often enough to catch an error in a single look.

## 2. Model contract

A model is a `model.py` defining `build() -> Model` with named parts
(names are how the CLI refers to geometry, e.g. `--only lid`):

```python
from doichi3d import Model, box, cylinder

def build() -> Model:
    m = Model("box_with_lid")
    # Outer 60x40x25 (z -12.5..12.5) minus a cavity that overshoots the
    # top face: 3 mm walls and floor, open at the top.
    body = box(60, 40, 25) - box(54, 34, 24, at=(0, 0, 2.5))
    m.add("body", body)
    m.add("lid", box(62, 42, 4, at=(0, 0, 14.5)))      # rests on top face
    m.add("handle", cylinder(6, 6, at=(0, 0, 19.5)))   # knob on the lid
    return m
```

Rules:

- **Units are always mm.** No unit conversion exists or is needed;
  `Model(..., units="mm")` is the only accepted value.
- **Part names are unique, non-empty, descriptive** (`lid`, `handle`,
  `pin`, `left_leaf`). Duplicates raise an error listing existing parts.
  Use snake_case; names become handles for `--only/--hide/--highlight/
  --focus`, per-part export filenames, and validation messages.
- All parts of one model (and both sides of any boolean) must use the
  **same backend**; mixing raises `DoichiError`.
- `build()` may also be spelled `create()`/`make()`, or the module may hold
  a `model`/`MODEL` variable — but always write the canonical `build()`.

### Primitives (`from doichi3d import ...`)

All primitives are **centered at the origin** unless `at=(x, y, z)` moves
their center, and operations return *new* shapes (the receiver is unchanged,
so one shape can be reused in several parts/booleans).

| Function | Signature essentials | Notes |
|---|---|---|
| `box(l, w, h, at=None)` | axis-aligned | centered at origin/`at` |
| `cylinder(r, h, at=None, axis="Z", segments=64)` | along +Z by default | `axis` = `"X"\|"Y"\|"Z"` (any case) or a 3-tuple direction (normalized); `segments` honored by mesh backend only |
| `cone(r_bottom, r_top, h, at=None, axis="Z", segments=64)` | frustum along +Z | `r_top=0` = pointed cone |
| `sphere(r, at=None)` | | centered |
| `torus(major_r, minor_r, at=None)` | ring in XY plane, axis +Z | rotate it if you need another axis |
| `extrude_polygon(points, h, at=None)` | 2D XY polygon extruded +Z | **exception:** spans z `0..h` before `at` (not centered in Z) |

Shape operations: `a + b` union, `a - b` cut, `a & b` intersect
(`a | b` also union; `.union()/.cut()/.intersect()` methods exist too),
`.translate((x, y, z))`, `.rotate(axis, degrees)`, `.fillet(r)`,
`.chamfer(len)`, queries `.volume_mm3`, `.area_mm2`, `.bbox`, `.size`.
For multi-step booleans use intermediate variables or parentheses — don't
rely on operator precedence for clever one-liners.

## 3. CLI cheat sheet

Common flags (every command): `--backend auto|build123d|mesh`,
`--tolerance MM` (default `0.1`, tessellation fineness), `--verbose`
(full traceback instead of one-line `error: ...`).

| Command | What it does | Example |
|---|---|---|
| `new NAME [--dir DIR]` | scaffold `NAME/model.py` + `README.md`; refuses a non-empty existing folder | `doichi3d new my_box` |
| `build MODEL [-o OUT] [--format F]` | builds, prints part summary + `result: valid/INVALID`, optionally also exports. **Skips overlap checks** (unlike `validate`) | `doichi3d build model.py -o box.stl` |
| `info MODEL [--json]` | parts, bbox/size per part, volumes, faces, watertight — no issues reported | `doichi3d info model.py --json` |
| `validate MODEL [--json] [--strict]` | watertight/winding/volume/size errors + thin-feature (<0.8 mm) and >5%-overlap warnings; `--strict` makes warnings fail too | `doichi3d validate model.py` |
| `render MODEL -o PNG [options]` | one PNG view, headless | `doichi3d render model.py -o preview.png --view iso` |
| `views MODEL -o PNG` | 3x3 contact sheet (see §1) | `doichi3d views model.py -o sheet.png` |
| `export MODEL -o OUT [--format F] [--fused \| --per-part]` | STL/STEP/GLB/OBJ; format inferred from `-o` extension (`.stp`→STEP); default = assembly, `--fused` unions all parts first, `--per-part` writes one file per part into the `-o` directory | `doichi3d export model.py -o box.step --fused` |
| `doctor` | Python version, dependency versions, requested vs active backend; exit 1 if a core dep/backend is broken | `doichi3d doctor` |

Start any unfamiliar environment with `doichi3d doctor`. `--format` and the
output extension must agree when both are given; `--fused` and `--per-part`
are mutually exclusive.

Render views for `--view`: `iso` (default), `iso_back`, `front`, `back`,
`right`, `left`, `top`, `bottom`. `--az DEG` / `--el DEG` override the named
camera; `--size WIDTHxHEIGHT` (default `900x675`, minimum `50x50`);
`--wireframe`; `--bbox` draws the bounding box + overall dimensions;
`--title TEXT`.

## 4. Inspecting geometry (render flags that matter)

- `--only lid` — render only these parts (repeat the flag or comma-separate:
  `--only lid --only handle`, `--only lid,handle`). Framing uses only them.
  Use it to see a part hidden inside an assembly, or to check one part alone.
- `--hide lid` — render everything except these (same repeat/comma syntax).
  With both given, `--hide` wins inside the `--only` selection. Filtering
  out *every* part is an error (exit 2) that lists the real part names.
- `--highlight lid` / `--highlight lid:#ff0000` — highlighted part keeps full
  color (or the given matplotlib color, `PART:COLOR`); all others are faded
  to grey at 45% alpha. Best for "where is X relative to Y?" questions.
- `--focus handle` — centers the camera on that part's bbox center. Pair it
  with `--zoom 3` (factor >1, closer) **or** `--distance 40` (view span in
  mm, smaller = closer). Passing both `--zoom` and `--distance` is an error.
  `--focus` alone only recenters; it does not zoom.
- `--clip z<12`, `--clip x>=0` — section preview: keeps only faces whose
  center is on one side of an axis plane (axis `x|y|z`, ops `< <= > >= =`;
  `<` behaves as `<=`, `=` keeps the `<=` side). This is how you *see*
  cavities, wall thickness, blind holes and internal overlaps. It affects
  **rendering only** — it never cuts the exported model. If the clip removes
  every face you get an error; move the value or flip the comparison.
- `views` supports `--only/--hide/--highlight` but not `--clip/--focus/
  --zoom` — drop to a single `render` for those.

Unknown part names in any of these flags fail with an error listing the
available parts — run `doichi3d info model.py --json` first when unsure.

## 5. Backends

Select via `--backend`, or env `DOICHI3D_BACKEND=auto|build123d|mesh`
(per-command `--backend` wins). Default `auto`: build123d if importable,
else mesh.

| | `build123d` (OpenCascade) | `mesh` (trimesh + manifold3d) |
|---|---|---|
| Solids | exact CAD | tessellated meshes (curves faceted) |
| STEP export | **yes** | **no** — clear error, use STL/GLB/OBJ |
| `fillet()` / `chamfer()` | **yes** (all edges, §7) | **no** — `DoichiError` |
| Install cost | heavy: `pip install 'doichi3d[cad]'` (hundreds of MB) | light core install; fallback for ARM/Android/CI |

Consequences to plan for:

- If the deliverable needs STEP or fillets, pin the backend explicitly
  (`--backend build123d` / env var) — under `auto`, a machine without
  build123d will silently fall back to mesh and fail only later, at
  fillet/STEP time. Run `doichi3d doctor` to see the *active* backend.
- On the mesh backend, cylinder/cone smoothness is controlled by
  `segments=` (default 64) at construction; `--tolerance` governs
  tessellation of CAD solids and does not refine mesh-backend facets.
- STL/GLB/OBJ export, rendering and validation work on both backends.

## 6. Exit codes and `--json`

| Code | Meaning |
|---|---|
| `0` | success |
| `1` | validation failed (`validate`, and `build` when INVALID); also `doctor` with a broken core/backend |
| `2` | usage error: bad flags/arguments, unknown part/view, missing file, or a `DoichiError` from your model — one-line `error: ...` on stderr (add `--verbose` for the traceback) |

`validate --json` prints a machine-readable report (`ok`, `strict`,
`issues[]` with `level/part/message`, per-part `size_mm`, `volume_mm3`,
`faces`, `watertight`, ...) and **still exits 1 on failure** — read `ok`/
`issues`, not just the code. `info --json` prints the same part data without
`issues/ok/strict`. Prefer `--json` whenever you (the agent) parse output;
use human output only for eyeballing. Note `build`/`info` skip the overlap
check, so only `validate` warns about overlapping parts.

Validation, in short: errors = not watertight, inconsistent winding, zero
volume, degenerate/zero-size dimension, empty part. Warnings = any dimension
< 0.8 mm (thin feature), or two parts overlapping by >5% of the smaller
part's volume ("union them or move them apart if accidental"). Warnings pass
unless `--strict`. Model volume is the *sum* of part volumes — overlaps are
counted twice.

## 7. Pitfalls (read before debugging booleans)

1. **`rotate()` rotates around the world origin, not the shape's center.**
   `box(10,10,10, at=(50,0,0)).rotate("Z", 90)` orbits the box to `(0,50,0)`.
   To rotate in place: rotate first (while still at the origin), then move:
   `box(...).rotate("Z", 45).translate((50, 0, 0))`. Conversely, for radial
   arrays the orbit is exactly what you want:
   `box(5,3,12, at=(21.5,0,9)).rotate("Z", i*15)` (see `examples/screw_cap`).
   For torus/extrusion reorientation the pattern is likewise
   `.rotate(...).translate(...)` (see `examples/bracket`, `sword_prop`).
2. **Cutters must be longer than the part.** A hole/blind-cavity cutter
   should protrude past every face it pierces (a few mm overshoot), centered
   on the same axis — e.g. `cylinder(4, 12, ...)` through a 5 mm plate.
   Ending a cutter exactly flush/coplanar with a face risks fragile or
   non-watertight booleans. Exception: a *blind* hole's end legitimately
   defines its depth — overshoot the entry side, keep the bottom where you
   want it. For an open-top cavity, overshooting the top is safest (same
   result, no coplanar face).
3. **`cylinder`/`cone` run along +Z by default.** A hole along Y needs
   `cylinder(r, h, axis="Y", at=...)` — `at` is still the *center*.
   `axis` also accepts a 3-tuple direction, e.g. `axis=(1, 1, 0)` (normalized
   for you). Wrong-axis holes are invisible in volume numbers — that's what
   the render is for.
4. **Touching ≠ overlapping.** To fuse/open-into one solid, parts/shapes must
   overlap by a real volume (embed by ~0.5–2 mm or more), not just kiss at a
   face/edge/point: tangent-only contact gives fragile/non-manifold unions.
   Separate *assembly* parts may legitimately rest face-to-face (a lid on a
   box) — that's fine, just don't expect `--fused` to weld face-only contact
   into one clean solid. The mirror problem: intended-clearance pairs (pin
   in bore) must *not* overlap, or `validate` warns (>5% of the smaller
   part) — bore the hole slightly larger (see `examples/hinge`: r2.8 bore,
   r2.5 pin, 0.3 mm radial clearance).
5. **`fillet()`/`chamfer()` affect ALL edges (v0.1)** — there is no
   edge-selection API. The radius must fit the thinnest adjacent wall/feature
   (try small, e.g. 1–2 mm on small parts), and filleting after cutting holes
   also rounds the hole rims, which frequently fails. If it errors, shrink
   the radius or move the fillet earlier/later (before holes) and re-render.
   For dual-backend portability the established pattern is
   `try: s = s.fillet(1) except DoichiError: pass` (see
   `examples/bracket`) — but know that this *silently differs* between
   machines; if the fillet is a requirement, pin `--backend build123d`.
6. **Mixing backends in one expression** (`build123d_shape + mesh_shape`)
   raises `DoichiError`. Recreate both sides with one backend
   (`DOICHI3D_BACKEND=...`, or `backend=` on the primitive).
7. **Thin walls < 0.8 mm** trigger validate warnings and often break
   meshing/printing. Design walls/floors with margin; check the number in
   the render (clip view), not just in your head.
8. **`extrude_polygon` is not Z-centered** (z `0..h`), and its sketch points
   are absolute XY coordinates — account for both before rotating/translating.
9. **Duplicate/empty part names** raise errors; fix names in `model.py`, and
   check names with `info --json` before using `--only/--hide/--focus`.

## 8. Examples to copy (runnable from repo root)

- `examples/box_with_lid/` — hollow box (outer minus cavity), lid, knob,
  feet fused with a union loop. Start here for containers.
- `examples/bracket/model.py` — L-bracket: `extrude_polygon` gusset ribs
  (rotate-then-translate), holes on Z and Y axes, `fillet` try/except.
- `examples/screw_cap/model.py` — hollow cylinder cap + 24 grip ridges via
  intentional rotate-around-origin radial array.
- `examples/hinge/model.py` — multi-part assembly, pin axis along Y,
  bore-with-clearance so parts don't overlap.
- `examples/sword_prop/model.py` — extruded blade profile, torus rotated to
  the X axis, axis="X" grip; display prop only.

Try any of them with `doichi3d views examples/bracket/model.py -o sheet.png`,
then open the sheet.

## 9. Finish checklist

- [ ] Latest `render`/`views` output opened and inspected by eye
- [ ] `doichi3d validate model.py` exits 0 (or `--strict` if you promised strict)
- [ ] Backend is the one the deliverable needs (STEP/fillet ⇒ build123d)
- [ ] Exported file written with the intended format/mode, e.g.
      `doichi3d export model.py -o model.stl`, `-o model.step`, `--per-part`
