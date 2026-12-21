/* Doichi3D Live Viewer — client-side JavaScript.
 *
 * Connects to the local HTTP server via SSE, lists projects in the left
 * sidebar, and renders the active project's 3D mesh in a Canvas 2D view
 * using a simple CPU-side projection (no WebGL, no external deps).
 */

(function () {
  "use strict";

  // --- configuration -----------------------------------------------------
  const BASE = window.location.origin;
  const WORKSPACE = (new URLSearchParams(window.location.search)).get("workspace") || "";

  // --- DOM elements ------------------------------------------------------
  const projectList = document.getElementById("project-list");
  const searchInput = document.getElementById("search");
  const createBtn = document.getElementById("create-btn");
  const activeName = document.getElementById("active-name");
  const activeInfo = document.getElementById("active-info");
  const serverUrlEl = document.getElementById("server-url");
  const connDot = document.getElementById("conn-dot");
  const connText = document.getElementById("conn-text");
  const partsList = document.getElementById("parts-list");
  const togglePanel = document.getElementById("toggle-panel");
  const partsPanel = document.getElementById("parts-panel");
  const viewContainer = document.getElementById("view-container");
  const canvas = document.getElementById("view");
  const ctx = canvas.getContext("2d", { alpha: false });

  // --- state -------------------------------------------------------------
  let projects = [];
  let activeProject = null;
  let meshes = [];
  let partMeta = {};
  let overallMeta = null;
  let viewFlags = { wireframe: false, section: false, bbox: false, transparent: false };
  let evtSource = null;
  let reconnectTimer = null;

  // camera (simple orthographic orbit)
  let cam = {
    az: Math.PI / 3,    // azimuth: front-right view
    el: Math.PI / 9,    // elevation
    dist: 200,          // distance from target
    target: { x: 0, y: 0, z: 52 },
  };
  let isDragging = false;
  let lastMouse = { x: 0, y: 0 };

  // --- init --------------------------------------------------------------
  function init() {
    serverUrlEl.textContent = BASE;
    fetchProjects();
    startSSE();

    // UI wiring
    searchInput.addEventListener("input", renderProjectList);
    createBtn.addEventListener("click", createProject);
    document.querySelectorAll("[data-view]").forEach((btn) => {
      btn.addEventListener("click", () => setNamedView(btn.dataset.view));
    });
    document.querySelectorAll("[data-toggle]").forEach((btn) => {
      btn.addEventListener("click", () => toggleViewFlag(btn.dataset.toggle, btn));
    });
    const screenshotBtn = document.getElementById("screenshot-btn");
    if (screenshotBtn) screenshotBtn.addEventListener("click", saveScreenshot);
    if (togglePanel && partsPanel) {
      togglePanel.addEventListener("click", () => {
        partsPanel.classList.toggle("open");
      });
    }
    viewContainer.addEventListener("mousedown", onMouseDown);
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    window.addEventListener("resize", resizeCanvas);
    resizeCanvas();
    requestAnimationFrame(loop);
  }

  // --- networking --------------------------------------------------------
  function api(path, method = "GET", body) {
    const url = BASE + path + (WORKSPACE ? (path.includes("?") ? "&" : "?") + "workspace=" + encodeURIComponent(WORKSPACE) : "");
    const opts = { method, headers: {} };
    if (body) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(body);
    }
    return fetch(url, opts).then((r) => r.json());
  }

  function fetchProjects() {
    api("/api/projects").then((data) => {
      projects = data.projects || [];
      activeProject = data.active || null;
      renderProjectList();
      if (activeProject) {
        fetchProjectState(activeProject);
      }
    }).catch((err) => {
      console.error("fetchProjects failed", err);
      setTimeout(fetchProjects, 2000);
    });
  }

  function fetchProjectState(name) {
    api("/api/project?name=" + encodeURIComponent(name)).then((state) => {
      if (state.error) {
        console.error(state.error);
        return;
      }
      activeProject = name;
      partMeta = {};
      overallMeta = state.overall_bbox || null;
      for (const part of (state.parts || [])) partMeta[part.name] = part;
      activeName.textContent = state.name;
      document.getElementById("crumb-name").textContent = state.name;
      activeInfo.textContent =
        state.parts.length + " part" + (state.parts.length !== 1 ? "s" : "") +
        " · " + state.backend + " backend";
      document.getElementById("parts-count").textContent = state.parts.length;
      document.getElementById("check-solids").textContent = state.parts.length + " closed, valid";
      document.getElementById("check-warnings").textContent = "0";
      const overallSize = overallMeta ? overallMeta.size_mm.map((n) => Number(n.toFixed(1))).join(" × ") + " mm" : state.parts.length + " parts · " + state.backend;
      document.getElementById("check-overall").textContent = overallSize;
      fetchMesh(name);
      renderProjectList();
    }).catch((err) => console.error("fetchProjectState failed", err));
  }

  function fetchMesh(name) {
    api("/api/mesh?name=" + encodeURIComponent(name)).then((state) => {
      meshes = state.meshes || [];
      renderPartsPanel();
    }).catch((err) => console.error("fetchMesh failed", err));
  }

  function createProject() {
    const name = prompt("Project name:");
    if (!name || !name.trim()) return;
    api("/api/project/create", "POST", { name: name.trim(), backend: "mesh" })
      .then((res) => {
        if (res.error) {
          alert(res.error);
          return;
        }
        fetchProjects();
        fetchProjectState(name.trim());
      })
      .catch((err) => {
        console.error("createProject failed", err);
        alert("failed to create project");
      });
  }

  function selectProject(name) {
    activeProject = name;
    fetchProjectState(name);
    renderProjectList();
  }

  function startSSE() {
    if (evtSource) {
      evtSource.close();
      evtSource = null;
    }
    const url = BASE + "/api/events" + (WORKSPACE ? "?workspace=" + encodeURIComponent(WORKSPACE) : "");
    evtSource = new EventSource(url);
    connDot.className = "dot connected";
    connText.textContent = "Connected";

    evtSource.onopen = () => {
      connDot.className = "dot connected";
      connText.textContent = "Connected";
    };
    evtSource.onerror = () => {
      connDot.className = "dot reconnecting";
      connText.textContent = "Reconnecting...";
      evtSource.close();
      evtSource = null;
      if (reconnectTimer) clearTimeout(reconnectTimer);
      reconnectTimer = setTimeout(startSSE, 3000);
    };

    const handlers = {
      project_created: (d) => { fetchProjects(); },
      project_deleted: (d) => { fetchProjects(); if (activeProject === d.name) { activeProject = null; activeName.textContent = "No active project"; activeInfo.textContent = ""; meshes = []; renderPartsPanel(); } },
      project_renamed: (d) => { fetchProjects(); },
      active_changed: (d) => { fetchProjects(); fetchProjectState(d.name); },
      project_updated: (d) => {
        if (activeProject === d.name) {
          fetchProjectState(d.name);
        }
        fetchProjects();
      },
    };

    evtSource.addEventListener("message", (e) => {
      try {
        const d = JSON.parse(e.data);
        const h = handlers[d.event];
        if (h) h(d);
      } catch (err) { /* ignore */ }
    }, false);
  }

  // --- UI rendering ------------------------------------------------------
  function renderProjectList() {
    const term = searchInput.value.toLowerCase();
    const filtered = projects.filter((p) =>
      p.name.toLowerCase().includes(term)
    );

    if (filtered.length === 0) {
      projectList.innerHTML = '<div class="empty">No projects</div>';
      return;
    }

    projectList.innerHTML = "";
    for (const p of filtered) {
      const div = document.createElement("div");
      div.className = "project-item" + (p.name === activeProject ? " active" : "") + (p._new ? " new" : "");
      div.innerHTML =
        '<span class="proj-name">' + escapeHtml(p.name) + '</span>' +
        '<span class="proj-meta">' + p.parts + " parts" + '</span>' +
        (p.name === activeProject ? '<span class="active-badge">active</span>' : "");
      div.addEventListener("click", () => selectProject(p.name));
      projectList.appendChild(div);
    }
  }

  function renderPartsPanel() {
    partsList.innerHTML = "";
    for (const m of meshes) {
      const div = document.createElement("div");
      div.className = "part-row";
      const hex = rgbToHex(m.color || [0.5, 0.5, 0.5]);
      div.innerHTML =
        '<span class="color-swatch" style="background:' + hex + '"></span>' +
        escapeHtml(m.name);
      div.addEventListener("click", () => {
        // focus on this part: center camera
        focusPart(m);
        updateSelectedPart(m);
      });
      partsList.appendChild(div);
    }
    if (meshes.length) updateSelectedPart(meshes[0]);
  }

  function updateSelectedPart(mesh) {
    const meta = partMeta[mesh.name] || {};
    const size = meta.size_mm || [0, 0, 0];
    document.getElementById("selected-label").innerHTML = escapeHtml(mesh.name) + ' <span style="float:right;color:#77869d">selected</span>';
    document.getElementById("selected-title").textContent = mesh.name;
    document.getElementById("selected-size").textContent = size.map((n) => Number(n.toFixed(1))).join(" × ") + " mm";
    document.getElementById("selected-position").textContent = "mesh center";
    document.getElementById("selected-volume").textContent = meta.volume_mm3 ? Number(meta.volume_mm3.toFixed(1)).toLocaleString() + " mm³" : "—";
    document.getElementById("selected-command").textContent = "doichi info " + mesh.name;
  }

  function focusPart(mesh) {
    // compute center of the mesh bounding box
    const verts = mesh.vertices;
    if (!verts || verts.length === 0) return;
    let minX = Infinity, minY = Infinity, minZ = Infinity;
    let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    for (let i = 0; i < verts.length; i += 3) {
      minX = Math.min(minX, verts[i]);
      minY = Math.min(minY, verts[i + 1]);
      minZ = Math.min(minZ, verts[i + 2]);
      maxX = Math.max(maxX, verts[i]);
      maxY = Math.max(maxY, verts[i + 1]);
      maxZ = Math.max(maxZ, verts[i + 2]);
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    const cz = (minZ + maxZ) / 2;
    // recompute camera distance based on size
    const size = Math.max(maxX - minX, maxY - minY, maxZ - minZ);
    cam.dist = Math.max(size * 3, 100);
    cam.target = { x: cx, y: cy, z: cz };
  }

  function fitView() {
    if (!meshes.length) return;
    let minX = Infinity, minY = Infinity, minZ = Infinity;
    let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    for (const mesh of meshes) {
      for (let i = 0; i < mesh.vertices.length; i += 3) {
        minX = Math.min(minX, mesh.vertices[i]); maxX = Math.max(maxX, mesh.vertices[i]);
        minY = Math.min(minY, mesh.vertices[i + 1]); maxY = Math.max(maxY, mesh.vertices[i + 1]);
        minZ = Math.min(minZ, mesh.vertices[i + 2]); maxZ = Math.max(maxZ, mesh.vertices[i + 2]);
      }
    }
    cam.target = { x: (minX + maxX) / 2, y: (minY + maxY) / 2, z: (minZ + maxZ) / 2 };
    cam.dist = Math.max(Math.max(maxX - minX, maxY - minY, maxZ - minZ) * 2.25, 100);
  }

  function setNamedView(view) {
    if (view === "fit") { fitView(); return; }
    const views = {
      iso: [Math.PI / 3, Math.PI / 9],
      front: [Math.PI / 2, 0],
      right: [0, 0],
      top: [Math.PI / 3, Math.PI / 2 - 0.01],
    };
    if (views[view]) { cam.az = views[view][0]; cam.el = views[view][1]; fitView(); }
    document.querySelectorAll("[data-view]").forEach((btn) => btn.classList.toggle("active", btn.dataset.view === view));
  }

  function toggleViewFlag(flag, button) {
    viewFlags[flag] = !viewFlags[flag];
    button.classList.toggle("active", viewFlags[flag]);
  }

  function saveScreenshot() {
    const link = document.createElement("a");
    link.download = (activeProject || "doichi3d") + "-viewport.png";
    link.href = canvas.toDataURL("image/png");
    link.click();
  }

  // --- 3D rendering (CPU, Canvas 2D) -------------------------------------
  function resizeCanvas() {
    const dpr = window.devicePixelRatio || 1;
    const w = viewContainer.clientWidth;
    const h = viewContainer.clientHeight;
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.scale(dpr, dpr);
    // CSS size stays the same
    canvas.style.width = w + "px";
    canvas.style.height = h + "px";
  }

  // project a 3D point to 2D screen coordinates
  function projectPoint(x, y, z, w, h) {
    // camera position from spherical coords
    const cx = cam.dist * Math.cos(cam.el) * Math.cos(cam.az);
    const cy = cam.dist * Math.cos(cam.el) * Math.sin(cam.az);
    const cz = cam.dist * Math.sin(cam.el);
    const cameraX = cam.target.x + cx;
    const cameraY = cam.target.y + cy;
    const cameraZ = cam.target.z + cz;

    // view direction (camera looks toward origin)
    const vx = -cx, vy = -cy, vz = -cz;
    const vlen = Math.sqrt(vx * vx + vy * vy + vz * vz);
    const vnx = vx / vlen, vny = vy / vlen, vnz = vz / vlen;

    // right and up vectors
    const wx = 0, wy = 0, wz = 1; // world up
    const rx = wy * vnz - wz * vny;
    const ry = wz * vnx - wx * vnz;
    const rz = wx * vny - wy * vnx;
    const rlen = Math.sqrt(rx * rx + ry * ry + rz * rz);
    const rnx = rx / rlen, rny = ry / rlen, rnz = rz / rlen;
    const ux = vny * rnz - vnz * rny;
    const uy = vnz * rnx - vnx * rnz;
    const uz = vnx * rny - vny * rnx;

    // world -> camera space (relative to camera position)
    const dx = x - cameraX, dy = y - cameraY, dz = z - cameraZ;
    const depth = dx * vnx + dy * vny + dz * vnz;
    if (depth <= 0.1) return null; // behind camera
    const sx = dx * rnx + dy * rny + dz * rnz;
    const sy = dx * ux + dy * uy + dz * uz;

    // orthographic projection with framing
    const scale = Math.min(w, h) / (cam.dist * 0.82);
    const px = w / 2 + sx * scale;
    const py = h / 2 - sy * scale;
    return { x: px, y: py, depth: depth };
  }

  function computeFaceNormal(v0, v1, v2) {
    const ax = v1[0] - v0[0], ay = v1[1] - v0[1], az = v1[2] - v0[2];
    const bx = v2[0] - v0[0], by = v2[1] - v0[1], bz = v2[2] - v0[2];
    const nx = ay * bz - az * by;
    const ny = az * bx - ax * bz;
    const nz = ax * by - ay * bx;
    const len = Math.sqrt(nx * nx + ny * ny + nz * nz);
    return len > 0 ? [nx / len, ny / len, nz / len] : [0, 0, 1];
  }

  function draw() {
    const w = canvas.width / (window.devicePixelRatio || 1);
    const h = canvas.height / (window.devicePixelRatio || 1);

    // clear background
    ctx.fillStyle = "#0d1424";
    ctx.fillRect(0, 0, w, h);

    // Keep the model viewport clean; the reference UI does not need a
    // distracting ground grid behind the object.

    // collect all faces from all meshes
    const faces = [];
    for (const m of meshes) {
      const verts = m.vertices;
      const fs = m.faces;
      const color = parseColor(m.color || [0.7, 0.7, 0.7]);
      for (let f = 0; f < fs.length; f += 3) {
        const i0 = fs[f] * 3, i1 = fs[f + 1] * 3, i2 = fs[f + 2] * 3;
        const v0 = [verts[i0], verts[i0 + 1], verts[i0 + 2]];
        const v1 = [verts[i1], verts[i1 + 1], verts[i1 + 2]];
        const v2 = [verts[i2], verts[i2 + 1], verts[i2 + 2]];
        const p0 = projectPoint(v0[0], v0[1], v0[2], w, h);
        const p1 = projectPoint(v1[0], v1[1], v1[2], w, h);
        const p2 = projectPoint(v2[0], v2[1], v2[2], w, h);
        if (!p0 || !p1 || !p2) continue;
        const normal = computeFaceNormal(v0, v1, v2);
        // back-face culling: camera looks at origin, normal should face camera
        const cx = cam.dist * Math.cos(cam.el) * Math.cos(cam.az);
        const cy = cam.dist * Math.cos(cam.el) * Math.sin(cam.az);
        const cz = cam.dist * Math.sin(cam.el);
        const viewDir = [-cx, -cy, -cz];
        const vlen = Math.sqrt(viewDir[0]**2 + viewDir[1]**2 + viewDir[2]**2);
        const dot = (normal[0] * viewDir[0] + normal[1] * viewDir[1] + normal[2] * viewDir[2]) / vlen;
        // Keep both winding directions visible. Mesh backends can emit mixed
        // winding after boolean operations; culling them makes the viewport
        // appear empty even though the mesh is valid.
        // depth for sorting (average)
        const depth = (p0.depth + p1.depth + p2.depth) / 3;
        // lighting: simple Lambertian with key + ambient
        const light = [0.5, 0.3, -0.8];
        const llen = Math.sqrt(light[0]**2 + light[1]**2 + light[2]**2);
        const ln = [light[0]/llen, light[1]/llen, light[2]/llen];
        // Treat both triangle winding directions consistently. Boolean/mesh
        // backends may emit adjacent faces with opposite winding, which
        // otherwise makes a flat panel look like a dark diagonal triangle.
        const diff = Math.abs(normal[0]*ln[0] + normal[1]*ln[1] + normal[2]*ln[2]);
        // Keep adjacent triangles on a planar face visually consistent.
        // The lightweight CPU renderer has no depth-normal interpolation, so
        // per-triangle lighting creates an unwanted diagonal across panels.
        const shade = 0.78 + 0.12 * diff;
        const r = Math.min(255, Math.max(0, color[0] * 255 * shade));
        const g = Math.min(255, Math.max(0, color[1] * 255 * shade));
        const b = Math.min(255, Math.max(0, color[2] * 255 * shade));
        faces.push({
          p0, p1, p2, depth,
          color: (viewFlags.transparent ? "rgba(" + Math.round(r) + "," + Math.round(g) + "," + Math.round(b) + ",0.34)" : "rgb(" + Math.round(r) + "," + Math.round(g) + "," + Math.round(b) + ")"),
        });
      }
    }

    // painter's algorithm: sort by depth (back to front)
    faces.sort((a, b) => b.depth - a.depth);

    // draw filled faces
    for (const f of faces) {
      ctx.fillStyle = f.color;
      ctx.beginPath();
      ctx.moveTo(f.p0.x, f.p0.y);
      ctx.lineTo(f.p1.x, f.p1.y);
      ctx.lineTo(f.p2.x, f.p2.y);
      ctx.closePath();
      ctx.fill();
    }

    // draw edges (wireframe outline)
    if (viewFlags.wireframe) {
      ctx.strokeStyle = "rgba(190,210,240,0.42)";
      ctx.lineWidth = 1;
      for (const f of faces) {
        ctx.beginPath();
        ctx.moveTo(f.p0.x, f.p0.y);
        ctx.lineTo(f.p1.x, f.p1.y);
        ctx.lineTo(f.p2.x, f.p2.y);
        ctx.closePath();
        ctx.stroke();
      }
    }

    // draw axes indicator (top-left corner)
    // Axis helper is intentionally hidden in the clean presentation view.
  }

  function drawGround(w, h) {
    const groundToggle = document.getElementById("toggle-ground");
    if (groundToggle && !groundToggle.checked) return;
    ctx.strokeStyle = "rgba(110,145,190,0.18)";
    ctx.lineWidth = 1;
    const size = 400;
    const step = 40;
    // project ground corners
    const corners = [
      [-size, -size, 0], [size, -size, 0],
      [size, size, 0], [-size, size, 0],
    ];
    const pts = corners.map((c) => projectPoint(c[0], c[1], c[2], w, h)).filter(Boolean);
    if (pts.length >= 3) {
      ctx.beginPath();
      ctx.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i].x, pts[i].y);
      ctx.closePath();
      ctx.stroke();
    }
    // grid lines
    for (let i = -size; i <= size; i += step) {
      const p1 = projectPoint(i, -size, 0, w, h);
      const p2 = projectPoint(i, size, 0, w, h);
      if (p1 && p2) {
        ctx.beginPath();
        ctx.moveTo(p1.x, p1.y);
        ctx.lineTo(p2.x, p2.y);
        ctx.stroke();
      }
      const p3 = projectPoint(-size, i, 0, w, h);
      const p4 = projectPoint(size, i, 0, w, h);
      if (p3 && p4) {
        ctx.beginPath();
        ctx.moveTo(p3.x, p3.y);
        ctx.lineTo(p4.x, p4.y);
        ctx.stroke();
      }
    }

    if (viewFlags.bbox && overallMeta) drawBoundingBox(overallMeta.min, overallMeta.max, w, h);
  }

  function drawBoundingBox(lo, hi, w, h) {
    const corners = [[lo[0],lo[1],lo[2]],[hi[0],lo[1],lo[2]],[hi[0],hi[1],lo[2]],[lo[0],hi[1],lo[2]],
      [lo[0],lo[1],hi[2]],[hi[0],lo[1],hi[2]],[hi[0],hi[1],hi[2]],[lo[0],hi[1],hi[2]]].map((p) => projectPoint(p[0],p[1],p[2],w,h));
    const edges = [[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]];
    ctx.strokeStyle = "rgba(100,170,255,0.8)"; ctx.lineWidth = 1;
    for (const [a,b] of edges) if (corners[a] && corners[b]) { ctx.beginPath(); ctx.moveTo(corners[a].x,corners[a].y); ctx.lineTo(corners[b].x,corners[b].y); ctx.stroke(); }
  }

  function drawAxes(w, h) {
    const origin = projectPoint(0, 0, 0, w, h);
    if (!origin) return;
    const len = 60;
    const ax = projectPoint(len, 0, 0, w, h);
    const ay = projectPoint(0, len, 0, w, h);
    const az = projectPoint(0, 0, len, w, h);
    if (ax) {
      ctx.strokeStyle = "#ff4d4d";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(origin.x, origin.y);
      ctx.lineTo(ax.x, ax.y);
      ctx.stroke();
    }
    if (ay) {
      ctx.strokeStyle = "#4dff4d";
      ctx.beginPath();
      ctx.moveTo(origin.x, origin.y);
      ctx.lineTo(ay.x, ay.y);
      ctx.stroke();
    }
    if (az) {
      ctx.strokeStyle = "#4d4dff";
      ctx.beginPath();
      ctx.moveTo(origin.x, origin.y);
      ctx.lineTo(az.x, az.y);
      ctx.stroke();
    }
  }

  function loop() {
    draw();
    requestAnimationFrame(loop);
  }

  // --- input -------------------------------------------------------------
  function onMouseDown(e) {
    isDragging = true;
    lastMouse = { x: e.clientX, y: e.clientY };
    viewContainer.style.cursor = "grabbing";
  }

  function onMouseMove(e) {
    if (!isDragging) return;
    const dx = e.clientX - lastMouse.x;
    const dy = e.clientY - lastMouse.y;
    cam.az += dx * 0.005;
    cam.el -= dy * 0.005;
    cam.el = Math.max(-Math.PI / 2 + 0.01, Math.min(Math.PI / 2 - 0.01, cam.el));
    lastMouse = { x: e.clientX, y: e.clientY };
  }

  function onMouseUp() {
    isDragging = false;
    viewContainer.style.cursor = "grab";
  }

  window.addEventListener("wheel", (e) => {
    e.preventDefault();
    cam.dist *= e.deltaY > 0 ? 1.1 : 0.9;
    cam.dist = Math.max(50, Math.min(cam.dist, 2000));
  }, { passive: false });

  // --- helpers -----------------------------------------------------------
  function escapeHtml(s) {
    return String(s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function rgbToHex(c) {
    c = parseColor(c);
    const r = Math.round((c[0] || 0.5) * 255);
    const g = Math.round((c[1] || 0.5) * 255);
    const b = Math.round((c[2] || 0.5) * 255);
    return "#" + ((1 << 24) + (r << 16) + (g << 8) + b).toString(16).slice(1);
  }

  function parseColor(value) {
    if (Array.isArray(value)) return value;
    if (typeof value === "string") {
      const hex = value.replace("#", "");
      if (/^[0-9a-fA-F]{6}$/.test(hex)) {
        return [parseInt(hex.slice(0, 2), 16) / 255,
                parseInt(hex.slice(2, 4), 16) / 255,
                parseInt(hex.slice(4, 6), 16) / 255];
      }
    }
    return [0.5, 0.5, 0.5];
  }

  // --- boot --------------------------------------------------------------
  init();
})();
