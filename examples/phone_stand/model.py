"""Parametric desktop phone stand.

Units: millimetres. The stand has a broad base, a tilted back support,
a front retaining lip, and a cable pass-through notch.
"""

from doichi3d import Model, box, cylinder


def build() -> Model:
    m = Model("phone_stand")

    # Base: 100 x 80 x 6 mm, with a rounded-looking cylindrical cable opening.
    base = box(100, 80, 6, at=(0, 0, 3))
    base = base.cut(cylinder(8, 10, at=(0, 28, 3)))

    # Back support tilted 15 degrees toward the viewer.
    support = box(86, 8, 82, at=(0, 23, 45))
    support = support.rotate("X", -15)

    # Lower lip keeps the phone from sliding forward.
    lip = box(86, 12, 10, at=(0, -20, 11))
    lip_top = box(86, 8, 4, at=(0, -14, 18))

    # Two small side cheeks stabilize the phone in portrait orientation.
    left_cheek = box(6, 20, 12, at=(-40, -10, 12))
    right_cheek = box(6, 20, 12, at=(40, -10, 12))

    m.add("base", base)
    m.add("back_support", support)
    m.add("front_lip", lip.union(lip_top))
    m.add("left_cheek", left_cheek)
    m.add("right_cheek", right_cheek)
    return m


if __name__ == "__main__":
    print(build())
