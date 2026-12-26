/**
 * The keys of macros and saved queries beside the app's own (docs/one-app/PLAN.md §8): no key does two
 * things. The two are written differently (`Ctrl+Up`, `Ctrl+ArrowUp`).
 */
import { ownerOf, tidy } from '$lib/ownKeys';
import type { Os, Place } from '$lib/shortcuts';
import { wordsOf } from '$lib/shortcutWords';
import { parseKeys, showKeys } from './macros';

/** A macro or a saved query with a key. */
export interface KeyOwner {
  kind: 'macro' | 'query';
  name: string;
  keys: string;
}

/** A macro's or a query's key, written as the app's list has it; null when it is not one. */
export function asAppKey(keys: string): string | null {
  const k = parseKeys(keys);
  return k && tidy([k.ctrl && 'Ctrl', k.shift && 'Shift', k.alt && 'Alt', k.meta && 'Cmd', k.code.replace(/^(Key|Digit)/, '')].filter(Boolean).join('+'));
}

/** An app key and one of theirs are the same press. */
export const sameKeys = (app: string, theirs: string): boolean => tidy(app) === asAppKey(theirs);

/** What to say when the app has this key where theirs would work, or ''. A macro's works in a terminal. */
export function appHas(keys: string | null | undefined, os: Os, places?: readonly Place[]): string {
  const k = keys && asAppKey(keys);
  const s = k && ownerOf(k, os, places);
  return s ? `${showKeys(keys!, os)} is one of Kairo’s own: ${wordsOf(s.id)}. Use another, or change that one in Settings › Shortcuts.` : '';
}
