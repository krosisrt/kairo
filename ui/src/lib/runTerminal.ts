import type { SkeinState, SkeinTarget } from './tauri';
import { commandsOf } from './runBlocks';

/**
 * Tools › Run Selection in Terminal: what runs, as the page decides it. The
 * terminal itself is started by the app (src-tauri/src/terminal.rs).
 */
export const TERMINAL_NAMES: Record<string, string> = {
  terminal: 'Terminal',
  iterm: 'iTerm2',
  ghostty: 'Ghostty',
  wezterm: 'WezTerm',
  kitty: 'kitty',
  skein: 'Skein',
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

/** A place in Skein to run in, as the Run in Skein menus list it. */
export interface SkeinChoice {
  label: string;
  /** Quieter, beside it: the host or group. */
  description?: string;
  kind: 'local' | 'host' | 'tab';
  target: SkeinTarget;
}

/**
 * Where Skein can run the text: a new local tab, a new tab on each of its
 * hosts, then its open tabs. Skein asks the user before an open tab or a host.
 */
export function skeinChoices(state: SkeinState): SkeinChoice[] {
  const hostName = new Map(state.hosts.map((h) => [h.alias, h.label || h.alias]));
  const out: SkeinChoice[] = [{ label: 'New Local Tab', kind: 'local', target: { tab: 'new' } }];
  for (const h of state.hosts) {
    out.push({
      label: `New Tab on ${h.label || h.alias}`,
      description: [h.group, h.label && h.label !== h.alias ? h.alias : null].filter(Boolean).join(' · ') || undefined,
      kind: 'host',
      target: { tab: 'new', host: h.alias },
    });
  }
  for (const t of state.tabs) {
    out.push({
      label: t.title || `Tab ${t.id}`,
      description: t.host ? hostName.get(t.host) ?? t.host : 'local',
      kind: 'tab',
      target: { tab: t.id },
    });
  }
  return out;
}

/**
 * Open Skein, then run: wait for `skein list` to say Skein is running. Asks
 * every `everyMs` until `timeoutMs` has passed. A list that fails or doesn't
 * answer counts as not running yet. Null when Skein never came up.
 */
export async function waitForSkein(
  list: () => Promise<SkeinState>,
  { timeoutMs = 20_000, everyMs = 500, now = Date.now, sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms)) } = {},
): Promise<SkeinState | null> {
  const end = now() + timeoutMs;
  for (;;) {
    const s = await list().catch(() => null);
    if (s?.running) return s;
    if (now() + everyMs > end) return null;
    await sleep(everyMs);
  }
}
