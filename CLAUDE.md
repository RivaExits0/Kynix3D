# Claude Code

@AGENTS.md

Read and follow `AGENTS.md` in full before doing any Doichi3D modeling work
in this repo — it is the authoritative usage guide for agents (golden loop,
CLI, inspection flags, backends, exit codes, pitfalls, examples).

Non-negotiable core loop: edit `model.py` → `doichi3d render`/`views` →
**open and look at the PNG** → `doichi3d validate` → fix → repeat → export.
Re-render and inspect after every meaningful change; never trust code or
exit codes alone. Units are mm, primitives are origin-centered, parts are
named. If `AGENTS.md` and the code disagree, trust `doichi3d --help` and
`src/doichi3d/`.
