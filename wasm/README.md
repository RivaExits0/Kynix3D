# kynix3d-wasm

WebAssembly bindings for Kynix3D. Build the npm package with `npm run build` (requires `wasm-pack`).

The API is JSON-first so it can be called directly from JavaScript:

```js
import init, { build_mesh, export_mesh_json } from "kynix3d-wasm";
await init();
const mesh = build_mesh(JSON.stringify({ primitive: "box", size: [10, 20, 5] }));
const payload = export_mesh_json(mesh, "3mf");
```

Supported primitive specs are `box`/`cube`, `cylinder`, `sphere`, and `cone`. Supported format names follow the core exporter (`stl`, `obj`, `glb`, `ply`, `step`, `3mf`, and `usdz`). `export_mesh_json` returns a stable JSON payload containing the requested format and serialized mesh, suitable for a browser Blob/download adapter or a native export bridge.
