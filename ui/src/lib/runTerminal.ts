import type { MenuEntry } from './contextMenu';
import type { RunPlace } from './tauri';
import { commandsOf } from './runBlocks';

/**
 * Tools › Run Selection in Terminal: what runs, as the page decides it. Where,
 * and whether the user is asked first, is src-tauri/src/terminal.rs.
 */
export const TERMINAL_NAMES: Record<string, string> = {
  app: 'Kairo',
  terminal: 'Terminal',
  iterm: 'iTerm2',
  ghostty: 'Ghostty',
  wezterm: 'WezTerm',
  kitty: 'kitty',
};

/**
 * The text to run: the selection, else the line at the cursor; blank lines at
 * either end dropped. Empty when there is nothing but whitespace. Text with
 * `$ ` prompts is a console transcript: only the prompted lines run, without
 * the prompt, as the preview's ▶ on a `console` block does. With nothing
 * selected, a line that is only a comment or a `#!` line gives nothing.
 */
export function textToRun(sel: { text: string; line: { text: string } } | null): string {
  if (!sel) return '';
  const selected = !!sel.text.trim();
  const raw = selected ? sel.text : sel.line.text;
  // A cursor line that is only a comment (or a #! line) is nothing to run.
  if (!selected && raw.trim().startsWith('#')) return '';
  const lines = raw.replace(/\r\n?/g, '\n').split('\n');
  while (lines.length && !lines[0].trim()) lines.shift();
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
  return commandsOf({ lang: 'console', text: lines.join('\n') });
}

/** A place in this app to run in, as the Run In menus list it. */
export interface RunChoice {
  label: string;
  /** Quieter, beside it: the host or folder. */
  description?: string;
  kind: 'local' | 'host' | 'tab';
  place: RunPlace;
}

export interface RunHost { alias: string; title?: string | null; group?: string | null }
/** An open terminal; `host` null is a shell of this computer. */
export interface RunTab { id: string; title: string; host: string | null }

/** Where the text can run: a new local tab, a new tab on each host, then the open tabs. The app
 *  asks the user before an open tab or a host. */
export function runChoices(hosts: readonly RunHost[], tabs: readonly RunTab[]): RunChoice[] {
  const names = new Map(hosts.map((h) => [h.alias, h.title || h.alias]));
  const out: RunChoice[] = [{ label: 'New Local Tab', kind: 'local', place: { tab: 'new' } }];
  for (const h of hosts) {
    out.push({
      label: `New Tab on ${h.title || h.alias}`,
      description: [h.group, h.title && h.title !== h.alias ? h.alias : null].filter(Boolean).join(' · ') || undefined,
      kind: 'host',
      place: { tab: 'new', host: h.alias },
    });
  }
  for (const t of tabs) {
    out.push({
      label: t.title || `Tab ${t.id}`,
      description: t.host ? names.get(t.host) ?? t.host : 'local',
      kind: 'tab',
      place: { tab: t.id },
    });
  }
  return out;
}

/** The right-click menu's Run In ▸: the same places, the hosts as a tree of their folders (`hosts`,
 *  as the menu of + has them) instead of one long list. */
export function runMenu(choices: readonly RunChoice[], hosts: MenuEntry[], run: (place: RunPlace) => void): MenuEntry[] {
  const of = (kind: RunChoice['kind']) =>
    choices.filter((c) => c.kind === kind).map((c): MenuEntry => ({ label: c.description ? `${c.label} — ${c.description}` : c.label, action: () => run(c.place) }));
  const parts = [of('local'), hosts.length ? [{ label: 'New Tab on', submenu: hosts }] : [], of('tab')].filter((p) => p.length);
  return parts.flatMap((p, i): MenuEntry[] => (i ? ['separator', ...p] : p));
}
