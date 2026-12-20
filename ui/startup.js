// The Startup page: what opens by itself when you log in, with ways to add and remove.
import { dialog, enter, h, ico, invoke, label, setText, tile, toast } from './shared.js';

const $ = (q) => document.querySelector(q);
let turn = 0;

const onOff = (name, on, change) => h('button', { class: 'onoff', role: 'switch', 'aria-checked': String(on), 'aria-label': name, onclick: async (e) => {
  const b = e.currentTarget, next = b.getAttribute('aria-checked') !== 'true';
  b.setAttribute('aria-checked', String(next)); // show it at once, go back if macOS refuses
  b.disabled = true;
  try { await change(next); } catch (err) { b.setAttribute('aria-checked', String(!next)); toast(String(err)); }
  b.disabled = false;
} }, h('i'));
const row = (pic, name, note, act) => h('div', { class: 'boot' }, pic, h('div', { style: { minWidth: 0 } }, h('b', { class: 'cut' }, name), h('small', { class: 'cut' }, note)), act);
const pic = (e, other = '') => tile({ id: e.app ?? other });
const GONE = 'No longer on this Mac';

export function page() {
  const lead = h('p', { class: 'lead' }, 'Looking for what starts by itself…'), titan = h('div'), apps = h('div'), helpers = h('div');
  const mark = h('img', { alt: '' });
  invoke('logo').then((src) => { if (src) mark.src = src; });

  let first = true;
  async function load() {
    const mine = ++turn, s = await invoke('startup_list');
    if (mine !== turn) return;
    const on = s.helpers.filter((x) => x.on).length;
    setText(lead, `${s.apps.length} ${s.apps.length === 1 ? 'app opens' : 'apps open'} and ${on} ${on === 1 ? 'helper starts' : 'helpers start'} when you log in. Fewer means a faster start.`);
    titan.replaceChildren(row(h('div', { class: 'tile img' }, mark), 'Titan', 'Starts with your Mac and waits in the menu bar', onOff('Open Titan at login', s.titan, (v) => invoke('startup_titan', { on: v }))));
    apps.replaceChildren(...s.apps.map((a) => row(pic(a, 'gone.app'), a.name, a.missing ? GONE : 'Opens at login',
      h('button', { class: 'btn', onclick: (e) => { e.currentTarget.disabled = true; change('startup_remove', a.id, `${a.name} no longer opens at login. The app itself is still here.`); } }, ...label('minus', 'Remove')))));
    if (!s.apps.length) apps.append(h('p', { class: 'none' }, 'No other apps open at login.'));
    helpers.replaceChildren(...s.helpers.map((x) => row(pic(x), x.name, x.missing ? `${GONE}, ${x.id}` : x.id,
      onOff(`Start ${x.name} at login`, x.on, (v) => invoke('startup_switch', { id: x.id, on: v }).then(() => toast(`${x.name} ${v ? 'starts' : 'stays off'} from your next login.`)).then(load)))));
    if (!s.helpers.length) helpers.append(h('p', { class: 'none' }, 'No helpers start at login.'));
    if (first) enter(titan, apps, helpers);
    first = false;
  }
  async function change(command, id, done) {
    try { await invoke(command, { id }); toast(done); } catch (e) { toast(String(e)); }
    load();
  }

  const card = (title, side, ...kids) => h('section', { class: 'well' }, h('header', {}, h('h3', {}, title), side), ...kids);
  load();
  return [h('h1', {}, 'Startup'), lead,
    h('section', { class: 'well', 'aria-label': 'Titan' }, titan),
    card('Apps', h('button', { class: 'btn solid', onclick: () => choose((a) => change('startup_add', a.id, `${a.name} will open when you log in.`)) }, ...label('plus', 'Add App')), apps),
    card('Background helpers', null, h('p', {}, 'Small programs that apps and tools start for you. Switching one off takes effect the next time you log in.'), helpers),
    h('div', { class: 'more' }, h('p', {}, 'Some apps keep their own startup switch, which only macOS can show.'),
      h('button', { class: 'btn', onclick: () => invoke('startup_settings') }, ...label('gear', 'System Settings')))];
}
export const close = () => { turn++; };

async function choose(done) {
  const list = h('div', { class: 'choices' }, h('p', { class: 'none' }, 'Looking for apps…'));
  const find = h('input', { type: 'text', placeholder: 'Search apps', 'aria-label': 'Search apps to add', spellcheck: 'false', autofocus: true });
  const d = dialog('Add an app to startup', [h('label', { class: 'search' }, ico('search'), find), list]);
  const all = await invoke('startup_choices');
  const draw = () => {
    const q = find.value.trim().toLowerCase(), show = all.filter((a) => a.name.toLowerCase().includes(q));
    list.replaceChildren(...show.map((a) => h('button', { class: 'choice', title: a.id, onclick: () => { d.close(); done(a); } }, tile(a), h('span', { class: 'cut' }, a.name))));
    if (!show.length) list.append(h('p', { class: 'none' }, `No app matches “${find.value.trim()}”.`));
  };
  find.oninput = draw;
  draw();
}
