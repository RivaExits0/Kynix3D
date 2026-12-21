"""End-to-end CLI tests for the command-driven kynix editor."""

import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
KYNIX = [sys.executable, "-m", "kynix3d.cli"]


def run_kynix(*args, cwd=None, env_backend="mesh"):
    env = dict(os.environ)
    env["KYNIX3D_BACKEND"] = env_backend
    env["PYTHONPATH"] = str(ROOT / "src") + os.pathsep + env.get("PYTHONPATH", "")
    return subprocess.run(
        [*KYNIX, *args], capture_output=True, text=True, env=env, cwd=cwd, timeout=120,
    )


def test_create_project(tmp_path):
    result = run_kynix("create", "my_box", cwd=tmp_path)
    assert result.returncode == 0, result.stderr
    assert (tmp_path / "my_box" / "scene.json").is_file()


def test_create_duplicate_name(tmp_path):
    run_kynix("create", "my_box", cwd=tmp_path)
    result = run_kynix("create", "my_box", cwd=tmp_path)
    assert result.returncode == 2
    assert "already exists" in result.stderr


def test_add_cube_and_list(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    result = run_kynix(
        "add", "cube", "--name", "body", "--size", "40", "20", "12",
        "--at", "0", "0", "6", cwd=proj,
    )
    assert result.returncode == 0, result.stderr
    result = run_kynix("list", cwd=proj)
    assert result.returncode == 0, result.stderr
    assert "body" in result.stdout


def test_add_list_json(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    run_kynix(
        "add", "cube", "--name", "body", "--size", "40", "20", "12",
        "--at", "0", "0", "6", cwd=proj,
    )
    result = run_kynix("list", "--json", cwd=proj)
    assert result.returncode == 0, result.stderr
    data = json.loads(result.stdout)
    assert data["parts"][0]["name"] == "body"


def test_subtract_unknown_part(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    result = run_kynix("subtract", "body", "cavity", cwd=proj)
    assert result.returncode == 2
    assert "unknown part" in result.stderr
    assert "body" in result.stderr or "cavity" in result.stderr


def test_full_workflow(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    run_kynix("add", "cube", "--name", "body", "--size", "40", "20", "12",
              "--at", "0", "0", "6", cwd=proj)
    run_kynix("add", "cube", "--name", "cavity", "--size", "34", "14", "10",
              "--at", "0", "0", "2", cwd=proj)
    result = run_kynix("subtract", "body", "cavity", cwd=proj)
    assert result.returncode == 0, result.stderr
    run_kynix("add", "cylinder", "--name", "knob", "--radius", "4",
              "--height", "4", "--at", "0", "0", "11", cwd=proj)
    result = run_kynix("union", "body", "knob", cwd=proj)
    assert result.returncode == 0, result.stderr

    result = run_kynix("list", cwd=proj)
    assert result.returncode == 0
    assert "body" in result.stdout

    result = run_kynix("check", cwd=proj)
    assert result.returncode == 0, result.stderr
    assert "OK" in result.stdout

    out = proj / "model.stl"
    result = run_kynix("export", "-o", str(out), cwd=proj)
    assert result.returncode == 0, result.stderr
    assert out.is_file()

    result = run_kynix("screenshot", "-o", str(proj / "preview.png"),
                       "--view", "iso", cwd=proj)
    assert result.returncode == 0, result.stderr
    assert (proj / "preview.png").is_file()


def test_undo_redo(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    run_kynix("add", "cube", "--name", "body", "--size", "40", "20", "12",
              cwd=proj)
    run_kynix("undo", cwd=proj)
    result = run_kynix("list", cwd=proj)
    assert result.returncode == 0
    assert "body" not in result.stdout
    run_kynix("redo", cwd=proj)
    result = run_kynix("list", cwd=proj)
    assert result.returncode == 0
    assert "body" in result.stdout


def test_invalid_scale_factor(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    run_kynix("add", "cube", "--name", "body", "--size", "40", "20", "12",
              cwd=proj)
    result = run_kynix("scale", "body", "0", cwd=proj)
    assert result.returncode == 2
    assert "scale factor" in result.stderr


def test_no_scene_file(tmp_path):
    result = run_kynix("list", cwd=tmp_path)
    assert result.returncode == 2
    assert "scene file not found" in result.stderr


def test_batch_file(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    batch = tmp_path / "cmds.txt"
    batch.write_text(
        "add cube --name body --size 40 20 12 --at 0 0 6\n"
        "add cylinder --name knob --radius 4 --height 4 --at 0 0 11\n"
        "union body knob\n"
    )
    result = run_kynix("batch", str(batch), cwd=proj)
    assert result.returncode == 0, result.stderr
    assert "batch complete" in result.stdout
    result = run_kynix("list", cwd=proj)
    assert "body" in result.stdout


def test_check_json(tmp_path):
    proj = tmp_path / "my_box"
    proj.mkdir()
    run_kynix("create", "my_box", cwd=tmp_path)
    run_kynix("add", "cube", "--name", "body", "--size", "40", "20", "12",
              cwd=proj)
    result = run_kynix("check", "--json", cwd=proj)
    assert result.returncode == 0, result.stderr
    data = json.loads(result.stdout)
    assert data["ok"] is True
    assert len(data["parts"]) == 1
    # scene_revision is persisted in scene.json and reported by check --json.
    scene_data = json.loads((proj / "scene.json").read_text())
    assert data["scene_revision"] == scene_data["revision"] >= 1
