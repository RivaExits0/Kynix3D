"""Headless render tests: PNG output, named views, clip, contact sheet."""

import pytest

from kynix3d import KynixError, Model, box, cylinder
from kynix3d.render import (
    _clipped_mesh,
    contact_sheet,
    parse_clip,
    parse_highlight,
    render_model,
)


@pytest.fixture()
def two_part_model():
    model = Model("render_test", backend="mesh")
    model.add("body", box(40, 25, 15, backend="mesh"))
    model.add("knob", cylinder(5, 6, at=(0, 0, 10.5), backend="mesh"))
    return model


def _assert_png(path):
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    assert len(data) > 3000


def _nonwhite_pixels(path):
    import numpy as np
    from PIL import Image

    arr = np.asarray(Image.open(path).convert("RGB")).astype(int)
    return int((np.abs(arr - 255).sum(axis=2) > 10).sum())


def test_render_is_not_blank_without_ground_or_axes(tmp_path, two_part_model):
    """Regression: rasterizer output was discarded, leaving a blank frame
    (only ground/axes showed). With those off, geometry must still draw."""
    out = tmp_path / "iso_solid.png"
    render_model(two_part_model, out, size=(200, 150), tolerance=0.5,
                 ground=False, axes=False)
    _assert_png(out)
    assert _nonwhite_pixels(out) > 1000


def test_render_iso_default(tmp_path, two_part_model):
    out = tmp_path / "iso.png"
    render_model(two_part_model, out, tolerance=0.5)
    _assert_png(out)


@pytest.mark.parametrize("view", ["front", "back", "left", "right", "top", "bottom"])
def test_render_named_views(tmp_path, two_part_model, view):
    out = tmp_path / f"{view}.png"
    render_model(two_part_model, out, view=view, tolerance=0.5)
    _assert_png(out)


def test_render_custom_camera_and_filters(tmp_path, two_part_model):
    out = tmp_path / "custom.png"
    render_model(
        two_part_model, out, view="iso", azim=30, elev=45, only=["body"],
        wireframe=True, show_bbox=True, tolerance=0.5,
    )
    _assert_png(out)


def test_render_highlight_and_clip(tmp_path, two_part_model):
    highlight = parse_highlight(two_part_model, ["knob:#ff0000"])
    out = tmp_path / "highlight.png"
    render_model(two_part_model, out, highlight=highlight,
                 clip=parse_clip("z<8"), tolerance=0.5)
    _assert_png(out)


def test_render_unknown_part_is_actionable(two_part_model, tmp_path):
    with pytest.raises(KynixError, match="no part named 'nope'.*body"):
        render_model(two_part_model, tmp_path / "x.png", only=["nope"])


def test_parse_clip_forms():
    assert parse_clip("z<12") == (2, "<=", 12.0)
    assert parse_clip("x>=0") == (0, ">=", 0.0)
    assert parse_clip("Y=30") == (1, "<=", 30.0)
    with pytest.raises(KynixError, match="cannot parse clip"):
        parse_clip("sideways")


def test_clipped_mesh_actually_cuts(two_part_model):
    mesh = two_part_model.part("body").shape.to_mesh(0.5)
    clipped = _clipped_mesh(mesh, (2, "<=", 0))
    assert len(clipped.faces) < len(mesh.faces)
    # Clip is face-centroid based: kept faces have centers on the kept side
    # (side faces crossing the plane are kept whole, so bounds can exceed it).
    assert clipped.triangles_center[:, 2].max() <= 0.01


def test_focus_and_zoom(tmp_path, two_part_model):
    out = tmp_path / "zoom.png"
    render_model(two_part_model, out, focus="knob", zoom=2.0, tolerance=0.5)
    _assert_png(out)


def test_contact_sheet(tmp_path, two_part_model):
    out = tmp_path / "sheet.png"
    contact_sheet(two_part_model, out, tolerance=0.5)
    _assert_png(out)
