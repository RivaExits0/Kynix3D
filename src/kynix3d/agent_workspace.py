"""Confined workspace for AI agents: create/read/edit/list with etags.

An :class:`AgentWorkspace` roots every operation at one directory:

* only **relative** paths are accepted (absolute paths are rejected);
* the resolved target must stay inside the root (``..`` traversal, symlink
  escapes and null bytes are rejected);
* writes are **atomic** (temp file in the same directory + ``os.replace``);
* every file has a content **etag** (``sha256:<hex>``) so agents can use
  optimistic concurrency (``expected_etag``) instead of clobbering edits;
* file size is capped (:data:`MAX_FILE_BYTES` by default).

This module has no MCP dependency: the MCP server is a thin adapter over
these helpers, and ``import kynix3d`` never requires the ``mcp`` package.
"""

from __future__ import annotations

import hashlib
import os
import tempfile
from dataclasses import dataclass
from pathlib import Path

from .errors import KynixError

MAX_FILE_BYTES = 1_048_576  # 1 MiB per file through the agent workspace


class AgentWorkspaceError(KynixError):
    """Structured workspace error carrying a stable ``code`` for agents."""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code
        self.message = message

    def as_dict(self) -> dict:
        return {"code": self.code, "message": self.message}


def etag_for(content: bytes) -> str:
    """Content etag: ``sha256:<hexdigest>``."""
    return "sha256:" + hashlib.sha256(content).hexdigest()


def sha256_hex(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


@dataclass(frozen=True)
class FileRead:
    path: str        # workspace-relative POSIX path
    content: str
    etag: str
    size_bytes: int


@dataclass(frozen=True)
class FileWrite:
    path: str        # workspace-relative POSIX path
    etag: str
    size_bytes: int
    created: bool


class AgentWorkspace:
    """Sandboxed file access rooted at one directory."""

    def __init__(self, root: str | Path, *, max_file_bytes: int = MAX_FILE_BYTES):
        if max_file_bytes <= 0:
            raise AgentWorkspaceError("invalid_limit", "max_file_bytes must be > 0")
        self.root = Path(root).expanduser().resolve()
        self.root.mkdir(parents=True, exist_ok=True)
        self.max_file_bytes = int(max_file_bytes)

    # -- path safety ---------------------------------------------------------
    def _resolve(self, path: str | Path) -> tuple[Path, str]:
        """Resolve a relative path inside the root or raise AgentWorkspaceError."""
        raw = str(path)
        if not raw or not raw.strip():
            raise AgentWorkspaceError("invalid_path", "path must not be empty")
        if "\x00" in raw:
            raise AgentWorkspaceError("invalid_path", "path contains a null byte")
        p = Path(raw)
        if p.is_absolute():
            raise AgentWorkspaceError(
                "absolute_path",
                f"absolute paths are not allowed in the workspace: {raw!r}; "
                "use a path relative to the workspace root",
            )
        resolved = (self.root / p).resolve()
        if resolved != self.root and self.root not in resolved.parents:
            raise AgentWorkspaceError(
                "path_traversal",
                f"path escapes the workspace: {raw!r}",
            )
        rel = resolved.relative_to(self.root).as_posix() if resolved != self.root else "."
        return resolved, rel

    def resolve(self, path: str | Path) -> Path:
        return self._resolve(path)[0]

    def relative(self, path: str | Path) -> str:
        """Workspace-relative POSIX path for a relative or in-root absolute path."""
        p = Path(path)
        if p.is_absolute():
            resolved = p.resolve()
            if resolved != self.root and self.root not in resolved.parents:
                raise AgentWorkspaceError(
                    "path_traversal", f"path escapes the workspace: {path!r}"
                )
            return (resolved.relative_to(self.root).as_posix()
                    if resolved != self.root else ".")
        return self._resolve(path)[1]

    # -- helpers -------------------------------------------------------------
    def _check_size(self, data: bytes, rel: str) -> None:
        if len(data) > self.max_file_bytes:
            raise AgentWorkspaceError(
                "file_too_large",
                f"{rel}: {len(data)} bytes exceeds the "
                f"{self.max_file_bytes}-byte workspace limit",
            )

    def _read_bytes(self, resolved: Path, rel: str) -> bytes:
        if not resolved.is_file():
            raise AgentWorkspaceError("not_found", f"no such file in workspace: {rel}")
        data = resolved.read_bytes()
        if len(data) > self.max_file_bytes:
            raise AgentWorkspaceError(
                "file_too_large",
                f"{rel}: {len(data)} bytes exceeds the "
                f"{self.max_file_bytes}-byte workspace limit",
            )
        return data

    def _atomic_write(self, resolved: Path, data: bytes) -> None:
        resolved.parent.mkdir(parents=True, exist_ok=True)
        fd, tmp_name = tempfile.mkstemp(
            dir=str(resolved.parent), prefix=".kynix-", suffix=".tmp"
        )
        try:
            with os.fdopen(fd, "wb") as fh:
                fh.write(data)
                fh.flush()
                os.fsync(fh.fileno())
            os.replace(tmp_name, resolved)
        except BaseException:
            try:
                os.unlink(tmp_name)
            except OSError:
                pass
            raise

    def _check_expected(self, resolved: Path, rel: str,
                        expected_etag: str | None) -> None:
        if expected_etag is None:
            return
        if not resolved.is_file():
            raise AgentWorkspaceError(
                "etag_mismatch",
                f"{rel}: expected etag {expected_etag!r} but the file does not exist",
            )
        actual = etag_for(resolved.read_bytes())
        if actual != expected_etag:
            raise AgentWorkspaceError(
                "etag_mismatch",
                f"{rel}: etag mismatch (expected {expected_etag!r}, "
                f"current {actual!r}); re-read the file before editing",
            )

    # -- operations ------------------------------------------------------------
    def create(self, path: str | Path, content: str, *,
               expected_etag: str | None = None) -> FileWrite:
        """Create a new file; fails if it already exists."""
        resolved, rel = self._resolve(path)
        if resolved == self.root:
            raise AgentWorkspaceError("invalid_path", "cannot create the workspace root itself")
        if resolved.exists():
            current = etag_for(resolved.read_bytes()) if resolved.is_file() else None
            raise AgentWorkspaceError(
                "already_exists",
                f"{rel} already exists"
                + (f" (etag {current})" if current else "")
                + "; use edit (exact snippet) or write (with expected_etag) to change it",
            )
        self._check_expected(resolved, rel, expected_etag)
        data = content.encode("utf-8")
        self._check_size(data, rel)
        self._atomic_write(resolved, data)
        return FileWrite(path=rel, etag=etag_for(data), size_bytes=len(data), created=True)

    def write(self, path: str | Path, content: str, *,
              expected_etag: str | None = None) -> FileWrite:
        """Create or overwrite a file (with optional optimistic concurrency)."""
        resolved, rel = self._resolve(path)
        if resolved == self.root:
            raise AgentWorkspaceError("invalid_path", "cannot write the workspace root itself")
        created = not resolved.exists()
        self._check_expected(resolved, rel, expected_etag)
        data = content.encode("utf-8")
        self._check_size(data, rel)
        self._atomic_write(resolved, data)
        return FileWrite(path=rel, etag=etag_for(data), size_bytes=len(data), created=created)

    def read(self, path: str | Path) -> FileRead:
        resolved, rel = self._resolve(path)
        data = self._read_bytes(resolved, rel)
        try:
            text = data.decode("utf-8")
        except UnicodeDecodeError as exc:
            raise AgentWorkspaceError(
                "not_text", f"{rel} is not valid UTF-8 text ({exc})"
            ) from exc
        return FileRead(path=rel, content=text, etag=etag_for(data), size_bytes=len(data))

    def edit(self, path: str | Path, old_string: str, new_string: str, *,
             expected_etag: str | None = None, replace_all: bool = False) -> FileWrite:
        """Exact snippet replacement; refuses ambiguous or missing snippets."""
        if not old_string:
            raise AgentWorkspaceError("invalid_edit", "old_string must not be empty")
        resolved, rel = self._resolve(path)
        self._check_expected(resolved, rel, expected_etag)
        current = self.read(path)
        count = current.content.count(old_string)
        if count == 0:
            raise AgentWorkspaceError(
                "snippet_not_found",
                f"{rel}: old_string not found exactly; re-read the file "
                "and copy the snippet verbatim (including indentation)",
            )
        if count > 1 and not replace_all:
            raise AgentWorkspaceError(
                "snippet_ambiguous",
                f"{rel}: old_string occurs {count} times; add more context "
                "to make it unique, or pass replace_all=true",
            )
        new_content = (current.content.replace(old_string, new_string)
                       if replace_all else
                       current.content.replace(old_string, new_string, 1))
        data = new_content.encode("utf-8")
        self._check_size(data, rel)
        self._atomic_write(resolved, data)
        return FileWrite(path=rel, etag=etag_for(data), size_bytes=len(data), created=False)

    def exists(self, path: str | Path) -> bool:
        resolved, _ = self._resolve(path)
        return resolved.is_file()

    def etag(self, path: str | Path) -> str:
        resolved, rel = self._resolve(path)
        return etag_for(self._read_bytes(resolved, rel))

    def list_files(self, prefix: str | Path = "") -> list[dict]:
        """List files under the workspace (optionally below ``prefix``)."""
        base, _ = self._resolve(prefix) if str(prefix).strip() else (self.root, ".")
        if base.is_file():
            targets = [base]
        else:
            targets = [p for p in base.rglob("*") if p.is_file()]
        out: list[dict] = []
        for p in sorted(targets):
            rel = p.relative_to(self.root).as_posix()
            # Skip our own scratch/temp files and caches.
            parts = Path(rel).parts
            if any(part in (".kynix_cache", "__pycache__") for part in parts):
                continue
            if p.name.startswith(".kynix-") and p.name.endswith(".tmp"):
                continue
            try:
                data = p.read_bytes()
            except OSError:
                continue
            out.append({
                "path": rel,
                "size_bytes": len(data),
                "etag": etag_for(data),
            })
        return out


__all__ = [
    "MAX_FILE_BYTES",
    "AgentWorkspace",
    "AgentWorkspaceError",
    "FileRead",
    "FileWrite",
    "etag_for",
    "sha256_hex",
]
