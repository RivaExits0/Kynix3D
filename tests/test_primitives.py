"""Primitive and boolean tests for the mesh backend (always available)
and, when installed, the build123d CAD backend."""

import math

import pytest

from doichi3d import DoichiError, box, cone, cylinder, extrude_polygon, sphere, torus


def close(actual, expected, rel=0.03):
    assert actual == pytest.approx(expected, rel=rel)


# -- mesh backend -------------------------------------------------------------

def test_mesh_box_volume_and_centered_bbox():
    shape = box(40, 20, 10, backend="mesh")
    close(shape.volume_mm3, 40 * 20 * 10, rel=1e-6)
    lo, hi = shape.bbox
    assert lo == pytest.approx((-20, -10, -5))
    assert hi == pytest.approx((20, 10, 5))


def test_mesh_cylinder_and_cone_volumes():
    cyl = cylinder(5, 20, backend="mesh")
    close(cyl.volume_mm3, math.pi * 25 * 20, rel=0.02)
    frustum = cone(10, 4, 12, backend="mesh")
    expected = math.pi * 12 / 3 * (100 + 40 + 16)
    close(frustum.volume_mm3, expected, rel=0.02)


def test_mesh_sphere_and_torus_volumes():
    close(sphere(6, backend="mesh").volume_mm3, 4 / 3 * math.pi * 216, rel=0.05)
    close(torus(20, 3, backend="mesh").volume_mm3, 2 * math.pi**2 * 20 * 9, rel=0.05)


def test_mesh_booleans():
    plate = box(40, 40, 10, backend="mesh")
    hole = cylinder(5, 20, backend="mesh")
    drilled = plate.cut(hole)
    close(drilled.volume_mm3, 16000 - math.pi * 25 * 10, rel=0.02)

    a = box(20, 20, 20, backend="mesh")
    b = box(20, 20, 20, at=(10, 0, 0), backend="mesh")
    close(a.union(b).volume_mm3, 8000 * 1.5, rel=1e-6)
    close(a.intersect(b).volume_mm3, 4000, rel=1e-6)


def test_mesh_transforms_and_axis():
    moved = box(10, 10, 10, at=(5, 0, 0), backend="mesh")
    lo, _ = moved.bbox
    assert lo[0] == pytest.approx(0)

    rotated = box(30, 10, 10, backend="mesh").rotate("Z", 90)
    size = rotated.size
    assert size[0] == pytest.approx(10, abs=0.01)
    assert size[1] == pytest.approx(30, abs=0.01)

    along_x = cylinder(5, 30, axis="X", backend="mesh")
    assert along_x.size[0] == pytest.approx(30, abs=0.01)
    assert along_x.size[1] == pytest.approx(10, abs=0.01)


def test_mesh_extrude_polygon():
    shape = extrude_polygon([(0, 0), (20, 0), (20, 10), (0, 10)], 5, backend="mesh")
    close(shape.volume_mm3, 20 * 10 * 5, rel=1e-6)
    lo, hi = shape.bbox
    assert (lo[2], hi[2]) == pytest.approx((0, 5))


def test_mesh_fillet_gives_actionable_error():
    with pytest.raises(DoichiError, match="fillet is not available in the mesh backend"):
        box(10, 10, 10, backend="mesh").fillet(1)


def test_bad_inputs():
    with pytest.raises(DoichiError, match="dimensions"):
        box(0, 10, 10)
    with pytest.raises(DoichiError, match="unknown axis"):
        cylinder(5, 10, axis="W")
    with pytest.raises(DoichiError, match="at least 3 points"):
        extrude_polygon([(0, 0), (1, 1)], 5, backend="mesh")


# -- build123d backend (optional) ----------------------------------------------

try:
    import build123d  # noqa: F401

    HAS_CAD = True
except ImportError:
    HAS_CAD = False

requires_cad = pytest.mark.skipif(
    not HAS_CAD, reason="build123d not installed (pip install 'doichi3d[cad]')"
)


@requires_cad
def test_cad_box_volume_exactish():
    shape = box(40, 20, 10, backend="build123d")
    close(shape.volume_mm3, 8000, rel=1e-6)
    lo, hi = shape.bbox
    assert lo == pytest.approx((-20, -10, -5), abs=0.01)
    assert hi == pytest.approx((20, 10, 5), abs=0.01)


@requires_cad
def test_cad_cylinder_cone_sphere():
    close(cylinder(5, 20, backend="build123d").volume_mm3, math.pi * 25 * 20, rel=1e-6)
    close(cone(10, 4, 12, backend="build123d").volume_mm3,
          math.pi * 12 / 3 * (100 + 40 + 16), rel=1e-6)
    close(sphere(6, backend="build123d").volume_mm3, 4 / 3 * math.pi * 216, rel=1e-6)


@requires_cad
def test_cad_booleans_and_extrude():
    plate = box(40, 40, 10, backend="build123d")
    drilled = plate.cut(cylinder(5, 20, backend="build123d"))
    close(drilled.volume_mm3, 16000 - math.pi * 25 * 10, rel=1e-6)

    prism = extrude_polygon([(0, 0), (20, 0), (20, 10), (0, 10)], 5,
                            backend="build123d")
    close(prism.volume_mm3, 1000, rel=1e-6)


@requires_cad
def test_cad_fillet_and_chamfer_reduce_volume():
    cube = box(20, 20, 20, backend="build123d")
    filleted = cube.fillet(2)
    assert 0 < filleted.volume_mm3 < cube.volume_mm3
    chamfered = cube.chamfer(2)
    assert 0 < chamfered.volume_mm3 < cube.volume_mm3


@requires_cad
def test_cad_transforms():
    along_x = cylinder(5, 30, axis="X", backend="build123d")
    assert along_x.size[0] == pytest.approx(30, abs=0.01)
    rotated = box(30, 10, 10, backend="build123d").rotate("Z", 90)
    assert rotated.size[0] == pytest.approx(10, abs=0.01)
    assert rotated.size[1] == pytest.approx(30, abs=0.01)


@requires_cad
def test_mixed_backend_shapes_cannot_combine():
    with pytest.raises(DoichiError, match="recreate both with the same backend"):
        box(10, 10, 10, backend="mesh").union(box(10, 10, 10, backend="build123d"))
