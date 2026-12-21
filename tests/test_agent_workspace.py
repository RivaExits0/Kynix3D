"""AgentWorkspace tests: sandbox, etags, exact edits, atomic writes."""

import pytest

from kynix3d.agent_workspace import (
    AgentWorkspace,
    AgentWorkspaceError,
    etag_for,
)


@pytest.fixture()
def ws(tmp_path):
    return AgentWorkspace(tmp_path / "ws")


def test_write_then_read_roundtrip(ws):
    result = ws.write("notes/hello.txt", "merhaba\n")
    assert result.created is True
    assert result.path == "notes/hello.txt"
    got = ws.read("notes/hello.txt")
    assert got.content == "merhaba\n"
    assert got.etag == result.etag
    assert got.size_bytes == len("merhaba\n".encode())


def test_create_fails_when_file_exists(ws):
    ws.create("a.txt", "one")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.create("a.txt", "two")
    assert exc.value.code == "already_exists"
    assert ws.read("a.txt").content == "one"  # unchanged


def test_etag_is_content_hash_and_changes_on_edit(ws):
    w = ws.write("a.txt", "v1")
    assert w.etag == etag_for(b"v1")
    assert ws.etag("a.txt") == w.etag
    w2 = ws.edit("a.txt", "v1", "v2")
    assert w2.etag == etag_for(b"v2")
    assert w2.etag != w.etag


def test_expected_etag_match_allows_write(ws):
    w = ws.write("a.txt", "v1")
    w2 = ws.write("a.txt", "v2", expected_etag=w.etag)
    assert ws.read("a.txt").content == "v2"
    assert w2.etag != w.etag


def test_expected_etag_mismatch_on_write(ws):
    ws.write("a.txt", "v1")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.write("a.txt", "v2", expected_etag="sha256:" + "0" * 64)
    assert exc.value.code == "etag_mismatch"
    assert ws.read("a.txt").content == "v1"  # not clobbered


def test_expected_etag_mismatch_on_edit(ws):
    ws.write("a.txt", "hello world")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.edit("a.txt", "world", "kynix", expected_etag="sha256:deadbeef")
    assert exc.value.code == "etag_mismatch"
    assert ws.read("a.txt").content == "hello world"


@pytest.mark.parametrize("evil", ["../outside.txt", "sub/../../outside.txt", ".."])
def test_path_traversal_rejected(ws, evil):
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.write(evil, "x")
    assert exc.value.code == "path_traversal"
    with pytest.raises(AgentWorkspaceError):
        ws.read(evil)


@pytest.mark.parametrize("absolute", ["/etc/hostname", "/tmp/evil.txt"])
def test_absolute_paths_rejected(ws, absolute):
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.write(absolute, "x")
    assert exc.value.code == "absolute_path"


def test_symlink_escape_rejected(tmp_path):
    outside = tmp_path / "secret.txt"
    outside.write_text("secret")
    ws = AgentWorkspace(tmp_path / "ws")
    link = ws.root / "link"
    try:
        link.symlink_to(tmp_path)
    except OSError:  # pragma: no cover - platform without symlinks
        pytest.skip("symlinks unavailable")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.read("link/secret.txt")
    assert exc.value.code == "path_traversal"


def test_exact_snippet_edit(ws):
    ws.write("model.py", "x = 1\n# TODO fix\n")
    out = ws.edit("model.py", "# TODO fix", "# fixed")
    assert ws.read("model.py").content == "x = 1\n# fixed\n"
    assert out.etag == ws.etag("model.py")


def test_edit_missing_snippet_is_actionable(ws):
    ws.write("a.txt", "hello")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.edit("a.txt", "goodbye", "x")
    assert exc.value.code == "snippet_not_found"
    assert "re-read" in str(exc.value)


def test_edit_duplicate_requires_replace_all(ws):
    ws.write("a.txt", "foo bar foo baz foo")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.edit("a.txt", "foo", "qux")
    assert exc.value.code == "snippet_ambiguous"
    assert "3" in str(exc.value)
    assert ws.read("a.txt").content == "foo bar foo baz foo"

    ws.edit("a.txt", "foo", "qux", replace_all=True)
    assert ws.read("a.txt").content == "qux bar qux baz qux"


def test_max_file_size_enforced(tmp_path):
    ws = AgentWorkspace(tmp_path / "ws", max_file_bytes=8)
    ws.write("ok.txt", "12345678")
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.write("big.txt", "123456789")
    assert exc.value.code == "file_too_large"
    assert not (ws.root / "big.txt").exists()


def test_atomic_write_content_and_no_temp_leftovers(ws):
    ws.write("deep/nested/scene.json", '{"a": 1}')
    on_disk = (ws.root / "deep" / "nested" / "scene.json").read_text()
    assert on_disk == '{"a": 1}'
    leftovers = [p for p in ws.root.rglob("*") if p.name.endswith(".tmp")]
    assert leftovers == []
    # Overwrite keeps the same invariants.
    ws.write("deep/nested/scene.json", '{"a": 2}')
    assert (ws.root / "deep" / "nested" / "scene.json").read_text() == '{"a": 2}'
    assert [p for p in ws.root.rglob("*") if p.name.endswith(".tmp")] == []


def test_list_files(ws):
    ws.write("b/one.txt", "1")
    ws.write("a.txt", "22")
    ws.write(".kynix_cache/render.png", "x")  # cache is hidden from listings
    listing = ws.list_files()
    paths = [f["path"] for f in listing]
    assert paths == ["a.txt", "b/one.txt"]
    assert listing[0]["size_bytes"] == 2
    assert listing[0]["etag"] == etag_for(b"22")
    sub = ws.list_files("b")
    assert [f["path"] for f in sub] == ["b/one.txt"]


def test_read_missing_file(ws):
    with pytest.raises(AgentWorkspaceError) as exc:
        ws.read("nope.txt")
    assert exc.value.code == "not_found"
    assert exc.value.as_dict()["code"] == "not_found"
