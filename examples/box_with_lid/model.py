"""Box with lid: a hollow storage box, its lid, a knob and rubber feet.

Units: mm. Body is 60 x 40 x 25 with 3 mm walls; the lid overhangs the
body by 1 mm on each side and rests on the top face.
"""

from doichi3d import Model, box, cylinder


def build() -> Model:
    m = Model("box_with_lid")

    # Hollow body: outer box minus a cavity that opens through the top.
    # Outer z: -12.5..12.5, cavity z: -9.5..14.5 (extends past the top face
    # on purpose -- coplanar cutter faces make booleans fragile) -> 3 mm floor.
    body = box(60, 40, 25) - box(54, 34, 24, at=(0, 0, 2.5))
    m.add("body", body)

    # Lid: 62 x 42 plate resting on the body top (z 12.5..16.5).
    lid = box(62, 42, 4, at=(0, 0, 14.5))
    m.add("lid", lid)

    # Knob on the lid (z 16.5..22.5).
    knob = cylinder(6, 6, at=(0, 0, 19.5))
    m.add("knob", knob)

    # Four feet under the body, fused into one part (z -15.5..-12.5).
    feet = None
    for x in (-24, 24):
        for y in (-14, 14):
            foot = cylinder(3, 3, at=(x, y, -14))
            feet = foot if feet is None else feet.union(foot)
    m.add("feet", feet)

    return m
