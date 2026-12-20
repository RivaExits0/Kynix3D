"""L-bracket: base plate + upright plate + two triangular gusset ribs.

Units: mm. Base is 60 x 40 x 5 with two M8-style clearance holes; the
upright (60 wide, 5 thick, 55 tall past the base) has two holes for
bolts along Y. On the build123d backend the bracket is filleted; the
mesh backend skips the fillet (see AGENTS.md).
"""

from doichi3d import DoichiError, Model, box, cylinder, extrude_polygon


def _rib(x_center: float):
    """Triangular rib in the YZ plane, 3 mm thick along X.

    extrude_polygon sketches in XY and extrudes +Z; rotate X+90 then
    Z+90 maps sketch-X->world-Y, sketch-Y->world-Z, extrusion->world-X.
    """
    # Sketch starts 1 mm inside the base (z=4 < 5) and the upright (y=-16 > -20)
    # so the rib unions volumetrically instead of face-to-face.
    rib = extrude_polygon([(-16, 4), (10, 4), (-16, 35)], 3)
    rib = rib.rotate("X", 90).rotate("Z", 90)
    return rib.translate((x_center - 1.5, 0, 0))


def build() -> Model:
    m = Model("bracket")

    base = box(60, 40, 5, at=(0, 0, 2.5))                    # z 0..5
    upright = box(60, 5, 55, at=(0, -17.5, 32.5))             # y -20..-15, z 5..60
    bracket = base.union(upright).union(_rib(-12)).union(_rib(12))

    # Round every edge if the CAD backend is available (v0.1: all edges).
    # Fillet BEFORE drilling (sharp hole rims are fine) and keep the radius
    # below half the rib thickness (3 mm) or the fillet self-intersects.
    try:
        bracket = bracket.fillet(1)
    except DoichiError:
        pass  # mesh backend: sharp edges are fine for a preview/print

    # Base holes (axis Z) and upright holes (axis Y).
    for x in (-20, 20):
        bracket = bracket.cut(cylinder(4, 12, at=(x, 10, 2.5)))
        bracket = bracket.cut(cylinder(4, 12, axis="Y", at=(x, -17.5, 45)))

    m.add("bracket", bracket)
    return m
