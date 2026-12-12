const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const SEP = navigator.userAgent.includes("Windows") ? "\\" : "/";

// ───────────── state ─────────────
const boot = await invoke("boot");
let reg = boot.registry;
const KINDS = Object.fromEntries(boot.kinds.map((k) => [k.id, k]));
const info = {};            // path -> { detection, git, size }
let current = null;         // selected workspace
const layouts = JSON.parse(localStorage.getItem("neonws.layouts") || "{}"); // ws.id -> [paths]
let panes = [];             // [{ path, entries, sel:Set, anchor }]
let focusPane = 0;
let clip = null;            // { mode: 'copy'|'cut', paths: [] }
let tabs = [];              // editor tabs
let activeTab = -1;
const S = () => reg.settings;

// ───────────── helpers ─────────────
let toastT;
function toast(msg, err = false) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.toggle("err", err);
  t.classList.add("show");
  clearTimeout(toastT);
  toastT = setTimeout(() => t.classList.remove("show"), err ? 4500 : 2200);
}
async function call(cmd, args) {
  try { return await invoke(cmd, args); } catch (e) { toast(String(e), true); throw e; }
}
const fmtSize = (b) => (b >= 1e12 ? (b / 1e12).toFixed(2) + " TB" : b >= 1e9 ? (b / 1e9).toFixed(1) + " GB" : b >= 1e6 ? (b / 1e6).toFixed(1) + " MB" : b >= 1e3 ? Math.round(b / 1e3) + " KB" : b + " B");
const fmtTime = (s) => {
  if (!s) return "";
  const d = new Date(s * 1000), now = new Date();
  return d.toDateString() === now.toDateString() ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : d.toLocaleDateString(undefined, { day: "2-digit", month: "short", year: d.getFullYear() === now.getFullYear() ? undefined : "2-digit" });
};
const ago = (s) => {
  if (!s) return "—";
  const m = (Date.now() / 1000 - s) / 60;
  return m < 60 ? Math.max(1, Math.round(m)) + " min ago" : m < 1440 ? Math.round(m / 60) + " h ago" : Math.round(m / 1440) + " d ago";
};
const baseName = (p) => p.split(/[\\/]/).filter(Boolean).pop() || p;
const parent = (p) => {
  const i = Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/"));
  if (i <= 0) return p;
  const par = p.slice(0, i);
  return /^[A-Za-z]:$/.test(par) ? par + "\\" : par;
};
const join = (a, b) => (a.endsWith("\\") || a.endsWith("/") ? a + b : a + SEP + b);
const sameP = (a, b) => a && b && a.replace(/[\\/]+$/, "").toLowerCase() === b.replace(/[\\/]+$/, "").toLowerCase();

function modal({ tag = "INPUT", title = "", body = "", value = null, ok = "OK" }) {
  return new Promise((resolve) => {
    $("modal-tag").textContent = tag;
    $("modal-title").textContent = title;
    $("modal-body").innerHTML = body;
    $("modal-input").classList.toggle("hidden", value === null);
    $("modal-input").value = value ?? "";
    $("modal-ok").textContent = ok;
    $("modal").classList.remove("hidden");
    const done = (v) => { $("modal").classList.add("hidden"); window.removeEventListener("keydown", key, true); resolve(v); };
    const key = (e) => { if (e.key === "Escape") { e.stopPropagation(); done(null); } if (e.key === "Enter") { e.stopPropagation(); done(value === null ? true : $("modal-input").value); } };
    window.addEventListener("keydown", key, true);
    $("modal-ok").onclick = () => done(value === null ? true : $("modal-input").value);
    $("modal-cancel").onclick = () => done(null);
    if (value !== null) {
      const i = $("modal-input");
      i.focus();
      const dot = i.value.lastIndexOf(".");
      i.setSelectionRange(0, dot > 0 ? dot : i.value.length);
    }
  });
}

// ───────────── icons ─────────────
const GLYPH = {
  unity: '<path class="g" d="M16 6l9 5v10l-9 5-9-5V11z M16 6v10m0 0l9-5m-9 5l-9-5m9 5v10"/>',
  unreal: '<circle class="g" cx="16" cy="16" r="9"/><path class="g" d="M12 11v7a4 4 0 008 0v-7"/>',
  godot: '<path class="g" d="M8 13l3-5h10l3 5v7c0 3-3 5-8 5s-8-2-8-5z"/><circle class="g" cx="12.5" cy="17" r="1.6"/><circle class="g" cx="19.5" cy="17" r="1.6"/>',
  comfy: '<circle class="g" cx="9" cy="10" r="2.5"/><circle class="g" cx="23" cy="10" r="2.5"/><circle class="g" cx="16" cy="23" r="2.5"/><path class="g" d="M11 11.5l3.5 9.5M21 11.5l-3.5 9.5M11.5 10h9"/>',
  ml: '<path class="g" d="M6 24l6-8 5 4 9-12"/><circle class="g" cx="12" cy="16" r="1.5"/><circle class="g" cx="17" cy="20" r="1.5"/><circle class="g" cx="26" cy="8" r="1.5"/>',
  ai: '<path class="g" d="M16 5l2.5 8.5L27 16l-8.5 2.5L16 27l-2.5-8.5L5 16l8.5-2.5z"/>',
  tauri: '<circle class="g" cx="12" cy="13" r="4"/><circle class="g" cx="20" cy="19" r="4"/><path class="g" d="M8 22a9 9 0 0010 4M24 10a9 9 0 00-10-4"/>',
  node: '<path class="g" d="M16 5l9.5 5.5v11L16 27l-9.5-5.5v-11z"/><text x="16" y="16.5" font-size="8">JS</text>',
  rust: '<circle class="g" cx="16" cy="16" r="8"/><circle class="g" cx="16" cy="16" r="3"/><path class="g" d="M16 5v3M16 24v3M5 16h3M24 16h3M8.5 8.5l2 2M21.5 21.5l2 2M8.5 23.5l2-2M21.5 10.5l2-2"/>',
  python: '<path class="g" d="M16 6c-5 0-5 2-5 4v3h6M16 26c5 0 5-2 5-4v-3h-6M11 13H8c-2 0-2 3-2 3s0 4 2 4h3m10-7h3c2 0 2 3 2 3s0 4-2 4h-3"/>',
  dotnet: '<text x="16" y="16.5" font-size="9">.NET</text>',
  go: '<text x="16" y="16.5" font-size="11">GO</text>',
  jvm: '<path class="g" d="M9 13h13v6a6 6 0 01-6 6h-1a6 6 0 01-6-6zM22 15h2a2 2 0 010 4h-2M13 6c0 2 2 2 2 4M17 6c0 2 2 2 2 4"/>',
  xcode: '<path class="g" d="M9 24l9-13M14 8l9 3-3 4M7 25l3 1"/>',
  web: '<circle class="g" cx="16" cy="16" r="9"/><path class="g" d="M7 16h18M16 7c3 3 3 15 0 18M16 7c-3 3-3 15 0 18"/>',
  blender: '<circle class="g" cx="18" cy="17" r="6"/><circle class="g" cx="18" cy="17" r="2"/><path class="g" d="M5 15l9-5M7 20l6-4"/>',
  daw: '<path class="g" d="M5 16h3l2-6 3 12 3-15 3 18 3-12 2 3h3"/>',
  notes: '<path class="g" d="M10 6h10l4 4v16H10zM20 6v4h4M13 15h8M13 19h8M13 23h5"/>',
  git: '<circle class="g" cx="11" cy="9" r="2.5"/><circle class="g" cx="11" cy="23" r="2.5"/><circle class="g" cx="22" cy="13" r="2.5"/><path class="g" d="M11 11.5v9M22 15.5c0 4-11 2-11 5"/>',
  docs: '<path class="g" d="M10 6h9l5 5v15H10zM19 6v5h5M13 16h8M13 20h8"/>',
  folder: '<path class="g" d="M6 10h8l2 2h10v12H6z"/>',
};
function kindIcon(kind, size = "") {
  const k = kind || KINDS.folder;
  return `<svg class="icon k-${k.color} ${size}" viewBox="0 0 32 32"><rect class="bg" x="1.5" y="1.5" width="29" height="29" rx="6"/>${GLYPH[k.icon] || GLYPH.folder}</svg>`;
}
const EXT_GROUP = [
  [/^(rs|js|ts|tsx|jsx|py|cs|cpp|c|h|hpp|go|java|kt|rb|php|swift|lua|gd|shader|hlsl|glsl|vue|svelte|sh|ps1|bat|cmd)$/, "#00f0ff", "code"],
  [/^(json|toml|yaml|yml|xml|ini|cfg|conf|env|lock|asmdef|meta|uproject|godot|csproj|sln)$/, "#a77bff", "conf"],
  [/^(md|txt|rtf|log|csv)$/, "#d8f6ff", "text"],
  [/^(png|jpg|jpeg|gif|bmp|webp|svg|ico|tga|psd|exr|hdr|tif|tiff)$/, "#ffd23f", "image"],
  [/^(mp3|wav|flac|ogg|m4a|aiff|als|flp)$/, "#b66bff", "audio"],
  [/^(mp4|mkv|mov|webm|avi)$/, "#ff7a3d", "video"],
  [/^(zip|7z|rar|tar|gz|unitypackage|pak)$/, "#d9a066", "archive"],
  [/^(pdf|docx|doc|pptx|xlsx)$/, "#7cff6b", "doc"],
  [/^(blend|fbx|obj|gltf|glb|unity|prefab|asset|mat|uasset|umap|tscn|tres)$/, "#ff2bd6", "3d"],
];
function fileIcon(e) {
  if (e.is_dir) return `<svg class="fi" viewBox="0 0 16 16"><path d="M1.5 4h5l1.5 1.5h6.5v8h-13z" fill="${e.noise ? "#3a4652" : "rgba(0,240,255,.14)"}" stroke="${e.noise ? "#7d97a3" : "#00f0ff"}" stroke-width="1.1"/></svg>`;
  const g = EXT_GROUP.find(([re]) => re.test(e.ext));
  const c = g ? g[1] : "#7d97a3";
  return `<svg class="fi" viewBox="0 0 16 16"><path d="M3.5 1.5h6l3 3v10h-9z" fill="none" stroke="${c}" stroke-width="1.1"/><path d="M9.5 1.5v3h3" fill="none" stroke="${c}" stroke-width="1.1"/></svg>`;
}
const isImage = (ext) => /^(png|jpg|jpeg|gif|bmp|webp|svg|ico)$/.test(ext);
const isText = (ext) => !/^(png|jpg|jpeg|gif|bmp|webp|ico|tga|psd|exr|hdr|tif|tiff|mp3|wav|flac|ogg|m4a|mp4|mkv|mov|webm|avi|zip|7z|rar|gz|pdf|docx|doc|pptx|xlsx|exe|dll|so|dylib|blend|fbx|uasset|umap|unitypackage|pak|bin|safetensors|ckpt|pt|gguf|onnx|als|flp)$/.test(ext);

// ───────────── rail ─────────────
async function detectAll() {
  await Promise.all(reg.workspaces.map(async (w) => {
    if (!info[w.path]) info[w.path] = await invoke("workspace_info", { path: w.path }).catch(() => null);
  }));
}
function renderRail() {
  const q = $("search").value.trim().toLowerCase();
  const list = reg.workspaces.filter((w) => !q || w.name.toLowerCase().includes(q) || w.path.toLowerCase().includes(q) || (info[w.path]?.detection.primary.name || "").toLowerCase().includes(q) || w.tags.some((t) => t.toLowerCase().includes(q)));
  const groups = new Map();
  const pinned = list.filter((w) => w.pinned);
  if (pinned.length) groups.set("★ Pinned", { kind: { color: "amber" }, items: pinned });
  for (const w of list.filter((w) => !w.pinned).sort((a, b) => a.name.localeCompare(b.name))) {
    const k = info[w.path]?.detection.primary || KINDS.folder;
    if (!groups.has(k.name)) groups.set(k.name, { kind: k, items: [] });
    groups.get(k.name).items.push(w);
  }
  let html = "";
  for (const [name, g] of groups) {
    html += `<div class="group k-${g.kind.color}"><i></i>${esc(name)}</div>`;
    for (const w of g.items) {
      const d = info[w.path]?.detection;
      const k = d?.primary || KINDS.folder;
      html += `<div class="wsi k-${k.color} ${current?.id === w.id ? "on" : ""}" data-id="${w.id}" title="${esc(w.path)}">
        <div class="ic">${kindIcon(k)}</div>
        <div style="min-width:0"><div class="nm">${esc(w.name)}${w.pinned ? '<span class="star">★</span>' : ""}</div><div class="pt">${esc(w.path)}</div></div>
        <div class="bd">${(d?.badges || []).slice(0, 4).map((b) => `<span class="k-${b.color}" title="${esc(b.name)}"></span>`).join("")}</div></div>`;
    }
  }
  $("rail").innerHTML = html || `<div class="empty">${reg.workspaces.length ? "No matches" : "No workspaces yet"}</div>`;
  $("rail").querySelectorAll(".wsi").forEach((el) => {
    el.onclick = () => select(reg.workspaces.find((w) => w.id === el.dataset.id));
    el.oncontextmenu = (e) => { e.preventDefault(); const w = reg.workspaces.find((x) => x.id === el.dataset.id); railMenu(e, w); };
  });
}
$("search").oninput = renderRail;

function railMenu(e, w) {
  showMenu(e, [
    ["Open", () => select(w)],
    [w.pinned ? "Unpin" : "Pin to top", () => call("update_workspace", { ws: { ...w, pinned: !w.pinned } })],
    ["Rename…", async () => { const n = await modal({ tag: "RENAME", title: w.name, value: w.name }); if (n) call("update_workspace", { ws: { ...w, name: n } }); }],
    ["Show in file manager", () => call("reveal", { path: w.path })],
    ["Open in VS Code", () => call("open_vscode", { path: w.path })],
    ["Open terminal here", () => call("open_terminal", { dir: w.path, cmd: null })],
    null,
    ["Remove from NEONWORKSPACE", async () => { if (await modal({ tag: "REMOVE", title: w.name, body: `<p class="dim">Removes it from the list. <b>The folder and its files are not touched.</b></p>`, ok: "Remove" })) call("remove_workspace", { id: w.id }); }, "danger"],
  ]);
}

// ───────────── workspace view ─────────────
async function select(w, focusPath) {
  if (!w) return;
  if (current) layouts[current.id] = panes.map((p) => p.path);
  current = w;
  localStorage.setItem("neonws.layouts", JSON.stringify(layouts));
  localStorage.setItem("neonws.last", w.id);
  $("welcome").classList.add("hidden");
  $("ws").classList.remove("hidden");
  renderRail();
  info[w.path] = info[w.path] || (await invoke("workspace_info", { path: w.path }).catch(() => null));
  renderCard();
  const saved = (layouts[w.id] || []).filter(Boolean);
  panes = (saved.length ? saved : [w.path]).map((p) => ({ path: p, entries: [], sel: new Set(), anchor: null }));
  if (focusPath && !panes.some((p) => sameP(p.path, focusPath))) panes[0].path = focusPath;
  focusPane = 0;
  await refreshAll();
  loadSize(w);
}

function renderCard() {
  const w = current, i = info[w.path], d = i?.detection, k = d?.primary || KINDS.folder;
  $("ws-icon").innerHTML = kindIcon(k);
  $("ws-name").textContent = w.name;
  $("ws-path").textContent = w.path;
  $("ws-pin").classList.toggle("on", w.pinned);
  $("ws-kinds").innerHTML = [k, ...(d?.badges || [])].map((b, n) => `<span class="chip k-${b.color} ${n ? "" : "primary"}">${esc(b.name)}</span>`).join("") + w.tags.map((t) => `<span class="chip k-grey">#${esc(t)}</span>`).join("");
  const facts = (d?.facts || []).map((f) => `<span class="fact"><span>${esc(f.label)}</span><b>${esc(f.value)}</b></span>`);
  if (i?.git) {
    const g = i.git;
    facts.unshift(`<span class="fact git k-red" title="${esc(g.last_commit)} · ${esc(g.last_when)}"><span>⎇</span><b>${esc(g.branch)}</b>${g.ahead ? `<span class="warn">↑${g.ahead}</span>` : ""}${g.behind ? `<span class="warn">↓${g.behind}</span>` : ""}<span class="${g.changed ? "bad" : ""}">● ${g.changed} changed</span>${g.untracked ? `<span>+${g.untracked} new</span>` : ""}</span>`);
    if (g.last_commit) facts.push(`<span class="fact"><span>Last commit</span><b>${esc(g.last_commit.slice(0, 48))}</b><span>${esc(g.last_when)}</span></span>`);
  }
  facts.push(`<span class="fact" id="size-fact"><span>Size</span><b>${i?.size ? fmtSize(i.size.total) : "measuring…"}</b>${i?.size?.noise ? `<span class="warn">${fmtSize(i.size.noise)} build/cache</span>` : ""}${i?.size ? `<span>· ${i.size.files.toLocaleString()} files · active ${ago(i.size.last_modified)}</span>` : ""}</span>`);
  $("ws-facts").innerHTML = facts.join("");
  $("ws-actions").innerHTML = (d?.actions || []).map((a, n) => `<button class="btn sm" data-a="${n}">${esc(a.label)}</button>`).join("");
  $("ws-actions").querySelectorAll("[data-a]").forEach((b) => (b.onclick = () => runAction(d.actions[+b.dataset.a])));
  $("ws-pins").innerHTML = d?.pinned?.length ? `<span class="lbl">QUICK</span>` + d.pinned.map((p) => `<button class="pin" data-p="${esc(p)}" title="Open in the focused pane (Shift: new pane)">${esc(p)}</button>`).join("") : "";
  $("ws-pins").querySelectorAll(".pin").forEach((b) => (b.onclick = (e) => {
    const path = join(w.path, b.dataset.p.replaceAll("/", SEP));
    if (e.shiftKey) addPane(path); else navigate(focusPane, path);
  }));
}

async function loadSize(w) {
  const d = info[w.path]?.detection;
  const s = await invoke("workspace_size", { path: w.path, noise: d?.noise || [] }).catch(() => null);
  if (!s || !info[w.path]) return;
  info[w.path].size = s;
  if (current?.id === w.id) renderCard();
}

function runAction(a) {
  const ws = current.path;
  switch (a.kind) {
    case "open": return call("open_default", { path: a.target });
    case "vscode": return call("open_vscode", { path: a.target });
    case "terminal": return call("open_terminal", { dir: a.target, cmd: null });
    case "terminal_cmd": return call("open_terminal", { dir: ws, cmd: a.target });
    case "edit": return openFile(a.target);
    case "reveal": return call("reveal", { path: a.target });
    case "run": return call("run_program", { target: a.target, args: a.args || [] });
  }
}

$("ws-path").onclick = () => { navigator.clipboard.writeText(current.path); toast("Path copied"); };
$("ws-name").ondblclick = async () => { const n = await modal({ tag: "RENAME", title: current.name, value: current.name }); if (n) call("update_workspace", { ws: { ...current, name: n } }); };
$("ws-pin").onclick = () => call("update_workspace", { ws: { ...current, pinned: !current.pinned } });
$("ws-remove").onclick = () => railMenu({ clientX: $("ws-remove").getBoundingClientRect().left - 200, clientY: $("ws-remove").getBoundingClientRect().bottom, preventDefault() {} }, current);
$("ws-refresh").onclick = async () => { delete info[current.path]; info[current.path] = await invoke("workspace_info", { path: current.path }); renderCard(); renderRail(); refreshAll(); loadSize(current); };

// ───────────── panes ─────────────
function noiseList() {
  return info[current?.path]?.detection?.noise || [];
}
async function loadPane(i) {
  const p = panes[i];
  try {
    let entries = await invoke("list_dir", { path: p.path, showHidden: S().show_hidden, noise: S().dim_noise || S().hide_noise ? noiseList() : [] });
    if (S().hide_noise) entries = entries.filter((e) => !e.noise);
    p.entries = entries;
    p.error = null;
  } catch (e) {
    p.entries = [];
    p.error = String(e);
  }
}
async function refreshAll() {
  await Promise.all(panes.map((_, i) => loadPane(i)));
  renderPanes();
  invoke("watch_dirs", { paths: panes.map((p) => p.path) });
}
async function navigate(i, path) {
  panes[i].path = path;
  panes[i].sel.clear();
  panes[i].anchor = null;
  focusPane = i;
  await loadPane(i);
  renderPanes();
  invoke("watch_dirs", { paths: panes.map((p) => p.path) });
}
async function addPane(path) {
  panes.push({ path: path || current.path, entries: [], sel: new Set(), anchor: null });
  focusPane = panes.length - 1;
  await loadPane(focusPane);
  renderPanes();
  invoke("watch_dirs", { paths: panes.map((p) => p.path) });
  $("panes").scrollLeft = $("panes").scrollWidth;
}
function closePane(i) {
  if (panes.length === 1) return;
  panes.splice(i, 1);
  focusPane = Math.min(focusPane, panes.length - 1);
  renderPanes();
  invoke("watch_dirs", { paths: panes.map((p) => p.path) });
}

function crumbs(path) {
  // workspace-relative crumbs, plus one step above the root
  const root = current.path;
  const parts = [];
  let p = path;
  for (let guard = 0; guard < 40; guard++) {
    parts.unshift(p);
    if (sameP(p, root) || parent(p) === p) break;
    p = parent(p);
  }
  if (sameP(parts[0], root) && parent(root) !== root) parts.unshift(parent(root));
  return parts;
}

function renderPanes() {
  const html = panes.map((p, i) => {
    const cr = crumbs(p.path);
    const crumbHtml = cr.map((c, n) => `<span>${n ? '<span class="sep">›</span>' : ""}<button class="crumb ${n === cr.length - 1 ? "last" : ""}" data-pane="${i}" data-path="${esc(c)}">${esc(sameP(c, current.path) ? current.name : n === 0 && !sameP(c, current.path) && cr.length > 1 && sameP(cr[1], current.path) ? "…" : baseName(c))}</button></span>`).join("");
    const rows = p.error
      ? `<div class="empty">${esc(p.error)}</div>`
      : p.entries.map((e, n) => `<div class="f ${p.sel.has(e.path) ? "sel" : ""} ${e.noise ? "noise" : ""} ${e.hidden ? "hid" : ""} ${clip?.mode === "cut" && clip.paths.includes(e.path) ? "cut" : ""}" draggable="true" data-pane="${i}" data-n="${n}" title="${esc(e.name)}">
          ${fileIcon(e)}<span class="fn">${esc(e.name)}</span><span class="fs">${e.is_dir ? "" : fmtSize(e.size)}</span><span class="fm">${fmtTime(e.modified)}</span></div>`).join("") || `<div class="empty">Empty folder</div>`;
    const dirs = p.entries.filter((e) => e.is_dir).length;
    return `<div class="pane box ${i === focusPane ? "focus" : ""}" data-pane="${i}">
      <div class="p-head"><div class="crumbs"><span class="in">${crumbHtml}</span></div>
        <div class="p-tools">
          <button class="ibtn" data-act="up" data-pane="${i}" title="Up (Backspace)">↑</button>
          <button class="ibtn" data-act="newdir" data-pane="${i}" title="New folder (Ctrl+Shift+N)">＋▭</button>
          <button class="ibtn" data-act="newfile" data-pane="${i}" title="New file (Ctrl+N)">＋✎</button>
          <button class="ibtn" data-act="term" data-pane="${i}" title="Terminal here">❯_</button>
          ${panes.length > 1 ? `<button class="ibtn del" data-act="close" data-pane="${i}" title="Close pane">✕</button>` : ""}
        </div></div>
      <div class="p-list" tabindex="0" data-pane="${i}">${rows}</div>
      <div class="p-foot"><span>${dirs} folders · ${p.entries.length - dirs} files</span><span>${p.sel.size ? p.sel.size + " selected" : ""}</span></div>
    </div>`;
  }).join("") + `<div class="add-pane" id="add-pane" title="Add a pane side by side">＋ PANE</div>`;
  $("panes").innerHTML = html;
  bindPanes();
}

function paneOf(el) { return +el.closest("[data-pane]").dataset.pane; }
function entryOf(el) { const i = paneOf(el); return panes[i].entries[+el.dataset.n]; }
function selectedPaths(i) { return [...panes[i].sel]; }

function bindPanes() {
  $("add-pane").onclick = () => addPane(panes[focusPane]?.path);
  $("panes").querySelectorAll(".pane").forEach((pe) => {
    pe.addEventListener("mousedown", () => { if (focusPane !== +pe.dataset.pane) { focusPane = +pe.dataset.pane; $("panes").querySelectorAll(".pane").forEach((x) => x.classList.toggle("focus", +x.dataset.pane === focusPane)); } });
  });
  $("panes").querySelectorAll(".crumb").forEach((b) => {
    b.onclick = () => navigate(+b.dataset.pane, b.dataset.path);
    dropTarget(b, () => b.dataset.path);
  });
  $("panes").querySelectorAll("[data-act]").forEach((b) => (b.onclick = () => paneAct(+b.dataset.pane, b.dataset.act)));
  $("panes").querySelectorAll(".p-list").forEach((l) => {
    const i = +l.dataset.pane;
    dropTarget(l.closest(".pane"), () => panes[i].path, true);
    l.addEventListener("click", (e) => { if (e.target === l) { panes[i].sel.clear(); renderPanes(); } });
    l.addEventListener("contextmenu", (e) => { if (e.target === l || e.target.classList.contains("empty")) { e.preventDefault(); panes[i].sel.clear(); fileMenu(e, i, null); } });
    l.addEventListener("keydown", (e) => paneKey(e, i));
  });
  $("panes").querySelectorAll(".f").forEach((row) => {
    const i = paneOf(row), e = entryOf(row);
    row.onclick = (ev) => clickRow(ev, i, +row.dataset.n);
    row.ondblclick = () => openEntry(i, e);
    row.oncontextmenu = (ev) => {
      ev.preventDefault();
      if (!panes[i].sel.has(e.path)) { panes[i].sel = new Set([e.path]); renderPanes(); }
      fileMenu(ev, i, e);
    };
    row.ondragstart = (ev) => {
      if (!panes[i].sel.has(e.path)) { panes[i].sel = new Set([e.path]); row.classList.add("sel"); }
      ev.dataTransfer.setData("text/neonws", JSON.stringify(selectedPaths(i)));
      ev.dataTransfer.effectAllowed = "copyMove";
    };
    if (e.is_dir) dropTarget(row, () => e.path);
  });
}

function dropTarget(el, dest, isPane = false) {
  el.addEventListener("dragover", (ev) => {
    if (!ev.dataTransfer.types.includes("text/neonws")) return;
    ev.preventDefault();
    if (!isPane) ev.stopPropagation();
    ev.dataTransfer.dropEffect = ev.ctrlKey ? "copy" : "move";
    el.classList.add("drop");
  });
  el.addEventListener("dragleave", () => el.classList.remove("drop"));
  el.addEventListener("drop", async (ev) => {
    ev.preventDefault();
    ev.stopPropagation();
    el.classList.remove("drop");
    const paths = JSON.parse(ev.dataTransfer.getData("text/neonws") || "[]").filter((p) => !sameP(p, dest()));
    if (!paths.length) return;
    const copy = ev.ctrlKey || ev.altKey;
    await call(copy ? "copy_paths" : "move_paths", { paths, dest: dest() });
    toast(`${copy ? "Copied" : "Moved"} ${paths.length} item${paths.length > 1 ? "s" : ""} → ${baseName(dest())}`);
    refreshAll();
  });
}

function clickRow(ev, i, n) {
  const p = panes[i], e = p.entries[n];
  focusPane = i;
  if (ev.shiftKey && p.anchor != null) {
    const [a, b] = [Math.min(p.anchor, n), Math.max(p.anchor, n)];
    if (!ev.ctrlKey) p.sel.clear();
    for (let k = a; k <= b; k++) p.sel.add(p.entries[k].path);
  } else if (ev.ctrlKey) {
    p.sel.has(e.path) ? p.sel.delete(e.path) : p.sel.add(e.path);
    p.anchor = n;
  } else {
    p.sel = new Set([e.path]);
    p.anchor = n;
  }
  renderPanes();
  $("panes").querySelector(`.p-list[data-pane="${i}"]`)?.focus();
  if (!e.is_dir && !ev.ctrlKey && !ev.shiftKey && !$("drawer").classList.contains("hidden") && (isImage(e.ext) || e.ext === "md")) openFile(e.path, true);
}

function openEntry(i, e) {
  if (e.is_dir) return navigate(i, e.path);
  openFile(e.path);
}

async function paneAct(i, act) {
  const p = panes[i];
  if (act === "up") return navigate(i, parent(p.path));
  if (act === "close") return closePane(i);
  if (act === "term") return call("open_terminal", { dir: p.path, cmd: null });
  if (act === "newdir") { const n = await modal({ tag: "NEW FOLDER", title: p.path, value: "New folder" }); if (n) { await call("make_dir", { parent: p.path, name: n }); refreshAll(); } }
  if (act === "newfile") { const n = await modal({ tag: "NEW FILE", title: p.path, value: "untitled.txt" }); if (n) { const f = await call("make_file", { parent: p.path, name: n }); await refreshAll(); openFile(f); } }
}

async function renameSel(i) {
  const [path] = selectedPaths(i);
  if (!path) return;
  const n = await modal({ tag: "RENAME", title: path, value: baseName(path) });
  if (n && n !== baseName(path)) { const np = await call("rename_path", { path, name: n }); tabs.forEach((t) => { if (t.path === path) t.path = np; }); renderTabs(); refreshAll(); }
}
async function trashSel(i) {
  const paths = selectedPaths(i);
  if (!paths.length) return;
  const ok = await modal({ tag: "RECYCLE BIN", title: `${paths.length} item${paths.length > 1 ? "s" : ""}`, body: `<p class="dim">Move to the Recycle Bin? You can restore ${paths.length > 1 ? "them" : "it"} from there.</p><p class="mono small">${paths.slice(0, 6).map((p) => esc(baseName(p))).join("<br>")}${paths.length > 6 ? "<br>…" : ""}</p>`, ok: "Move to Recycle Bin" });
  if (!ok) return;
  await call("trash_paths", { paths });
  panes[i].sel.clear();
  toast(`Moved ${paths.length} to the Recycle Bin`);
  refreshAll();
}
async function paste(i, dest) {
  if (!clip) return;
  const target = dest || panes[i].path;
  await call(clip.mode === "copy" ? "copy_paths" : "move_paths", { paths: clip.paths, dest: target });
  toast(`${clip.mode === "copy" ? "Pasted" : "Moved"} ${clip.paths.length} item${clip.paths.length > 1 ? "s" : ""}`);
  if (clip.mode === "cut") clip = null;
  refreshAll();
}

function paneKey(e, i) {
  const p = panes[i];
  const k = e.key, ctrl = e.ctrlKey || e.metaKey;
  const sel = selectedPaths(i);
  if (k === "Delete") { e.preventDefault(); trashSel(i); }
  else if (k === "F2") { e.preventDefault(); renameSel(i); }
  else if (k === "Enter" && sel.length === 1) { const en = p.entries.find((x) => x.path === sel[0]); if (en) openEntry(i, en); }
  else if (k === "Backspace") { e.preventDefault(); navigate(i, parent(p.path)); }
  else if (ctrl && k.toLowerCase() === "a") { e.preventDefault(); p.sel = new Set(p.entries.map((x) => x.path)); renderPanes(); }
  else if (ctrl && k.toLowerCase() === "c" && sel.length) { clip = { mode: "copy", paths: sel }; toast(`Copied ${sel.length}`); renderPanes(); }
  else if (ctrl && k.toLowerCase() === "x" && sel.length) { clip = { mode: "cut", paths: sel }; toast(`Cut ${sel.length}`); renderPanes(); }
  else if (ctrl && k.toLowerCase() === "v") { e.preventDefault(); paste(i); }
  else if (ctrl && e.shiftKey && k.toLowerCase() === "n") { e.preventDefault(); paneAct(i, "newdir"); }
  else if (ctrl && k.toLowerCase() === "n") { e.preventDefault(); paneAct(i, "newfile"); }
  else if (k === "ArrowDown" || k === "ArrowUp") {
    e.preventDefault();
    const idx = p.entries.findIndex((x) => x.path === sel[sel.length - 1]);
    const n = Math.max(0, Math.min(p.entries.length - 1, idx + (k === "ArrowDown" ? 1 : -1)));
    if (p.entries[n]) { p.sel = new Set([p.entries[n].path]); p.anchor = n; renderPanes(); $("panes").querySelector(`.p-list[data-pane="${i}"]`)?.focus(); $("panes").querySelector(`.f[data-pane="${i}"][data-n="${n}"]`)?.scrollIntoView({ block: "nearest" }); }
  }
}

// ───────────── context menu ─────────────
function showMenu(e, items) {
  const m = $("menu");
  m.innerHTML = items.map((it, n) => (it ? `<button data-n="${n}" class="${it[2] || ""}">${esc(it[0])}${it[3] ? `<kbd>${it[3]}</kbd>` : ""}</button>` : "<hr>")).join("");
  m.classList.remove("hidden");
  const r = m.getBoundingClientRect();
  m.style.left = Math.min(e.clientX, innerWidth - r.width - 10) + "px";
  m.style.top = Math.min(e.clientY, innerHeight - r.height - 10) + "px";
  m.querySelectorAll("button").forEach((b) => (b.onclick = () => { m.classList.add("hidden"); items[+b.dataset.n][1](); }));
}
window.addEventListener("mousedown", (e) => { if (!$("menu").contains(e.target)) $("menu").classList.add("hidden"); });

function fileMenu(e, i, en) {
  const p = panes[i], sel = selectedPaths(i);
  const items = [];
  if (en) {
    items.push(["Open", () => openEntry(i, en), "", "Enter"]);
    if (!en.is_dir && isText(en.ext)) items.push(["Edit in NEONWORKSPACE", () => openFile(en.path)]);
    if (!en.is_dir) items.push(["Open with default app", () => call("open_default", { path: en.path })]);
    if (en.is_dir) items.push(["Open in new pane", () => addPane(en.path)]);
    items.push(["Open in VS Code", () => call("open_vscode", { path: en.path })]);
    items.push(["Terminal here", () => call("open_terminal", { dir: en.is_dir ? en.path : p.path, cmd: null })]);
    items.push(["Show in file manager", () => call("reveal", { path: en.path })]);
    items.push(["Copy path", () => { navigator.clipboard.writeText(sel.join("\n")); toast("Path copied"); }]);
    items.push(null);
    items.push(["Rename…", () => renameSel(i), "", "F2"]);
    items.push(["Copy", () => { clip = { mode: "copy", paths: sel }; renderPanes(); }, "", "Ctrl+C"]);
    items.push(["Cut", () => { clip = { mode: "cut", paths: sel }; renderPanes(); }, "", "Ctrl+X"]);
    if (clip && en.is_dir) items.push(["Paste into", () => paste(i, en.path)]);
  }
  if (clip) items.push(["Paste here", () => paste(i), "", "Ctrl+V"]);
  items.push(null);
  items.push(["New file…", () => paneAct(i, "newfile"), "", "Ctrl+N"]);
  items.push(["New folder…", () => paneAct(i, "newdir"), "", "Ctrl+Shift+N"]);
  if (en) { items.push(null); items.push([`Move to Recycle Bin${sel.length > 1 ? ` (${sel.length})` : ""}`, () => trashSel(i), "danger", "Del"]); }
  showMenu(e, items);
}

// ───────────── editor / preview ─────────────
async function openFile(path, previewOnly = false) {
  keepEditor();
  const ext = (path.split(".").pop() || "").toLowerCase();
  let t = tabs.find((x) => x.path === path);
  if (!t) {
    if (isImage(ext)) t = { path, kind: "image", mode: "preview" };
    else if (!isText(ext)) return call("open_default", { path });
    else {
      const f = await call("read_text", { path });
      if (f.binary || f.too_big) { toast(f.binary ? "Binary file: opening with the default app" : "Too large to edit here: opening with the default app"); return call("open_default", { path }); }
      t = { path, kind: ext === "md" ? "md" : "text", text: f.text, orig: f.text, crlf: f.crlf, mode: ext === "md" && previewOnly ? "preview" : "edit" };
    }
    if (previewOnly && tabs.length && tabs[activeTab] && !tabs[activeTab].dirty && tabs[activeTab].preview) tabs[activeTab] = { ...t, preview: true };
    else tabs.push({ ...t, preview: previewOnly });
    t = tabs.find((x) => x.path === path);
  }
  activeTab = tabs.indexOf(t);
  $("drawer").classList.remove("hidden");
  renderTabs();
  showTab();
}
function renderTabs() {
  $("tabs").innerHTML = tabs.map((t, n) => `<div class="tab ${n === activeTab ? "on" : ""}" data-n="${n}" title="${esc(t.path)}">${t.preview ? "<i>" : ""}${esc(baseName(t.path))}${t.preview ? "</i>" : ""}${t.dirty ? '<span class="dot">●</span>' : ""}<span class="tx" data-x="${n}">✕</span></div>`).join("");
  $("tabs").querySelectorAll(".tab").forEach((el) => (el.onclick = (e) => { if (e.target.dataset.x) return closeTab(+e.target.dataset.x); keepEditor(); activeTab = +el.dataset.n; renderTabs(); showTab(); }));
}
function keepEditor() { const t = tabs[activeTab]; if (t && t.kind !== "image" && t.mode === "edit") { t.text = $("editor").value; t.caret = $("editor").selectionStart; t.scroll = $("editor").scrollTop; } }
function showTab() {
  const t = tabs[activeTab];
  if (!t) { $("drawer").classList.add("hidden"); return; }
  $("ed-path").textContent = t.path;
  const editing = t.kind !== "image" && t.mode === "edit";
  $("editor-wrap").classList.toggle("hidden", !editing);
  $("preview").classList.toggle("hidden", editing);
  $("ed-save").classList.toggle("hidden", t.kind === "image");
  $("ed-find").classList.toggle("hidden", !editing);
  $("ed-mode").classList.toggle("hidden", t.kind === "image");
  $("ed-mode").textContent = t.mode === "edit" ? "Preview" : "Edit";
  document.documentElement.style.setProperty("--ed-font", S().editor_font + "px");
  if (editing) { const ed = $("editor"); ed.value = t.text; ed.setSelectionRange(t.caret || 0, t.caret || 0); ed.focus({ preventScroll: true }); ed.scrollTop = t.scroll || 0; gutter(); }
  else if (t.kind === "image") $("preview").innerHTML = `<img src="${convertFileSrc(t.path)}" alt=""><div class="meta">${esc(t.path)}</div>`;
  else $("preview").innerHTML = t.kind === "md" ? md(t.text) : `<pre><code>${esc(t.text)}</code></pre>`;
}
async function closeTab(n) {
  keepEditor();
  const t = tabs[n];
  if (t.dirty && !(await modal({ tag: "UNSAVED", title: baseName(t.path), body: `<p class="dim">Close without saving your changes?</p>`, ok: "Discard" }))) return;
  tabs.splice(n, 1);
  activeTab = Math.min(activeTab, tabs.length - 1);
  renderTabs();
  showTab();
}
function gutter() {
  const lines = $("editor").value.split("\n").length;
  let s = "";
  for (let i = 1; i <= lines; i++) s += i + "\n";
  $("gutter").textContent = s;
  $("gutter").scrollTop = $("editor").scrollTop;
}
$("editor").addEventListener("input", () => {
  const t = tabs[activeTab];
  t.text = $("editor").value;
  const d = t.text !== t.orig;
  if (d !== !!t.dirty) { t.dirty = d; t.preview = false; renderTabs(); }
  gutter();
});
$("editor").addEventListener("scroll", () => ($("gutter").scrollTop = $("editor").scrollTop));
$("editor").addEventListener("keydown", (e) => {
  if (e.key === "Tab") { e.preventDefault(); $("editor").setRangeText("\t", $("editor").selectionStart, $("editor").selectionEnd, "end"); $("editor").dispatchEvent(new Event("input")); }
});
async function save() {
  const t = tabs[activeTab];
  if (!t || t.kind === "image") return;
  keepEditor();
  await call("write_text", { path: t.path, text: t.text, crlf: !!t.crlf });
  t.orig = t.text;
  t.dirty = false;
  renderTabs();
  toast(`Saved ${baseName(t.path)}`);
}
$("ed-save").onclick = save;
$("ed-mode").onclick = () => { keepEditor(); const t = tabs[activeTab]; t.mode = t.mode === "edit" ? "preview" : "edit"; showTab(); };
$("drawer-close").onclick = async () => { for (let n = tabs.length - 1; n >= 0; n--) await closeTab(n); };
$("ed-find").onclick = () => { $("findbar").classList.toggle("hidden"); $("find-in").focus(); };
function findNext() {
  const q = $("find-in").value;
  if (!q) return;
  const ed = $("editor"), txt = ed.value.toLowerCase(), ql = q.toLowerCase();
  let at = txt.indexOf(ql, ed.selectionEnd);
  if (at < 0) at = txt.indexOf(ql);
  const count = txt.split(ql).length - 1;
  $("find-count").textContent = count ? `${count} found` : "no matches";
  if (at >= 0) {
    ed.focus();
    ed.setSelectionRange(at, at + q.length);
    const line = ed.value.slice(0, at).split("\n").length;
    ed.scrollTop = Math.max(0, (line - 5) * parseFloat(getComputedStyle(ed).lineHeight));
    $("find-in").focus();
  }
}
$("find-next").onclick = findNext;
$("find-in").addEventListener("keydown", (e) => { if (e.key === "Enter") findNext(); if (e.key === "Escape") $("findbar").classList.add("hidden"); });

/** Small markdown renderer for previews (headings, lists, code, quotes, links, emphasis). */
function md(src) {
  const inline = (s) => esc(s)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<b>$1</b>")
    .replace(/\*([^*]+)\*/g, "<i>$1</i>")
    .replace(/\[([^\]]+)\]\((https?:[^)]+)\)/g, '<a href="$2" target="_blank">$1</a>');
  const out = [];
  let inCode = false, code = [], list = null;
  const flushList = () => { if (list) { out.push(`<${list.t}>${list.items.map((i) => `<li>${inline(i)}</li>`).join("")}</${list.t}>`); list = null; } };
  for (const line of src.split("\n")) {
    if (line.startsWith("```")) { if (inCode) { out.push(`<pre><code>${esc(code.join("\n"))}</code></pre>`); code = []; } else flushList(); inCode = !inCode; continue; }
    if (inCode) { code.push(line); continue; }
    const h = line.match(/^(#{1,3})\s+(.*)/);
    const ul = line.match(/^\s*[-*+]\s+(.*)/), ol = line.match(/^\s*\d+[.)]\s+(.*)/);
    if (h) { flushList(); out.push(`<h${h[1].length}>${inline(h[2])}</h${h[1].length}>`); }
    else if (ul || ol) { const t = ul ? "ul" : "ol"; if (!list || list.t !== t) { flushList(); list = { t, items: [] }; } list.items.push((ul || ol)[1]); }
    else if (line.startsWith(">")) { flushList(); out.push(`<blockquote>${inline(line.replace(/^>\s?/, ""))}</blockquote>`); }
    else if (!line.trim()) { flushList(); }
    else { flushList(); out.push(`<p>${inline(line)}</p>`); }
  }
  flushList();
  if (inCode) out.push(`<pre><code>${esc(code.join("\n"))}</code></pre>`);
  return out.join("");
}

// ───────────── add / settings / agent ─────────────
async function addWorkspace() {
  const path = await window.__TAURI__.dialog.open({ directory: true, multiple: false, title: "Choose a workspace folder" });
  if (!path) return;
  const w = await call("add_workspace", { path, name: null });
  info[w.path] = await invoke("workspace_info", { path: w.path });
  toast(`Added ${w.name} · ${info[w.path].detection.primary.name}`);
  select(w);
}
$("add").onclick = addWorkspace;
$("welcome-add").onclick = addWorkspace;

function seg(id, val, apply) {
  $(id).querySelectorAll("button").forEach((b) => { b.classList.toggle("on", b.dataset.v === String(val)); b.onclick = () => apply(b.dataset.v); });
}
const saveSettings = async (patch) => { await call("save_settings", { settings: { ...S(), ...patch } }); };
async function openSettings(scrollAgent = false) {
  const s = S();
  seg("set-hidden", s.show_hidden ? 1 : 0, (v) => saveSettings({ show_hidden: v === "1" }));
  seg("set-noise", s.hide_noise ? "hide" : s.dim_noise ? "dim" : "show", (v) => saveSettings({ hide_noise: v === "hide", dim_noise: v === "dim" }));
  seg("set-font", s.editor_font, (v) => saveSettings({ editor_font: Number(v) }));
  seg("set-auto", s.autostart ? 1 : 0, (v) => saveSettings({ autostart: v === "1" }));
  $("set-code").value = s.vscode_cmd;
  $("set-code").onchange = () => saveSettings({ vscode_cmd: $("set-code").value.trim() || "code" });
  const ci = await invoke("cli_info");
  $("mcp-cmd").textContent = ci.mcp_add;
  $("snippet").textContent = ci.snippet;
  $("cli-state").textContent = ci.on_path ? "Installed ✓" : "";
  $("data-dir").textContent = boot.data_dir;
  $("settings").classList.remove("hidden");
  if (scrollAgent) $("agent-sec").scrollIntoView();
}
$("settings-btn").onclick = () => openSettings();
$("agent-btn").onclick = () => openSettings(true);
$("welcome-agent").onclick = () => openSettings(true);
$("settings-close").onclick = () => $("settings").classList.add("hidden");
$("cli-install").onclick = async () => { const m = await call("install_cli"); $("cli-state").textContent = "Installed ✓"; toast(m); };
$("mcp-copy").onclick = () => { navigator.clipboard.writeText($("mcp-cmd").textContent); toast("Command copied"); };
$("snippet-copy").onclick = () => { navigator.clipboard.writeText($("snippet").textContent); toast("Snippet copied"); };
$("quit").onclick = () => invoke("quit");

// ───────────── window + global keys ─────────────
$("w-min").onclick = () => win.minimize();
$("w-max").onclick = () => window.__TAURI__.core.invoke("toggle_max");
$("w-close").onclick = () => invoke("hide_window");
window.addEventListener("keydown", (e) => {
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl && e.key.toLowerCase() === "s" && !$("drawer").classList.contains("hidden")) { e.preventDefault(); save(); }
  if (ctrl && e.key.toLowerCase() === "f" && document.activeElement === $("editor")) { e.preventDefault(); $("findbar").classList.remove("hidden"); $("find-in").focus(); }
  if (ctrl && e.key.toLowerCase() === "k") { e.preventDefault(); $("search").focus(); }
  if (e.key === "Escape") { $("menu").classList.add("hidden"); $("settings").classList.add("hidden"); }
});

// ───────────── live updates ─────────────
listen("registry", async (e) => {
  reg = e.payload;
  await detectAll();
  if (current) current = reg.workspaces.find((w) => w.id === current.id) || null;
  renderRail();
  if (current) { renderCard(); refreshAll(); }
  else if (!reg.workspaces.length) { $("ws").classList.add("hidden"); $("welcome").classList.remove("hidden"); }
});
let changeT = {};
listen("dir-changed", (e) => {
  const d = e.payload;
  panes.forEach((p, i) => {
    if (sameP(p.path, d)) {
      clearTimeout(changeT[i]);
      changeT[i] = setTimeout(async () => { await loadPane(i); renderPanes(); }, 180);
    }
  });
});
listen("focus", async (e) => {
  const path = e.payload;
  await detectAll();
  const w = reg.workspaces.find((x) => sameP(x.path, path) || path.toLowerCase().startsWith(x.path.toLowerCase() + SEP));
  if (w) select(w, sameP(w.path, path) ? null : path);
});

// ───────────── boot ─────────────
await detectAll();
renderRail();
const last = reg.workspaces.find((w) => w.id === localStorage.getItem("neonws.last")) || reg.workspaces.find((w) => w.pinned) || reg.workspaces[0];
if (last) select(last);
else $("welcome").classList.remove("hidden");
