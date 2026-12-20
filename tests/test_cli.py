"""End-to-end CLI tests (in-process) plus example models on both backends."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

import doichi3d
from doichi3d import cli
from doichi3d.loader import load_model
from doichi3d.validate import validate_model

ROOT = Path(__file__).resolve().parents[1]
EXAMPLES = sorted(p.parent for p in (ROOT / "examples").glob("*/model.py"))


def run_cli_subprocess(*args, env_backend="mesh"):
    env = dict(os.environ)
    env["DOICHI3D_BACKEND"] = env_backend
    env["PYTHONPATH"] = str(ROOT / "src") + os.pathsep + env.get("PYTHONPATH", "")
    return subprocess.run(
        [sys.executable, "-m", "doichi3d.cli", *args],
        capture_output=True, text=True, env=env, cwd=ROOT, timeout=300, check=False,
    )


def test_new_scaffold_then_info_json(tmp_path, capsys):
    target_dir = tmp_path / "proj"
    assert cli.main(["new", "widget", "--dir", str(target_dir)]) == 0
    model_file = target_dir / "widget" / "model.py"
    assert model_file.is_file()
    capsys.readouterr()  # drop the "created ..." lines

    assert cli.main(["info", str(model_file), "--json", "--backend", "mesh"]) == 0
    report = json.loads(capsys.readouterr().out)
    assert report["name"] == "widget"
    assert [p["name"] for p in report["parts"]] == ["body", "lid", "knob"]
    assert report["size_mm"] == pytest.approx([42, 22, 19], abs=0.01)
    assert report["units"] == "mm"


def test_missing_and_bad_model_errors_are_actionable(tmp_path, capsys):
    assert cli.main(["validate", "does_not_exist.py"]) == 2
    err = capsys.readouterr().err
    assert "error:" in err and "not found" in err

    bad = tmp_path / "bad_model.py"
    bad.write_text("x = 1\n")
    assert cli.main(["validate", str(bad)]) == 2
    assert "must define build()" in capsys.readouterr().err


def test_validate_good_model(tmp_path, capsys):
    model_file = tmp_path / "good.py"
    model_file.write_text(
        "from doichi3d import Model, box\n"
        "def build():\n"
        "    m = Model('good')\n"
        "    m.add('body', box(20, 10, 5))\n"
        "    return m\n"
    )
    assert cli.main(["validate", str(model_file), "--backend", "mesh"]) == 0
    assert "OK" in capsys.readouterr().out
    assert cli.main(["validate", str(model_file), "--backend", "mesh", "--json"]) == 0
    report = json.loads(capsys.readouterr().out)
    assert report["ok"] is True
    assert report["parts"][0]["watertight"] is True


def test_validate_detects_open_mesh():
    import trimesh

    from doichi3d import Model, Shape
    from doichi3d.backends import get_backend

    backend = get_backend("mesh")
    open_mesh = trimesh.creation.box(extents=[10, 10, 10])
    open_mesh.faces = open_mesh.faces[:-1]  # punch a hole
    model = Model("broken", backend="mesh")
    model.add("leaky", Shape(open_mesh, backend))
    report = validate_model(model)
    assert report["ok"] is False
    assert any(i["level"] == "error" and "watertight" in i["message"]
               for i in report["issues"])


def test_render_and_unknown_part_error(tmp_path):
    model_file = ROOT / "examples" / "box_with_lid" / "model.py"
    out = tmp_path / "preview.png"
    result = run_cli_subprocess(
        "render", str(model_file), "-o", str(out),
        "--view", "front", "--bbox", "--backend", "mesh",
    )
    assert result.returncode == 0, result.stderr
    assert out.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"
    assert out.stat().st_size > 1000

    bad = run_cli_subprocess(
        "render", str(model_file), "-o", str(tmp_path / "x.png"),
        "--only", "nope", "--backend", "mesh",
    )
    assert bad.returncode == 2
    assert "no part named 'nope'" in bad.stderr
    assert "body" in bad.stderr  # lists the available parts


def test_views_contact_sheet(tmp_path):
    model_file = ROOT / "examples" / "screw_cap" / "model.py"
    out = tmp_path / "sheet.png"
    result = run_cli_subprocess("views", str(model_file), "-o", str(out),
                                "--backend", "mesh")
    assert result.returncode == 0, result.stderr
    assert out.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_export_mesh_formats_and_per_part(tmp_path):
    model_file = ROOT / "examples" / "bracket" / "model.py"
    for ext in ("stl", "glb", "obj"):
        out = tmp_path / f"bracket.{ext}"
        result = run_cli_subprocess("export", str(model_file), "-o", str(out),
                                    "--backend", "mesh")
        assert result.returncode == 0, result.stderr
        assert out.stat().st_size > 100

    per_part = tmp_path / "parts"
    result = run_cli_subprocess(
        "export", str(ROOT / "examples" / "box_with_lid" / "model.py"),
        "-o", str(per_part), "--per-part", "--backend", "mesh",
    )
    assert result.returncode == 0, result.stderr
    assert (per_part / "body.stl").is_file()
    assert (per_part / "lid.stl").is_file()


def test_step_export_on_mesh_backend_is_a_clear_error(tmp_path):
    result = run_cli_subprocess(
        "export", str(ROOT / "examples" / "bracket" / "model.py"),
        "-o", str(tmp_path / "bracket.step"), "--backend", "mesh",
    )
    assert result.returncode == 2
    assert "STEP export needs the build123d" in result.stderr


@pytest.mark.parametrize("example_dir", EXAMPLES, ids=[p.name for p in EXAMPLES])
def test_example_models_validate_on_mesh_backend(example_dir):
    model = load_model(example_dir / "model.py", backend="mesh")
    report = validate_model(model)
    errors = [i for i in report["issues"] if i["level"] == "error"]
    assert errors == []
    assert report["ok"] is True
    assert report["volume_mm3"] > 0


try:
    import build123d  # noqa: F401

    HAS_CAD = True
except ImportError:
    HAS_CAD = False


@pytest.mark.skipif(not HAS_CAD, reason="build123d not installed")
@pytest.mark.parametrize("example_dir", EXAMPLES, ids=[p.name for p in EXAMPLES])
def test_example_models_validate_on_cad_backend(example_dir):
    model = load_model(example_dir / "model.py", backend="build123d")
    report = validate_model(model)
    errors = [i for i in report["issues"] if i["level"] == "error"]
    assert errors == []
    assert report["volume_mm3"] > 0


def test_doctor_runs(capsys):
    assert cli.main(["doctor", "--backend", "mesh"]) == 0
    out = capsys.readouterr().out
    assert "active backend: mesh" in out
    assert doichi3d.__version__ == "0.1.0"
