/**
 * What a tab of the layout keeps about a session (docs/one-app/PLAN.md §2.1): enough to draw it,
 * save it and open it again. How the session stands (connected, its log, its notices) is in the
 * sessions' own store (tabs.svelte.ts), by the tab's id.
 */

import { unclearPassword, withoutPassword } from './address';

/** A local shell (or a profile or command), an ssh session, a host's files with no terminal, a
 *  logged session's replay, or a database's query tab. */
export type SessionKind = 'local' | 'ssh' | 'files' | 'replay' | 'database';

export interface TabSession {
  kind: SessionKind;
  /** A host's name or `user@host:port`; a profile's or a command's name; null for a plain shell. */
  target: string | null;
  title: string;
  /** A SQLite file opened by itself: its whole path. `target` is then null, as there is no host. */
  file?: string;
  /** What is typed in a database's tab and not saved; the file of the saved query it began as, and the
   *  text that file had then: saving compares it, so a query changed elsewhere is not overwritten. */
  sql?: string;
  query?: string;
  was?: string;
  /** A replay's session in the logs folder: its host's folder and the file's stem. */
  replay?: { host: string; stem: string };
}

/** A longer text is not kept with its tab: the whole layout is written at every change. */
export const MAX_SQL = 200_000;

/** The text of a database's tab, of what was saved. */
function textOf({ sql, query, was }: Partial<TabSession>, max: number): Pick<TabSession, 'sql' | 'query' | 'was'> {
  if (typeof sql !== 'string' || !sql || sql.length > max) return {};
  return { sql, ...(typeof query === 'string' && query && typeof was === 'string' && was.length <= max ? { query, was } : {}) };
}

/** A session as it is saved, checked as a typed target is (no spaces, no leading dash). A replay
 *  is not: it is opened again from the logs. `max`: the longest text it may bring. */
export function readSession(x: unknown, max = MAX_SQL): TabSession | null {
  if (!x || typeof x !== 'object') return null;
  const { kind, target, title, file } = x as Partial<TabSession>;
  if (typeof title !== 'string') return null;
  const ok = typeof target === 'string' && !!target && !/\s/.test(target) && !target.startsWith('-') ? target : null;
  if (kind === 'database' && typeof file === 'string' && file.startsWith('/')) return { kind, target: null, title, file, ...textOf(x, max) };
  if (kind === 'local') return { kind, target: ok, title };
  // A password typed in an address was kept with it once.
  if ((kind === 'ssh' || kind === 'files') && ok) {
    if (unclearPassword(ok)) return null;
    const clean = withoutPassword(ok);
    return { kind, target: clean, title: title.replaceAll(ok, clean) };
  }
  if (kind === 'database' && ok) return { kind, target: ok, title, ...textOf(x, max) };
  return null;
}

/** A text with a password in it is not written to a file, by the rule of the query history
 *  (`may_keep` in skein/src/db/mod.rs): the word, or a login in an address. */
function mayKeep(text: string): boolean {
  if (/password/i.test(text)) return false;
  return !text.split('://').slice(1).some((rest) => {
    const address = /^[^\s'"]*/.exec(rest)![0];
    return address.slice(0, Math.max(0, address.lastIndexOf('@'))).includes(':');
  });
}

export function saveSession(s: TabSession): TabSession | null {
  return s.kind === 'replay' ? null : { kind: s.kind, target: s.target, title: s.title, ...(s.file ? { file: s.file } : {}), ...(s.kind === 'database' && mayKeep(s.sql ?? '') && mayKeep(s.was ?? '') ? textOf(s, MAX_SQL) : {}) };
}

/** `base`, or `base (2)`, `base (3)`… when another tab already has the name. */
export function uniqueTitle(base: string, taken: string[]): string {
  if (!taken.includes(base)) return base;
  let n = 2;
  while (taken.includes(`${base} (${n})`)) n++;
  return `${base} (${n})`;
}

/** The name of a session opened again, before it is made unique: the host's, or "shell". */
export function againTitle(s: TabSession): string {
  if (s.kind === 'ssh') return s.target?.replace(/^.*@/, '').replace(/:\d+$/, '') ?? s.title;
  if (s.kind === 'local' && !s.target) return 'shell';
  return s.title.replace(/ \(\d+\)$/, '');
}

/** A connected session on its way to another window (`live` of the hand-over message, windows.rs): that
 *  window attaches to it instead of opening it again, and shows its screen first. */
export interface LiveSession {
  id: number;
  /** The screen and what scrolled out of it, serialised by the window it leaves. */
  screen: string;
  logPath: string | null;
  logError: string | null;
  user: string;
  /** A debug connection (SKEIN-17): its level and file, so its panel goes along. */
  debug?: number;
  debugPath?: string | null;
  /** The jump hosts on the way (SKEIN-26). */
  route?: string[];
}

export function readLive(x: unknown): LiveSession | null {
  if (!x || typeof x !== 'object') return null;
  const l = x as LiveSession;
  return typeof l.id === 'number' && typeof l.screen === 'string' ? l : null;
}
