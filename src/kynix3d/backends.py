"""Backend selection.

``KYNIX3D_BACKEND`` may be ``auto`` (default), ``build123d`` or ``mesh``.
``auto`` prefers build123d (exact CAD + STEP) and falls back to the mesh
backend when OpenCascade is unavailable -- which is what makes Kynix3D
usable on ARM boards, Android/Termux and small CI runners.
"""

from __future__ import annotations

import os

from .errors import KynixError

_cache: dict[str, object] = {}


def requested_backend(explicit: str | None = None) -> str:
    name = (explicit or os.environ.get("KYNIX3D_BACKEND") or "auto").lower()
    if name not in {"auto", "build123d", "mesh"}:
        raise KynixError(
            f"unknown backend {name!r}: expected 'auto', 'build123d' or 'mesh' "
            "(or set KYNIX3D_BACKEND)"
        )
    return name


def get_backend(name: str | None = None):
    """Return a (cached, stateless) backend instance."""
    wanted = requested_backend(name)
    if wanted == "auto":
        wanted = "build123d" if _build123d_available() else "mesh"
    if wanted not in _cache:
        if wanted == "build123d":
            from .backend_build123d import Build123dBackend

            _cache[wanted] = Build123dBackend()
        else:
            from .backend_mesh import MeshBackend

            _cache[wanted] = MeshBackend()
    return _cache[wanted]


def _build123d_available() -> bool:
    if "build123d_ok" not in _cache:
        try:
            import build123d  # noqa: F401

            _cache["build123d_ok"] = True
        except Exception:
            _cache["build123d_ok"] = False
    return bool(_cache["build123d_ok"])


def default_backend_name(explicit: str | None = None) -> str:
    return str(get_backend(explicit).name)
