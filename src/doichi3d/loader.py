"""Load a model.py file and return a Model.

Accepted shapes (checked in this order):
  * ``build()`` / ``create()`` / ``make()`` returning a Model (preferred;
    a callable may also take one optional backend-name argument)
  * a module-level ``model`` / ``MODEL`` variable holding a Model
  * a callable returning a single Shape (wrapped as one part named "part")
"""

from __future__ import annotations

import contextlib
import importlib.util
import inspect
import os
import sys
from pathlib import Path

from .errors import DoichiError
from .model import Model
from .shapes import Shape


def _load_module(path: Path):
    module_name = f"doichi3d_model_{path.stem}_{abs(hash(str(path.resolve()))) % 10**8}"
    spec = importlib.util.spec_from_file_location(module_name, path)
    if spec is None or spec.loader is None:
        raise DoichiError(f"cannot import model file {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = module
    # Sibling imports (e.g. shared params.py next to model.py) should work.
    parent = str(path.resolve().parent)
    added = parent not in sys.path
    if added:
        sys.path.insert(0, parent)
    try:
        spec.loader.exec_module(module)
    except DoichiError:
        raise
    except Exception as exc:
        raise DoichiError(
            f"model file {path.name} raised {type(exc).__name__}: {exc}. "
            "Fix the traceback above/below in your model.py (run with --verbose "
            "for the full traceback)."
        ) from exc
    finally:
        if added:
            try:
                sys.path.remove(parent)
            except ValueError:
                pass
    return module


def _call_builder(func, backend_name: str | None):
    """Call a builder with zero args, or one backend-name arg if it asks for one."""
    try:
        params = [p for p in inspect.signature(func).parameters.values()
                  if p.kind in (p.POSITIONAL_ONLY, p.POSITIONAL_OR_KEYWORD)]
    except (TypeError, ValueError):
        params = []
    required = [p for p in params if p.default is p.empty]
    if required:
        return func(backend_name or "auto")
    return func()


def _load_model_inner(path: str | Path, backend: str | None = None) -> Model:
    """Import ``path`` (a model.py) and return its Model."""
    model_path = Path(path).expanduser()
    if not model_path.is_file():
        raise DoichiError(
            f"model file not found: {model_path}. "
            "Pass a path like examples/bracket/model.py or create one with "
            "'doichi3d new <name>'."
        )
    module = _load_module(model_path)

    result = None
    for attr in ("build", "create", "make"):
        func = getattr(module, attr, None)
        if callable(func):
            try:
                result = _call_builder(func, backend)
            except DoichiError:
                raise
            except Exception as exc:
                raise DoichiError(
                    f"{attr}() in {model_path.name} raised "
                    f"{type(exc).__name__}: {exc} (run with --verbose for the traceback)"
                ) from exc
            break
    if result is None:
        for attr in ("model", "MODEL"):
            if isinstance(getattr(module, attr, None), Model):
                result = getattr(module, attr)
                break
    if isinstance(result, Shape):
        wrapped = Model(name=model_path.stem, backend=backend)
        return wrapped.add("part", result)
    if not isinstance(result, Model):
        raise DoichiError(
            f"{model_path.name} must define build() returning a doichi3d Model, "
            "e.g.\n  from doichi3d import Model, box\n"
            "  def build():\n"
            "      m = Model('mine')\n"
            "      m.add('body', box(40, 20, 10))\n"
            "      return m"
        )
    if result._backend_name is None and backend is not None:  # noqa: SLF001 - same package
        result._backend_name = backend  # noqa: SLF001
    return result


@contextlib.contextmanager
def _forced_backend_env(backend: str | None):
    """Temporarily set DOICHI3D_BACKEND so default-backend primitives in the
    model file use the requested backend. Without this, `--backend mesh`
    would silently build CAD shapes (primitives resolve the backend while
    build() runs, before the loader can impose one)."""
    if not backend or backend == "auto":
        yield
        return
    previous = os.environ.get("DOICHI3D_BACKEND")
    os.environ["DOICHI3D_BACKEND"] = backend
    try:
        yield
    finally:
        if previous is None:
            os.environ.pop("DOICHI3D_BACKEND", None)
        else:
            os.environ["DOICHI3D_BACKEND"] = previous


def load_model(path: str | Path, backend: str | None = None) -> Model:
    """Import ``path`` (a model.py) and return its Model.

    ``backend`` (e.g. from ``--backend``) is forced for primitives that use
    the default backend while the model file runs.
    """
    with _forced_backend_env(backend):
        return _load_model_inner(path, backend=backend)
