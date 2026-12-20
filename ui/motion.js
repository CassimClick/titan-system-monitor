// Movement shared by both windows. All of it is skipped when macOS is set to reduce motion.
const calm = matchMedia('(prefers-reduced-motion: reduce)');
const SOFT = 'cubic-bezier(.2, .7, .3, 1)';
const still = () => calm.matches || document.visibilityState !== 'visible';

/** Something new: it fades in and settles into place. */
export function enter(...els) {
  if (still()) return;
  for (const e of els) e.animate([{ opacity: 0, translate: '0 7px' }, { opacity: 1, translate: '0 0' }], { duration: 240, easing: SOFT });
}

export function leave(e) {
  if (still()) return e.remove();
  e.animate([{ opacity: 1 }, { opacity: 0, translate: '0 -6px' }], { duration: 180, easing: 'ease-in', fill: 'forwards' }).onfinish = () => e.remove();
}

/** Puts rows in order. They slide to their new places, and new ones fade in. */
export function arrange(box, rows, fresh = new Set(), slide = true) {
  if (!fresh.size && rows.every((e, i) => box.children[i] === e)) return;
  const move = slide && !still() && fresh.size < rows.length;
  const top = (e) => e.getBoundingClientRect().top;
  const before = move && rows.map((e) => (fresh.has(e) ? null : top(e)));
  rows.forEach((e, i) => { if (box.children[i] !== e) box.insertBefore(e, box.children[i] ?? null); });
  if (!move) return;
  const { top: from, bottom: to, height } = box.getBoundingClientRect();
  const after = rows.map(top);
  rows.forEach((e, i) => {
    if (before[i] === null) return enter(e);
    const by = before[i] - after[i], seen = (y) => y > from - 60 && y < to;
    if (Math.abs(by) < 1 || !(seen(before[i]) || seen(after[i]))) return;
    e.animate([{ translate: `0 ${Math.max(-height, Math.min(height, by))}px` }, { translate: '0 0' }], { duration: 320, easing: SOFT });
  });
}

/** Changes how everything looks by melting from the old picture to the new one. */
export function melt(change) {
  if (still() || !document.startViewTransition) return change();
  const t = document.startViewTransition(change);
  // A quicker second change simply takes over from the first.
  for (const p of [t.ready, t.finished]) p.catch(() => {});
}
