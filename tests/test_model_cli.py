"""`kynix model …` (model.py workflow) CLI tests."""

import json

import numpy as np
import pytest
from PIL import Image

from kynix3d.cli import main


@pytest.fixture()
def thin_model(tmp_path):
    p = tmp_path / "thin" / "model.py"
    p.parent.mkdir()
    p.write_text(
        "from kynix3d import Model, box\n"
        "def build():\n"
        "    m = Model('thin_wall')\n"
        "    m.add('wall', box(20, 20, 0.5))\n"
        "    return m\n"
    )
    return p


def test_model_new_scaffolds_and_refuses_nonempty(tmp_path):
    rc = main(["model", "new", "demo", "--dir", str(tmp_path)])
    assert rc == 0
    assert (tmp_path / "demo" / "model.py").is_file()
    rc = main(["model", "new", "demo", "--dir", str(tmp_path)])
    assert rc == 2


def test_model_new_rejects_path_names(tmp_path):
    assert main(["model", "new", "../evil", "--dir", str(tmp_path)]) == 2


def test_model_info_json(tmp_path, capsys):
    rc = main(["model", "info", "examples/box_with_lid/model.py",
               "--backend", "mesh", "--json"])
    assert rc == 0
    data = json.loads(capsys.readouterr().out)
    names = [p["name"] for p in data["parts"]]
    assert {"body", "lid", "knob"} <= set(names)


def test_model_validate_exit_codes(tmp_path, thin_model, capsys):
    # Thin wall = warning: passes normally, fails with --strict (exit 1).
    rc = main(["model", "validate", str(thin_model), "--backend", "mesh", "--json"])
    assert rc == 0
    data = json.loads(capsys.readouterr().out)
    assert data["ok"] is True
    assert any(i["level"] == "warning" for i in data["issues"])

    rc = main(["model", "validate", str(thin_model), "--backend", "mesh",
               "--strict", "--json"])
    assert rc == 1
    data = json.loads(capsys.readouterr().out)
    assert data["ok"] is False


def test_model_render_produces_nonblank_png(tmp_path):
    out = tmp_path / "preview.png"
    rc = main(["model", "render", "examples/box_with_lid/model.py",
               "--backend", "mesh", "-o", str(out),
               "--size", "200x150", "--tolerance", "0.5"])
    assert rc == 0
    arr = np.asarray(Image.open(out).convert("RGB")).astype(int)
    nonwhite = int((np.abs(arr - 255).sum(axis=2) > 10).sum())
    assert nonwhite > 1000


def test_model_export_and_build(tmp_path):
    out = tmp_path / "box.stl"
    rc = main(["model", "export", "examples/box_with_lid/model.py",
               "--backend", "mesh", "-o", str(out), "--tolerance", "0.5"])
    assert rc == 0 and out.stat().st_size > 500

    rc = main(["model", "build", "examples/box_with_lid/model.py",
               "--backend", "mesh", "--tolerance", "0.5"])
    assert rc == 0


def test_model_doctor_json(capsys):
    assert main(["model", "doctor", "--backend", "mesh", "--json"]) == 0
    data = json.loads(capsys.readouterr().out)
    assert data["active_backend"] == "mesh"
    assert data["dependencies"]["trimesh"]


def test_model_missing_subcommand_is_usage_error():
    with pytest.raises(SystemExit) as exc:
        main(["model"])
    assert exc.value.code == 2
