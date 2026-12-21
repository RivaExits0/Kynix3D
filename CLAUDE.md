# Claude Code

@AGENTS.md

Read and follow `AGENTS.md` in full before doing any Kynix3D modeling work
in this repo — it is the authoritative usage guide for agents (golden loop,
CLI, inspection flags, backends, exit codes, pitfalls, examples).

Non-negotiable core loop: create/edit (scene commands, `model.py`, or MCP tools) → render/screenshot/preview →
**open and look at the PNG** → validate/check → fix → repeat → export.
Re-render and inspect after every meaningful change; never trust code or
exit codes alone. Units are mm, primitives are origin-centered, parts are
named. If `AGENTS.md` and the code disagree, trust `kynix3d --help` and
`src/kynix3d/`.
