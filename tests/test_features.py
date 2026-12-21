"""Mesh features + agent tools: revolve/mirror/array/subdivide, GLB colors,
semantic MCP scene editing, distance, diagnostic hints, keyframe animation.
"""

import math

import pytest
import trimesh

from kynix3d import Model, array, box, pipe, revolve, wedge
from kynix3d.agent_workspace import AgentWorkspace
from kynix3d.animation import Pose, animated_model, interpolate_pose, parse_frame_range
from kynix3d.cli import main
from kynix3d.export import export_model
from kynix3d.mcp_server import (
    RenderCache,
    add_part,
    boolean_parts,
    check_scene,
    delete_part,
    export_animation,
    keyframe_scene,
    move_part,
    part_distance,
    preview_scene,
    redo_scene,
    rename_part,
    scale_part,
    set_part_color,
    undo_scene,
)
from kynix3d.scene import Scene


@pytest.fixture()
def ws(tmp_path):
    return AgentWorkspace(tmp_path / "ws")


def _cube_scene(ws, dirname="proj", at=(0, 0, 0), size=(20, 20, 20)):
    scene = Scene(name=dirname, backend="mesh")
    scene.operations = [
        {"op": "add", "primitive": "cube", "name": "body",
         "params": {"size": list(size), "at": list(at)}, "color": None},
    ]
    scene.history_index = 1
    scene.save(ws.root / dirname / "scene.json")
    return f"{dirname}/scene.json"


# -- new primitives / modifiers ------------------------------------------------

def test_wedge_volume_both_backends():
    for be in ("mesh", "build123d"):
        w = wedge(20, 10, 6, backend=be)
        assert w.volume_mm3 == pytest.approx(600, rel=0.03)


def test_pipe_volume():
    p = pipe(10, 6, 20, backend="mesh")
    assert p.volume_mm3 == pytest.approx(math.pi * (100 - 36) * 20, rel=0.02)
    with pytest.raises(Exception, match="inner radius"):
        pipe(6, 10, 20, backend="mesh")


@pytest.mark.parametrize("be", ["mesh", "build123d"])
def test_revolve_tube_and_cone(be):
    tube = revolve([(5, 0), (15, 0), (15, 10), (5, 10)], backend=be)
    assert tube.volume_mm3 == pytest.approx(math.pi * (225 - 25) * 10, rel=0.03)
    assert tube.size[0] == pytest.approx(30, abs=0.1)
    cone = revolve([(0, 0), (10, 0), (0, 10)], backend=be)
    assert cone.volume_mm3 == pytest.approx(math.pi * 100 * 10 / 3, rel=0.04)


def test_mirror_preserves_volume_and_watertight():
    shape = box(10, 14, 6, at=(3, 4, 0), backend="mesh")
    mirrored = shape.mirror("X")
    assert mirrored.volume_mm3 == pytest.approx(shape.volume_mm3)
    lo, hi = mirrored.bbox
    assert lo[0] == pytest.approx(-hi[0] - 0) or abs(lo[0] + 8) < 1e-6
    assert mirrored.to_mesh().is_watertight


def test_array_and_subdivide():
    rod = array(box(5, 5, 5, backend="mesh"), (12, 0, 0), 3)
    assert rod.volume_mm3 == pytest.approx(375)
    assert rod.size[0] == pytest.approx(29)
    cube = box(10, 10, 10, backend="mesh")
    fine = cube.subdivide(1)
    assert len(fine.to_mesh().faces) > len(cube.to_mesh().faces)
    assert fine.volume_mm3 == pytest.approx(1000)
    with pytest.raises(Exception, match="mesh-backend"):
        box(10, 10, 10, backend="build123d").subdivide()


def test_glb_export_carries_part_colors(tmp_path):
    m = Model("painted", backend="mesh")
    m.add("red_part", box(10, 10, 10, backend="mesh"), color="#ff0000")
    m.add("blue_part", box(8, 8, 8, at=(20, 0, 0), backend="mesh"), color="#0000ff")
    out = tmp_path / "painted.glb"
    export_model(m, out)
    loaded = trimesh.load(str(out))
    factors = []
    for geom in loaded.geometry.values():
        mat = getattr(getattr(geom, "visual", None), "material", None)
        if mat is not None and getattr(mat, "baseColorFactor", None) is not None:
            vals = [float(v) for v in mat.baseColorFactor[:3]]
            if vals and max(vals) > 1.0:  # trimesh may reload 0..255 scaled
                vals = [v / 255.0 for v in vals]
            factors.append([round(v, 2) for v in vals])
    assert [1.0, 0.0, 0.0] in factors
    assert [0.0, 0.0, 1.0] in factors


# -- semantic scene editing (MCP helpers) ---------------------------------------

def test_add_move_boolean_undo_redo_flow(ws):
    rel = _cube_scene(ws)
    r = add_part(ws, rel, "hole", "cylinder",
                 {"radius": 4, "height": 30}, color="#ff0000")
    assert r["ok"] is True, r
    assert set(r["part_names"]) == {"body", "hole"}

    r = boolean_parts(ws, rel, "body", "hole", "subtract")
    assert r["ok"] is True and r["part_names"] == ["body"]
    drilled = r["parts"][0]["volume_mm3"]
    assert drilled < 8000

    r = move_part(ws, rel, "body", [5, 0, 0])
    assert r["ok"] is True and r["scene_revision"] >= 3

    r = scale_part(ws, rel, "body", 0)
    assert r["ok"] is False and "must be > 0" in r["error"]["message"]

    r = rename_part(ws, rel, "body", "main")
    assert r["ok"] is True and r["part_names"] == ["main"]

    r = set_part_color(ws, rel, "main", "#00ff00")
    assert r["ok"] is True

    r = undo_scene(ws, rel)
    assert r["ok"] is True and r["undone"] is True
    r = redo_scene(ws, rel)
    assert r["ok"] is True and r["redone"] is True

    r = delete_part(ws, rel, "main")
    assert r["ok"] is True and r["part_names"] == []
    r = undo_scene(ws, rel)
    assert r["part_names"] == ["main"]


def test_failed_mutation_leaves_scene_file_untouched(ws):
    rel = _cube_scene(ws)
    before = (ws.root / rel).read_bytes()
    r = add_part(ws, rel, "body", "cube", {"size": [1, 1, 1]})  # duplicate name
    assert r["ok"] is False
    r = add_part(ws, rel, "x", "cylinder", {"radius": 1})  # missing height
    assert r["ok"] is False and "height" in r["error"]["message"]
    assert (ws.root / rel).read_bytes() == before


def test_distance_and_intersection_clearance(ws):
    scene = Scene(name="pair", backend="mesh")
    scene.operations = [
        {"op": "add", "primitive": "cube", "name": "a",
         "params": {"size": [10, 10, 10], "at": [0, 0, 0]}, "color": None},
        {"op": "add", "primitive": "cube", "name": "b",
         "params": {"size": [10, 10, 10], "at": [25, 0, 0]}, "color": None},
    ]
    scene.history_index = 2
    scene.save(ws.root / "pair" / "scene.json")
    r = part_distance(ws, "pair/scene.json", "a", "b", tolerance=0.5)
    assert r["ok"] is True, r
    assert r["intersecting"] is False
    assert r["bbox_gap_mm"] == pytest.approx(15.0)
    assert r["vertex_distance_mm"] == pytest.approx(15.0, abs=0.5)


def test_check_issues_carry_hints(ws):
    scene = Scene(name="thin", backend="mesh")
    scene.operations = [
        {"op": "add", "primitive": "cube", "name": "wall",
         "params": {"size": [20, 20, 0.5]}, "color": None},
    ]
    scene.history_index = 1
    scene.save(ws.root / "thin" / "scene.json")
    r = check_scene(ws, "thin/scene.json")
    assert r["ok"] is True
    hints = [i.get("hint") for i in r["issues"]]
    assert any(h and "thicken" in h for h in hints)


# -- animation -------------------------------------------------------------------

def test_interpolate_pose_clamps_and_midpoint():
    keys = [(0, Pose(loc=(0, 0, 0))), (10, Pose(loc=(100, 0, 0), scale=2.0))]
    assert interpolate_pose(keys, -5) == keys[0][1]
    assert interpolate_pose(keys, 99) == keys[1][1]
    mid = interpolate_pose(keys, 5)
    assert mid.loc == (50.0, 0.0, 0.0)
    assert mid.scale == pytest.approx(1.5)


def test_parse_frame_range():
    assert parse_frame_range("0:3") == [0, 1, 2, 3]
    assert parse_frame_range("0..2") == [0, 1, 2]
    assert parse_frame_range("7") == [7]
    with pytest.raises(Exception, match="cannot parse"):
        parse_frame_range("soon")


def test_animated_model_moves_part(ws):
    rel = _cube_scene(ws)
    assert keyframe_scene(ws, rel, "body", 0, loc=[0, 0, 0])["ok"] is True
    assert keyframe_scene(ws, rel, "body", 10, loc=[100, 0, 0])["ok"] is True
    scene = Scene.load(ws.root / rel)
    moved = animated_model(scene, 5)
    lo, hi = moved.part("body").shape.bbox
    assert (lo[0] + hi[0]) / 2 == pytest.approx(50.0)


def test_preview_at_frame_and_cache_separation(ws):
    rel = _cube_scene(ws)
    cache = RenderCache(ws.root)
    keyframe_scene(ws, rel, "body", 0, loc=[0, 0, 0])
    keyframe_scene(ws, rel, "body", 10, loc=[60, 0, 0])
    r0 = preview_scene(ws, cache, rel, output="previews/f0.png", width=200,
                       height=150, tolerance=0.5, frame=0)
    r10 = preview_scene(ws, cache, rel, output="previews/f10.png", width=200,
                        height=150, tolerance=0.5, frame=10)
    assert r0["ok"] is True and r10["ok"] is True, (r0, r10)
    assert r0["cache_key"] != r10["cache_key"]
    assert _bytes_differ(ws.root / r0["path"], ws.root / r10["path"])


def _bytes_differ(a, b):
    return a.read_bytes() != b.read_bytes()


def test_export_animation_gif_frames(ws):
    rel = _cube_scene(ws)
    keyframe_scene(ws, rel, "body", 0, loc=[0, 0, 0])
    keyframe_scene(ws, rel, "body", 4, loc=[40, 0, 0])
    r = export_animation(ws, rel, frames="0:4", width=160, height=120,
                         tolerance=0.5)
    assert r["ok"] is True, r
    assert r["frame_count"] == 5
    from PIL import Image

    gif = Image.open(ws.root / r["path"])
    assert getattr(gif, "n_frames", 1) == 5


def test_cli_keyframe_screenshot_frame_and_animate(tmp_path):
    proj = tmp_path / "animproj"
    proj.mkdir()
    scene = Scene(name="animproj", backend="mesh")
    scene.operations = [
        {"op": "add", "primitive": "cube", "name": "body",
         "params": {"size": [20, 20, 20]}, "color": None},
    ]
    scene.history_index = 1
    scene.save(proj / "scene.json")

    assert main(["keyframe", "body", "--project", str(proj), "--frame", "0",
                 "--loc", "0", "0", "0"]) == 0
    assert main(["keyframe", "body", "--project", str(proj), "--frame", "10",
                 "--loc", "60", "0", "0"]) == 0

    out = tmp_path / "f10.png"
    assert main(["screenshot", "--project", str(proj), "-o", str(out),
                 "--frame", "10", "--size", "200x150",
                 "--tolerance", "0.5"]) == 0
    assert out.is_file() and out.stat().st_size > 1000

    gif = tmp_path / "anim.gif"
    assert main(["animate", "--project", str(proj), "-o", str(gif),
                 "--frames", "0:4", "--size", "160x120",
                 "--tolerance", "0.5"]) == 0
    from PIL import Image

    assert getattr(Image.open(gif), "n_frames", 1) == 5


# -- diff / sheet / point query / bed layout -------------------------------------

from kynix3d.mcp_server import (  # noqa: E402
    arrange_on_bed,
    diff_scenes,
    part_at_point,
    preview_sheet,
)


def _two_cube_scene(ws, dirname="pair2"):
    scene = Scene(name=dirname, backend="mesh")
    scene.operations = [
        {"op": "add", "primitive": "cube", "name": "a",
         "params": {"size": [10, 10, 10], "at": [0, 0, 0]}, "color": None},
        {"op": "add", "primitive": "cube", "name": "b",
         "params": {"size": [10, 10, 10], "at": [50, 0, 0]}, "color": "#ff0000"},
    ]
    scene.history_index = 2
    scene.save(ws.root / dirname / "scene.json")
    return f"{dirname}/scene.json"


def test_diff_scenes_added_removed_changed(ws):
    rel = _two_cube_scene(ws)
    scene_b = Scene.load(ws.root / rel)
    scene_b.operations.append({"op": "delete", "name": "a"})
    scene_b.operations.append(
        {"op": "add", "primitive": "sphere", "name": "c",
         "params": {"radius": 3}, "color": None})
    scene_b.operations.append({"op": "color", "name": "b", "color": "#00ff00"})
    scene_b.history_index = len(scene_b.operations)
    scene_b.save(ws.root / "pair2b" / "scene.json")

    r = diff_scenes(ws, rel, "pair2b/scene.json")
    assert r["ok"] is True, r
    assert r["added"] == ["c"]
    assert r["removed"] == ["a"]
    assert [c["name"] for c in r["changed"]] == ["b"]
    assert r["changed"][0]["fields"]["color"] == ["#ff0000", "#00ff00"]


def test_preview_sheet_nonblank_and_cached(ws):
    rel = _two_cube_scene(ws)
    cache = RenderCache(ws.root)
    r = preview_sheet(ws, cache, rel, width=600, height=450, tolerance=0.5)
    assert r["ok"] is True, r
    assert r["nonwhite_pixels"] > 1000
    r2 = preview_sheet(ws, cache, rel, width=600, height=450, tolerance=0.5)
    assert r2["cached"] is True and r2["cache_key"] == r["cache_key"]


def test_part_at_point_inside_and_nearest(ws):
    rel = _two_cube_scene(ws)
    r = part_at_point(ws, rel, [0, 0, 0], tolerance=0.5)
    assert r["ok"] is True, r
    assert r["inside_parts"] == ["a"]
    r = part_at_point(ws, rel, [20, 0, 0], tolerance=0.5)
    assert r["inside_parts"] == []
    assert r["nearest"]["name"] in ("a", "b")
    assert r["nearest"]["bbox_distance_mm"] == pytest.approx(15.0)


def test_arrange_on_bed_dry_run_and_apply(ws):
    rel = _two_cube_scene(ws)
    before = (ws.root / rel).read_bytes()
    r = arrange_on_bed(ws, rel, bed_x_mm=60, bed_y_mm=60, gap_mm=2)
    assert r["ok"] is True, r
    assert r["applied"] is False
    assert (ws.root / rel).read_bytes() == before  # dry-run never writes
    # placements do not overlap in XY and fit the bed
    rects = []
    for pl in r["placements"]:
        x, y = pl["to_min_xy"]
        w, d = pl["size_xy_mm"]
        rects.append((x, y, x + w, y + d))
        assert x + w <= 60 and y + d <= 60
    for i in range(len(rects)):
        for j in range(i + 1, len(rects)):
            ax0, ay0, ax1, ay1 = rects[i]
            bx0, by0, bx1, by1 = rects[j]
            overlap = ax0 < bx1 and bx0 < ax1 and ay0 < by1 and by0 < ay1
            assert not overlap

    r2 = arrange_on_bed(ws, rel, bed_x_mm=60, bed_y_mm=60, gap_mm=2, apply=True)
    assert r2["ok"] is True and r2["applied"] is True
    assert (ws.root / rel).read_bytes() != before
