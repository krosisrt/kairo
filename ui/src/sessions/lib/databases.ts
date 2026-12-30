/**
 * Query tabs (SKEIN-68): what the core answers (`src/db/mod.rs`, `src-tauri/src/databases.rs`)
 * and how it is said. Nothing here names a kind of database.
 */
import type { Column, Value } from './resultGrid';

/** Rows a query tab reads: the rest of a longer result is not read. */
export const LIMIT = 10_000;

export interface Protection {
  text: string;
  detail: string;
  /** Someone on the way could read it, or stand in for the server. */
  warn: boolean;
}

export interface About {
  server: string;
  database: string;
  dialect: string;
  via: string | null;
  /** How it is reached, in words. */
  route: string;
  protection: Protection;
}

export interface Rows {
  columns: Column[];
  rows: Value[][];
  /** The result went on past the rows read. */
  more: boolean;
  /** Values too long to be kept whole. */
  cut: number;
  elapsedMs: number;
}

/** What a statement did that may change data. */
export interface Written {
  rows: Rows;
  /** Rows inserted, updated or deleted; null: it is not of that kind. */
  changed: number | null;
  /** Not committed: rolled back by itself after so many milliseconds. */
  waitsMs: number | null;
}

/** What the database says of a statement it has read and not run. */
export interface Checked {
  columns: Column[];
  /** The type of each value it takes, in order. */
  values: string[];
}

export type DbError =
  | { kind: 'login' | 'ended' | 'notDatabase' | 'other'; message: string }
  /** `unknown`: lost while something was committed. `waits`: a change waits for Commit, and does so still. */
  | { kind: 'unknown' | 'waits'; message: string }
  | { kind: 'certificate'; fingerprint: string; reason: string; changed: boolean }
  | { kind: 'statement'; message: string; detail: string | null; hint: string | null; /** What `code` is of. */ system: string; code: string; place: [line: number, column: number] | null; /** Refused because it may only read. */ writes: boolean; /** It cannot run in a transaction, and did nothing. */ outside: boolean }
  | { kind: 'stopped' };

/** Whatever `invoke` threw, as a DbError: a refused command is plain text. */
export function asDbError(e: unknown): DbError {
  if (e && typeof e === 'object' && 'kind' in e) return e as DbError;
  return { kind: 'other', message: String(e) };
}

export function errorText(e: DbError): string {
  if (e.kind === 'stopped') return 'stopped';
  if (e.kind === 'certificate') return `the certificate is not trusted: ${e.reason}`;
  return e.message;
}

/** One statement of the history. */
export interface Ran {
  id: number;
  sql: string;
  ranAt: string;
  elapsedMs: number;
  outcome: 'done' | 'failed' | 'stopped' | 'rolledback' | 'unknown';
  /** Rows shown, or changed. */
  rows: number;
  more: boolean;
}

/** `38 ms`, `4.2 s`, `2 min 5 s`. */
export function took(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(Math.floor(ms / 100) / 10).toFixed(1)} s`;
  return `${Math.floor(ms / 60_000)} min ${Math.floor((ms % 60_000) / 1000)} s`;
}

/** `1 row`, `14 rows`, `first 10,000 rows`. */
export function rowsText(n: number, more: boolean): string {
  const count = `${n.toLocaleString('en-US')} ${n === 1 ? 'row' : 'rows'}`;
  return more ? `first ${count}` : count;
}

/** `3 rows changed`, `Done` for what changes no rows (CREATE TABLE). */
export function changedText(changed: number | null): string {
  return changed === null ? 'Done' : `${rowsText(changed, false)} changed`;
}

/** The change that waits, in words: `1 row changed, not committed yet.` */
export function waitingText(changed: number | null): string {
  return changed === null ? 'Not committed yet.' : `${changedText(changed)}, not committed yet.`;
}

/** What happened to a change when the connection went; null: the tab could change nothing. */
export function lostText(what: { unlocked: boolean; waiting: boolean; writing: boolean; unknown: boolean }): string | null {
  if (what.unknown) return 'A change was being saved just then: it may be done or not. Look before you run it again.';
  if (what.waiting) return 'The change that waited was not committed: the database rolls it back.';
  if (what.writing) return 'The statement that was running changed nothing.';
  return what.unlocked ? 'No change was waiting to be committed.' : null;
}

/** What Reconnect gives up on a connection that is still there; null: nothing, so nothing is asked. */
export function dropText(what: { saving: boolean; waiting: boolean; writing: boolean; exporting: boolean }): string | null {
  if (what.saving) return 'A change is being saved: it may be done or not.';
  if (what.waiting) return 'The change that waits for Commit is rolled back.';
  if (what.writing) return 'A statement that may change data is running: it is stopped, and may be done or not.';
  return what.exporting ? 'The export is stopped.' : null;
}

/** What was left out of a result, or null. */
export function leftOut(r: Rows): string | null {
  const out: string[] = [];
  if (r.more) out.push(`These are the first ${r.rows.length.toLocaleString('en-US')} rows. The rest was not read.`);
  if (r.cut) out.push(r.cut === 1 ? 'One long value is cut.' : `${r.cut.toLocaleString('en-US')} long values are cut.`);
  return out.join(' ') || null;
}

/** A statement on one line, for a list: comments at its start left out. */
export function oneLine(sql: string): string {
  let s = sql.trim();
  for (let m; (m = /^(?:--[^\n]*(?:\n|$)|\/\*[\s\S]*?\*\/)\s*/.exec(s)); ) s = s.slice(m[0].length);
  return (s || sql.trim()).replace(/\s+/g, ' ').slice(0, 400);
}

/** The statements that hold every word typed, in any order. */
export function findRan(all: Ran[], typed: string): Ran[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return words.length ? all.filter((r) => words.every((w) => r.sql.toLowerCase().includes(w))) : all;
}

/** When a statement ran: `14:29` today, else `24 Dec, 14:29`. */
export function ranText(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  const time = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
  if (d.toDateString() === now.toDateString()) return time;
  const day = `${d.getDate()} ${d.toLocaleString('en-GB', { month: 'short' })}`;
  return `${day}${d.getFullYear() === now.getFullYear() ? '' : ` ${d.getFullYear()}`}, ${time}`;
}

/** How a query tab stands, for the title bar, the status bar and its tab. */
export interface TabDatabase {
  state: 'opening' | 'open' | 'lost' | 'closed';
  /** What the last statement gave, in words: `14 rows · 38 ms`. */
  result: string | null;
  about: About | null;
  /** A change waits for Commit. */
  waiting?: boolean;
  /** It may change data. */
  unlocked?: boolean;
}

/** The status bar's right side: `PostgreSQL 18.7 · through bastion · encrypted by ssh`. */
export function aboutText(a: About): string {
  return [a.server, a.route, a.protection.text].filter(Boolean).join(' · ');
}
