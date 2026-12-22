import { arrange, connect, deg, disk, diskLevel, diskPct, enter, h, ico, invoke, live, mem, memPct, pct, pressure, quit, rate, s, setText, sortRows, sub, tile } from './shared.js';

const $ = (q) => document.querySelector(q);
const ROUND = 2 * Math.PI * 37;
const RINGS = [
  ['Memory', memPct, (x) => mem(x.mem_used), (x) => pressure(x)[1]],
  ['Processor', (x) => x.cpu, (x) => x.watts.toFixed(1) + ' W', () => ''],
  ['Storage', diskPct, (x) => disk(x.disk_free) + ' free', diskLevel],
];
const rings = RINGS.map(([name, value, small, level]) => {
  const arc = s('circle', { cx: 42, cy: 42, r: 37, 'stroke-dasharray': ROUND, 'stroke-dashoffset': ROUND });
  const b = h('b', { class: 'num' }, '–'), sm = h('small', { class: 'num' }, '\u00a0');
  const svg = s('svg', { viewBox: '0 0 84 84', 'aria-hidden': 'true' });
  svg.append(s('circle', { cx: 42, cy: 42, r: 37 }), arc);
  $('#rings').append(h('div', { class: 'ring' }, h('div', {}, svg, b), h('span', {}, name), sm));
  return (x) => {
    const v = Math.min(100, value(x));
    arc.style.strokeDashoffset = ROUND * (1 - v / 100);
    arc.setAttribute('class', level(x));
    setText(b, v.toFixed(0) + '%');
    setText(sm, small(x));
  };
});
const trio = [['Temperature', (x) => deg(x.temp)], ['Download', (x) => rate(x.net_in)], ['Upload', (x) => rate(x.net_out)]].map(([name, f]) => {
  const b = h('b', { class: 'num' }, '–');
  $('#trio').append(h('div', {}, h('small', {}, name), b));
  return (x) => setText(b, f(x));
});

let by = 'mem', asking = null, hover = false;
const rows = new Map();
const list = $('#list');
list.onpointerenter = () => { hover = true; };
list.onpointerleave = () => { hover = false; render(); };

function make(r) {
  const name = h('div', { class: 'name cut' }, r.name), small = h('div', { class: 's cut num' }), val = h('span', { class: 'num' });
  const end = h('div', { class: 'acts' });
  const el = h('div', { class: 'item' }, tile(r), h('div', {}, name, small), end);
  const item = { el, r, mode: null };
  item.update = (r) => {
    item.r = r;
    const mode = asking === r.id ? 'ask' : 'idle';
    setText(val, by === 'mem' ? mem(r.mem) : pct(r.cpu));
    setText(small, mode === 'ask' ? 'Force loses unsaved work' : by === 'mem' ? sub(r) : mem(r.mem));
    if (mode === item.mode) return;
    const first = item.mode === null;
    item.mode = mode;
    el.classList.toggle('asking', mode === 'ask');
    if (mode === 'ask') {
      end.replaceChildren(
        h('button', { class: 'btn', onclick: () => { asking = null; quit(item.r, false, (x) => { asking = x.id; render(); }); render(); } }, 'Quit'),
        h('button', { class: 'btn kill', onclick: () => { asking = null; quit(item.r, true); render(); } }, 'Force'),
        h('button', { class: 'x', 'aria-label': 'Cancel', onclick: () => { asking = null; render(); } }, ico('x')));
    } else {
      end.replaceChildren(val, h('button', { class: 'x', 'aria-label': 'Quit ' + r.name, title: 'Quit ' + r.name, onclick: () => { asking = item.r.id; render(); } }, ico('x')));
    }
    if (!first) enter(end);
  };
  return item;
}

function render() {
  if (!live.tick) return;
  const show = sortRows(live.tick.rows.filter((r) => !r.protected), by).slice(0, 25);
  const ids = new Set(show.map((r) => r.id));
  for (const [id, it] of rows) if (!ids.has(id)) { it.el.remove(); rows.delete(id); }
  const fresh = new Set();
  for (const r of show) {
    if (!rows.has(r.id)) { const it = make(r); rows.set(r.id, it); list.append(it.el); fresh.add(it.el); }
    rows.get(r.id).update(r);
  }
  // Never shuffle rows under the pointer: a click must land on the app it was aimed at.
  if (!hover && !asking) arrange(list, show.map((r) => rows.get(r.id).el), fresh);
}

$('.pickby').append(ico('chev'));
$('#sort').onchange = (e) => { by = e.target.value; render(); list.scrollTop = 0; };
const pin = $('#pin');
const setPin = (on) => {
  pin.setAttribute('aria-pressed', on);
  pin.title = on ? 'Stays open. Click to let it close by itself.' : 'Keep open and on top';
};
pin.append(ico('pin'));
setPin(window.__PINNED__ === true);
pin.onclick = async () => {
  const on = pin.getAttribute('aria-pressed') !== 'true';
  setPin(on);
  try { await invoke('pin', { on }); } catch { setPin(!on); }
};
$('#open').onclick = () => invoke('open_main');
document.onkeydown = (e) => {
  if (e.key !== 'Escape') return;
  if (asking) { asking = null; render(); } else invoke('hide_popover');
};

connect(({ stats }) => {
  rings.forEach((f) => f(stats));
  trio.forEach((f) => f(stats));
  const [word, cls] = pressure(stats);
  $('.dot').className = 'dot ' + cls;
  setText($('#state'), `Memory pressure ${word.toLowerCase()}`);
  render();
});
