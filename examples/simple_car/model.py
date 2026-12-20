"""Simple generic car model. Units: mm.

A chassis, cabin, hood, trunk and four wheels. Purely mechanical,
non-branded display model for Doichi3D testing.
"""

from doichi3d import Model, box, cylinder


def build() -> Model:
    m = Model("simple_car")

    # Chassis: long low box (x: -80..80, y: -35..35, z: 0..30)
    chassis = box(160, 70, 30, at=(0, 0, 15))
    m.add("chassis", chassis, color="#E45756")  # red

    # Cabin on top of the chassis (x: -45..45, y: -25..25, z: 30..75)
    cabin = box(90, 50, 45, at=(0, 0, 52.5))
    m.add("cabin", cabin, color="#4C78A8")  # blue

    # Hood at the front (x: 40..90, z: 10..30)
    hood = box(50, 65, 20, at=(65, 0, 20))
    m.add("hood", hood, color="#54A24B")  # green

    # Trunk at the rear (x: -95..-55, z: 5..30)
    trunk = box(40, 60, 25, at=(-75, 0, 17.5))
    m.add("trunk", trunk, color="#F58518")  # orange

    # Four wheels: cylinders with axis along Y (side-to-side), radius 14, width 22
    wheel_fl = cylinder(14, 22, axis="Y", at=(-60, -42, 14))
    wheel_fr = cylinder(14, 22, axis="Y", at=(-60, 42, 14))
    wheel_rl = cylinder(14, 22, axis="Y", at=(60, -42, 14))
    wheel_rr = cylinder(14, 22, axis="Y", at=(60, 42, 14))

    m.add("wheel_fl", wheel_fl, color="#BAB0AC")  # gray
    m.add("wheel_fr", wheel_fr, color="#BAB0AC")
    m.add("wheel_rl", wheel_rl, color="#BAB0AC")
    m.add("wheel_rr", wheel_rr, color="#BAB0AC")

    return m


if __name__ == "__main__":
    model = build()
    print("parts:", ", ".join(model.names))
