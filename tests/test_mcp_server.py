"""MCP server tests.

Two layers:
* pure helpers (no MCP SDK required) — structured ok/error dicts;
* a real stdio protocol test (skipped when the optional mcp extra is absent).
"""

import asyncio
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

from kynix3d.agent_workspace import AgentWorkspace
from kynix3d.mcp_server import (
    RenderCache,
    _png_nonwhite_pixels,
    check_scene,
    clear_cache,
    create_file,
    edit_file,
    export_scene,
    get_info,
    interference_scene,
    list_files,
    mass_properties,
    measure_scene,
    print_report,
    read_file,
    section_scene,
)
from kynix3d.scene import Scene

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture()
def ws(tmp_path):
    return AgentWorkspace(tmp_path / "ws")


@pytest.fixture()
def cache(ws):
    return RenderCache(ws.root)


def _make_scene(ws, dirname="proj", ops=None, name="proj"):
    scene = Scene(name=name, backend="mesh")
    scene.operations = ops or [
        {"op": "add", "primitive": "cube", "name": "body",
         "params": {"size": [40, 25, 15], "at": [0, 0, 0]}, "color": None},
    ]
    scene.history_index = len(scene.operations)
    target = ws.root / dirname / "scene.json"
    scene.save(target)
    return f"{dirname}/scene.json", scene


# -- file helpers ------------------------------------------------------------

def test_file_helpers_structured_roundtrip(ws):
    r = create_file(ws, "notes/a.txt", "hello")
    assert r["ok"] is True and r["error"] is None
    etag = r["etag"]
    r = read_file(ws, "notes/a.txt")
    assert r["content"] == "hello" and r["etag"] == etag
    r = edit_file(ws, "notes/a.txt", "hello", "kynix", expected_etag=etag)
    assert r["ok"] is True and r["etag"] != etag
    r = list_files(ws)
    assert [f["path"] for f in r["files"]] == ["notes/a.txt"]


def test_file_helpers_structured_errors(ws):
    create_file(ws, "a.txt", "x")
    r = edit_file(ws, "a.txt", "x", "y", expected_etag="sha256:deadbeef")
    assert r["ok"] is False
    assert r["error"]["code"] == "etag_mismatch"
    r = create_file(ws, "../evil.txt", "x")
    assert r["ok"] is False and r["error"]["code"] == "path_traversal"
    r = read_file(ws, "missing.txt")
    assert r["ok"] is False and r["error"]["code"] == "not_found"


def test_geometry_tools_require_scene_json(ws):
    create_file(ws, "model.py", "# not a scene\n")
    r = check_scene(ws, "model.py")
    assert r["ok"] is False and r["error"]["code"] == "not_a_scene"
    r = check_scene(ws, "nope/scene.json")
    assert r["ok"] is False and r["error"]["code"] == "not_found"


# -- geometry helpers ----------------------------------------------------------

def test_check_scene_reports_ok_and_revision(ws):
    rel, scene = _make_scene(ws)
    r = check_scene(ws, rel)
    assert r["ok"] is True
    assert r["parts"][0]["name"] == "body"
    assert r["scene_revision"] == scene.revision == 1
    assert r["issues"] == []


def test_check_scene_accepts_project_directory(ws):
    rel, _scene = _make_scene(ws)
    r = check_scene(ws, "proj")
    assert r["ok"] is True
    assert r["path"] == rel


def test_get_info_and_measure(ws):
    rel, _scene = _make_scene(ws)
    info = get_info(ws, rel)
    assert info["ok"] is True
    assert info["parts"][0]["size_mm"] == [40.0, 25.0, 15.0]
    assert info["operations"] == 1

    m = measure_scene(ws, rel, part="body")
    assert m["ok"] is True
    assert m["parts"][0]["volume_mm3"] == pytest.approx(40 * 25 * 15)
    bad = measure_scene(ws, rel, part="nope")
    assert bad["ok"] is False and "unknown part" in bad["error"]["message"]


def _preview(ws, cache, rel, **kw):
    from kynix3d.mcp_server import preview_scene

    kw.setdefault("width", 200)
    kw.setdefault("height", 150)
    kw.setdefault("tolerance", 0.5)
    return preview_scene(ws, cache, rel, **kw)


def test_preview_produces_nonblank_png_and_caches(ws, cache):
    rel, _scene = _make_scene(ws)
    r = _preview(ws, cache, rel)
    assert r["ok"] is True, r
    assert r["cached"] is False
    assert r["nonwhite_pixels"] > 500  # real geometry, not a blank frame
    out = ws.root / r["path"]
    assert out.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"

    r2 = _preview(ws, cache, rel)
    assert r2["ok"] is True and r2["cached"] is True
    assert r2["cache_key"] == r["cache_key"]

    # Any scene edit must invalidate the cache (dependency-aware key).
    scene = Scene.load(ws.root / rel)
    scene.operations.append(
        {"op": "add", "primitive": "sphere", "name": "ball",
         "params": {"radius": 5, "at": [0, 0, 15]}, "color": None})
    scene.history_index = len(scene.operations)
    scene.save(ws.root / rel)
    r3 = _preview(ws, cache, rel)
    assert r3["ok"] is True and r3["cached"] is False
    assert r3["cache_key"] != r["cache_key"]


def test_preview_blank_detection_helper(tmp_path):
    from PIL import Image

    blank = tmp_path / "blank.png"
    Image.new("RGB", (40, 30), (255, 255, 255)).save(blank)
    assert _png_nonwhite_pixels(blank) == 0


def test_clear_cache(ws, cache):
    rel, _scene = _make_scene(ws)
    _preview(ws, cache, rel)
    assert cache.stats()["entries"] == 1
    r = clear_cache(ws, cache)
    assert r["ok"] is True and r["removed"] == 1
    assert cache.stats()["entries"] == 0


@pytest.mark.parametrize("fmt", ["stl", "glb"])
def test_export_scene(ws, rel_scene, fmt):
    r = export_scene(ws, rel_scene, format=fmt, tolerance=0.5)
    assert r["ok"] is True, r
    f = r["files"][0]
    assert f["path"].endswith(f".{fmt}")
    assert f["size_bytes"] > 100
    assert (ws.root / f["path"]).stat().st_size == f["size_bytes"]


@pytest.fixture()
def rel_scene(ws):
    rel, _scene = _make_scene(ws)
    return rel


def test_export_default_output_and_per_part(ws, rel_scene):
    r = export_scene(ws, rel_scene, output="exports/box.stl", tolerance=0.5)
    assert r["ok"] is True and r["files"][0]["path"] == "exports/box.stl"
    r = export_scene(ws, rel_scene, format="stl", per_part=True, tolerance=0.5)
    assert r["ok"] is True
    assert r["files"][0]["path"].endswith("body.stl")


def test_interference_detects_overlap_volume(ws):
    ops = [
        {"op": "add", "primitive": "cube", "name": "a",
         "params": {"size": [20, 20, 20], "at": [0, 0, 0]}, "color": None},
        {"op": "add", "primitive": "cube", "name": "b",
         "params": {"size": [20, 20, 20], "at": [10, 0, 0]}, "color": None},
    ]
    rel, _scene = _make_scene(ws, dirname="overlap", ops=ops, name="overlap")
    r = interference_scene(ws, rel)
    assert r["ok"] is True, r
    assert r["interference_count"] == 1
    pair = r["pairs"][0]
    assert pair["intersection_volume_mm3"] == pytest.approx(4000, rel=0.02)
    assert pair["fraction_of_smaller"] == pytest.approx(0.5, rel=0.05)


def test_interference_none_for_separate_parts(ws):
    ops = [
        {"op": "add", "primitive": "cube", "name": "a",
         "params": {"size": [10, 10, 10], "at": [0, 0, 0]}, "color": None},
        {"op": "add", "primitive": "cube", "name": "b",
         "params": {"size": [10, 10, 10], "at": [30, 0, 0]}, "color": None},
    ]
    rel, _scene = _make_scene(ws, dirname="sep", ops=ops, name="sep")
    r = interference_scene(ws, rel, tolerance=0.5)
    assert r["ok"] is True and r["interference_count"] == 0


def test_mass_properties_with_density(ws):
    rel, _scene = _make_scene(ws)
    r = mass_properties(ws, rel, density_g_cm3=1.24, tolerance=0.5)
    assert r["ok"] is True
    assert r["total_volume_mm3"] == pytest.approx(15000)
    assert r["total_mass_g"] == pytest.approx(15.0 * 1.24)
    assert r["centroid_mm"] == pytest.approx([0, 0, 0], abs=1e-3)


def test_section_keeps_half_volume(ws, cache):
    rel, _scene = _make_scene(ws)
    r = section_scene(ws, cache, rel, axis="z", at=0.0, side="<=", tolerance=0.5)
    assert r["ok"] is True, r
    part = r["parts"][0]
    assert part["volume_before_mm3"] == pytest.approx(15000)
    assert part["volume_after_mm3"] == pytest.approx(7500, rel=0.02)


def test_print_report_bed_fit_and_mass(ws):
    rel, _scene = _make_scene(ws)
    r = print_report(ws, rel, density_g_cm3=1.24, tolerance=0.5)
    assert r["ok"] is True
    assert r["printable"] is True and r["fits_bed"] is True
    assert r["estimated_mass_g"] == pytest.approx(15 * 1.24)
    assert r["parts"][0]["watertight"] is True

    big_ops = [
        {"op": "add", "primitive": "cube", "name": "slab",
         "params": {"size": [300, 300, 5], "at": [0, 0, 0]}, "color": None},
    ]
    rel2, _s2 = _make_scene(ws, dirname="big", ops=big_ops, name="big")
    r2 = print_report(ws, rel2, tolerance=0.5)
    assert r2["fits_bed"] is False
    assert r2["printable"] is False


# -- optional-MCP behaviour ------------------------------------------------------

def test_core_importable_without_mcp_package():
    """`import kynix3d` and the CLI must work when mcp is unavailable."""
    env = dict(os.environ)
    env["PYTHONPATH"] = str(ROOT / "src")
    code = (
        "import sys; sys.modules['mcp'] = None\n"
        "import kynix3d\n"
        "import kynix3d.mcp_server as s\n"
        "print(kynix3d.__version__)\n"
        "print(s.RenderCache)\n"
    )
    result = subprocess.run(
        [sys.executable, "-c", code], capture_output=True, text=True,
        env=env, timeout=60,
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip().splitlines()[0].strip() == "0.2.0"

    result = subprocess.run(
        [sys.executable, "-c",
         "import sys; sys.modules['mcp'] = None\n"
         "sys.argv = ['kynix', '--version']\n"
         "from kynix3d.cli import main\n"
         "raise SystemExit(main(['--version']))"],
        capture_output=True, text=True, env=env, timeout=60,
    )
    assert result.returncode == 0, result.stderr


def test_mcp_protocol_over_stdio(tmp_path):
    pytest.importorskip("mcp")
    from mcp.client.session import ClientSession
    from mcp.client.stdio import StdioServerParameters, stdio_client

    ws_root = tmp_path / "ws"
    ws_root.mkdir()

    def _structured(result):
        data = getattr(result, "structuredContent", None)
        if data:
            return data
        text = "".join(
            getattr(c, "text", "") for c in getattr(result, "content", [])
        )
        return json.loads(text)

    async def go():
        env = dict(os.environ)
        env["PYTHONPATH"] = str(ROOT / "src")
        params = StdioServerParameters(
            command=sys.executable,
            args=["-m", "kynix3d.mcp_server", "--workspace", str(ws_root)],
            env=env,
        )
        async with stdio_client(params) as streams:
            async with ClientSession(*streams) as session:
                await session.initialize()
                tools = await session.list_tools()
                names = {t.name for t in tools.tools}
                expected = {
                    "kynix_create", "kynix_read", "kynix_edit",
                    "kynix_check", "kynix_measure", "kynix_preview",
                    "kynix_export", "kynix_list_files", "kynix_get_info",
                    "kynix_clear_cache", "kynix_interference",
                    "kynix_section", "kynix_print_report",
                    "kynix_mass_properties",
                }
                assert expected <= names
                for tool in tools.tools:
                    if tool.name in expected:
                        assert tool.annotations is not None, tool.name

                r = await session.call_tool(
                    "kynix_create", {"path": "hello.txt", "content": "merhaba"})
                assert _structured(r)["ok"] is True
                r = await session.call_tool("kynix_read", {"path": "hello.txt"})
                data = _structured(r)
                assert data["content"] == "merhaba" and data["etag"]
                r = await session.call_tool("kynix_list_files", {})
                assert _structured(r)["files"][0]["path"] == "hello.txt"
                # Structured error over the wire (no exception leakage):
                r = await session.call_tool(
                    "kynix_read", {"path": "../escape.txt"})
                data = _structured(r)
                assert data["ok"] is False
                assert data["error"]["code"] == "path_traversal"

    asyncio.run(go())
