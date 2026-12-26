/**
 * A result's grid (SKEIN-68), the arithmetic: which rows and columns are drawn, how wide a column
 * starts, what copying gives. ResultGrid.svelte draws it.
 */

/** A result's column, as the core sends it (src/db/mod.rs). */
export type Column = { name: string; typeName: string; /** Aligned right. */ numeric: boolean };
/** A value as the server wrote it; null is NULL. */
export type Value = string | null;

/** A row's height, the header's too: a list row's (theme-kit STYLE.md, Sidebar). */
export const ROW = 22;
/** Rows drawn beyond the view on each side: the web view scrolls ahead of the page's own code, and
 *  this is what it finds there. */
export const OVER = 16;
const MIN_WIDTH = 48;
const MAX_WIDTH = 320;
/** Rows looked at for a column's first width. */
const SAMPLE = 200;

/** The first row drawn and how many. The number is the same wherever the view is, so the rows on
 *  the page are reused, never made while scrolling. */
export function rowWindow(top: number, height: number, count: number): { from: number; n: number } {
  const n = Math.min(count, Math.ceil(height / ROW) + 1 + 2 * OVER);
  const from = Math.max(0, Math.min(count - n, Math.floor(top / ROW) - OVER));
  return { from, n };
}

/** The row that place `slot` of `n` holds: a row keeps its place while it is drawn. */
export function rowAt(slot: number, from: number, n: number): number {
  return from + ((((slot - from) % n) + n) % n);
}

/** Each column's left edge, and the width of all after the last. */
export function edges(widths: number[]): number[] {
  const out = [0];
  for (const w of widths) out.push(out[out.length - 1] + w);
  return out;
}

/** The columns drawn: those in view and some beyond, the same number wherever the view is, so they
 *  are reused as the rows are (made while scrolling sideways, they stopped WebKitGTK for 200 ms). */
export function colWindow(left: number, width: number, at: number[], n: number): { from: number; n: number } {
  const count = at.length - 1;
  // Half of the spare ones before the view.
  let first = 0;
  while (first < count - 1 && at[first + 1] <= left) first++;
  let last = first;
  while (last < count && at[last] < left + width) last++;
  const from = Math.max(0, Math.min(count - n, first - Math.floor((n - (last - first)) / 2)));
  return { from, n };
}

/** How many columns to keep on the page: the most a view ever shows, and four more. */
export function colCount(width: number, at: number[]): number {
  const count = at.length - 1;
  let [most, b] = [0, 0];
  for (let a = 0; a < count; a++) {
    while (b < count && at[b] < at[a + 1] + width) b++;
    most = Math.max(most, b - a);
  }
  return Math.min(count, most + 4);
}

/** A column's first width, from its name, its type and its first values; `char`: one character's
 *  width in the grid's font. */
export function firstWidths(columns: Column[], rows: Value[][], char: number): number[] {
  return columns.map((c, i) => {
    let long = c.name.length + c.typeName.length + 1;
    for (let r = 0; r < Math.min(rows.length, SAMPLE); r++) long = Math.max(long, rows[r][i]?.length ?? 4);
    return Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.ceil(long * char) + 26));
  });
}

/** What a cell holds beside its text: the padding and the line at its right. */
export const PAD = 25;

/** A value as one line of a cell, cut to fit `width`. Cut here and not by the page: a box that
 *  clips its text is a layer of its own to WebKit, and a thousand of them made WebKitGTK's
 *  scrolling half as fast. `char`: a character's width in the grid's font; `measure` is asked only for text
 *  that may hold wider ones. */
export function fitText(v: string, width: number, char: number, measure: (s: string) => number): string {
  const room = Math.max(1, Math.floor(width / char));
  const whole = v.length <= room;
  const s = (whole ? v : v.slice(0, room + 1)).replace(/\r\n|[\n\r]/g, '↵').replace(/\t/g, ' ');
  if (/^[\x20-\x7e]*$/.test(s)) return whole ? s : `${s.slice(0, room - 1)}…`;
  if (whole && measure(s) <= width) return s;
  const chars = [...s];
  if (!whole) chars.pop();
  while (chars.length && measure(`${chars.join('')}…`) > width) chars.pop();
  return `${chars.join('')}…`;
}

/** Selected cells: a corner where it began, and the one it was extended to. */
export type Selection = { r0: number; c0: number; r1: number; c1: number };
export type Box = { top: number; bottom: number; left: number; right: number };

export function boxOf(s: Selection): Box {
  return { top: Math.min(s.r0, s.r1), bottom: Math.max(s.r0, s.r1), left: Math.min(s.c0, s.c1), right: Math.max(s.c0, s.c1) };
}

/** What copying the selection gives: one cell as it is; several with tabs and line ends, as a
 *  spreadsheet takes them, the names first when whole rows are taken. NULL is empty. */
export function copyText(columns: Column[], rows: Value[][], s: Selection): string {
  const b = boxOf(s);
  if (b.top === b.bottom && b.left === b.right) return rows[b.top]?.[b.left] ?? '';
  const quote = (v: string) => (/["\t\n\r]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  const out: string[] = [];
  if (b.left === 0 && b.right === columns.length - 1) out.push(columns.map((c) => quote(c.name)).join('\t'));
  for (let r = b.top; r <= b.bottom; r++) out.push(rows[r].slice(b.left, b.right + 1).map((v) => quote(v ?? '')).join('\t'));
  return out.join('\n');
}
