/**
 * The table view's data and rules (OCU-67), knowing nothing of where the rows come from: a CSV is
 * read by ./csv, and another source (an Excel sheet) only has to make a `TableData`.
 */
import { rowsToMarkdown, toCsv } from '$lib/tools/csv';
import { type ColorRule, ruleRanges } from '$lib/highlightRules';
import { findRanges, type Matcher } from '$lib/searchQuery';

export type ColumnKind = 'text' | 'number' | 'date';

export interface TableData {
  columns: string[];
  kinds: ColumnKind[];
  /** Cells as text. A row may be shorter than the columns: those cells are missing, not empty. */
  rows: string[][];
  /** The line of the source each row starts on. */
  lines: number[];
  /** Where in the source's text each row starts, when it is text that can be edited. */
  starts?: number[];
  /** The first row names the columns. */
  header: boolean;
  /** How many cells a row should have: the header's, or without one the first row's. */
  width: number;
  /** Rows with fewer or more cells than the header (or, without one, than the first row). */
  uneven: Set<number>;
  /** A row that ends early has empty cells, not missing ones (an Excel sheet). */
  loose?: boolean;
  /** What a cell shows where that is not its value ("25%" for 0.25), laid out as `rows`. */
  shown?: (string | null)[][];
  /** The formulas the values come from, laid out as `rows`. */
  formulas?: (string | null)[][];
  /** Rows left out because they are hidden in Excel. */
  hiddenRows?: number;
  /** Why there are no rows, when the source could not be read as a table. */
  error?: string;
}

/** What a cell shows: its value, or how Excel writes it. Sorting and totals use the value. */
export const shownText = (t: TableData, r: number, c: number): string | undefined => t.shown?.[r]?.[c] ?? t.rows[r]?.[c];

/** One column's filter: all the parts given must hold. */
export interface ColumnFilter {
  /** The text contains this (case ignored). */
  has?: string;
  /** Only these values, or all but these. */
  in?: string[];
  not?: string[];
  /** From and to, as typed: numbers, or ISO dates. */
  min?: string;
  max?: string;
}

/** How a tab shows its table. Saved with the tab; columns by number, checked against `names`. */
export interface TableView {
  /** The columns' names when saved: a file whose columns changed keeps only what still fits. */
  names?: string[];
  sort?: { col: number; dir: 1 | -1 };
  filters?: Record<number, ColumnFilter>;
  /** One line per value of this column; the sort's column is then the summary's. */
  group?: { col: number; sort?: { col: number; dir: 1 | -1 } };
  hidden?: number[];
  widths?: Record<number, number>;
  /** How many of the shown columns stay in place at the left. */
  frozen?: number;
  /** Set by hand; absent: guessed. */
  header?: boolean;
  /** An Excel sheet: the number of the row chosen as its header, and its hidden rows shown. */
  headerRow?: number;
  showHidden?: boolean;
}

/** Plain numbers only: "007" and "1,234" stay text, as codes and amounts must not change. */
const NUMBER = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/;
/** ISO dates only: in 03/04/2026 nothing says which is the month. */
const DATE = /^\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?)?$/;
/** Ways to write "no value", which do not make a number column a text one. */
const NOTHING = /^(?:|-|n\/?a|nan|null|none|#(?:n\/a|div\/0!|ref!|value!|num!|null!|name\?))$/i;

export const looksTyped = (cell: string): boolean => NUMBER.test(cell.trim()) || DATE.test(cell.trim());

/** A date's time in ms, a date alone at its midnight here; NaN for anything else. */
export function dateValue(v: string): number {
  const t = v.trim();
  if (!DATE.test(t)) return NaN;
  if (t.length === 10) return Date.parse(`${t}T00:00`);
  return Date.parse(t.replace(' ', 'T').replace(/([+-]\d{2})(\d{2})$/, '$1:$2'));
}

/** A cell as its column's number (a date as its time); NaN when it has none. */
export function cellValue(v: string | undefined, kind: ColumnKind): number {
  if (v === undefined || kind === 'text') return NaN;
  if (kind === 'date') return dateValue(v);
  const t = v.trim();
  return NUMBER.test(t) ? Number(t) : NaN;
}

export function columnKind(rows: string[][], col: number): ColumnKind {
  let kind: ColumnKind | null = null;
  for (const r of rows) {
    const v = r[col]?.trim();
    if (v === undefined || NOTHING.test(v)) continue;
    const k: ColumnKind = NUMBER.test(v) ? 'number' : DATE.test(v) ? 'date' : 'text';
    if (k === 'text' || (kind && k !== kind)) return 'text';
    kind = k;
  }
  return kind ?? 'text';
}

/** A, B … Z, AA: the names of columns without one. */
export function letters(i: number): string {
  let s = '';
  for (let k = i + 1; k > 0; k = Math.floor((k - 1) / 26)) s = String.fromCharCode(65 + ((k - 1) % 26)) + s;
  return s;
}

export function makeTable(names: string[] | null, rows: string[][], lines: number[]): TableData {
  const expected = names?.length ?? rows[0]?.length ?? 0;
  let width = expected;
  const uneven = new Set<number>();
  rows.forEach((r, i) => {
    if (r.length !== expected) uneven.add(i);
    if (r.length > width) width = r.length;
  });
  const columns = Array.from({ length: width }, (_, i) => names?.[i]?.trim() || letters(i));
  return { columns, kinds: columns.map((_, c) => columnKind(rows, c)), rows, lines, header: !!names, width: expected, uneven };
}

// ── The view ───────────────────────────────────────────────────────────────

export const isFilterEmpty = (f: ColumnFilter | undefined): boolean =>
  !f || (!f.has && !f.in && !f.not?.length && !f.min && !f.max);

/** A limit as typed; "25%" is 0.25, as in the cells of an Excel sheet. */
const limit = (v: string, kind: ColumnKind): number =>
  kind === 'number' && v.trim().endsWith('%') ? cellValue(v.trim().slice(0, -1), kind) / 100 : cellValue(v, kind);

/** The test a filter makes of a cell: its value, and the text it shows. */
function filterTest(f: ColumnFilter, kind: ColumnKind): (v: string | undefined, shown: string | undefined) => boolean {
  const has = f.has?.toLowerCase();
  const only = f.in && new Set(f.in);
  const not = f.not?.length ? new Set(f.not) : null;
  const lo = f.min ? limit(f.min, kind) : NaN;
  let hi = f.max ? limit(f.max, kind) : NaN;
  // "To" a day means to its end.
  if (kind === 'date' && f.max?.trim().length === 10) hi += 86_400_000 - 1;
  const ranged = !Number.isNaN(lo) || !Number.isNaN(hi);
  return (v, shown) => {
    const s = v ?? '';
    if (has && !(shown ?? s).toLowerCase().includes(has)) return false;
    if (only && !only.has(s)) return false;
    if (not?.has(s)) return false;
    if (ranged) {
      const n = cellValue(v, kind);
      if (Number.isNaN(n) || n < lo || n > hi) return false;
    }
    return true;
  };
}

/** The rows the filters let through, in file order; `skip` leaves one column's filter out. */
export function filterRows(t: TableData, filters: TableView['filters'] = {}, skip = -1): number[] {
  const tests = Object.entries(filters)
    .map(([c, f]) => [Number(c), f] as const)
    .filter(([c, f]) => c !== skip && c < t.columns.length && !isFilterEmpty(f))
    .map(([c, f]) => [c, filterTest(f, t.kinds[c])] as const);
  const out: number[] = [];
  for (let i = 0; i < t.rows.length; i++) {
    const r = t.rows[i];
    if (tests.every(([c, test]) => test(r[c], shownText(t, i, c)))) out.push(i);
  }
  return out;
}

const collator = new Intl.Collator(undefined, { numeric: true });

/** `rows` sorted by a column. Empty cells, and those not of the column's kind, come last both ways. */
export function sortRows(t: TableData, rows: number[], sort: TableView['sort']): number[] {
  if (!sort || sort.col >= t.columns.length) return rows;
  const { col, dir } = sort;
  const kind = t.kinds[col];
  const out = [...rows];
  if (kind === 'text') {
    return out.sort((a, b) => {
      const x = t.rows[a][col] ?? '';
      const y = t.rows[b][col] ?? '';
      if (!x || !y) return x === y ? a - b : x ? -1 : 1;
      return dir * collator.compare(x, y) || a - b;
    });
  }
  const key = new Map(out.map((i) => [i, cellValue(t.rows[i][col], kind)]));
  return out.sort((a, b) => {
    const x = key.get(a)!;
    const y = key.get(b)!;
    if (Number.isNaN(x) || Number.isNaN(y)) return Number.isNaN(x) === Number.isNaN(y) ? a - b : Number.isNaN(x) ? 1 : -1;
    return dir * (x - y) || a - b;
  });
}

const tests = (m: Matcher, s: string) =>
  m.regexes.map((re) => {
    re.lastIndex = 0;
    const hit = re.test(s);
    re.lastIndex = 0;
    return hit;
  });

/** The rows where every term is found, each in any of the shown cells. */
export function matchingRows(t: TableData, rows: number[], cols: number[], m: Matcher): number[] {
  if (!m.regexes.length) return rows;
  return rows.filter((i) => {
    const found = m.regexes.map(() => false);
    for (const c of cols) {
      const v = shownText(t, i, c);
      if (v) tests(m, v).forEach((hit, k) => { if (hit) found[k] = true; });
      if (found.every(Boolean)) return true;
    }
    return false;
  });
}

/** A cell of the table as shown: its place in the rows and columns shown. */
export interface Cell { r: number; c: number }

/** The most cells the find bar counts and steps through. */
export const MAX_HITS = 100_000;

/** The cells with a hit, row by row. */
export function findCells(t: TableData, rows: number[], cols: number[], m: Matcher): Cell[] {
  const out: Cell[] = [];
  if (!m.regexes.length) return out;
  for (let r = 0; r < rows.length; r++) {
    for (let c = 0; c < cols.length; c++) {
      const v = shownText(t, rows[r], cols[c]);
      if (v && tests(m, v).some(Boolean)) {
        out.push({ r, c });
        if (out.length >= MAX_HITS) return out;
      }
    }
  }
  return out;
}

export interface CellPart {
  text: string;
  hit: boolean;
  /** The colour a highlight rule gives it. */
  color?: string;
}

/** A row's card shows its cells whole, maybe megabytes of them: the rules colour this much from its start. */
const MAX_COLOURED = 100_000;
/** What the rules colour in one cell of the table, where a screen has a thousand of them. */
const MAX_COLOURS = 20;

/**
 * A cell's text in parts, the hits and what the rules colour apart (drawn as text, never as HTML).
 * Every colour is a node on the page and the file is anybody's: only `most` of them, in its first `chars`.
 */
export function cellParts(v: string, m: Matcher | null, rules: readonly ColorRule[] = [], most = MAX_COLOURS, chars = MAX_COLOURED): CellPart[] {
  const hits = m ? findRanges(v, m) : [];
  const colours = rules.length && chars > 0 ? ruleRanges(v.slice(0, chars), rules).slice(0, most) : [];
  if (!hits.length && !colours.length) return [{ text: v, hit: false }];
  const cuts = [...new Set([0, v.length, ...[...hits, ...colours].flatMap((r) => [r.start, r.end])])].sort((a, b) => a - b);
  // Both lists are in order and every edge is a cut: one look along each is enough.
  let h = 0;
  let c = 0;
  return cuts.slice(1).map((end, i) => {
    const start = cuts[i];
    while (h < hits.length && hits[h].end <= start) h++;
    while (c < colours.length && colours[c].end <= start) c++;
    const color = colours[c]?.start <= start ? colours[c].color : undefined;
    return { text: v.slice(start, end), hit: hits[h]?.start <= start, ...(color && { color }) };
  });
}

/** The cells of a row's card, each in parts: whole, and what the rules may colour shared by all of them. */
export function cardParts(cells: readonly (string | undefined)[], m: Matcher | null, rules: readonly ColorRule[] = []): CellPart[][] {
  let left = MAX_COLOURED;
  return cells.map((v = '') => {
    const parts = cellParts(v, m, rules, Infinity, left);
    left = Math.max(0, left - v.length);
    return parts;
  });
}

// ── Grouping ───────────────────────────────────────────────────────────────

/** The digits after a number's point, as written; null when it is in powers of ten. */
const decimalsOf = (v: string): number | null => {
  if (/e/i.test(v)) return null;
  const dot = v.indexOf('.');
  return dot < 0 ? 0 : v.trimEnd().length - dot - 1;
};
/** A sum has no more digits after the point than what was added: the rest is binary rounding. */
const sumText = (n: number, decimals: number | null): string =>
  String(Number(decimals === null ? n.toPrecision(15) : n.toFixed(Math.min(100, decimals))));
const averageText = (n: number, decimals: number | null): string =>
  String(Number(Math.abs(n) >= 1 ? n.toFixed(Math.min(100, Math.max(4, decimals ?? 4))) : n.toPrecision(5)));

/**
 * One row per different value of `col` among `rows`: how many rows have it, and the sum and
 * average of each other number column in `cols`. The groups come in order of appearance.
 */
export function groupTable(t: TableData, rows: number[], col: number, cols: number[]): TableData {
  const sums = cols.filter((c) => c !== col && t.kinds[c] === 'number');
  const groups = new Map<string, { first: number; rows: number; n: number[]; sum: number[] }>();
  /** The most digits after the point in each summed column. */
  const decimals: (number | null)[] = sums.map(() => 0);
  for (const i of rows) {
    const r = t.rows[i];
    const v = r[col] ?? '';
    let g = groups.get(v);
    if (!g) groups.set(v, (g = { first: i, rows: 0, n: sums.map(() => 0), sum: sums.map(() => 0) }));
    g.rows++;
    for (let k = 0; k < sums.length; k++) {
      const x = cellValue(r[sums[k]], 'number');
      if (Number.isNaN(x)) continue;
      g.n[k]++;
      g.sum[k] += x;
      const d = decimalsOf(r[sums[k]]);
      const most = decimals[k];
      if (most !== null && (d === null || d > most)) decimals[k] = d;
    }
  }
  const out = [...groups].map(([v, g]) => [
    v,
    String(g.rows),
    // No number in the group: no total, rather than a zero nobody wrote.
    ...sums.flatMap((_, k) => (g.n[k] ? [sumText(g.sum[k], decimals[k]), averageText(g.sum[k] / g.n[k], decimals[k])] : ['', ''])),
  ]);
  const columns = [t.columns[col], 'rows', ...sums.flatMap((c) => [`${t.columns[c]} sum`, `${t.columns[c]} average`])];
  return {
    columns,
    kinds: columns.map((_, c) => (c ? 'number' : t.kinds[col])),
    rows: out,
    ...(t.shown ? { shown: [...groups.values()].map((g) => [t.shown?.[g.first]?.[col] ?? null]) } : {}),
    lines: out.map((_, i) => i + 1),
    header: true,
    width: columns.length,
    uneven: new Set(),
  };
}

// ── Duplicates ─────────────────────────────────────────────────────────────

export interface Duplicates {
  /** The rows that come more than once, the copies of one together. */
  rows: number[];
  /** Which set of copies each belongs to, from 0. */
  set: Map<number, number>;
  sets: number;
}

/**
 * The rows equal to another in all of `cols`, sets in the order their first copy comes in `rows`.
 * A missing cell is not an empty one. For a single column (`skipEmpty`), empty cells are no value
 * and so no duplicates.
 */
export function duplicateSets(t: TableData, rows: number[], cols: number[], skipEmpty = false): Duplicates {
  const same = new Map<string, number[]>();
  for (const i of rows) {
    const r = t.rows[i];
    let key = '';
    // Each cell with its length before it, so that no two different rows make one key.
    for (const c of cols) { const v = r[c] ?? (t.loose ? '' : undefined); key += v === undefined ? '-' : `${v.length}:${v}`; }
    if (skipEmpty && cols.every((c) => !r[c])) continue;
    const s = same.get(key);
    if (s) s.push(i);
    else same.set(key, [i]);
  }
  const out: Duplicates = { rows: [], set: new Map(), sets: 0 };
  for (const s of same.values()) {
    if (s.length < 2) continue;
    for (const i of s) { out.rows.push(i); out.set.set(i, out.sets); }
    out.sets++;
  }
  return out;
}

// ── A column at a glance ───────────────────────────────────────────────────

/** A column's different values with how often each comes, the most frequent first. */
export function valueCounts(t: TableData, rows: number[], col: number): [string, number][] {
  const n = new Map<string, number>();
  for (const i of rows) {
    const v = t.rows[i][col] ?? '';
    n.set(v, (n.get(v) ?? 0) + 1);
  }
  return [...n].sort((a, b) => b[1] - a[1] || collator.compare(a[0], b[0]));
}

export interface Spread { min: number; max: number; bins: number[] }

/** How a number or date column's values spread, in `count` equal steps. */
export function spread(t: TableData, rows: number[], col: number, count = 20): Spread | null {
  const kind = t.kinds[col];
  const values: number[] = [];
  let min = Infinity;
  let max = -Infinity;
  for (const i of rows) {
    const v = cellValue(t.rows[i][col], kind);
    if (Number.isNaN(v)) continue;
    values.push(v);
    if (v < min) min = v;
    if (v > max) max = v;
  }
  if (!values.length) return null;
  const bins = new Array<number>(count).fill(0);
  const step = (max - min) / count || 1;
  for (const v of values) bins[Math.min(count - 1, Math.floor((v - min) / step))]++;
  return { min, max, bins };
}

/** Tick or untick a value; `all` is every value of the column. */
export function toggleValue(f: ColumnFilter | undefined, value: string, on: boolean, all: number): ColumnFilter {
  const { in: only, not, ...rest } = f ?? {};
  if (only) {
    const next = on ? [...new Set([...only, value])] : only.filter((v) => v !== value);
    return next.length >= all ? rest : { ...rest, in: next };
  }
  const next = on ? (not ?? []).filter((v) => v !== value) : [...new Set([...(not ?? []), value])];
  return next.length ? { ...rest, not: next } : rest;
}

export const isTicked = (f: ColumnFilter | undefined, value: string): boolean =>
  f?.in ? f.in.includes(value) : !f?.not?.includes(value);

/** A filter in a few words, for its chip. */
export function filterWords(f: ColumnFilter): string {
  const some = (list: string[]) =>
    list.slice(0, 2).map((v) => (v === '' ? '(empty)' : v.length > 24 ? `${v.slice(0, 23)}…` : v)).join(', ') +
    (list.length > 2 ? ` +${list.length - 2}` : '');
  const out: string[] = [];
  if (f.has) out.push(`contains “${f.has}”`);
  if (f.in) out.push(f.in.length ? some(f.in) : 'none');
  if (f.not?.length) out.push(`not ${some(f.not)}`);
  if (f.min) out.push(`from ${f.min}`);
  if (f.max) out.push(`to ${f.max}`);
  return out.join(' · ');
}

// ── The selection ──────────────────────────────────────────────────────────

export interface Totals { cells: number; numbers: number; sum: number; min: number; max: number }

/** The count of the cells given, and the totals of those in number columns. */
export function totals(t: TableData, rows: number[], cols: number[]): Totals {
  const out: Totals = { cells: rows.length * cols.length, numbers: 0, sum: 0, min: Infinity, max: -Infinity };
  for (const c of cols) {
    if (t.kinds[c] !== 'number') continue;
    for (const i of rows) {
      const v = cellValue(t.rows[i][c], 'number');
      if (Number.isNaN(v)) continue;
      out.numbers++;
      out.sum += v;
      if (v < out.min) out.min = v;
      if (v > out.max) out.max = v;
    }
  }
  return out;
}

export type CopyFormat = 'cells' | 'csv' | 'markdown' | 'json';

/** Cells as text to paste: 'cells' is tab-separated without the names, as Excel copies. */
export function copyText(t: TableData, rows: number[], cols: number[], format: CopyFormat): string {
  const body = rows.map((i) => cols.map((c) => t.rows[i][c] ?? ''));
  const names = cols.map((c) => t.columns[c]);
  if (format === 'cells') return toCsv(body, '\t').replace(/\n$/, '');
  if (format === 'csv') return toCsv([names, ...body]);
  if (format === 'markdown') return rowsToMarkdown([names, ...body]);
  const seen = new Map<string, number>();
  const keys = names.map((n) => {
    const k = (seen.get(n) ?? 0) + 1;
    seen.set(n, k);
    return k > 1 ? `${n}_${k}` : n;
  });
  const value = (v: string, c: number) => {
    const n = cellValue(v, t.kinds[c] === 'number' ? 'number' : 'text');
    // A number JSON would write differently (too long to hold exactly) stays text.
    return !Number.isNaN(n) && (Number.isSafeInteger(n) || (v.includes('.') && v.replace(/\D/g, '').length <= 15)) ? n : v === '' ? null : v;
  };
  return JSON.stringify(body.map((r) => Object.fromEntries(r.map((v, k) => [keys[k], value(v, cols[k])]))), null, 2) + '\n';
}

// ── Saving ─────────────────────────────────────────────────────────────────

const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const texts = (v: unknown): string[] | undefined => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : undefined);
const isColumn = (v: unknown): v is number => Number.isInteger(v) && (v as number) >= 0;

/** A saved view, with anything malformed left out; undefined when nothing is left. */
export function readView(raw: unknown): TableView | undefined {
  if (!isObject(raw)) return undefined;
  const v: TableView = {};
  const names = texts(raw.names);
  if (names) v.names = names;
  if (isObject(raw.sort) && isColumn(raw.sort.col)) v.sort = { col: raw.sort.col, dir: raw.sort.dir === -1 ? -1 : 1 };
  if (isObject(raw.filters)) {
    const filters: Record<number, ColumnFilter> = {};
    for (const [c, f] of Object.entries(raw.filters)) {
      if (!isColumn(Number(c)) || !isObject(f)) continue;
      const one: ColumnFilter = {};
      for (const k of ['has', 'min', 'max'] as const) if (typeof f[k] === 'string' && f[k]) one[k] = f[k] as string;
      for (const k of ['in', 'not'] as const) { const l = texts(f[k]); if (l) one[k] = l; }
      if (!isFilterEmpty(one)) filters[Number(c)] = one;
    }
    if (Object.keys(filters).length) v.filters = filters;
  }
  if (isObject(raw.group) && isColumn(raw.group.col)) {
    const s = raw.group.sort;
    v.group = { col: raw.group.col };
    if (isObject(s) && isColumn(s.col)) v.group.sort = { col: s.col, dir: s.dir === -1 ? -1 : 1 };
  }
  if (Array.isArray(raw.hidden)) { const h = raw.hidden.filter(isColumn); if (h.length) v.hidden = h; }
  if (isObject(raw.widths)) {
    const w = Object.entries(raw.widths).filter(([c, n]) => isColumn(Number(c)) && typeof n === 'number' && n > 0);
    if (w.length) v.widths = Object.fromEntries(w) as Record<number, number>;
  }
  if (isColumn(raw.frozen) && raw.frozen > 0) v.frozen = raw.frozen;
  if (typeof raw.header === 'boolean') v.header = raw.header;
  if (isColumn(raw.headerRow) && raw.headerRow > 0) v.headerRow = raw.headerRow;
  if (raw.showHidden === true) v.showHidden = true;
  return Object.keys(v).some((k) => k !== 'names') ? v : undefined;
}

/** A workbook's saved state. A sheet left with nothing set is kept too: its hidden columns were shown. */
export function readBook(raw: unknown): { sheet?: string; views?: Record<string, TableView> } | undefined {
  if (!isObject(raw)) return undefined;
  const views = isObject(raw.views) ? Object.entries(raw.views).filter(([, v]) => isObject(v)).map(([n, v]) => [n, readView(v) ?? {}]) : [];
  const sheet = typeof raw.sheet === 'string' ? raw.sheet : undefined;
  if (sheet === undefined && !views.length) return undefined;
  return { ...(sheet === undefined ? {} : { sheet }), ...(views.length ? { views: Object.fromEntries(views) } : {}) };
}

/**
 * A saved view fitted to the columns the file has now: a column that moved keeps its settings,
 * one that is gone (or whose name comes twice) loses them.
 */
export function fitView(v: TableView, columns: string[]): TableView {
  const names = v.names;
  if (!names || (names.length === columns.length && names.every((n, i) => n === columns[i]))) return v;
  const now = (c: number): number => {
    const n = names[c];
    const at = columns.indexOf(n);
    return n !== undefined && at >= 0 && columns.lastIndexOf(n) === at && names.indexOf(n) === names.lastIndexOf(n) ? at : -1;
  };
  const move = <T>(m: Record<number, T> | undefined) =>
    m && Object.fromEntries(Object.entries(m).map(([c, x]) => [now(Number(c)), x]).filter(([c]) => (c as number) >= 0)) as Record<number, T>;
  const out: TableView = { ...v, names: columns, filters: move(v.filters), widths: move(v.widths), hidden: v.hidden?.map(now).filter((c) => c >= 0) };
  const col = v.sort ? now(v.sort.col) : -1;
  out.sort = v.sort && col >= 0 ? { ...v.sort, col } : undefined;
  // The summary's own columns depend on the file's: their sort is dropped with the change.
  const by = v.group ? now(v.group.col) : -1;
  out.group = by >= 0 ? { col: by } : undefined;
  return out;
}
