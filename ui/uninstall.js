// The Uninstaller page: every installed app, what it left on the disk, and one button to remove it.
import { dialog, disk, enter, h, invoke, label as face, setText, tile, toast } from './shared.js';

const $ = (q) => document.querySelector(q);
const body = $('#installed-rows');
const size = (b) => (b === null || b === undefined ? '–' : b >= 1e9 ? disk(b) : b >= 1e6 ? Math.round(b / 1e6) + ' MB' : Math.max(1, Math.round(b / 1e3)) + ' KB');
let apps = [], picked = null, query = '', turn = 0, busy = false;
const FOLD = ['Temporary files', 'Crash reports', 'Scripts', 'Website data'];
const sizes = new Map();
const els = new Map();

const shown = () => {
  const q = query.trim().toLowerCase();
  const v = apps.filter((a) => !q || a.name.toLowerCase().includes(q));
  return $('#installed-sort').value === 'size' ? v.sort((a, b) => (sizes.get(b.id) ?? -1) - (sizes.get(a.id) ?? -1)) : v;
};

function draw() {
  const list = shown();
  body.replaceChildren(...list.map((a) => {
    if (!els.has(a.id)) {
      const val = h('div', { class: 'val num' });
      els.set(a.id, { val, el: h('button', { class: 'app', onclick: () => pick(a) }, tile(a), h('div', { style: { minWidth: 0 } }, h('div', { class: 'name cut' }, a.name), h('div', { class: 's cut' }, a.version ? 'Version ' + a.version : '')), val) });
    }
    const { el, val } = els.get(a.id);
    setText(val, sizes.has(a.id) ? size(sizes.get(a.id)) : '…');
    a.id === picked ? el.setAttribute('aria-current', 'true') : el.removeAttribute('aria-current');
    return el;
  }));
  if (!list.length) body.append(h('p', { class: 'empty' }, query ? `No installed app matches “${query.trim()}”.` : 'Looking for apps…'));
  setText($('#installed-count'), `${list.length} installed`);
}

const intro = () => $('#detail').replaceChildren(h('div', { class: 'scroll' }, h('h1', {}, 'Uninstall an app'),
  h('p', { class: 'lead' }, 'Choose an app on the left. Titan finds the app and everything it left around your Mac, asks once, then deletes it for good. Nothing goes to the Trash. Apps that come with macOS are not listed.')));

export async function open(q) {
  const mine = ++turn;
  query = q;
  picked = null;
  intro();
  draw();
  const found = await invoke('installed');
  if (mine !== turn) return;
  apps = found;
  draw();
  // One at a time, so a small Mac is never swamped.
  for (const a of found) {
    if (sizes.has(a.id)) continue;
    const n = await invoke('app_size', { id: a.id });
    if (mine !== turn) return;
    sizes.set(a.id, n);
    const row = els.get(a.id);
    if (row) setText(row.val, size(n));
  }
  if ($('#installed-sort').value === 'size') draw();
}
export const close = () => { turn++; };
export function search(q) { query = q; draw(); }
$('#installed-sort').onchange = () => { draw(); body.scrollTop = 0; };

async function pick(a) {
  picked = a.id;
  draw();
  const mine = turn;
  const lead = h('p', { class: 'lead num' }, 'Looking for its files…'), files = h('div');
  const go = h('button', { class: 'btn big kill', disabled: true }, ...face('trash', 'Uninstall'));
  $('#detail').replaceChildren(
    h('div', { class: 'scroll' }, h('div', { class: 'who' }, tile(a, true), h('div', { style: { minWidth: 0 } }, h('h1', { title: a.id }, a.name), lead)), files),
    h('div', { class: 'acts foot-acts' }, go));
  enter($('#detail').firstElementChild);
  let items;
  try { items = await invoke('uninstall_plan', { id: a.id }); } catch (e) { return setText(lead, String(e)); }
  if (mine !== turn || picked !== a.id) return;
  const keep = new Set();
  const chosen = () => items.filter((i) => !keep.has(i.path));
  const total = () => chosen().reduce((n, i) => n + (i.size ?? 0), 0);
  const label = () => setText(lead, `${chosen().length} of ${items.length} ${items.length === 1 ? 'item' : 'items'} chosen, ${size(total())}.`);
  // Small things an app has dozens of share one line.
  const lines = [];
  for (const i of items) {
    const same = FOLD.includes(i.kind) && lines.find((l) => l[0].kind === i.kind);
    same ? same.push(i) : lines.push([i]);
  }
  files.replaceChildren(h('h3', { class: 'over' }, 'What will be deleted'), ...lines.map((l, n) => {
    const box = h('input', { type: 'checkbox', checked: true, disabled: n === 0, onchange: () => { for (const i of l) box.checked ? keep.delete(i.path) : keep.add(i.path); label(); } });
    const sum = l.some((i) => i.size !== null) ? l.reduce((t, i) => t + (i.size ?? 0), 0) : null;
    return h('label', { class: 'file', title: l.map((i) => i.path).join('\n') }, box,
      h('span', { style: { minWidth: 0 } }, h('b', {}, l[0].kind), h('small', { class: 'cut' }, '\u200e' + (l.length > 1 ? `${l.length} items` : l[0].path))), h('span', { class: 'num' }, size(sum)));
  }));
  enter(files);
  label();
  go.disabled = busy;
  go.onclick = () => confirm(a, chosen(), total());
}

function confirm(a, items, total) {
  const files = items.length - 1;
  const d = dialog(`Uninstall ${a.name}?`,
    [h('p', {}, `Titan closes ${a.name} and deletes it${files ? ` with ${files} ${files === 1 ? 'file or folder' : 'files and folders'} it left behind` : ''}, ${size(total)} in all. Its settings and saved data go too. `, h('b', {}, 'This cannot be undone.'))],
    h('button', { class: 'btn kill', onclick: () => { d.close(); run(a, items); } }, ...face('trash', 'Delete Forever')));
}

async function run(a, items) {
  busy = true;
  document.querySelectorAll('.btn.big').forEach((b) => { b.disabled = true; });
  toast(`Uninstalling ${a.name}… macOS may ask for your password.`);
  let done;
  try {
    done = await invoke('uninstall', { id: a.id, paths: items.map((i) => i.path) });
  } catch (e) {
    busy = false;
    document.querySelectorAll('.btn.big').forEach((b) => { b.disabled = false; });
    return toast(String(e));
  }
  busy = false;
  apps = apps.filter((x) => x.id !== a.id);
  els.delete(a.id);
  if (picked === a.id && !$('#installed').hidden) { picked = null; intro(); }
  draw();
  toast(`${a.name} is gone for good. ${size(done.freed)} freed.`);
  if (done.failed.length) {
    const d = dialog(`${a.name} is gone, but some files stayed`, [h('p', {}, 'macOS did not let Titan delete these. Allow Titan under Full Disk Access in System Settings, Privacy & Security, or delete them in Finder.'), h('ul', {}, ...done.failed.map((p) => h('li', {}, p)))],
      h('button', { class: 'btn solid', onclick: () => d.close() }, ...face('check', 'OK')));
  } else if (done.empty) {
    const d = dialog(`${a.name} is gone for good`, [h('p', {}, `${size(done.freed)} freed. macOS keeps ${done.empty === 1 ? 'one empty folder' : `${done.empty} empty folders`} with a tiny marker file that no app may delete. ${a.name}’s data in ${done.empty === 1 ? 'it is' : 'them is'} deleted.`)],
      h('button', { class: 'btn solid', onclick: () => d.close() }, ...face('check', 'OK')));
  }
}
