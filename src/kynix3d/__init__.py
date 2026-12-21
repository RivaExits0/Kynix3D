"""Kynix3D: a lightweight, headless 3D modeling toolkit for AI agents.

Models are Python files that build a :class:`Model` of named parts from
primitives and booleans, all in millimetres::

    from kynix3d import Model, box, cylinder

    def build():
        m = Model("box_with_lid")
        m.add("body", box(40, 20, 10) - box(36, 16, 9, at=(0, 0, 3)))
        m.add("lid", box(40, 20, 3, at=(0, 0, 11.5)))
        return m

Then inspect, validate and export it with the ``kynix3d`` CLI
(render/validate/export/info). No GUI, no GPU, CPU only.
"""

from .backends import default_backend_name, get_backend
from .errors import KynixError
from .model import Model, Part
from .shapes import (
    Shape,
    array,
    box,
    cone,
    cylinder,
    extrude_polygon,
    pipe,
    revolve,
    sphere,
    torus,
    wedge,
)

__version__ = "0.2.0"

__all__ = [
    "KynixError",
    "Model",
    "Part",
    "Shape",
    "__version__",
    "array",
    "box",
    "cone",
    "cylinder",
    "default_backend_name",
    "extrude_polygon",
    "get_backend",
    "pipe",
    "revolve",
    "sphere",
    "torus",
    "wedge",
]
