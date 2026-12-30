/**
 * The results of a query tab (OCU-95): each query keeps its own, until it runs again. A result is
 * held to its query by the query's place in the text, which moves as the text is edited. Edited, the
 * query keeps the result it had, marked as from the older text; taken out of the text, the result
 * stays under its first words, and finds its query again when that comes back (Undo, a paste).
 */
import { changedText, oneLine, rowsText, took, type DbError, type Rows } from './databases';
import type { Shaped } from './shape';
import type { Span } from './sqlText';

/** Results kept in a tab: the oldest closes for the next one. */
export const MOST = 10;
/** The characters they may hold together, each value counted with {@link VALUE} more; one result alone may hold more. */
export const MOST_TEXT = 128 * 1024 * 1024;
/** What a value takes beside its text, in bytes: 10,000 rows of 100 short ones are 33 MB, not 8 (measured in Node). */
const VALUE = 24;

export interface Failure {
  error: DbError;
  ms: number;
  /** The error's place, counted from the start of the query. */
  at: Span | null;
  /** A saved query run directly. */
  direct?: boolean;
  /** Commit was refused. */
  commit?: boolean;
}

/** What one run gave. */
export interface Outcome {
  /** The SQL that ran, as it was typed. */
  text: string;
  /** It was a selection, not a whole query. */
  part: boolean;
  rows: Rows | null;
  /** It changed something, or may have: what it did, in words. */
  did: string | null;
  failure: Failure | null;
  /** The connection went while it was being saved: it may be changed or not. */
  unsure?: boolean;
  /** What the rows came from, to be exported: null when it changed something. */
  source: { sql: string; values: (string | null)[] } | null;
  /** When the rows were read. */
  readAt: string;
}

export interface Kept {
  id: number;
  /** Its query's place in the text now; null: it is not there any more. */
  at: Span | null;
  /** The query was edited since: the result is from the older text. */
  older: boolean;
  /** The line over the rows, on what was left out, was dismissed. */
  shut: boolean;
  /** Which run of the tab this was. */
  turn: number;
  run: Outcome;
  /** Sorted and filtered by its columns; and why another way was refused. Gone when the query runs again. */
  shaped?: Shaped;
  refused?: string;
}

/** An edit, as CodeMirror's ChangeDesc tells it. */
export interface Moves {
  mapPos(pos: number, assoc?: number): number;
  iterChangedRanges(f: (from: number, to: number) => void): void;
}

/** Where a place is after an edit; null: all of it was replaced or deleted. */
export function moved(at: Span, moves: Moves): Span | null {
  let gone = false;
  moves.iterChangedRanges((from, to) => (gone ||= from <= at.from && to >= at.to));
  if (gone) return null;
  const [from, to] = [moves.mapPos(at.from, 1), moves.mapPos(at.to, -1)];
  return to > from ? { from, to } : null;
}

const meet = (a: Span, b: Span) => a.from < b.to && b.from < a.to;
const same = (a: Span | null, b: Span | null) => a === b || (!!a && !!b && a.from === b.from && a.to === b.to);

/** Holds each result to its query again after an edit: `all`, the queries of the text now. What did
 *  not change is the same object, so nothing of it is drawn again. */
export function attach(list: Kept[], text: string, all: Span[]): Kept[] {
  const is = (s: Span, k: Kept) => text.slice(s.from, s.to) === k.run.text;
  const places = list.map((k): Span | null => {
    if (!k.at || k.run.part) return k.at;
    const near = all.filter((s) => meet(s, k.at!));
    return near.find((s) => is(s, k)) ?? near[0] ?? null;
  });
  // One whose query went looks for the same text elsewhere, where no other result is.
  for (const [i, k] of list.entries()) {
    if (places[i] || k.run.part) continue;
    places[i] = all.find((s) => is(s, k) && !places.some((p) => same(p, s))) ?? null;
  }
  return list.map((k, i) => {
    const at = places[i];
    const older = !!at && !is(at, k);
    return same(at, k.at) && older === k.older ? k : { ...k, at, older };
  });
}

const size = (r: Rows | null) => r?.rows.reduce((n, row) => n + row.reduce((m, v) => m + VALUE + (v?.length ?? 0), 0), 0) ?? 0;

/** Keeps what a run gave, in the place of its query's last result. `watched`: the result on screen,
 *  which does not close by itself. */
export function keep(list: Kept[], at: Span | null, run: Outcome, watched: number | null): { list: Kept[]; id: number } {
  const own = at ? list.filter((k) => k.at && k.run.part === run.part && (run.part ? same(k.at, at) : meet(k.at, at))) : [];
  const next = (of: 'id' | 'turn') => Math.max(0, ...list.map((k) => k[of])) + 1;
  // The same number again, so its grid stays, with the widths the user gave its columns.
  const one: Kept = { id: own[0]?.id ?? next('id'), at, older: false, shut: false, turn: next('turn'), run };
  const out = [...list.filter((k) => !own.includes(k)), one];
  let held = out.map((k) => size(k.run.rows)).reduce((a, b) => a + b, 0);
  while (out.length > MOST || held > MOST_TEXT) {
    const old = out.filter((k) => k !== one && k.id !== watched).sort((a, b) => a.turn - b.turn)[0];
    if (!old) break;
    held -= size(old.run.rows);
    out.splice(out.indexOf(old), 1);
  }
  return { list: out, id: one.id };
}

const END = Number.MAX_SAFE_INTEGER;
/** As they are shown: in the order of the text, then those whose query is not in it. */
export function inOrder(list: Kept[]): Kept[] {
  return [...list].sort((a, b) => (a.at?.from ?? END) - (b.at?.from ?? END) || a.turn - b.turn);
}

/** `Line 8`, `Lines 1 to 3`; the query's first words once it is not in the text. */
export function placeText(k: Kept, text: string): string {
  if (!k.at) {
    const words = oneLine(k.run.text);
    return words.length > 28 ? `${words.slice(0, 27).trimEnd()}…` : words;
  }
  const line = (at: number) => text.slice(0, at).split('\n').length;
  const [from, to] = [line(k.at.from), line(k.at.to)];
  return from === to ? `Line ${from}` : `Lines ${from} to ${to}`;
}

/** What it gave, in few words: `4 rows`, `1 row changed`, `failed`. */
export function gaveText({ rows, did, failure, unsure }: Outcome): string {
  if (failure) return failure.error.kind === 'stopped' ? 'stopped' : 'failed';
  if (rows?.columns.length) return rowsText(rows.rows.length, rows.more);
  if (unsure) return 'not known';
  // Without rows, a change that was not kept: the page says why.
  return !rows ? 'rolled back' : did && /^\d/.test(did) ? did : changedText(null).toLowerCase();
}

/** Beside its query: `4 rows in 12 ms`. */
export function saidText(run: Outcome): string {
  const ms = run.failure ? run.failure.ms : run.rows?.elapsedMs;
  return ms === undefined || run.failure?.commit ? gaveText(run) : `${gaveText(run)} ${run.failure?.error.kind === 'stopped' ? 'after' : 'in'} ${took(ms)}`;
}
