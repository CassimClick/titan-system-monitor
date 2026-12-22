import { THEMES, arrange, chart, chooseLook, connect, deg, dialog, disk, diskLevel, diskPct, enter, follow, fullness, h, ico, invoke, label, live, look, mem, memPct, modeSwitch, pct, pressure, quit, rate, s, setLook, setText, sortRows, spark, sub, tile, toast } from './shared.js';
import * as startup from './startup.js';
import * as uninstaller from './uninstall.js';

const $ = (q) => document.querySelector(q);
const ONE = 'var(--series-1)', TWO = 'var(--series-2)', THREE = 'var(--series-3)';
const count = (kind) => live.tick.rows.filter((r) => r.kind === kind).length;
const uptime = (x) => {
  if (!x) return '–';
  const d = Math.floor(x / 86400), hr = Math.floor((x % 86400) / 3600), m = Math.floor((x % 3600) / 60);
  return d ? `${d}d ${hr}h` : hr ? `${hr}h ${m}m` : `${m}m`;
};
const TIER = { E: 'Efficiency', P: 'Performance', S: 'Super' };
const speed = (x, label) => {
  const t = x.tiers.find((t) => t.label === label);
  return t ? (t.mhz / 1000).toFixed(1) + ' GHz' : '–';
};
const fan = (x) => (x.fans.length ? (x.fans[0] ? x.fans[0] + ' rpm' : 'Off') : 'None');
const hungriest = () => sortRows(live.tick.rows.filter((r) => !r.protected), 'mem')[0];

// id: icon, name, side panel value, which apps to list (none = the detail fills the window), sort
const PAGES = {
  overview: ['grid', 'Overview', () => '', 'app', 'mem'],
  memory: ['memory', 'Memory', (x) => pct(memPct(x)), 'all', 'mem'],
  cpu: ['cpu', 'Processor', (x) => pct(x.cpu), 'all', 'cpu'],
  temp: ['temp', 'Temperature', (x) => deg(x.temp), 'all', 'cpu'],
  storage: ['storage', 'Storage', (x) => pct(diskPct(x))],
  network: ['network', 'Network', (x) => rate(x.net_in)],
  all: ['grid', 'Everything', () => live.tick.rows.length, 'all', 'mem'],
  app: ['apps', 'Apps', () => count('app'), 'app', 'mem'],
  background: ['layers', 'Background', () => count('background'), 'background', 'mem'],
  system: ['lock', 'System', () => count('system'), 'system', 'mem'],
  startup: ['power', 'Startup', () => ''],
  uninstall: ['trash', 'Uninstaller', () => ''],
  settings: ['gear', 'Settings', () => ''],
};
const navs = {};
for (const [id, [icon, name]] of Object.entries(PAGES)) {
  if (id === 'settings') break;
  if (id === 'memory') $('#nav').append(h('h3', {}, 'Monitor'));
  if (id === 'all') $('#nav').append(h('h3', {}, 'Running now'));
  if (id === 'startup') $('#nav').append(h('h3', {}, 'Manage'));
  const n = h('span', { class: 'num' });
  const b = h('button', { class: 'nav', onclick: () => go(id) }, ico(icon), h('span', {}, name), n);
  navs[id] = { b, n };
  $('#nav').append(b);
}
// Settings at the bottom left, light and dark at the bottom right
navs.settings = { b: h('button', { class: 'gear', 'aria-label': 'Settings', title: 'Settings', onclick: () => go('settings') }, ico('gear')), n: h('span') };
$('#foot').append(navs.settings.b, modeSwitch());

// Building blocks for the detail side
const well = (title, side, ...kids) => h('section', { class: 'well' }, h('header', {}, h('h3', {}, ...[title].flat()), side), ...kids);
const legend = (items, box) => h('div', { class: 'legend' + (box ? ' box' : '') }, ...items.map(([c, n, b]) => h('span', {}, h('i', { style: { background: c } }), n, b)));
function head(title, lead) {
  const a = h('h1'), b = h('p', { class: 'lead num' });
  return [[a, b], (x) => { setText(a, title(x)); setText(b, lead(x)); }];
}
function facts(defs) {
  const dds = defs.map(() => h('dd', { class: 'num' }, '–'));
  const el = h('dl', { class: 'facts' }, ...defs.map(([name], i) => h('div', {}, h('dt', {}, name), dds[i])));
  return [[el], (x) => defs.forEach(([, f], i) => setText(dds[i], String(f(x))))];
}
function one(title, key, opts) {
  const c = chart({ series: [{ key, name: title, color: ONE }], ...opts });
  return [[well(title, null, c)], () => c.draw()];
}
function two(title, a, b) {
  const va = h('b', { class: 'num' }), vb = h('b', { class: 'num' });
  const c = chart({ series: [{ ...a, color: ONE }, { ...b, color: TWO }], fmt: rate, floor: 1e5 });
  return [[well(title, legend([[ONE, a.name, va], [TWO, b.name, vb]]), c)], (x) => { c.draw(); setText(va, rate(x[a.key])); setText(vb, rate(x[b.key])); }];
}
/** Makes one of the parts take all the height that is left. */
const tall = ([els, upd]) => { els[0].classList.add('tall'); return [els, upd]; };
const peak = (key) => () => rate(Math.max(...live.history.map((p) => p[key])));
const join = (...parts) => [parts.flatMap((p) => p[0]), (x) => parts.forEach((p) => p[1](x))];
const KINDS = { 'built-in': ['storage', 'Built in'], usb: ['usb', 'USB drive'], card: ['card', 'Memory card'], image: ['disc', 'Disk image'], network: ['globe', 'Network drive'], external: ['storage', 'External drive'] };
/** One card per drive. They come and go as drives are plugged in and ejected. */
function drives() {
  const grid = h('div', { class: 'drives' }), cards = new Map();
  const make = (d) => {
    const [icon, kind] = KINDS[d.kind];
    const free = h('b', { class: 'num' }), used = h('small', { class: 'num' }), share = h('small', { class: 'num' }), bar = h('i');
    const el = h('section', { class: 'well drive', title: d.id }, h('div', { class: 'tile' }, ico(icon)),
      h('div', { style: { minWidth: 0 } }, h('h3', { class: 'cut' }, d.name), h('small', {}, kind + (d.read_only ? ', read only' : ''))),
      free, h('div', { class: 'track' }, bar), used, share);
    return [el, (x) => {
      const p = (1 - x.free / x.total) * 100;
      setText(free, x.read_only ? disk(x.total) : disk(x.free) + ' free');
      setText(used, `${disk(x.total - x.free)} of ${disk(x.total)} used`);
      setText(share, pct(p));
      bar.style.width = p + '%';
      bar.className = x.read_only ? 'calm' : fullness(p); // a read-only disk is always full, which is fine
    }];
  };
  return [[grid], ({ drives: all }) => {
    const key = (d) => d.id + d.name + d.kind + d.read_only;
    const now = new Set(all.map(key));
    for (const [k, [el]] of cards) if (!now.has(k)) { el.remove(); cards.delete(k); }
    all.forEach((d, i) => {
      if (!cards.has(key(d))) cards.set(key(d), make(d));
      const [el, upd] = cards.get(key(d));
      if (grid.children[i] !== el) grid.insertBefore(el, grid.children[i] ?? null);
      upd(d);
    });
  }];
}

// Overview's top: the whole Mac at a glance
const HEADLINE = ['Your Mac is running well', 'Memory is getting tight', 'Your Mac is out of memory'];
const strip = (() => {
  const gauges = [
    ['memory', 'Memory', (x) => pct(memPct(x)), [{ key: 'mem', color: ONE }], 100],
    ['cpu', 'Processor', (x) => pct(x.cpu), [{ key: 'cpu', color: ONE }], 100],
    ['temp', 'Temperature', (x) => deg(x.temp), [{ key: 'temp', color: ONE }], 110],
    ['storage', 'Storage', (x) => pct(diskPct(x)), null],
    ['network', 'Network', (x) => rate(x.net_in), [{ key: 'net_in', color: ONE }, { key: 'net_out', color: TWO }]],
  ].map(([id, name, val, keys, max]) => {
    const v = h('b', { class: 'num' }, '–'), g = s('svg', { class: 'spark', 'aria-hidden': 'true' }), bar = h('i');
    const el = h('button', { class: 'gauge', title: 'Open ' + name, onclick: () => go(id) }, h('div', { class: 'tile' }, ico(PAGES[id][0])), h('div', {}, h('small', {}, name), v),
      h('div', { class: 'under' }, keys ? g : h('div', { class: 'track' }, bar)));
    return [el, (x) => {
      setText(v, val(x));
      if (keys) spark(g, keys, max); else { bar.style.width = diskPct(x) + '%'; bar.className = diskLevel(x); }
    }];
  });
  const [els, title] = head((x) => HEADLINE[x.pressure ?? 0], (x) => {
    const r = hungriest();
    return `${mem(x.mem_used)} of ${mem(x.mem_total)} memory in use, ${disk(x.disk_free)} storage free.${r ? ` ${r.name} is using the most memory, ${mem(r.mem)}.` : ''}`;
  });
  $('#strip').append(...els, h('div', { class: 'gauges' }, ...gauges.map((g) => g[0])));
  return (x) => { title(x); gauges.forEach((g) => g[1](x)); };
})();

const BUILD = {
  memory() {
    const parts = [['mem_app', 'Apps', ONE], ['mem_wired', 'Reserved by macOS', TWO], ['mem_compressed', 'Compressed', THREE]];
    const segs = parts.map(([, , c]) => h('i', { style: { background: c } })), vals = [...parts, 0].map(() => h('b', { class: 'num' }));
    const split = well('Where it goes', null, h('div', { class: 'stack' }, ...segs), legend([...parts.map(([, n, c], i) => [c, n, vals[i]]), ['var(--track)', 'Available', vals[3]]], true));
    return join(head((x) => `${pct(memPct(x))} of memory in use`, (x) => `Memory pressure is ${pressure(x)[0].toLowerCase()}. ${mem(x.swap)} has spilled over to your disk, which slows things down.`),
      one('Last ten minutes', 'mem', { max: 100, fmt: pct }),
      [[split], (x) => {
        parts.forEach(([k], i) => { segs[i].style.width = (x[k] / x.mem_total) * 100 + '%'; setText(vals[i], mem(x[k])); });
        setText(vals[3], mem(Math.max(0, x.mem_total - x.mem_used)));
      }],
      facts([['Used', (x) => mem(x.mem_used)], ['Installed', (x) => mem(x.mem_total)], ['On disk', (x) => mem(x.swap)]]));
  },
  cpu() {
    const grid = h('div', { class: 'cores' }), cells = [];
    return join(head((x) => `Processor at ${pct(x.cpu)}`, (x) => `${x.tiers.reduce((n, t) => n + t.cores.length, 0)} cores, drawing ${x.watts.toFixed(1)} watts. Your Mac has been on for ${uptime(x.uptime)}.`),
      one('Last ten minutes', 'cpu', { max: 100, fmt: pct }),
      [[well('Cores', null, grid)], (x) => {
        const cores = x.tiers.flatMap((t) => t.cores.map((v, i) => [`${TIER[t.label] ?? 'Core'} ${i + 1}`, v]));
        grid.style.gridTemplateRows = `repeat(${Math.ceil(cores.length / 2)}, auto)`;
        cores.forEach(([name, v], i) => {
          if (!cells[i]) {
            const bar = h('i'), val = h('span', { class: 'num' });
            grid.append(h('div', {}, h('span', { class: 'cut' }, name), h('div', { class: 'track one' }, bar), val));
            cells[i] = [bar, val];
          }
          cells[i][0].style.width = v + '%';
          setText(cells[i][1], v.toFixed(0) + '%');
        });
      }],
      facts([['Graphics', (x) => pct(x.gpu)], ['Efficiency', (x) => speed(x, 'E')], ['Performance', (x) => speed(x, 'P')]]));
  },
  temp: () => join(head((x) => `Running at ${deg(x.temp)}`, () => 'Heat comes from work, so the busiest apps are listed first.'),
    one('Processor temperature', 'temp', { min: 20, max: 110, fmt: deg }),
    facts([['Processor', (x) => deg(x.temp)], ['Graphics', (x) => deg(x.gpu_temp)], ['Fan', fan], ['Power', (x) => x.watts.toFixed(1) + ' W'],
      ['Battery', (x) => (x.battery === null ? 'None' : x.battery + '%' + (x.charging ? ', charging' : ''))]])),
  storage: () => join(head((x) => `${disk(x.disk_free)} free`, (x) => `${disk(x.disk_total - x.disk_free)} of ${disk(x.disk_total)} is taken.${diskPct(x) >= 85 ? ' macOS slows down when the disk is nearly full.' : ''}${x.drives.length > 1 ? '' : ' Drives and cards you plug in show up here too.'}`),
    drives(), tall(two('Disk activity', { key: 'disk_read', name: 'Read' }, { key: 'disk_write', name: 'Written' })),
    facts([['Fastest read', peak('disk_read')], ['Fastest write', peak('disk_write')]])),
  network: () => join(head((x) => `${rate(x.net_in)} down, ${rate(x.net_out)} up`, () => 'Everything going through Wi-Fi and Ethernet.'),
    tall(two('Last ten minutes', { key: 'net_in', name: 'Download' }, { key: 'net_out', name: 'Upload' })),
    facts([['Fastest download', peak('net_in')], ['Fastest upload', peak('net_out')]])),
  startup: () => [startup.page(), () => {}],
  settings: () => join(head(() => 'Settings', () => 'Make Titan yours. Themes apply right away.'), [[themes(), logos(), about()], () => {}]),
};

function themes() {
  const picks = THEMES.map(([id, name]) => {
    const mini = h('div', { class: 'mini wash', 'data-theme': id, 'aria-hidden': 'true' }, h('i'), h('span', {}, h('b'), h('u'), h('u'), h('u')));
    return [id, mini, h('button', { class: 'pick', role: 'radio', onclick: () => chooseLook({ theme: id }) }, mini, name)];
  });
  const grid = h('div', { class: 'picks', role: 'radiogroup', 'aria-label': 'Theme' }, ...picks.map((p) => p[2]));
  return well(label('palette', 'Theme'), modeSwitch(), follow(grid, () => {
    const now = look();
    for (const [id, mini, el] of picks) { mini.dataset.mode = now.mode; el.setAttribute('aria-checked', String(now.theme === id)); }
  }), transparency());
}

/** How see-through the windows are, in every theme. Moves live, and is saved when let go. */
function transparency() {
  const out = h('output', { class: 'num' }), reset = h('button', { title: 'Back to what suits the theme', onclick: () => chooseLook({ clear: null }) }, 'Reset');
  let before = null;
  const slide = h('input', { type: 'range', min: 0, max: 100, step: 1, 'aria-label': 'Transparency',
    oninput: () => { before ??= look(); setLook({ ...look(), clear: Number(slide.value) }); },
    onchange: () => { chooseLook({ clear: Number(slide.value) }, before ?? look()); before = null; } });
  const box = h('div', { class: 'clear' }, h('b', {}, ...label('drop', 'Transparency')), h('small', {}, 'Solid'), slide, h('small', {}, 'See-through'), out, reset);
  return follow(box, () => {
    const { clear } = look(), usual = getComputedStyle(document.documentElement).getPropertyValue('--usual') * 100;
    const v = clear ?? Math.round(usual);
    slide.value = v;
    slide.style.setProperty('--at', v + '%');
    slide.setAttribute('aria-valuetext', v + '% see-through');
    setText(out, v + '%');
    reset.disabled = clear === null;
  });
}

function about() {
  const pic = h('img', { alt: '' }), version = h('span', { class: 'num' }), date = h('span', { class: 'num' });
  invoke('logo').then((src) => { if (src) pic.src = src; });
  invoke('about').then((a) => { setText(version, 'Version ' + a.version); setText(date, 'Released ' + a.released); });
  return well(label('info', 'About'), null, h('div', { class: 'about' }, pic,
    h('div', {}, h('b', { class: 'app-name' }, 'Titan'), h('span', {}, version, ' · ', date)),
    h('div', {}, h('b', {}, 'Developed by Cassim Mushi'), h('span', {}, '© 2026 Cassim Mushi'))));
}

function logos() {
  const grid = h('div', { class: 'picks logos', role: 'radiogroup', 'aria-label': 'Logo' });
  const state = h('p', { role: 'status' });
  const save = h('button', { class: 'btn solid', disabled: true }, ...label('check', 'Save Logo'));
  const file = h('input', { type: 'file', accept: '.png,image/png', hidden: true, 'aria-label': 'Upload a logo' });
  let saved = null, pick = null, list = [], fresh = false;
  const draw = () => {
    grid.replaceChildren(
      ...list.map((l) => h('button', { class: 'pick', role: 'radio', 'aria-checked': String(l.id === pick), onclick: () => { pick = l.id; draw(); } }, h('img', { src: l.src, alt: '' }), l.name)),
      h('button', { class: 'pick', onclick: () => file.click() }, h('span', { class: 'plus' }, ico('up')), list.some((l) => l.id === 'custom') ? 'Replace' : 'Upload'));
    const changed = pick !== saved || (fresh && pick === 'custom');
    save.disabled = !changed;
    setText(state, changed ? 'Not saved yet.' : '');
  };
  const load = async () => {
    const r = await invoke('logos');
    list = r.list; saved = pick = r.chosen; fresh = false;
    draw();
  };
  file.onchange = async () => {
    const f = file.files[0];
    file.value = '';
    if (!f) return;
    if (f.type !== 'image/png') return toast('Choose a PNG picture.');
    if (f.size > 2 * 1024 * 1024) return toast(`That picture is ${(f.size / 1048576).toFixed(1)} MB. Choose a PNG under 2 MB.`);
    const url = await new Promise((done, fail) => { const r = new FileReader(); r.onload = () => done(r.result); r.onerror = () => fail(r.error); r.readAsDataURL(f); }).catch(() => '');
    try {
      const src = await invoke('upload_logo', { data: url.split(',')[1] ?? '' });
      list = [...list.filter((l) => l.id !== 'custom'), { id: 'custom', name: 'Your picture', src }];
      pick = 'custom'; fresh = true;
      draw();
    } catch (e) { toast(String(e)); }
  };
  save.onclick = async () => {
    save.disabled = true;
    try { await invoke('save_logo', { id: pick }); await load(); toast('Logo saved.'); } catch (e) { toast(String(e)); draw(); }
  };
  load();
  return well(label('picture', 'Logo'), h('div', { class: 'save' }, state, save), h('p', {}, 'Used in the Dock, the menu bar and this window. Upload a PNG of up to 2 MB. Square with a clear background works best.'), grid, file);
}

function confirmForce(r) {
  const d = dialog(`Force quit ${r.name}?`,
    [h('p', {}, `This closes ${r.count === 1 ? 'the app' : `all ${r.count} of its processes`}, its menu bar icon and anything it started. It stays closed until you open it or log in again. Unsaved work is lost.`)],
    h('button', { class: 'btn', onclick: () => { d.close(); quit(r, false, confirmForce); } }, ...label('quit', 'Quit Normally')),
    h('button', { class: 'btn kill', onclick: () => { d.close(); quit(r, true); } }, ...label('bolt', 'Force Quit')));
}

/** The detail side for one app. */
function appDetail(first) {
  let r = first, busy = false;
  const lead = h('p', { class: 'lead num' }), kids = h('div');
  const [f, upd] = facts([['Memory', () => mem(r.mem)], ['Share', (x) => pct((r.mem / x.mem_total) * 100)], ['Processor', () => pct(r.cpu)]]);
  const bar = h('i');
  const scroll = h('div', { class: 'scroll' },
    BUILD[page] && h('button', { class: 'back', onclick: () => choose(null) }, ico('chev'), PAGES[page][1]),
    h('div', { class: 'who' }, tile(r, true), h('div', { style: { minWidth: 0 } }, h('h1', { title: r.id }, r.name), lead)),
    ...f, h('div', { class: 'track' }, bar), h('h3', { class: 'over' }, 'Processes'), kids);
  const foot = r.protected
    ? h('p', { class: 'lock' }, ico('lock'), r.is_self ? 'This is Titan itself. Right-click its menu bar icon to quit.' : 'Protected. Closing this could disrupt your Mac.')
    : h('div', { class: 'acts foot-acts' },
      h('button', { class: 'btn big', onclick: () => quit(r, false, confirmForce) }, ...label('quit', 'Quit')),
      h('button', { class: 'btn big kill', onclick: () => confirmForce(r) }, ...label('bolt', 'Force Quit')));
  async function list() {
    if (busy || kids.matches(':hover')) return; // leave it alone while it is being pointed at
    busy = true;
    const all = await invoke('children', { id: r.id }).finally(() => { busy = false; });
    kids.replaceChildren(...all.map((k) => h('div', { class: 'kid' },
      h('span', { class: 'cut' }, k.name, k.own ? null : h('small', {}, '  started by it')), h('span', { class: 'r num' }, mem(k.mem)), h('span', { class: 'r num' }, pct(k.cpu)),
      r.protected ? h('span') : h('button', { 'aria-label': 'Stop ' + k.name, onclick: async (e) => {
        const b = e.currentTarget;
        if (b.dataset.sure !== '1') { b.dataset.sure = '1'; b.textContent = 'Sure?'; return; }
        try { await invoke('stop_process', { id: r.id, pid: k.pid, start: k.start, force: true }); b.closest('.kid').remove(); toast(`Stopped ${k.name}.`); } catch (err) { toast(String(err)); }
      } }, 'Stop'))));
  }
  return [[scroll, foot], (x) => {
    r = live.tick.rows.find((q) => q.id === r.id) ?? r;
    upd(x);
    const share = (r.mem / x.mem_total) * 100;
    bar.style.width = Math.min(100, share) + '%';
    bar.className = share >= 30 ? 'bad' : share >= 12 ? 'warn' : '';
    setText(lead, `${sub(r)}${share >= 12 ? '. One of the biggest users of memory right now.' : '.'}`);
    list();
  }];
}

// State: a page, and maybe an app picked from its list
let page = 'overview', picked = null, shown = null, update = () => {}, by = 'mem', query = '', hover = false;
const rows = new Map();
const body = $('#rows');
const empty = h('p', { class: 'empty' });
body.onpointerenter = () => { hover = true; };
body.onpointerleave = () => { hover = false; renderList(); };

function showDetail() {
  if (page === 'uninstall') return;
  const r = picked && live.tick?.rows.find((q) => q.id === picked);
  const key = page + '|' + (r ? r.id : '');
  if (key === shown) return;
  shown = key;
  const [els, upd] = r ? appDetail(r) : BUILD[page] ? BUILD[page]() : [[h('p', { class: 'empty' }, 'Nothing running here.')], () => {}];
  $('#detail').replaceChildren(...(r ? els : [h('div', { class: 'scroll' }, ...els)]));
  enter($('#detail').firstElementChild); // the buttons below stay put
  update = upd;
}

function choose(id) {
  picked = id;
  renderList();
  showDetail();
  if (live.tick) update(live.tick.stats);
}

function make(first) {
  const val = h('span'), second = h('small'), small = h('div', { class: 's cut' });
  const item = { el: null };
  item.el = h('button', { class: 'app', onclick: () => choose(first.id) }, tile(first),
    h('div', { style: { minWidth: 0 } }, h('div', { class: 'name cut' }, first.name), small), h('div', { class: 'val num' }, val, second));
  item.update = (r) => {
    setText(val, by === 'cpu' ? pct(r.cpu) : mem(r.mem));
    setText(second, by === 'cpu' ? mem(r.mem) : pct(r.cpu));
    setText(small, sub(r));
    r.id === picked ? item.el.setAttribute('aria-current', 'true') : item.el.removeAttribute('aria-current');
  };
  return item;
}

function renderList(force) {
  const want = PAGES[page][3], cleaning = page === 'uninstall';
  $('#lists').hidden = !want;
  $('#strip').hidden = page !== 'overview';
  $('#installed').hidden = !cleaning;
  $('#main').className = 'main' + (page === 'overview' ? ' short' : want || cleaning ? '' : ' wide');
  $('.search').style.visibility = want || cleaning ? '' : 'hidden';
  if (!live.tick || !want) return;
  const q = query.trim().toLowerCase();
  const show = sortRows(live.tick.rows.filter((r) => (want === 'all' || r.kind === want) && (!q || r.name.toLowerCase().includes(q))), by);
  // The app pages are about one app at a time, so one is always picked. Elsewhere a closed app returns to the page.
  if (picked && !live.tick.rows.some((r) => r.id === picked)) picked = null;
  if (!picked && !BUILD[page] && show.length) picked = show[0].id;
  const ids = new Set(show.map((r) => r.id));
  for (const [id, it] of rows) if (!ids.has(id)) { it.el.remove(); rows.delete(id); }
  empty.remove();
  const fresh = new Set();
  for (const r of show) {
    if (!rows.has(r.id)) { const it = make(r); rows.set(r.id, it); body.append(it.el); fresh.add(it.el); }
    rows.get(r.id).update(r);
  }
  // Never shuffle rows under the pointer: a click must land on the app it was aimed at.
  if (force || !hover) arrange(body, show.map((r) => rows.get(r.id).el), fresh, force !== 'page');
  if (!show.length) { setText(empty, q ? `Nothing running matches “${query.trim()}”.` : 'Nothing running here.'); body.append(empty); }
  setText($('#count'), `${show.length} ${want === 'app' ? (show.length === 1 ? 'app' : 'apps') : 'running'}`);
  $('#count').title = want === 'all' || want === 'system' ? `macOS keeps ${live.tick.hidden} more system processes private.` : '';
}

function go(id) {
  page = id;
  picked = null;
  shown = null;
  by = PAGES[id][4] ?? 'mem';
  $('#sort').value = by;
  for (const k in navs) k === id ? navs[k].b.setAttribute('aria-current', 'page') : navs[k].b.removeAttribute('aria-current');
  setText($('#where'), PAGES[id][1]);
  body.scrollTop = 0;
  renderList('page');
  enter(...[$('#strip'), $('#lists'), $('#installed')].filter((e) => !e.hidden));
  update = () => {};
  if (id === 'uninstall') uninstaller.open(query);
  else uninstaller.close();
  if (id !== 'startup') startup.close();
  if (live.tick || id === 'settings' || id === 'startup') showDetail();
  if (live.tick) { strip(live.tick.stats); update(live.tick.stats); }
}

$('.pickby').append(ico('chev'));
$('#sort').onchange = (e) => { by = e.target.value; renderList(true); body.scrollTop = 0; };
$('.search').prepend(ico('search'));
$('#search').oninput = (e) => { query = e.target.value; renderList(true); if (page === 'uninstall') uninstaller.search(query); };
document.addEventListener('keydown', (e) => {
  if (e.metaKey && e.key === ',') { e.preventDefault(); go('settings'); }
  if (e.metaKey && e.key === 'f') { e.preventDefault(); $('#search').focus(); }
  if (e.key !== 'Escape' || $('#dialog').open) return;
  if (document.activeElement === $('#search')) { $('#search').value = query = ''; $('#search').oninput({ target: $('#search') }); $('#search').blur(); } else if (picked && BUILD[page]) choose(null);
});
go('overview');
connect(({ stats }) => {
  for (const id in PAGES) setText(navs[id].n, String(PAGES[id][2](stats)));
  renderList();
  showDetail();
  if (page === 'overview') strip(stats);
  update(stats);
});
