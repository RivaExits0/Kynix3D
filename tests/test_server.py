"""Viewer server pidfile/status helpers (no sockets bound)."""

import os

from kynix3d.server import _pidfile, _server_status, stop_server


def test_status_without_pidfile_is_not_running(tmp_path):
    status = _server_status(tmp_path, "127.0.0.1", 8765)
    assert status["running"] is False
    assert status["pid"] is None


def test_status_with_live_pid(tmp_path):
    _pidfile(tmp_path).write_text(f"{os.getpid()}\n8797\n127.0.0.1\n")
    status = _server_status(tmp_path, "127.0.0.1", 8765)
    assert status["running"] is True
    assert status["pid"] == os.getpid()
    assert status["port"] == 8797
    assert status["url"] == "http://127.0.0.1:8797/"


def test_stop_without_server_is_noop(tmp_path, capsys):
    assert stop_server(tmp_path) == 0
    assert "no server running" in capsys.readouterr().out
    assert not _pidfile(tmp_path).exists()


def test_stop_cleans_stale_pidfile(tmp_path, capsys):
    # PID 4194304 is beyond any sane pid_max on this platform class; even if
    # it existed, SIGTERM to a non-server pid is the documented risk of a
    # stale pidfile — use a dead pid by picking our own spawn-free range:
    _pidfile(tmp_path).write_text("999999937\n8797\n127.0.0.1\n")
    assert stop_server(tmp_path) == 0
    assert not _pidfile(tmp_path).exists()
