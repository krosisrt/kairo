/**
 * Changing a shortcut (Settings › Shortcuts): the key a press records, whether an item may have it, and
 * who has it already. Pure: a change is a new map of the user's keys, saved by the page.
 */
import type { KeyBinding } from '@codemirror/view';
import type { KeyMap } from './customKeys.svelte';
import { SHORTCUTS, answers, defaults, keysAt, leavesTerminal, parts, usual, type Os, type Place, type Press, type Shortcut } from './shortcuts';

const PLACES: Place[] = ['app', 'editor', 'terminal'];
const ORDER = ['Ctrl', 'Shift', 'Alt', 'Cmd'];
const CODES: Record<string, string> = { Comma: ',', Period: '.', Slash: '/', Minus: '-', Equal: '=', Backslash: '\\', BracketLeft: '[', BracketRight: ']' };

export type Field = 'keys' | 'terminal';

/** One way to write a key, to compare two. A plus is the = key with Shift. */
export function tidy(keys: string): string {
  const { mods, key } = parts(keys);
  const plain = ({ '+': '=', _: '-' } as Record<string, string>)[key];
  const all = plain ? [...mods, 'Shift'] : mods;
  return [...ORDER.filter((m) => all.includes(m)), plain ?? key].join('+');
}
const same = (a: string, b: string) => tidy(a) === tidy(b);

/** A press as a key of the list, or null: a modifier alone, or a key that cannot be one. */
export function recorded(e: Press): string | null {
  const typed = e.key ?? '';
  let key: string | undefined;
  if (/^Key[A-Z]$/.test(e.code)) key = /^[a-z]$/i.test(typed) ? typed.toUpperCase() : e.code.slice(3);
  else if (/^[a-z]$/i.test(typed)) key = typed.toUpperCase(); // a letter elsewhere on this layout
  else if (/^Digit\d$/.test(e.code)) key = e.code.slice(5);
  else if (!e.shiftKey && /^[,./\\[\]=-]$/.test(typed)) key = typed;
  else if (/^(F([1-9]|1[0-2])|Enter|Space|Tab|Arrow(Left|Right|Up|Down))$/.test(e.code)) key = e.code;
  else key = CODES[e.code];
  if (!key) return null;
  return tidy([e.ctrlKey && 'Ctrl', e.shiftKey && 'Shift', e.altKey && 'Alt', e.metaKey && 'Cmd', key].filter(Boolean).join('+'));
}

/** Kairo cannot change it: the system or the editor answers it. */
export const fixed = (s: Shortcut, os: Os): boolean => answers(s, os) === 'system';
/** On Linux an item that works everywhere has its own keys in a terminal. */
export const hasTerminal = (s: Shortcut, os: Os): boolean => os === 'linux' && s.where === 'app' && !fixed(s, os);

/** The map with an item's keys changed; what is the default again is left out. */
export function withKeys(map: KeyMap, s: Shortcut, os: Os, field: Field, keys: string[] | undefined): KeyMap {
  const next = { ...map };
  const mine = { ...next[s.id], [field]: keys };
  if (mine.keys === undefined || equal(mine.keys, s[os])) delete mine.keys;
  if (mine.terminal === undefined || (s.terminal && equal(mine.terminal, s.terminal))) delete mine.terminal;
  if (mine.keys || mine.terminal) next[s.id] = mine;
  else delete next[s.id];
  return next;
}
const equal = (a: string[], b: string[]) => a.length === b.length && a.every((k, i) => same(k, b[i]));

export interface Clash {
  other: Shortcut;
  keys: string;
  at: Place;
}

/** Who else has a key of this item, where both work. Not what the list itself has twice (an editor has
 *  its own meaning for one key). */
export function clashes(map: KeyMap, s: Shortcut, os: Os): Clash[] {
  const out: Clash[] = [];
  for (const at of PLACES) for (const keys of keysAt(s, os, at, map)) for (const other of SHORTCUTS) {
    if (other.id === s.id || !keysAt(other, os, at, map).some((k) => same(k, keys))) continue;
    const always = [s, other].every((x) => keysAt(x, os, at, defaults).some((k) => same(k, keys)));
    if (!always) out.push({ other, keys, at });
  }
  return out;
}

/** The map with those keys taken from the others. */
export function taken(map: KeyMap, all: readonly Clash[], os: Os): KeyMap {
  let next = map;
  for (const { other, keys, at } of all) {
    const field: Field = at === 'terminal' && hasTerminal(other, os) ? 'terminal' : 'keys';
    const have = field === 'terminal' ? keysAt(other, os, 'terminal', next) : usual(other, os, next);
    if (have.some((k) => same(k, keys))) next = withKeys(next, other, os, field, have.filter((k) => !same(k, keys)));
  }
  return next;
}

/** The item of the app that has this key in one of these places. */
export const ownerOf = (keys: string, os: Os, places: readonly Place[] = PLACES): Shortcut | undefined =>
  SHORTCUTS.find((s) => places.some((at) => keysAt(s, os, at).some((k) => same(k, keys))));

/** CodeMirror's keys for the text, as keys of the list. */
export function editorKeys(all: readonly KeyBinding[], os: Os): Set<string> {
  const out = new Set<string>();
  for (const b of all) {
    const name = (os === 'mac' ? b.mac : b.linux) ?? b.key;
    if (!name) continue;
    const bits = name.split(/-(?!$)/);
    const key = bits.pop()!;
    const mods = bits.map((m) => (m === 'Mod' ? (os === 'mac' ? 'Cmd' : 'Ctrl') : m === 'Meta' ? 'Cmd' : m));
    const spec = [...mods, /^[a-z]$/.test(key) ? key.toUpperCase() : key].join('+');
    out.add(tidy(spec));
    if (b.shift) out.add(tidy(`Shift+${spec}`));
  }
  return out;
}

/** Why an item cannot have this key, or null. `text`: `editorKeys` of the document's text. */
export function refusal(keys: string, s: Shortcut, os: Os, field: Field, text: ReadonlySet<string>): string | null {
  const { mods, key } = parts(keys);
  const has = (m: string) => mods.includes(m);
  // One of its own from the list is always good.
  if ((field === 'terminal' ? (s.terminal ?? []) : s[os]).some((k) => same(k, keys))) return null;
  const typing = !has('Ctrl') && !has('Cmd') && !/^F\d+$/.test(key) && !(has('Alt') && (os === 'linux' || key === 'Space'));
  if (typing) return os === 'mac' ? 'Use it with ⌘ or ⌃: on its own it types.' : 'Use it with Ctrl or Alt: on its own it types.';
  if (os === 'linux' && has('Cmd')) return 'The desktop keeps the Super key for itself.';
  if (os === 'mac' && ['Cmd+H', 'Alt+Cmd+H', 'Cmd+M'].some((k) => same(k, keys))) return 'macOS uses it itself.';
  if ((field === 'terminal' || s.where === 'terminal') && !leavesTerminal(keys, os)) {
    return os === 'mac' ? 'In a terminal use it with ⌘: the rest goes to the shell.' : 'In a terminal use Ctrl and Shift together: the rest goes to the shell.';
  }
  if (field === 'keys' && s.where !== 'terminal' && text.has(tidy(keys))) return 'It already has a use while you edit a document.';
  return null;
}
