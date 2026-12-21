"""Low wedge supercar test model (original, generic). Units: mm.

Built from an extruded side profile (body + cabin) so the nose wedges
down toward the front (+X), plus wheels, a rear wing and light bars.

Note: wheels, wing struts and light bars are deliberately embedded a few
mm into the body so the assembly reads as one car, so ``validate``
reports overlap *warnings* for them. That is intentional for this test
model — do not run ``kynix repair`` on it blindly.
"""

from kynix3d import Model, box, cylinder, extrude_polygon


def _profile(points, width):
    """Extrude an XZ side profile (x = length, y = height) across the width.

    extrude_polygon sketches in XY and extrudes +Z; rotating -90 deg about X
    maps sketch-Y to -Z and extrusion-Z to +Y, then we re-centre.
    """
    shape = extrude_polygon(points, width)
    shape = shape.rotate("X", -90)
    return shape


def build() -> Model:
    m = Model("lamborghini")

    # Body: low wedge, nose at +X. Sketch points are (length, height);
    # after _profile the section spans z = 46-height, y = -38..38.
    body_pts = [(-110, 8), (-108, 32), (-60, 38), (-20, 40),
                (60, 34), (105, 22), (112, 10)]
    body = _profile(body_pts, 76).translate((0, -38, 46))
    m.add("body", body, color="#EECA3B")

    # Cabin / glasshouse sitting on the body deck (z ~38..60).
    cabin_pts = [(-55, 38), (-35, 58), (25, 60), (45, 40)]
    cabin = _profile(cabin_pts, 60).translate((0, -30, 98))
    m.add("cabin", cabin, color="#232323")

    # Wheels: r16, width 12 along Y, embedded 4 mm into the body sides.
    for name, at in (
        ("wheel_front_left", (70, -40, 16)),
        ("wheel_front_right", (70, 40, 16)),
        ("wheel_rear_left", (-70, -40, 16)),
        ("wheel_rear_right", (-70, 40, 16)),
    ):
        m.add(name, cylinder(16, 12, axis="Y", at=at), color="#1A1A1A")

    # Rear wing on two struts (struts embed into the rear deck).
    m.add("spoiler", box(18, 80, 3, at=(-100, 0, 52)), color="#232323")
    m.add("spoiler_strut_left", box(4, 6, 16, at=(-102, -25, 44)), color="#232323")
    m.add("spoiler_strut_right", box(4, 6, 16, at=(-102, 25, 44)), color="#232323")

    # Light bars embedded in the nose wedge and the tail.
    m.add("headlight_left", box(6, 14, 5, at=(100, -22, 20)), color="#BFE3FF")
    m.add("headlight_right", box(6, 14, 5, at=(100, 22, 20)), color="#BFE3FF")
    m.add("taillight", box(4, 60, 4, at=(-109, 0, 30)), color="#E45756")

    return m


if __name__ == "__main__":
    model = build()
    print("parts:", ", ".join(model.names))
