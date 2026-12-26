/** What has the keyboard, for the key list (shortcuts.ts). */
import { layout } from './layout.svelte';
import { hasSession } from '$sessions/tabs.svelte';
import type { Place } from './shortcuts';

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

/** A dialog is up: the keys are its own. */
export const dialogUp = (): boolean => !!document.querySelector('.tk-backdrop, [aria-modal="true"]');
