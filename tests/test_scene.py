"""Scene persistence tests: atomic saves, revision counter, op schema."""

import json

import pytest

from kynix3d.errors import KynixError
from kynix3d.scene import Scene, validate_operations


def _scene_with_cube(name="proj"):
    scene = Scene(name=name, backend="mesh")
    scene.operations.append(
        {"op": "add", "primitive": "cube", "name": "body",
         "params": {"size": [10, 10, 10]}, "color": None}
    )
    scene.history_index = len(scene.operations)
    return scene


def test_save_is_atomic_and_persists_revision(tmp_path):
    path = tmp_path / "proj" / "scene.json"
    scene = _scene_with_cube()
    scene.save(path)
    assert path.is_file()
    leftovers = [p for p in path.parent.iterdir() if p.name.endswith(".tmp")]
    assert leftovers == []

    data = json.loads(path.read_text())
    assert data["revision"] == 1

    loaded = Scene.load(path)
    assert loaded.revision == 1
    assert loaded.scene_revision == 1

    loaded.operations.append({"op": "delete", "name": "body"})
    loaded.history_index = len(loaded.operations)
    loaded.save(path)
    assert json.loads(path.read_text())["revision"] == 2
    assert Scene.load(path).revision == 2


def test_failed_save_leaves_previous_file_intact(tmp_path):
    path = tmp_path / "scene.json"
    scene = _scene_with_cube()
    scene.save(path)
    before = path.read_text()

    scene.operations.append({"op": "bogus-op"})
    with pytest.raises(KynixError, match="unknown op"):
        scene.save(path)
    assert path.read_text() == before
    assert [p for p in tmp_path.iterdir() if p.name.endswith(".tmp")] == []


def test_load_rejects_corrupt_operations_with_action(tmp_path):
    path = tmp_path / "scene.json"
    scene = _scene_with_cube()
    scene.save(path)
    data = json.loads(path.read_text())
    data["operations"].append({"op": "scale", "name": "body", "factor": -2})
    path.write_text(json.dumps(data))

    with pytest.raises(KynixError, match=r"operation \[1\].*factor"):
        Scene.load(path)


@pytest.mark.parametrize("operations", [
    [{"op": "add", "name": "x"}],                                            # no primitive
    [{"op": "add", "name": "x", "primitive": "pyramid"}],                    # bad primitive
    [{"op": "subtract", "target": "a"}],                                     # no tool
    [{"op": "move", "name": "a", "by": [1, 2]}],                             # by needs 3
    [{"op": "rotate", "name": "a", "deg": "fast"}],                          # deg numeric
    [{"op": "scale", "name": "a", "factor": 0}],                             # factor > 0
    [{"op": "rename", "old": "a"}],                                          # no new
    [{"op": "teleport", "name": "a"}],                                       # unknown op
    ["not-an-object"],                                                       # op must be dict
])
def test_validate_operations_rejects_bad_ops(operations):
    with pytest.raises(KynixError):
        validate_operations(operations)


def test_validate_operations_accepts_all_command_ops():
    validate_operations([
        {"op": "add", "primitive": "cube", "name": "a", "params": {}, "color": None},
        {"op": "add", "primitive": "pipe", "name": "b", "params": {}, "color": "red"},
        {"op": "subtract", "target": "a", "tool": "b"},
        {"op": "union", "target": "a", "tool": "b"},
        {"op": "intersect", "target": "a", "tool": "b"},
        {"op": "move", "name": "a", "by": [1, 2, 3]},
        {"op": "rotate", "name": "a", "axis": "Z", "deg": 45, "pivot": None},
        {"op": "scale", "name": "a", "factor": 2, "pivot": None},
        {"op": "rename", "old": "a", "new": "c"},
        {"op": "duplicate", "old": "c", "new": "d"},
        {"op": "color", "name": "c", "color": "#ff0000"},
        {"op": "delete", "name": "d"},
    ])
