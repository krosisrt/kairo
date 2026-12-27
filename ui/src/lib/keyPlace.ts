/** What has the keyboard, for the key list (shortcuts.ts). */
import { layout } from './layout.svelte';
import { hasSession } from '$sessions/tabs.svelte';
import { OS, helpKeys, pressed, type Place } from './shortcuts';

/**
 * A terminal (or the find field over it), a document's text, or anything else. With nothing focused it
 * goes by the tab in front: a click on a terminal's tab leaves the keyboard nowhere for a moment.
 */
export function placeOf(target: EventTarget | null): Place {
  const el = target instanceof Element ? target : null;
  if (el?.closest('.xterm, .terminal-pane')) return 'terminal';
  if (el && el !== document.body && el !== document.documentElement) return el.closest('.cm-editor') && !el.closest('.terms') ? 'editor' : 'app';
  return hasSession(layout.activeTab?.session?.kind) ? 'terminal' : 'app';
}

/**
 * Help Here's key, wherever the keyboard is. In a terminal it is the program's when that has the whole screen (htop, vim):
 * TerminalPane marks its pane with `data-keeps-help`. No macro can have it: a macro's key needs a modifier.
 */
export function helpAsked(e: KeyboardEvent): boolean {
  if (!helpKeys(OS).some((k) => pressed(e, k))) return false;
  if (placeOf(e.target) !== 'terminal') return true;
  const el = e.target instanceof Element ? e.target : null;
  const pane = el?.closest('.terminal-pane, .replay-tab') ?? document.querySelector('.terminal-pane[data-front]');
  return !pane?.hasAttribute('data-keeps-help');
}

/** A dialog is up: the keys are its own. */
export const dialogUp = (): boolean => !!document.querySelector('.tk-backdrop, [aria-modal="true"]');
