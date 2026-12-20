"""Assembled butt hinge: two leaves, knuckles, a pin and pin caps.

Units: mm. The pin axis runs along Y at (0, 0, 12). Left and right
leaves are 3 mm plates (z 9..12) with two screw holes each; the
knuckle barrels (r 6) are bored out (r 2.8) so the pin (r 2.5) sits
inside with 0.3 mm radial clearance instead of overlapping the leaves.
Neighbouring knuckle segments keep a 0.6 mm axial gap so the hinge rotates.
"""

from doichi3d import Model, box, cylinder


def _leaf(side: int):
    """One leaf plate + its knuckle segments, with screw holes bored."""
    plate = box(29, 36, 3, at=(side * 17.5, 0, 10.5))  # x |3..32|, z 9..12
    leaf = plate
    segments = [(-11.2, 13.6), (11.2, 13.6)] if side < 0 else [(0, 7.6)]
    for y_center, length in segments:
        knuckle = cylinder(6, length, axis="Y", at=(0, y_center, 12))
        leaf = leaf.union(knuckle)
    # Bore for the pin along the whole hinge axis.
    leaf = leaf.cut(cylinder(2.8, 44, axis="Y", at=(0, 0, 12)))
    # Screw holes: two per leaf (four total).
    for y in (-10, 10):
        leaf = leaf.cut(cylinder(2.5, 10, at=(side * 22, y, 10.5)))
    return leaf


def build() -> Model:
    m = Model("hinge")
    m.add("left_leaf", _leaf(-1))
    m.add("right_leaf", _leaf(1))

    pin = cylinder(2.5, 44, axis="Y", at=(0, 0, 12))
    m.add("pin", pin)

    for label, y in (("front_cap", -23.5), ("back_cap", 23.5)):
        cap = cylinder(4, 3, axis="Y", at=(0, y, 12))
        m.add(label, cap)
    return m
