// Pieces both windows use: formatting, icons, small charts and the quit flow.
import { arrange, enter, leave, melt } from './motion.js';
export { arrange, enter };
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
export { invoke };

const ICONS = {
  grid: '<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>',
  cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="10" y="10" width="4" height="4"/><path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>',
  memory: '<rect x="2" y="7" width="20" height="10" rx="2"/><path d="M7 11v2M12 11v2M17 11v2M6 17v3M10 17v3M14 17v3M18 17v3"/>',
  storage: '<path d="M4 14 6.5 5.6A2 2 0 0 1 8.4 4h7.2a2 2 0 0 1 1.9 1.6L20 14"/><rect x="3" y="14" width="18" height="6" rx="2"/><path d="M7 17h.01M11 17h6"/>',
  usb: '<rect x="6.5" y="9" width="11" height="12" rx="2.5"/><path d="M8.5 9V3.5h7V9M11 6h.01M13 6h.01"/>',
  card: '<path d="M6 5a2 2 0 0 1 2-2h6l4 4v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2Z"/><path d="M9.5 6.5v3M12.5 6.5v3"/>',
  disc: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c5 5.5 5 12.5 0 18M12 3c-5 5.5-5 12.5 0 18"/>',
  network: '<path d="M8 20V5M4 9l4-4 4 4M16 4v15M12 15l4 4 4-4"/>',
  temp: '<path d="M14 14.5V5a2.5 2.5 0 0 0-5 0v9.5a4.5 4.5 0 1 0 5 0Z"/><path d="M11.5 9v8"/>',
  gpu: '<path d="m12 3 9 5-9 5-9-5 9-5Z"/><path d="m3 13 9 5 9-5"/>',
  apps: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18M7 6.5h.01M10 6.5h.01"/>',
  layers: '<path d="m12 3.5 9 4.7-9 4.7-9-4.7 9-4.7Z"/><path d="m3 12.4 9 4.7 9-4.7"/><path d="m3 16.4 9 4.7 9-4.7"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>',
  chev: '<path d="m9 5 7 7-7 7"/>',
  gear: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4"/>',
  moon: '<path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5Z"/>',
  up: '<path d="M12 16V4M7 9l5-5 5 5M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2"/>',
  trash: '<path d="M4 7h16M9.5 7V4.5h5V7M6.5 7l.8 12.5h9.4L17.5 7M10.2 10.5v5.5M13.8 10.5v5.5"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  palette: '<path d="M12 3a9 9 0 1 0 0 18c1.4 0 2-.9 2-1.9 0-1.5-1.2-1.7-1.2-2.9 0-.9.7-1.6 1.7-1.6H17a4 4 0 0 0 4-4C21 6.4 17 3 12 3Z"/><path d="M7.5 11.5h.01M10 7.5h.01M14.5 7.5h.01"/>',
  drop: '<path d="M12 3.5c3.5 4 6 7 6 10.3a6 6 0 0 1-12 0C6 10.5 8.5 7.5 12 3.5Z"/><path d="M12 17a3.2 3.2 0 0 0 3.2-3.2"/>',
  picture: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><circle cx="9" cy="10" r="1.6"/><path d="m4 17 4.5-4 3.5 3 3.5-4 4.8 5"/>',
  info: '<circle cx="12" cy="12" r="8.8"/><path d="M12 11.2V16M12 8h.01"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  check: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  quit: '<path d="M10 4H6.5A2.5 2.5 0 0 0 4 6.5v11A2.5 2.5 0 0 0 6.5 20H10M15.5 16.5 20 12l-4.5-4.5M20 12H9.5"/>',
  bolt: '<path d="M13 2.5 5 13.5h6L10.5 21.5 19 10h-6l0-7.5Z"/>',
  pin: '<path d="M9 3.5h6M10 3.5v6l-3.5 4.5h11L14 9.5v-6M12 14v6.5"/>',
  power: '<path d="M12 3v9M7 6.6a7.5 7.5 0 1 0 10 0"/>',
  warn: '<path d="M12 4 2.8 19.5h18.4L12 4Z"/><path d="M12 10v4.5M12 17h.01"/>',
};

const NS = 'http://www.w3.org/2000/svg';
export function s(tag, attrs = {}) {
  const e = document.createElementNS(NS, tag);
  for (const k in attrs) e.setAttribute(k, attrs[k]);
  return e;
}
/** h('div', {class:'a', onclick}, child, 'text'): names from the system are always set as text. */
export function h(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) e[k] = v;
    else if (k === 'style') Object.assign(e.style, v);
    else if (v !== null && v !== undefined && v !== false) e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.filter((x) => x !== null && x !== undefined && x !== false));
  return e;
}
export function ico(name) {
  const e = s('svg', { viewBox: '0 0 24 24', class: 'i', 'aria-hidden': 'true' });
  e.innerHTML = ICONS[name]; // fixed strings above, never data
  return e;
}
/** What a button holds: an icon and a word. */
export const label = (icon, text) => [ico(icon), text];
export const setText = (e, t) => { if (e.textContent !== t) e.textContent = t; };

// Memory counts in 1024s like Activity Monitor; storage and speeds in 1000s like Finder.
export function mem(b) {
  const m = b / 1048576;
  if (m >= 1000) return (m / 1024).toFixed(m / 1024 >= 10 ? 1 : 2) + ' GB';
  return (m >= 10 ? m.toFixed(0) : m.toFixed(1)) + ' MB';
}
export const disk = (b) => (b >= 1e12 ? (b / 1e12).toFixed(2) + ' TB' : b >= 1e9 ? (b / 1e9).toFixed(b >= 1e11 ? 0 : 1) + ' GB' : Math.round(b / 1e6) + ' MB');
export function rate(b) {
  if (b === null || b === undefined) return '–';
  if (b >= 1e6) return (b / 1e6).toFixed(b >= 1e8 ? 0 : 1) + ' MB/s';
  return Math.round(b / 1e3) + ' KB/s';
}
export const pct = (v) => (v === null || v === undefined ? '–' : v >= 10 || v < 0.05 ? v.toFixed(0) + '%' : v.toFixed(1) + '%');
export const deg = (v) => (v === null || v === undefined ? '–' : Math.round(v) + '°C');
export const memPct = (x) => (x.mem_used / x.mem_total) * 100;
export const diskPct = (x) => (1 - x.disk_free / x.disk_total) * 100;
export const PRESSURE = [['Normal', ''], ['Elevated', 'warn'], ['Critical', 'bad']];
export const pressure = (x) => PRESSURE[x.pressure ?? 0];
export const fullness = (p) => (p >= 95 ? 'bad' : p >= 85 ? 'warn' : '');
export const diskLevel = (x) => fullness(diskPct(x));
export function sub(r) {
  const n = r.count === 1 ? '1 process' : r.count + ' processes';
  return r.is_self ? n + ', this app' : n;
}

async function showLogo() {
  const src = await invoke('logo');
  if (src) document.querySelector('.mark').src = src;
}

// Theme
export const THEMES = [['dusk', 'Dusk'], ['ocean', 'Ocean'], ['amber', 'Amber'], ['glass', 'Glass']];
/** `clear` is null until the transparency slider has been used. */
export function look() {
  const { theme, mode, clear } = document.documentElement.dataset;
  return { theme, mode, clear: clear === undefined ? null : Number(clear) };
}
export function setLook(next) {
  const now = look();
  const apply = () => { window.applyLook(next); document.dispatchEvent(new Event('look')); };
  now.theme === next.theme && now.mode === next.mode ? apply() : melt(apply);
}
/** Keeps a control in step with the look for as long as it is on the page. */
export function follow(el, draw) {
  let seen = false;
  const run = () => {
    if (el.isConnected) seen = true;
    else if (seen) return document.removeEventListener('look', run);
    draw();
  };
  document.addEventListener('look', run);
  draw();
  return el;
}
/** The sun and moon switch. */
export function modeSwitch() {
  const b = h('button', { class: 'switch', role: 'switch', 'aria-label': 'Dark mode', title: 'Light or dark', onclick: () => chooseLook({ mode: look().mode === 'dark' ? 'light' : 'dark' }) }, h('i'), ico('sun'), ico('moon'));
  return follow(b, () => b.setAttribute('aria-checked', String(look().mode === 'dark')));
}
/** Shows the change at once, then saves it. Goes back if it cannot be saved. */
export async function chooseLook(change, before = look()) {
  const next = { ...look(), ...change };
  setLook(next);
  try { await invoke('set_look', next); } catch (e) { setLook(before); toast(String(e)); }
}

// Live data
export const live = { history: [], tick: null };
export async function connect(onTick) {
  const me = document.body.dataset.window;
  const take = (t) => {
    live.tick = t;
    const x = t.stats, last = live.history.at(-1);
    if (!last || x.t > last.t) {
      live.history.push({ t: x.t, cpu: x.cpu, gpu: x.gpu, mem: memPct(x), temp: x.temp, disk_read: x.disk_read ?? 0, disk_write: x.disk_write ?? 0, net_in: x.net_in ?? 0, net_out: x.net_out ?? 0 });
    }
    while (live.history.length && live.history[0].t < x.t - 600000) live.history.shift();
    onTick(t);
  };
  await listen('tick', (e) => take(e.payload), { target: { kind: 'WebviewWindow', label: me } });
  const sync = async () => {
    const on = document.visibilityState === 'visible';
    if (on) {
      const st = await invoke('start'); // refill what was missed while hidden
      live.history = st.history;
      if (st.last) take(st.last);
    }
    invoke('visible', { on });
  };
  await listen('logo', showLogo);
  await listen('look', (e) => { if (e.payload.from !== me) setLook(e.payload); });
  showLogo();
  document.addEventListener('visibilitychange', sync);
  document.addEventListener('contextmenu', (e) => e.preventDefault());
  await sync();
}

// Charts
function path(pts, x, y) {
  let d = '', pen = false;
  for (const p of pts) {
    if (p.v === null || p.v === undefined) { pen = false; continue; }
    d += (pen ? 'L' : 'M') + x(p.t).toFixed(1) + ' ' + y(p.v).toFixed(1);
    pen = true;
  }
  return d;
}
const SPAN = 180000;
export function spark(svg, keys, max) {
  const w = svg.clientWidth || 120, ht = svg.clientHeight || 30;
  const end = live.history.at(-1)?.t ?? 0;
  const pts = live.history.filter((p) => p.t >= end - SPAN);
  const top = max ?? Math.max(1e5, ...pts.flatMap((p) => keys.map((k) => p[k.key]))) * 1.15;
  const from = Math.max(end - SPAN, pts[0]?.t ?? 0);
  const x = (t) => (w * (t - from)) / Math.max(1, end - from);
  const y = (v) => ht - 1 - (Math.min(v, top) / top) * (ht - 4);
  svg.replaceChildren(...keys.flatMap((k) => {
    const d = path(pts.map((p) => ({ t: p.t, v: p[k.key] })), x, y);
    if (pts.length < 2 || !d) return [];
    return [s('path', { d: `${d}L${w} ${ht}L0 ${ht}Z`, class: 'area', fill: k.color }), s('path', { d, class: 'line', stroke: k.color })];
  }));
}
function niceMax(v) {
  const p = 10 ** Math.floor(Math.log10(v));
  return [1, 2, 4, 5, 10].map((m) => m * p).find((m) => m >= v);
}
/** A time chart with a crosshair readout. series: [{key, name, color}] */
export function chart({ series, fmt, max, min = 0, floor = 1 }) {
  const svg = s('svg', { role: 'img', 'aria-label': series.map((x) => x.name).join(' and ') + ' over the last ten minutes' });
  const tip = h('div', { class: 'tip', hidden: true });
  const el = h('div', { class: 'chart' }, svg, tip);
  let at = null;
  const L = 62, B = 20, T = 8;
  function draw() {
    const w = el.clientWidth, ht = el.clientHeight, pts = live.history;
    if (!w || pts.length < 2) return;
    const end = pts.at(-1).t, from = Math.max(pts[0].t, end - 600000);
    const top = max ?? niceMax(Math.max(floor, ...pts.flatMap((p) => series.map((k) => p[k.key] ?? 0))) * 1.05);
    const x = (t) => L + ((w - L - 6) * (t - from)) / (end - from);
    const y = (v) => ht - B - ((Math.min(Math.max(v, min), top) - min) / (top - min)) * (ht - B - T);
    const out = [];
    for (let i = 0; i <= 4; i += 2) {
      const v = min + ((top - min) * i) / 4;
      const label = s('text', { x: L - 8, y: y(v) + 4, 'text-anchor': 'end' });
      label.textContent = fmt(v);
      out.push(s('line', { x1: L, x2: w - 6, y1: y(v), y2: y(v), class: 'grid' }), label);
    }
    const ago = Math.round((end - from) / 1000);
    const a = s('text', { x: L, y: ht - 3 }), b = s('text', { x: w - 6, y: ht - 3, 'text-anchor': 'end' });
    a.textContent = ago >= 90 ? Math.round(ago / 60) + ' min ago' : ago + ' s ago';
    b.textContent = 'Now';
    out.push(a, b);
    for (const k of series) {
      const d = path(pts.map((p) => ({ t: p.t, v: p[k.key] })), x, y);
      if (series.length === 1) out.push(s('path', { d: `${d}L${x(end)} ${ht - B}L${x(from)} ${ht - B}Z`, class: 'area', fill: k.color }));
      out.push(s('path', { d, class: 'line', stroke: k.color }));
    }
    tip.hidden = at === null;
    if (at !== null) {
      const want = from + ((at - L) / (w - L - 6)) * (end - from);
      const p = pts.reduce((m, q) => (Math.abs(q.t - want) < Math.abs(m.t - want) ? q : m));
      const px = x(p.t);
      out.push(s('line', { x1: px, x2: px, y1: T, y2: ht - B, class: 'cross' }));
      for (const k of series) if (p[k.key] !== null) out.push(s('circle', { cx: px, cy: y(p[k.key]), r: 4, fill: k.color, stroke: 'var(--float)', 'stroke-width': 2 }));
      tip.replaceChildren(
        ...series.map((k) => h('div', {}, h('i', { style: { background: k.color } }), h('b', { class: 'num' }, fmt(p[k.key])), k.name)),
        h('div', { class: 'num' }, new Date(p.t).toLocaleTimeString()));
      tip.style.left = (px > w / 2 ? px - tip.offsetWidth - 12 : px + 12) + 'px';
    }
    svg.replaceChildren(...out);
  }
  el.onpointermove = (e) => { at = e.clientX - el.getBoundingClientRect().left; draw(); };
  el.onpointerleave = () => { at = null; draw(); };
  new ResizeObserver(draw).observe(el);
  el.draw = draw;
  return el;
}

// App icons, fetched once each
const icons = new Map();
export function tile(r, big) {
  const isApp = r.id.endsWith('.app');
  const size = big ? ' big' : '';
  const e = h('div', { class: 'tile' + size }, ico(isApp ? 'apps' : 'layers'));
  if (isApp) {
    if (!icons.has(r.id)) icons.set(r.id, invoke('icon', { id: r.id }).then((src) => { if (!src) icons.delete(r.id); return src; }));
    icons.get(r.id).then((src) => {
      if (!src) return;
      e.className = 'tile img' + size;
      e.replaceChildren(h('img', { src, alt: '' }));
    });
  }
  return e;
}

export function sortRows(rows, by) {
  if (by === 'name') return [...rows].sort((a, b) => a.name.localeCompare(b.name) || b.mem - a.mem);
  return [...rows].sort((a, b) => (b[by] ?? -1) - (a[by] ?? -1) || b.mem - a.mem);
}

/** A question over the window. The × in the corner, or Escape, means "never mind". */
export function dialog(title, kids, ...buttons) {
  const d = document.querySelector('#dialog');
  // Focused first, so a stray Return never does the dangerous thing.
  const x = h('button', { class: 'shut', 'aria-label': 'Cancel', title: 'Cancel', autofocus: true, onclick: () => d.close() }, ico('x'));
  if (kids.some((k) => k.querySelector('[autofocus]'))) x.removeAttribute('autofocus');
  d.replaceChildren(h('h3', {}, title), ...kids, ...(buttons.length ? [h('div', { class: 'acts' }, ...buttons)] : []), x);
  if (!d.open) d.showModal();
  return d;
}

// Quitting
let toastTimer;
export function toast(text, action) {
  const old = document.querySelector('.toast');
  old?.remove();
  clearTimeout(toastTimer);
  const t = h('div', { class: 'toast', role: 'status' }, text);
  if (action) t.append(h('button', { class: 'btn danger', onclick: () => { leave(t); action.run(); } }, action.label));
  (document.querySelector('dialog[open]') ?? document.body).append(t);
  if (!old) enter(t);
  toastTimer = setTimeout(() => leave(t), action ? 12000 : 4500);
}
export async function quit(r, force, askForce) {
  if (force) toast(`Closing ${r.name}…`);
  try {
    await invoke('quit', { id: r.id, force });
  } catch (e) {
    return toast(String(e));
  }
  if (force) return toast(`${r.name} is fully closed.`);
  toast(`Asked ${r.name} to quit.`);
  const asked = Date.now();
  setTimeout(() => {
    if (!(live.tick?.stats.t > asked + 1000)) return; // readings were paused, so nothing to judge by
    const now = live.tick.rows.find((x) => x.id === r.id);
    if (!now) return;
    toast(now.start === r.start ? `${r.name} is still open. It may be asking you to save.` : `Part of ${r.name} is still running.`, { label: 'Force Quit', run: () => askForce(now) });
  }, 7000);
}
