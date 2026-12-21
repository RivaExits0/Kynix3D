# Kynix3D Agent Setup

Set up Kynix3D for use with AI coding agents (Claude Code, Cursor, Codex, etc.).

## 1. Build Kynix3D

```bash
git clone https://github.com/RivaExits0/Kynix3D.git
cd Kynix3D
cargo build --release
```

The release binaries are at:
- `target/release/kynix3d` — CLI
- `target/release/kynix3d-mcp` — MCP server (stdio JSON-RPC)

## 2. MCP server configuration

Add to your MCP client config (e.g. Claude Code `~/.opencode/mcp.json` or Cursor MCP settings):

```json
{
  "mcpServers": {
    "kynix3d": {
      "command": "/path/to/Kynix3D/target/release/kynix3d-mcp"
    }
  }
}
```

## 3. Verify the installation

```bash
# Test CLI
./target/release/kynix3d create test_part --backend mesh
cd test_part
./target/release/kynix3d add box --name body --size 40 20 10
./target/release/kynix3d add cylinder --name hole --radius 3 --height 25 --at 0 0 -5
./target/release/kynix3d subtract body hole
./target/release/kynix3d check --strict
./target/release/kynix3d export -o test_part.stl
./target/release/kynix3d screenshot -o preview.png --view iso --ssao

# Test MCP server
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"kynix_pipe","arguments":{"pipe":{"op":{"Primitive":{"kind":"box","params":{"size":{"Arr":[{"Num":40},{"Num":20},{"Num":10}]}}}},"next":null}}}}' \
  | ./target/release/kynix3d-mcp
```

## 4. Sculta-Pipe examples

```bash
# Flange with holes
./target/release/kynix3d pipe 'box(4,2,0.4) | cut(cyl(0.5,1), at=[(-1.4,-0.5,0)]) | cut(cyl(0.5,1), at=[(1.4,-0.5,0)]) | chamfer(distance=0.2, angle=30)'

# Beveled enclosure
./target/release/kynix3d pipe 'box(60,40,30) | shell(thickness=2.0) | bevel(radius=2.0, angle=30, segments=3)'

# Threaded pipe
./target/release/kynix3d pipe 'pipe(outer_radius=10, inner_radius=8, height=20) | thread(radius=10, height=20, pitch=2.0)'

# Linear pattern
./target/release/kynix3d pipe 'polygon(points=[[0,0],[10,0],[10,10],[0,10]]) | pattern_linear(count=3, spacing=15, direction=[1,0,0])'
```

## 5. Troubleshooting

- **Boolean fails in strict mode**: The result is not watertight. Try `strict=false` or simplify the tool shape.
- **Empty mesh output**: Check that primitive parameters are valid (all dimensions > 0).
- **Winding issues**: Run `kynix3d check` to validate; most winding problems are auto-fixed.

## 6. More documentation

- `AGENTS.md` — full agent guide
- `SKILL.md` — agent skill instructions
- `README.md` — project overview
- `grammar/sculta_pipe.gbnf` — GBNF grammar for constrained decoding
- `llms.txt` — machine-readable index
