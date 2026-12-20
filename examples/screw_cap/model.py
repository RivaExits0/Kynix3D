"""Screw cap: hollow skirt, grip ridges around the outside, top disc.

Units: mm. The cap fits a nominal 36 mm bottle neck (inner radius 18);
the skirt is 4 mm thick with a 6 mm ceiling. Grip ridges are small
boxes centered at r=21.5 (19..24 mm radially: embedded 3 mm into the
skirt, protruding 2 mm, never reaching the inner wall at r=18),
rotated around Z every 15 degrees and unioned into the cap itself.
"""

from doichi3d import Model, cylinder, box


def build() -> Model:
    m = Model("screw_cap")

    # Hollow skirt: outer cylinder minus the cavity opening at the bottom.
    cap = cylinder(22, 18, at=(0, 0, 9)) - cylinder(18, 15, at=(0, 0, 4.5))

    # 24 grip ridges, unioned into the cap (one printable part; separate
    # ridge solids would overlap the skirt by ~80% of their volume).
    ridges = None
    for i in range(24):
        ridge = box(5, 3, 12, at=(21.5, 0, 9)).rotate("Z", i * 15)
        ridges = ridge if ridges is None else ridges.union(ridge)
    m.add("cap", cap.union(ridges))

    # Raised disc on top of the cap (informational/display detail).
    disc = cylinder(10, 1.5, at=(0, 0, 18.75))
    m.add("top_disc", disc)
    return m
