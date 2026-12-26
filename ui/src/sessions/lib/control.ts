// Text to run in a terminal from outside it: a note's Run, and `kairo run` from other programs
// (src-tauri/src/terminal.rs, skein/src-tauri/src/control.rs). The pure parts, tested in
// control.test.ts; App.svelte hears the events and Sessions.svelte wires them to the tabs.

import { typeable } from '$lib/controls';
import type { Tab } from './tabs.svelte';

/** A text to run, as the window gets it. */
export interface ControlRun {
  id: number;
  /** "new", or an open session's id. */
  tab: string;
  host: string | null;
  cwd: string | null;
  enter: boolean;
  text: string;
  /** The sheet comes first. Decided in Rust; the page only shows it. */
  ask: boolean;
  /** From a document of this window, not another program. */
  note: boolean;
}

/** The open tabs that can take text. Their ids are the sessions', good while they are open. */
export function listTabs(all: Tab[]): { id: string; title: string; host: string | null }[] {
  return all
    .filter((t) => t.sessionId !== null && t.state === 'running')
    .map((t) => ({ id: String(t.sessionId), title: t.title, host: t.kind === 'ssh' ? t.target : null }));
}

/** A `cd` first, for text that runs in an open or a remote tab (as `skein::control::with_cwd`). */
export function withCwd(cwd: string | null, text: string): string {
  if (!cwd) return text;
  return `cd -- '${cwd.replaceAll("'", "'\\''")}' && ${text}`;
}

/** What goes to the shell: line breaks as Enter (as xterm.js pastes), framed as a bracketed
 *  paste when the program asked for it, so a multi-line text is not run line by line before
 *  the final Enter; then Enter, unless `--no-enter`. */
export function pasteData(text: string, enter: boolean, bracketed: boolean): string {
  const body = typeable(text).replace(/\r?\n/g, '\r');
  return (bracketed ? `\x1b[200~${body}\x1b[201~` : body) + (enter ? '\r' : '');
}

// eslint-disable-next-line no-control-regex
const ANSI = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]/g;

/** Whether the terminal's last line is a login question (password, passphrase, a host key or
 *  one-time code): text sent now would be the answer. */
export function atLoginPrompt(tail: string): boolean {
  const lines = tail.replace(ANSI, '').split(/\r\n|\n|\r/);
  let last = '';
  for (let i = lines.length - 1; i >= 0; i--) {
    if (lines[i].trim()) {
      last = lines[i];
      break;
    }
  }
  return /(password|passphrase|passcode|verification code|one-time|otp|pin)[^:?]*[:?]\s*$/i.test(last) || /\(yes\/no[^)]*\)\?\s*$/i.test(last);
}
