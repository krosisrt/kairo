/**
 * The app's keys, all from one list, shortcuts.json: the page's listeners ask `shortcut` what a press
 * means, labels and Settings › About ask `keysOf`, and the menu bar (src-tauri/src/menu.rs) reads the
 * same file. Keys of one control only (a table's cells, the find bar, a list) stay with that control.
 *
 * In the list: `where` is what must have the keyboard (`app`: anything; `file`: a document's panel;
 * `editor`: its text; `terminal`: a terminal). A terminal keeps its own keys: there the app has only
 * those with Cmd on macOS, on Linux those with Ctrl+Shift, and Ctrl+Tab on both. `terminal` holds the
 * keys an item has there on Linux, where they are not its usual ones ([]: none). `by` is who answers, so that a press is never answered twice: `menu` (the menu
 * bar on macOS, App before the editor on Linux, which has none), `app` (App, after the rest), `panel`
 * (MainPanel), `search` (the header's field), `system` (the editor or the web view: listed only).
 * The keys the user changed (customKeys.svelte.ts) stand in for the list's.
 * The first key of an item is the one shown. `Cmd` is ⌘, on Linux the Super key.
 */
import { own, type KeyMap } from './customKeys.svelte';
import LIST from './shortcuts.json';

export type Os = 'mac' | 'linux';
export type Answers = 'menu' | 'app' | 'panel' | 'search' | 'system';
export type Where = 'app' | 'file' | 'editor' | 'terminal';
/** What has the keyboard. */
export type Place = 'app' | 'editor' | 'terminal';

export interface Shortcut {
  id: string;
  mac: string[];
  linux: string[];
  /** On Linux, in a terminal. */
  terminal?: string[];
  by: Answers | Record<Os, Answers>;
  where: Where;
}

export const SHORTCUTS = LIST as Shortcut[];

export const answers = (s: Shortcut, os: Os): Answers => (typeof s.by === 'string' ? s.by : s.by[os]);

/** The list as it is, without the user's changes. */
export const defaults: KeyMap = {};
const changed = (s: Shortcut, os: Os, map: KeyMap) => (answers(s, os) === 'system' ? undefined : map[s.id]);
/** An item's keys, outside a terminal of Linux. */
export const usual = (s: Shortcut, os: Os, map: KeyMap = own.map): string[] => changed(s, os, map)?.keys ?? s[os];

export type Press = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'> & { key?: string };

const CODES: Record<string, string> = { ',': 'Comma', '.': 'Period', '/': 'Slash', '-': 'Minus', '=': 'Equal', '\\': 'Backslash', '[': 'BracketLeft', ']': 'BracketRight' };

/** A key as written in the list, in parts. The last part may itself be a plus. */
export function parts(keys: string): { mods: string[]; key: string } {
  const at = keys.lastIndexOf('+', keys.length - 2);
  return at < 0 ? { mods: [], key: keys } : { mods: keys.slice(0, at).split('+'), key: keys.slice(at + 1) };
}

/**
 * Is `e` this key? A letter is the one the keyboard types, as in the menu bar; where that is not a
 * Latin letter (another script, or Option on a Mac) its place on the keyboard counts. Other keys go by
 * what they type or by their place: Shift changes what they type, and layouts move them.
 */
export function pressed(e: Press, keys: string): boolean {
  const { mods, key } = parts(keys);
  if (mods.includes('Cmd') !== e.metaKey || mods.includes('Ctrl') !== e.ctrlKey || mods.includes('Alt') !== e.altKey) return false;
  const shift = mods.includes('Shift') === e.shiftKey;
  const typed = e.key ?? '';
  if (/^[A-Z]$/.test(key)) return shift && (/^[a-z]$/i.test(typed) ? typed.toUpperCase() === key : e.code === `Key${key}`);
  // Typed as such: Shift may be needed for it (/ on many layouts).
  if (key.length === 1 && typed === key) return shift || !mods.includes('Shift');
  if (/^\d$/.test(key)) return shift && e.code === `Digit${key}`;
  return shift && (e.code === (CODES[key] ?? key) || (key.length > 1 && typed === key));
}

/** Not one of the shell's: Ctrl+W, F2 and Alt+B go to the program in the terminal. */
export function leavesTerminal(keys: string, os: Os): boolean {
  const { mods, key } = parts(keys);
  return mods.includes('Ctrl') && key === 'Tab' ? true : os === 'mac' ? mods.includes('Cmd') : mods.includes('Ctrl') && mods.includes('Shift');
}

/** The keys an item has with the keyboard there. */
export function keysAt(s: Shortcut, os: Os, at: Place, map: KeyMap = own.map): string[] {
  if (at !== 'terminal') return s.where === 'terminal' || (s.where === 'editor' && at !== 'editor') ? [] : usual(s, os, map);
  if (s.where === 'file' || s.where === 'editor') return [];
  return ((os === 'linux' && (changed(s, os, map)?.terminal ?? s.terminal)) || usual(s, os, map)).filter((k) => leavesTerminal(k, os));
}

/**
 * Help Here's keys that hold in a terminal too, while no program has its whole screen (keyPlace.ts, helpAsked):
 * function keys only, the rest of the keyboard is the shell's.
 */
export const helpKeys = (os: Os, map: KeyMap = own.map): string[] =>
  usual(SHORTCUTS.find((s) => s.id === 'helpHere')!, os, map).filter((k) => /^F\d+$/.test(k));

/** What a press means to the one who asks, or null. */
export function shortcut(e: Press, os: Os, by: Answers, at: Place = 'app'): string | null {
  return SHORTCUTS.find((s) => answers(s, os) === by && keysAt(s, os, at).some((k) => pressed(e, k)))?.id ?? null;
}

/** The app does something with this press, whoever answers it. The editor's and the system's own are left out. */
export const appTakes = (e: Press, os: Os, at: Place): string | null =>
  SHORTCUTS.find((s) => answers(s, os) !== 'system' && keysAt(s, os, at).some((k) => pressed(e, k)))?.id ?? null;

const SIGNS: Record<string, string> = { Ctrl: '⌃', Alt: '⌥', Cmd: '⌘', Shift: '⇧' };
const NAMES: Record<string, string> = { Enter: '↩', Tab: '⇥' };
const ARROWS: Record<string, string> = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓' };

/** A key as people read it: ⌥⌘F, Ctrl+Alt+F. */
export function shown(keys: string, os: Os): string {
  return keyCaps(keys, os).join(os === 'mac' ? '' : '+');
}

/** The same, one text for each key to press. */
export function keyCaps(keys: string, os: Os): string[] {
  const { mods, key: named } = parts(keys);
  const key = ARROWS[named] ?? named;
  if (os !== 'mac') return [...mods.map((m) => (m === 'Cmd' ? 'Super' : m)), key];
  return [...Object.keys(SIGNS).filter((m) => mods.includes(m)).map((m) => SIGNS[m]), NAMES[key] ?? key];
}

export const isMac = typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform || navigator.userAgent);
export const OS: Os = isMac ? 'mac' : 'linux';
/** The key held for a click or the wheel to do more: Command, or Ctrl on Linux. */
export const held = (e: Pick<MouseEvent, 'metaKey' | 'ctrlKey'>): boolean => (isMac ? e.metaKey : e.ctrlKey);
/** That click, in words. */
export const HELD_CLICK = isMac ? '⌘-click' : 'Ctrl-click';

/** Showing a file in its folder: one name for it in every menu. */
export const REVEAL = isMac ? 'Reveal in Finder' : 'Reveal in the File Manager';

/** The key shown for an item, as in the list, or undefined when it has none on this system. */
export const keysOf = (id: string, os: Os = OS, at?: Place): string | undefined => {
  const s = SHORTCUTS.find((x) => x.id === id);
  return s && (at ? keysAt(s, os, at) : usual(s, os))[0];
};

/** The key of an item for a label; '' when it has none. */
export function label(id: string, os: Os = OS, at?: Place): string {
  const k = keysOf(id, os, at);
  return k ? shown(k, os) : '';
}

/** A tooltip with its key: "Save (⌘S)". */
export function withKey(text: string, id: string, os: Os = OS, at?: Place): string {
  const k = label(id, os, at);
  return k ? `${text} (${k})` : text;
}
