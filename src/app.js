import { T } from "./i18n.js";

const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);
const store = {
  get(k, d) { try { return localStorage.getItem(k) ?? d; } catch { return d; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch { /* ohne Speicher weiterlaufen */ } },
};

// Sprache: "system" (voreingestellt), "de" oder "en"; jede andere Systemsprache ergibt Englisch.
let lang = store.get("lang", "system");
const sysIdx = () => ((navigator.languages?.[0] || navigator.language || "").toLowerCase().startsWith("de") ? 0 : 1);
const langIdx = () => (lang === "system" ? sysIdx() : lang === "en" ? 1 : 0);
// Einmalig ab 1.0.2: Bis 1.0.1 schrieb jedes Schließen der Einstellungen die Sprache fest. Entspricht sie der
// Systemsprache, war es keine bewusste Wahl: zurück auf „Wie System“.
if (store.get("lang-v", "") !== "2") {
  if ((lang === "de" || lang === "en") && (lang === "en" ? 1 : 0) === sysIdx()) { lang = "system"; store.set("lang", lang); }
  store.set("lang-v", "2");
}
let L = langIdx();
let theme = store.get("theme", "system");
let confirmAlways = store.get("confirm", "1") === "1";
let intervalS = Math.min(10, Math.max(1, Number(store.get("interval", "1")) || 1));
let view = "processes", filter = "all", sel = null, paused = false, hover = false, data = null;
let leaveT = 0;
const frozen = () => hover || ctx != null || !$("dlgwrap").hidden;
let rank = new Map(); // PID -> Position (bleibt stehen, solange die Maus über der Tabelle ist)
let timer = null;

const GRP_ORDER = ["type-tab", "type-extension", "type-gpu", "type-network", "type-utility", "type-main", "type-app", "type-system", "type-self"];
const t = (k, a = {}) => (T[k] ? T[k][L] : k).replace(/\{(\w+)\}/g, (_, x) => a[x] ?? "");
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const fmtN = (n, d = 0) => n.toLocaleString(undefined, { minimumFractionDigits: d, maximumFractionDigits: d });
const pct = (v) => (L ? fmtN(v, 1) + "%" : fmtN(v, 1) + "\u00a0%");
const mb = (v) => (v >= 1024 ? fmtN(v / 1024, 1) + "\u00a0GB" : fmtN(v) + "\u00a0MB");
const rate = (v) => (v >= 1024 ? fmtN(v / 1024, 1) + "\u00a0MB/s" : fmtN(v) + "\u00a0KB/s");
const sum = (l, k) => l.reduce((a, p) => a + p[k], 0);

function applyStatic() {
  document.documentElement.lang = L ? "en" : "de";
  if (theme === "system") delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = theme;
  document.querySelectorAll("[data-k]").forEach((e) => (e.textContent = t(e.dataset.k)));
  document.querySelectorAll("[data-ph]").forEach((e) => { e.placeholder = t(e.dataset.ph); e.setAttribute("aria-label", e.placeholder); });
  $("more").title = t("menu-more-tip");
  capLabels();
  $("pause").textContent = t(paused ? "status-resume" : "status-pause");
  $("pause").title = t("status-pause-tip");
  if (appVer) $("hVer").innerHTML = verHtml(appVer);
}

// Version aus dem Build (eine Stelle: Cargo.toml / tauri.conf.json), Vorabfassungen mit „Beta n“ hervorgehoben.
let appVer = "";
function verHtml(v) {
  const m = /^(\d+\.\d+\.\d+)(?:-beta\.(\d+))?/.exec(v) || [v, v];
  const beta = m[2] ? ` <b class="beta" data-tauri-drag-region>Beta ${m[2]}</b>` : "";
  // In der Kopfzeile bei schmalem Fenster nur die Nummer (CSS), sonst „Version 1.0.2“
  return `<span class="vl" data-tauri-drag-region>${esc(t("about-version", { v: m[1] }))}</span><span class="vs" data-tauri-drag-region>${esc(m[1])}</span>${beta}`;
}

function visible() {
  const q = $("q").value.trim().toLowerCase();
  let list = data.procs.filter((p) => filter === "all" || p.group === filter);
  if (view === "browsers" && filter === "all") list = list.filter((p) => data.browsers.some((b) => b.id === p.group));
  if (q) list = list.filter((p) => p.name.toLowerCase().includes(q) || String(p.pid).includes(q) || t(p.ty).toLowerCase().includes(q) ||
    !!ptOf(p)?.low.some((x) => x.includes(q)));
  return list;
}

const open = new Set(); // aufgeklappte Elternprozesse (PID)
let sortKey = "cpu", sortDir = -1;
const SORT_TEXT = new Set(["name", "ty"]);
let sideHover = false;
const lamp = (v, mid, hi) => (v >= hi ? "high" : v >= mid ? "mid" : "low");
const cellL = (txt, cls) => `<span class="load ${cls}" title="${esc(t("lamp-" + cls))}">${txt}</span>`;

function build(list, flat) {
  const ids = new Set(list.map((p) => p.pid));
  const byPid = new Map(list.map((p) => [p.pid, p]));
  const brIds = new Set(data.browsers.map((b) => b.id));
  const kids = new Map();
  const roots = [];
  for (const p of list) {
    if (!flat && p.parent != null && p.parent !== p.pid && ids.has(p.parent)) (kids.get(p.parent) ?? kids.set(p.parent, []).get(p.parent)).push(p);
    else roots.push(p);
  }
  // Browser-Hauptprozesse: Kinder nach Typ in aufklappbare Gruppen
  const isBrowserMain = (p) => p.ty === "type-main" && brIds.has(p.group);
  for (const [pid, arr] of [...kids]) {
    const par = byPid.get(pid);
    if (!par || !isBrowserMain(par)) continue;
    const byTy = new Map();
    for (const c of arr) (byTy.get(c.ty) ?? byTy.set(c.ty, []).get(c.ty)).push(c);
    const groups = [];
    for (const [ty, members] of byTy) {
      // Feste ID je Typ: Aufgeklapptes bleibt offen, auch wenn Typen dazukommen oder wegfallen
      const idx = GRP_ORDER.indexOf(ty);
      const gid = -(pid * 32 + (idx < 0 ? GRP_ORDER.length : idx) + 1);
      const gk = "grp-" + ty.slice(5);
      const g = { pid: gid, virtual: true, name: T[gk] ? t(gk) : t(ty), ty: "", raw: "", cpu: 0, mem_mb: 0, disk_kb: 0, group: par.group, sub: [], title: null, start: 0, parent: pid, prot: true, foreign: false };
      kids.set(gid, members);
      groups.push(g);
    }
    kids.set(pid, groups);
  }
  const aggMemo = new Map();
  const agg = (p, seen = new Set()) => {
    if (aggMemo.has(p.pid)) return aggMemo.get(p.pid);
    if (seen.has(p.pid)) return { cpu: 0, mem_mb: 0, disk_kb: 0, n: 0 };
    seen.add(p.pid);
    const a = { cpu: p.cpu, mem_mb: p.mem_mb, disk_kb: p.disk_kb, n: 0 };
    for (const c of kids.get(p.pid) ?? []) { const x = agg(c, seen); a.cpu += x.cpu; a.mem_mb += x.mem_mb; a.disk_kb += x.disk_kb; a.n += 1 + x.n; }
    aggMemo.set(p.pid, a);
    return a;
  };
  const tyLbl = new Map();
  const val = (p) => (sortKey === "name" ? p.name.toLowerCase() : sortKey === "ty" ? (tyLbl.get(p.ty) ?? tyLbl.set(p.ty, t(p.ty)).get(p.ty)) : sortKey === "pid" ? p.pid : agg(p)[sortKey]);
  const cmp = (x, y) => {
    const a = val(x), b = val(y);
    return (typeof a === "string" ? a.localeCompare(b) : a - b) * sortDir;
  };
  const sortSibs = (arr, idx) => {
    if (frozen() && rank.size) arr.sort((x, y) => (rank.get(x.pid) ?? 1e9) - (rank.get(y.pid) ?? 1e9) || cmp(x, y));
    else arr.sort(cmp);
    if (!frozen()) arr.forEach((p, i) => idx.set(p.pid, i));
  };
  const idx = new Map(), out = [], seen = new Set();
  const walk = (p, lv) => {
    if (seen.has(p.pid)) return;
    seen.add(p.pid);
    const a = agg(p), isOpen = open.has(p.pid);
    out.push({ p, lv: Math.min(lv, 6), n: a.n, isOpen, v: a.n && (!isOpen || p.virtual) ? a : p });
    if (a.n && isOpen) { const k = [...kids.get(p.pid)]; sortSibs(k, idx); for (const c of k) walk(c, lv + 1); }
  };
  sortSibs(roots, idx);
  for (const r of roots) walk(r, 0);
  if (!frozen()) rank = idx;
  return out;
}

function renderSide() {
  const s = $("side");
  const sumOf = (l) => `${pct(sum(l, "cpu"))} · ${mb(sum(l, "mem_mb"))}`;
  const col = $("body").classList.contains("collapsed");
  const row = (id, ic, nm, sub, off) =>
    `<button class="tbtn" data-f="${id}" aria-current="${filter === id}"${col ? ` title="${esc(nm + " – " + sub)}"` : ""}><span class="ic">${esc(ic)}</span><span class="nm">${esc(nm)}</span><span class="${off ? "off" : "sum"}">${esc(sub)}</span></button>`;
  let h = row("all", "∑", t("side-all"), sumOf(data.procs)) + `<div class="sep"></div>`;
  for (const b of data.browsers) {
    h += b.running ? row(b.id, initial(b.name), b.name, sumOf(data.procs.filter((p) => p.group === b.id))) : row(b.id, initial(b.name), b.name, t("browser-not-running"), true);
  }
  const wv = data.procs.filter((p) => p.group === "webview");
  h += `<div class="sep"></div>` + row("webview", "W", t("side-webview"), sumOf(wv));
  const top = [...data.procs].sort((a, b) => b.cpu - a.cpu).slice(0, 5);
  h += `<div class="sep"></div><div class="hd2 lbl" title="${esc(t("side-top-tip"))}">${t("side-top")}</div>`;
  top.forEach((p, i) => {
    h += `<button class="tbtn top" data-goto="${p.pid}" title="${esc(col ? `${p.name} – ${pct(p.cpu)} · ${mb(p.mem_mb)}` : t("side-top-tip"))}"><span class="ic">${i + 1}</span><span class="nm">${esc(p.name)}</span><span class="sum">${cellL(pct(p.cpu), lamp(p.cpu, 15, 50))} ${mb(p.mem_mb)}</span></button>`;
  });
  h += `<button class="collapse" id="coll" title="${t(col ? "side-expand" : "side-collapse")}">${col ? "»" : "« <span class=lbl>" + t("side-collapse") + "</span>"}</button>`;
  s.innerHTML = h;
}

function totalRow() {
  const memPct = (data.mem_used_mb / data.mem_total_mb) * 100;
  const disk = sum(data.procs, "disk_kb");
  return `<tr class="total"><td class="name">${t("total-pc")}</td><td></td><td class="num">${cellL(pct(data.cpu), lamp(data.cpu, 60, 85))}</td>` +
    `<td class="num">${cellL(`${mb(data.mem_used_mb)} (${fmtN(memPct)} %)`, lamp(memPct, 70, 90))}</td>` +
    `<td class="num">${cellL(rate(disk), lamp(disk, 20480, 102400))}</td><td class="num">${cellL(rate(data.net_kb), lamp(data.net_kb, 5120, 20480))}</td><td></td><td></td><td></td></tr>`;
}

function detailOf(p) {
  if (p.title) return t("tab-active", { title: p.title });
  return p.sub.join(", ");
}

// --- Tab-Liste (0.3.0) ---
let tabs = null, selTab = null, tabsBusy = false, tabsAt = 0;
let loads = null, loadsAt = null, loadBusy = false; // Firefox: Titel -> { pid, cpu, mem_mb, n }
let procTabs = null; // Firefox: PID -> { tabs: [Titel], low, domain, start } aus derselben Messung
const tabKey = (x) => `${x.hwnd}:${x.idx}:${x.title}`;
async function pollTabs(force) {
  if (tabsBusy || (!force && Date.now() - tabsAt < Math.max(3, intervalS) * 1000)) return;
  tabsBusy = true;
  try { tabs = await invoke("list_tabs"); tabsAt = Date.now(); } catch { /* nächster Durchlauf */ } finally { tabsBusy = false; }
  if (view === "tabs") render();
}
async function measureFirefox() {
  if (loadBusy) return;
  loadBusy = true; render();
  try {
    const res = await invoke("firefox_load");
    loads = new Map();
    const startOf = new Map(data.procs.map((p) => [p.pid, p.start]));
    procTabs = new Map(res.map((p) => [p.pid, { tabs: p.tabs, low: p.tabs.map((x) => x.toLowerCase()), domain: p.origin.replace(/^[a-z-]+:\/\/(www\.)?/, ""), start: startOf.get(p.pid) }]));
    for (const p of res) for (const title of p.tabs) if (!loads.has(title)) loads.set(title, { pid: p.pid, cpu: p.cpu, mem_mb: p.mem_mb, n: p.tabs.length });
    loadsAt = new Date();
  } catch (e) {
    toast(t("tabs-measure-failed", { reason: String(e) }));
  } finally { loadBusy = false; }
  pollTabs(true);
  render();
}
function visibleTabs() {
  const q = $("q").value.trim().toLowerCase();
  let list = tabs.filter((x) => filter === "all" || x.browser === filter);
  if (q) list = list.filter((x) => x.title.toLowerCase().includes(q) || x.domain.toLowerCase().includes(q));
  // Nach einer Messung: höchste CPU zuerst, ungemessene Tabs am Ende in Fensterreihenfolge
  if (loads) list = [...list].sort((a, b) => (loads.get(b.title)?.cpu ?? -1) - (loads.get(a.title)?.cpu ?? -1));
  return list;
}
// Kürzel aus dem letzten Wort („Microsoft Edge“ → E, „Mozilla Firefox“ → F)
const initial = (name) => name.split(" ").pop()[0];
function tabsCount(list) {
  const n = list.length, w = new Set(list.map((x) => x.hwnd)).size;
  return t(n === 1 ? "tabs-count-1" : "tabs-count", { n: fmtN(n) }) + " " + t(w === 1 ? "tabs-in-win-1" : "tabs-in-win", { w: fmtN(w) });
}
function renderTabs(c) {
  const top = c.scrollTop;
  if (!tabs) { c.innerHTML = `<p class="note">${esc(t("tabs-loading"))}</p>`; return; }
  const q = $("q").value.trim();
  const list = visibleTabs();
  if (selTab && !list.some((x) => tabKey(x) === selTab)) selTab = null;
  const bname = (id) => data?.browsers.find((b) => b.id === id)?.name ?? id;
  const hasFf = tabs.some((x) => x.browser === "firefox");
  const btn = hasFf ? ` <button class="btn" id="measure" title="${esc(t("tabs-measure-tip"))}"${loadBusy ? " disabled" : ""}>${esc(t(loadBusy ? "tabs-measuring" : "tabs-measure"))}</button>` : "";
  const when = loadsAt ? esc(t("tabs-measured-at", { time: loadsAt.toLocaleTimeString() })) : esc(t("tabs-no-load"));
  let h = `<p class="note">${esc(tabsCount(list))} · ${when}${btn}</p>` +
    `<table><thead><tr><th class="dot"></th>` +
    (loads ? `<th class="num" title="${esc(t("col-cpu-core-tip"))}">${t("col-cpu-core")}</th><th class="num">${t("col-memory")}</th>` : "") +
    `<th>${t("col-title")}</th><th>${t("col-domain")}</th><th>${t("col-browser")}</th><th class="num">${t("col-window")}</th>` +
    (loads ? `<th class="num">${t("col-pid")}</th>` : "") + `</tr></thead><tbody>`;
  if (!list.length) h += `<tr><td colspan="8" style="color:var(--muted)">${esc(q ? t("empty-search", { q }) : t("tabs-none"))}</td></tr>`;
  const tip = esc(t("tabs-front-tip"));
  for (const x of list) {
    const k = tabKey(x);
    let lc = "", pc = "";
    if (loads) {
      const l = x.browser === "firefox" ? loads.get(x.title) : null;
      const none = `<td class="num" style="color:var(--muted)" title="${esc(t("tabs-unloaded-tip"))}">—</td>`;
      lc = l ? `<td class="num">${cellL(pct(l.cpu), lamp(l.cpu, 15, 50))}</td><td class="num" title="${l.n > 1 ? esc(t("tabs-shared-tip", { n: l.n })) : ""}">${mb(l.mem_mb)}${l.n > 1 ? "*" : ""}</td>` : none + none;
      pc = l ? `<td class="num">${l.pid}</td>` : none;
    }
    h += `<tr data-tab="${esc(k)}" class="${k === selTab ? "sel" : ""}" title="${tip}"><td class="dot" title="${x.active ? esc(t("tabs-active-tip")) : ""}">${x.active ? "●" : ""}</td>${lc}` +
      `<td class="ttl">${esc(x.title)}</td><td class="type">${esc(x.domain)}</td><td class="type">${esc(bname(x.browser))}</td><td class="num">${x.win}</td>${pc}</tr>`;
  }
  c.innerHTML = h + "</tbody></table>";
  c.scrollTop = top;
}
async function activate(x) {
  if (!x) return toast(t("tab-front-failed"));
  try { await invoke("activate_tab", { hwnd: x.hwnd, pid: x.pid, idx: x.idx, title: x.title }); } catch { toast(t("tab-front-failed")); }
  pollTabs(true);
}
async function frontTab() {
  const x = tabs?.find((y) => tabKey(y) === selTab);
  if (x) await activate(x);
}

// Firefox-Tabprozess (Prozessansicht): angezeigten (ersten) Tab nach vorn holen; Zuordnung aus „Last messen“,
// gilt nur, solange die PID noch zum selben Prozess gehört (Startzeit)
const isFfTab = (p) => p.group === "firefox" && p.ty === "type-tab";
const ptOf = (p) => { const e = procTabs?.get(p.pid); return e && e.start === p.start && e.tabs.length ? e : null; };
const canFront = (pid) => { const p = data?.procs.find((x) => x.pid === pid); return !!(p && isFfTab(p) && ptOf(p)); };
async function frontProcTab(pid) {
  const p = data?.procs.find((x) => x.pid === pid);
  const titles = (p && ptOf(p)?.tabs) ?? [];
  await pollTabs(true);
  const ff = tabs?.filter((y) => y.browser === "firefox") ?? [];
  await activate(titles.map((ti) => ff.find((y) => y.title === ti)).find(Boolean));
}

function renderTable() {
  const c = $("content");
  const top = c.scrollTop;
  if (view === "performance") return renderPerf(c);
  if (view === "tabs") return renderTabs(c);
  const q = $("q").value.trim();
  const rows = build(visible(), !!q);
  const th = (key, label, cls = "", tip = "") => `<th data-sort="${key}" class="${cls}${sortKey === key ? " sorted" : ""}" title="${esc(tip || t("sort-tip"))}">${label}${sortKey === key ? (sortDir < 0 ? " ▼" : " ▲") : ""}</th>`;
  let h = `<table><thead><tr>${th("name", t("col-name"))}${th("ty", t("col-type"))}${th("cpu", t("col-cpu"), "num")}${th("mem_mb", t("col-memory"), "num", t("col-memory-tip"))}${th("disk_kb", t("col-disk"), "num")}<th class="num" title="${esc(t("net-unavailable"))}">${t("col-network")}</th>${th("pid", t("col-pid"), "num")}<th aria-label="Status"></th><th class="detail">${t("col-detail")}</th></tr></thead><thead>${totalRow()}</thead><tbody>`;
  if (!rows.length) h += `<tr><td colspan="9" style="color:var(--muted)">${esc(t("empty-search", { q }))}</td></tr>`;
  for (const { p, lv, n, isOpen, v } of rows) {
    const lock = p.prot || p.foreign ? "🔒" : "";
    const tip = p.raw ? ` title="${esc(t("type-tech-tip", { raw: p.raw }))}"` : "";
    const bro = p.ty !== "type-main" && !p.virtual && data.browsers.find((b) => b.id === p.group);
    const pt = isFfTab(p) ? ptOf(p) : null;
    const nm = pt ? pt.tabs[0] + (pt.tabs.length > 1 ? ` (+${pt.tabs.length - 1})` : "") : bro ? `${bro.name} – ${t(p.ty)}` : p.name;
    const det = pt ? pt.domain : isFfTab(p) && !procTabs ? t("tab-proc-hint") : detailOf(p);
    const tw = n ? `<span class="tw" data-tw="${p.pid}" title="${esc(t("children-show"))}">${isOpen ? "▾" : "▸"}</span>` : `<span class="tw"></span>`;
    h += `<tr data-pid="${p.pid}" class="${p.pid === sel ? "sel" : ""}"><td class="name" style="padding-left:${10 + lv * 18}px">${tw}${esc(nm)}${n ? ` <span class="cnt">${n}</span>` : ""}</td><td class="type"${tip}>${p.virtual ? "" : esc(t(p.ty))}</td>` +
      `<td class="num">${cellL(pct(v.cpu), lamp(v.cpu, 15, 50))}</td>` +
      `<td class="num">${cellL(mb(v.mem_mb), lamp(v.mem_mb, 800, 2048))}</td>` +
      `<td class="num">${rate(v.disk_kb)}</td><td class="num">—</td><td class="num">${p.virtual ? "" : p.pid}</td><td class="lock" title="${p.prot ? esc(t("action-protected-tip")) : p.foreign ? esc(t("action-foreign-tip")) : ""}">${lock}</td><td class="detail" title="${esc(det)}">${esc(det)}</td></tr>`;
  }
  c.innerHTML = h + "</tbody></table>";
  const th0 = c.querySelector("th");
  if (th0) c.style.setProperty("--th-h", th0.offsetHeight + "px");
  c.scrollTop = top;
}

// Neuester Wert rechts, feste Skala 0 bis 100 %
function histChart() {
  const n = cpuHist.length;
  if (n < 2) return `<div class="hist"></div><div class="k">${t("hist-wait")}</div>`;
  const x0 = HIST - n, y = (v) => (100 - v).toFixed(1);
  const pts = cpuHist.map((v, i) => `${x0 + i},${y(v)}`).join(" ");
  const label = t("hist-aria", { n, v: pct(cpuHist[n - 1]), min: pct(Math.min(...cpuHist)), max: pct(Math.max(...cpuHist)), avg: pct(cpuHist.reduce((a, b) => a + b, 0) / n) });
  return `<div class="hist" role="img" aria-label="${esc(label)}"><svg viewBox="0 0 ${HIST - 1} 100" preserveAspectRatio="none" aria-hidden="true">` +
    `<path class="mid" d="M0 50H${HIST - 1}"/><polygon points="${x0},100 ${pts} ${HIST - 1},100"/><polyline points="${pts}"/></svg></div>` +
    `<div class="k">${t("hist-label", { n })}</div>`;
}

function renderPerf(c) {
  const p = data.procs;
  const tile = (k, v, extra = "") => `<div class="tile"><div class="k">${k}</div><div class="v">${v}</div>${extra}</div>`;
  const bar = (v) => `<div class="bar"><i style="width:${Math.min(100, Math.max(0, v))}%"></i></div>`;
  const memPct = (data.mem_used_mb / data.mem_total_mb) * 100;
  const top = [...p].sort((a, b) => b.cpu - a.cpu).slice(0, 5).map((x) => `<li>${esc(x.name)} – ${pct(x.cpu)}</li>`).join("");
  const br = p.filter((x) => data.browsers.some((b) => b.id === x.group));
  c.innerHTML = `<div class="perf">` +
    tile(t("perf-cpu"), pct(data.cpu), histChart()) +
    tile(t("perf-memory"), `${mb(data.mem_used_mb)}`, bar(memPct) + `<div class="k">${t("status-memory", { used: mb(data.mem_used_mb), total: mb(data.mem_total_mb) })}</div>`) +
    tile(t("perf-disk"), rate(sum(p, "disk_kb"))) +
    tile(t("perf-network"), rate(data.net_kb)) +
    tile(t("perf-browsers"), `${pct(sum(br, "cpu"))} · ${mb(sum(br, "mem_mb"))}`) +
    tile(t("perf-top"), "", `<ol>${top}</ol>`) + `</div>`;
}

function target() {
  if (sel == null || !data) return null;
  const p = data.procs.find((x) => x.pid === sel);
  if (!p) return null;
  const kids = data.procs.filter((x) => x.parent === p.pid).length;
  const isBrowser = p.ty === "type-main" && data.browsers.some((b) => b.id === p.group);
  const kind = isBrowser ? "browser" : kids > 0 ? "tree" : "process";
  return { p, kids, kind };
}

function renderFooter() {
  const procs = data.procs;
  $("stCpu").innerHTML = `<b>${t("status-cpu", { v: pct(data.cpu) })}</b>`;
  $("stMem").textContent = t("status-memory", { used: mb(data.mem_used_mb), total: mb(data.mem_total_mb) });
  $("stNet").textContent = t("status-network", { v: rate(data.net_kb) });
  $("stCount").textContent = t("status-count", { n: procs.length });
  const a = $("act");
  if (view === "tabs") {
    a.textContent = t("action-front-tab");
    a.disabled = !selTab;
    a.title = selTab ? "" : t("action-none-tab-tip");
    return;
  }
  const tg = target();
  const key = { browser: "action-end-browser", tree: "action-end-tree", process: "action-end-process" }[tg ? tg.kind : "process"];
  a.textContent = t(key);
  a.disabled = !tg || tg.p.prot || (tg.p.ty === "type-self") || tg.p.foreign;
  a.title = !tg ? t("action-none-tip") : tg.p.prot || (tg.p.ty === "type-self") ? t("action-protected-tip") : tg.p.foreign ? t("action-foreign-tip") : "";
}

function render() {
  if (!data) return;
  if (!sideHover) renderSide();
  renderTable();
  renderFooter();
}

// Verlauf der CPU-Last: läuft in jeder Ansicht mit; der erste Wert nach dem Start hat noch keinen Vergleich
const HIST = 60, cpuHist = [];
let cpuFirst = true;

let busy = false;
async function poll() {
  if (paused || busy || document.hidden) return;
  busy = true;
  try { data = await invoke("snapshot"); } catch { return; } finally { busy = false; }
  if (!cpuFirst) { cpuHist.push(Math.min(100, Math.max(0, data.cpu))); if (cpuHist.length > HIST) cpuHist.shift(); }
  cpuFirst = false;
  if (sel != null && sel > 0 && !data.procs.some((p) => p.pid === sel)) sel = null;
  // Tab-Ansicht: Tabelle nur bei neuen Tab-Daten neu zeichnen (pollTabs), sonst Leiste und Fußzeile
  if (view === "tabs") { if (!sideHover) renderSide(); renderFooter(); pollTabs(); }
  else render();
}
function schedule() { clearInterval(timer); timer = setInterval(poll, intervalS * 1000); }

// --- Dialoge ---
function dialog(html, onMount) {
  $("dlg").innerHTML = html;
  $("dlgwrap").hidden = false;
  onMount?.($("dlg"));
  // Fokus auf den Knopf, aber lange Dialoge (Über, Hinweise) beginnen oben
  ($("dlg").querySelector("button.primary") ?? $("dlg").querySelector("button"))?.focus({ preventScroll: true });
  $("dlg").scrollTop = 0;
}
const closeDlg = () => { $("dlgwrap").hidden = true; };
let toastT;
function toast(msg) { const e = $("toast"); e.textContent = msg; e.hidden = false; clearTimeout(toastT); toastT = setTimeout(() => (e.hidden = true), 3500); }

async function endSelected() {
  const tg = target();
  if (!tg || $("act").disabled) return;
  const { p, kids, kind } = tg;
  const tree = kind !== "process";
  const tabProc = data.browsers.some((b) => b.id === p.group) && p.ty === "type-tab";
  const needAsk = confirmAlways || tree || tabProc;
  const run = async () => {
    closeDlg();
    try {
      const [n, total] = await invoke("end_process", { pid: p.pid, start: p.start, tree });
      if (n < total) toast(t("end-failed", { name: p.name, reason: `${n}/${total}` }));
    } catch (e) {
      toast(e === "gone" ? t("end-gone") : t("end-failed", { name: p.name, reason: String(e) }));
    }
    poll();
  };
  if (!needAsk) return run();
  const msg = kind === "browser" ? t("confirm-end-browser", { browser: p.name })
    : kind === "tree" ? t("confirm-end-tree", { name: p.name, pid: p.pid, count: kids })
    : tabProc ? t("confirm-end-tabproc", { name: p.name, pid: p.pid })
    : t("confirm-end", { name: p.name, pid: p.pid });
  dialog(`<h3>${t("title-confirm")}</h3><p>${esc(msg)}</p><div class="acts"><button class="btn" id="dNo">${t("confirm-no")}</button><button class="btn primary" id="dYes">${t("confirm-yes")}</button></div>`,
    () => { $("dNo").onclick = closeDlg; $("dYes").onclick = run; });
}

function settings() {
  const sel2 = (id, opts, cur) => `<select id="${id}">${opts.map(([v, l]) => `<option value="${v}"${v === cur ? " selected" : ""}>${l}</option>`).join("")}</select>`;
  dialog(`<h3>${t("set-title")}</h3>
    <label>${t("set-language")} ${sel2("sLang", [["system", t("set-theme-system")], ["de", "Deutsch"], ["en", "English"]], lang)}</label>
    <label>${t("set-theme")} ${sel2("sTheme", [["system", t("set-theme-system")], ["light", t("set-theme-light")], ["dark", t("set-theme-dark")]], theme)}</label>
    <label>${t("set-interval")} ${sel2("sInt", [1, 2, 5, 10].map((n) => [String(n), String(n)]), String(intervalS))}</label>
    <label><input type="checkbox" id="sConf"${confirmAlways ? " checked" : ""}> ${t("set-confirm")}</label>
    <p style="color:var(--muted)">${t("net-unavailable")}</p>
    <div class="acts"><button class="btn primary" id="sOk">${t("set-close")}</button></div>`, () => {
    $("sOk").onclick = () => {
      lang = $("sLang").value; L = langIdx(); theme = $("sTheme").value; intervalS = Number($("sInt").value); confirmAlways = $("sConf").checked;
      store.set("lang", lang); store.set("theme", theme); store.set("interval", String(intervalS)); store.set("confirm", confirmAlways ? "1" : "0");
      closeDlg(); applyStatic(); schedule(); render();
    };
  });
}

function about() {
  const mail = ["office", "software.solutions.foryou.at"].join("@");
  const guide = [1, 2, 3, 4].map((i) => `<li>${esc(t("about-guide-" + i))}</li>`).join("");
  dialog(`<h3>${t("menu-about")}</h3><p>${t("about-text")}</p><p>${appVer ? verHtml(appVer) : ""}</p><h4>${t("about-guide-h")}</h4><ul>${guide}</ul>
    <h4>${t("privacy-h")}</h4><p>${esc(t("privacy-local"))}</p>
    <p>${esc(t("privacy-rights"))}</p>
    <h4>${t("about-legal-h")}</h4><p>${esc(t("about-legal", { mail: "\u0000" })).replace("\u0000", `<button class="lnk" id="aMail">${t("about-mail-show")}</button>`)}</p><p>${t("about-license")} <button class="lnk" id="aNotice">${t("notice-h")}</button></p><div class="acts"><button class="btn primary" id="aOk">${t("set-close")}</button></div>`, () => {
    $("aOk").onclick = closeDlg; $("aMail").onclick = (e) => e.currentTarget.replaceWith(mail); $("aNotice").onclick = notice;
  });
}

// Zeigt die Datei NOTICE: Überschriften (Zeile mit === oder --- darunter) und Absätze.
async function notice() {
  const txt = await invoke("notice_text").catch(() => "");
  const html = txt.replace(/\r/g, "").trim().split(/\n\s*\n/).map((b) => {
    const l = b.split("\n"), h = /^[-=]+$/.test(l[1]?.trim() ?? "");
    const body = l.slice(h ? 2 : 0).join(" ");
    return (h ? `<h4>${esc(l[0])}</h4>` : "") + (body ? `<p>${esc(body)}</p>` : "");
  }).join("");
  dialog(`<h3>${t("notice-h")}</h3>${html}<div class="acts"><button class="btn" id="nBack">${t("notice-back")}</button><button class="btn primary" id="nOk">${t("set-close")}</button></div>`, () => {
    $("nOk").onclick = closeDlg; $("nBack").onclick = about;
  });
}

// --- Ereignisse ---
function gotoProc(pid) {
  const p = data.procs.find((x) => x.pid === pid);
  if (!p) return;
  filter = "all"; $("q").value = "";
  for (let cur = p.parent, i = 0; cur != null && i < 12; i++) { open.add(cur); cur = data.procs.find((x) => x.pid === cur)?.parent ?? null; }
  sel = pid;
  setView("processes");
  document.querySelector(`tr[data-pid="${pid}"]`)?.scrollIntoView({ block: "center" });
}

let ctx = null, ctxSeq = 0;
function hideCtx() { ctx?.remove(); ctx = null; ++ctxSeq; } // auch ein noch wartendes showCtx verwerfen
function placeCtx(html, x, y, h, onPick) {
  ctx = document.createElement("div");
  ctx.className = "menu ctx";
  ctx.innerHTML = html;
  ctx.style.left = Math.min(x, innerWidth - 210) + "px";
  ctx.style.top = Math.min(y, innerHeight - h) + "px";
  ctx.onmousedown = (e) => e.stopPropagation();
  ctx.onclick = (e) => {
    const c = e.target.closest("[data-c]")?.dataset.c;
    if (!c || e.target.disabled) return;
    hideCtx();
    onPick(c);
  };
  document.body.appendChild(ctx);
}
const frontItem = (ok, tip = "") => `<button data-c="front"${ok ? "" : " disabled"} title="${esc(tip)}">${t("ctx-front")}</button>`;
function showTabCtx(x, y) {
  hideCtx();
  placeCtx(frontItem(true), x, y, 40, () => frontTab());
}
async function showCtx(x, y) {
  hideCtx();
  const my = ctxSeq;
  const tg = target();
  if (!tg) return;
  const blocked = $("act").disabled;
  const cur = blocked ? null : await invoke("get_priority", { pid: tg.p.pid }).catch(() => null);
  if (my !== ctxSeq) return;
  const key = { browser: "action-end-browser", tree: "action-end-tree", process: "action-end-process" }[tg.kind];
  const lv = [["low", "prio-low"], ["below", "prio-below"], ["normal", "prio-normal"], ["above", "prio-above"], ["high", "prio-high"]];
  const ff = isFfTab(tg.p), ok = ff && canFront(tg.p.pid);
  const html = (ff ? frontItem(ok, ok || procTabs ? "" : t("tab-proc-hint")) + `<div class="sep"></div>` : "") + `<button data-c="end"${blocked ? " disabled" : ""}>${t(key)}</button><div class="sep"></div><div class="lbl2">${t("ctx-priority")}</div>` +
    lv.map(([id, k]) => `<button data-c="${id}"${blocked ? " disabled" : ""}>${cur === id ? "✓ " : " "}${t(k)}</button>`).join("");
  placeCtx(html, x, y, ff ? 270 : 230, async (c) => {
    if (c === "front") return frontProcTab(tg.p.pid);
    if (c === "end") return endSelected();
    try { await invoke("set_priority", { pid: tg.p.pid, start: tg.p.start, level: c }); } catch { toast(t("prio-failed", { name: tg.p.name })); }
  });
}
document.addEventListener("mousedown", () => hideCtx());

$("content").addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  const sh = e.target.closest("th[data-sort]");
  if (sh) {
    const k = sh.dataset.sort;
    if (sortKey === k) sortDir = -sortDir; else { sortKey = k; sortDir = SORT_TEXT.has(k) || k === "pid" ? 1 : -1; }
    rank = new Map();
    hover = false; render(); hover = true;
    return;
  }
  const tw = e.target.closest("[data-tw]");
  if (tw) { const id = Number(tw.dataset.tw); open.has(id) ? open.delete(id) : open.add(id); sel = id; return render(); }
  const tr = e.target.closest("tr[data-pid]");
  if (tr) { sel = Number(tr.dataset.pid); render(); }
  const tt = e.target.closest("tr[data-tab]");
  if (tt) { selTab = tt.dataset.tab; render(); }
});
$("content").addEventListener("click", (e) => { if (e.target.closest("#measure")) measureFirefox(); });
$("content").addEventListener("dblclick", (e) => {
  const tt = e.target.closest("tr[data-tab]");
  if (tt) { selTab = tt.dataset.tab; frontTab(); }
  const tr = e.target.closest("tr[data-pid]");
  if (tr && !e.target.closest("[data-tw]") && canFront(Number(tr.dataset.pid))) frontProcTab(Number(tr.dataset.pid));
});
$("content").addEventListener("contextmenu", (e) => {
  const tt = e.target.closest("tr[data-tab]");
  if (tt) { e.preventDefault(); selTab = tt.dataset.tab; render(); return showTabCtx(e.clientX, e.clientY); }
  const tr = e.target.closest("tr[data-pid]");
  if (!tr) return;
  e.preventDefault();
  sel = Number(tr.dataset.pid);
  render();
  showCtx(e.clientX, e.clientY);
});
// Reihenfolge einfrieren: schon bei Annäherung/Bewegung/Mausdruck, Freigabe erst 1,5 s nach Verlassen
const hold = () => { clearTimeout(leaveT); hover = true; };
for (const ev of ["mouseenter", "mousemove", "mousedown"]) $("content").addEventListener(ev, hold, true);
$("content").addEventListener("mouseleave", () => { clearTimeout(leaveT); leaveT = setTimeout(() => (hover = false), 1500); });
$("side").addEventListener("mouseenter", () => (sideHover = true));
$("side").addEventListener("mouseleave", () => (sideHover = false));
$("side").addEventListener("dblclick", (e) => {
  const g = e.target.closest("[data-goto]");
  if (g) gotoProc(Number(g.dataset.goto));
});
$("side").addEventListener("mousedown", (e) => {
  if (e.target.closest("[data-goto]")) return;
  sideHover = false;
  if (e.target.closest("#coll")) { const c = $("body").classList.toggle("collapsed"); if (!narrow.matches) wideCollapsed = c; render(); sideHover = true; return; }
  const b = e.target.closest("[data-f]");
  if (b) { filter = b.dataset.f; if (view === "performance") setView("processes"); render(); sideHover = true; }
});
function setView(v) {
  view = v;
  if (v === "tabs") pollTabs(true);
  document.querySelectorAll(".views button").forEach((b) => b.setAttribute("aria-selected", String(b.dataset.v === v)));
  document.querySelectorAll("[data-mv]").forEach((b) => b.setAttribute("aria-checked", String(b.dataset.mv === v)));
  render();
}
document.querySelectorAll(".views button").forEach((b) => (b.onclick = () => setView(b.dataset.v)));
$("q").addEventListener("input", render);
$("pause").onclick = () => { paused = !paused; applyStatic(); if (!paused) poll(); };
$("act").onclick = () => (view === "tabs" ? frontTab() : endSelected());
const menuItems = () => [...$("menu").querySelectorAll("button")].filter((b) => b.offsetParent);
$("more").onclick = (e) => { e.stopPropagation(); $("menu").hidden = !$("menu").hidden; $("more").setAttribute("aria-expanded", String(!$("menu").hidden)); if (!$("menu").hidden) menuItems()[0]?.focus(); };
document.addEventListener("click", () => { $("menu").hidden = true; $("more").setAttribute("aria-expanded", "false"); });
$("menu").addEventListener("click", (e) => {
  const m = e.target.closest("[data-m]")?.dataset.m, mv = e.target.closest("[data-mv]")?.dataset.mv;
  $("menu").hidden = true;
  if (mv) setView(mv);
  if (m === "settings") settings();
  if (m === "about") about();
});
document.addEventListener("keydown", (e) => {
  // Offenes Menü oder Kontextmenü: keine Tastenkürzel der Tabelle (Entf würde sonst den markierten Prozess beenden)
  if (!$("menu").hidden) {
    const close = () => { $("menu").hidden = true; $("more").setAttribute("aria-expanded", "false"); };
    if (e.key === "Tab") close();
    else if (e.key === "Escape") { e.preventDefault(); close(); $("more").focus(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const it = menuItems(), i = it.indexOf(document.activeElement), d = e.key === "ArrowDown" ? 1 : -1;
      it[(i + d + it.length) % it.length]?.focus();
    }
    return;
  }
  if (ctx) { if (e.key === "Escape") hideCtx(); return; }
  if (e.key === "Escape") { hideCtx(); if (!$("dlgwrap").hidden) closeDlg(); else if ($("q").value) { $("q").value = ""; render(); } }
  else if (e.key === "f" && e.ctrlKey) { e.preventDefault(); $("q").focus(); }
  else if (view === "tabs") {
    const tag = document.activeElement?.tagName;
    if (!$("dlgwrap").hidden || tag === "INPUT" || tag === "BUTTON" || !tabs) return;
    if (e.key === "Enter" && selTab) frontTab();
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const ks = [...document.querySelectorAll("tr[data-tab]")].map((r) => r.dataset.tab);
      const i = ks.indexOf(selTab);
      selTab = ks[Math.max(0, Math.min(ks.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))] ?? selTab;
      e.preventDefault(); render();
      document.querySelector("tr.sel")?.scrollIntoView({ block: "nearest" });
    }
  }
  else if (e.key === "Delete" && document.activeElement?.tagName !== "INPUT" && $("dlgwrap").hidden) endSelected();
  else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && sel != null && $("dlgwrap").hidden && document.activeElement?.tagName !== "INPUT") { if (e.key === "ArrowRight") open.add(sel); else open.delete(sel); render(); }
  else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && document.activeElement?.tagName !== "INPUT" && $("dlgwrap").hidden && data) {
    const ids = [...document.querySelectorAll("tr[data-pid]")].map((r) => Number(r.dataset.pid));
    const i = ids.indexOf(sel);
    sel = ids[Math.max(0, Math.min(ids.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))] ?? sel;
    e.preventDefault(); render();
    document.querySelector("tr.sel")?.scrollIntoView({ block: "nearest" });
  }
});

document.addEventListener("visibilitychange", poll);

// --- Linke Leiste: unter 1000 px eingeklappt, darüber die letzte Wahl ---
const narrow = matchMedia("(max-width: 999px)");
let wideCollapsed = false;
function fitSide() { $("body").classList.toggle("collapsed", narrow.matches || wideCollapsed); }
narrow.addEventListener("change", () => { fitSide(); sideHover = false; render(); });
fitSide();

// --- Eigene Titelleiste ---
const appWin = window.__TAURI__?.window?.getCurrentWindow();
let maxed = false;
function capLabels() {
  for (const [id, k] of [["capMin", "cap-min"], ["capMax", maxed ? "cap-restore" : "cap-max"], ["capClose", "cap-close"]]) {
    $(id).title = t(k); $(id).setAttribute("aria-label", t(k));
  }
  $("capMax").innerHTML = maxed ? "&#xE923;" : "&#xE922;";
}
async function syncMax() { maxed = !!(await appWin?.isMaximized().catch(() => false)); capLabels(); }
$("capMin").onclick = () => appWin?.minimize();
$("capMax").onclick = () => appWin?.toggleMaximize();
$("capClose").onclick = () => appWin?.close();
let maxT = 0;
appWin?.onResized(() => { clearTimeout(maxT); maxT = setTimeout(syncMax, 100); });
appWin?.onFocusChanged(({ payload }) => $("win").classList.toggle("inactive", !payload));
syncMax();

applyStatic();
// Erst zeigen, wenn Sprache und Darstellung feststehen (kein Aufblitzen); sonst zeigt Rust das Fenster nach 3 s.
appWin?.show().catch(() => {});
window.__TAURI__?.app?.getVersion().then((v) => { appVer = v; applyStatic(); }).catch(() => {});
window.addEventListener("languagechange", () => { if (lang === "system") { L = langIdx(); applyStatic(); render(); } });
poll(); setTimeout(poll, 400);
schedule();
// Nutzungsstatistik im Hintergrund, sobald das Hauptfenster offen ist
setTimeout(() => invoke("usage_begin").catch(() => {}), 500);
