"""Sword prop (display piece only): blade, guard, grip and pommel.

Units: mm. This is a visual prop at desktop-display scale (138.5 mm long),
with no mechanism of any kind -- just an extruded blade profile with a
shallow fuller groove, a crossguard, a wrapped grip and a round pommel.
The blade lies along +X so it renders nicely in iso view.
"""

from doichi3d import Model, box, cylinder, extrude_polygon, sphere, torus


def build() -> Model:
    m = Model("sword_prop")

    # Blade: extruded profile, tip at +X. z 10.6..11.8 (center 11.2).
    blade_profile = [(-22, -4), (58, -4), (78, 0), (58, 4), (-22, 4)]
    blade = extrude_polygon(blade_profile, 1.2, at=(0, 0, 10.6))
    # Fuller: a shallow 0.3 mm groove in the top face. The cutter bottom
    # (z=11.5) leaves 0.9 mm of blade under the groove -- keep it >= ~0.8 mm.
    blade = blade.cut(box(58, 1.6, 0.7, at=(15, 0, 11.85)))
    m.add("blade", blade)

    # Crossguard with ball ends, touching the blade base at x=-22.
    # Height 7 mm covers the 6.4 mm grip diameter where they meet.
    guard = box(6, 26, 7, at=(-25, 0, 11.2))
    for y in (-13, 13):
        guard = guard.union(sphere(3, at=(-25, y, 11.2)))
    m.add("guard", guard)

    # Grip core (axis X) plus wrap rings (torus axis rotated to X).
    grip = cylinder(3.2, 24, axis="X", at=(-40, 0, 11.2))
    for x in (-30, -35, -40, -45, -49):
        wrap = torus(3.2, 0.8).rotate("Y", 90).translate((x, 0, 11.2))
        grip = grip.union(wrap)
    m.add("grip", grip)

    # Pommel embedded 0.5 mm into the grip end (x=-52) -- attached, but
    # not overlapping enough to trip the validate overlap warning.
    m.add("pommel", sphere(4.5, at=(-56, 0, 11.2)))
    return m
