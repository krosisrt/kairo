/**
 * Changes to a CSV's text made from its table (OCU-67). Only what an edit is about is rewritten:
 * every other byte, quotes and line ends included, stays as it was written.
 */
import type { Delimiter } from '$lib/tools/csv';

/** Replace `from`..`to` with `insert`, by the text before the edit. */
export interface TextEdit { from: number; to: number; insert: string }

interface Field { from: number; to: number; quoted: boolean }
interface RowSpan {
  fields: Field[];
  /** Where the row's own text ends, and where the next row starts (after the line break). */
  end: number;
  next: number;
}

/** The fields of the row starting at `at`, read by the rules of ./csv's `readCsv`. */
export function rowSpan(text: string, at: number, delim: Delimiter): RowSpan {
  const n = text.length;
  const fields: Field[] = [];
  let i = at;
  for (;;) {
    const from = i;
    const quoted = text[i] === '"';
    if (quoted) {
      for (i++; ; ) {
        const q = text.indexOf('"', i);
        if (q < 0) { i = n; break; }
        if (text[q + 1] === '"') { i = q + 2; continue; }
        i = q + 1;
        break;
      }
    }
    while (i < n && text[i] !== delim && text[i] !== '\n' && text[i] !== '\r') i++;
    fields.push({ from, to: i, quoted });
    if (text[i] !== delim) break;
    i++;
  }
  const next = i >= n ? n : i + (text[i] === '\r' && text[i + 1] === '\n' ? 2 : 1);
  return { fields, end: i, next };
}

function written(value: string, delim: Delimiter, quoted: boolean): string {
  if (!quoted && !value.includes(delim) && !/["\r\n]/.test(value)) return value;
  return `"${value.replaceAll('"', '""')}"`;
}

/** The line break the text uses. */
export function lineBreak(text: string): string {
  const at = text.search(/[\r\n]/);
  if (at < 0) return '\n';
  return text[at] === '\n' ? '\n' : text[at + 1] === '\n' ? '\r\n' : '\r';
}

/** Write cells of one row (its start in the text, and column by column the new values). */
export function setCells(text: string, delim: Delimiter, start: number, values: Map<number, string>): TextEdit[] {
  const { fields, end } = rowSpan(text, start, delim);
  const out: TextEdit[] = [];
  let missing = '';
  let last = fields.length - 1;
  for (const [c, v] of [...values].sort((a, b) => a[0] - b[0])) {
    const f = fields[c];
    if (f) {
      out.push({ from: f.from, to: f.to, insert: written(v, delim, f.quoted) });
    } else if (v !== '') {
      // The row is too short: the cells up to this one are added.
      missing += delim.repeat(c - last) + written(v, delim, false);
      last = c;
    }
  }
  if (missing) {
    const tail = out.at(-1);
    if (tail && tail.to === end) tail.insert += missing;
    else out.push({ from: end, to: end, insert: missing });
  }
  return out.filter((e) => text.slice(e.from, e.to) !== e.insert);
}

/** Rows added after the one starting at `after`; without it, at the end of the text. */
function addAfter(text: string, delim: Delimiter, after: number | undefined, rows: string[]): TextEdit[] {
  const nl = lineBreak(text);
  const at = after === undefined ? text.length : rowSpan(text, after, delim).next;
  const body = rows.join(nl);
  // The text may end without a line break: then it still does.
  const ended = at === 0 || /[\r\n]/.test(text[at - 1]);
  return [{ from: at, to: at, insert: ended ? body + nl : nl + body }];
}

/** An empty row of `width` cells (at least two: a blank line is not a row). */
export const addRow = (text: string, delim: Delimiter, after: number | undefined, width: number): TextEdit[] =>
  addAfter(text, delim, after, [delim.repeat(Math.max(2, width) - 1)]);

/** The rows starting at `starts`, copied as written after the last of them in the text. */
export function duplicateRows(text: string, delim: Delimiter, starts: number[]): TextEdit[] {
  const inOrder = [...starts].sort((a, b) => a - b);
  const last = inOrder.at(-1);
  if (last === undefined) return [];
  return addAfter(text, delim, last, inOrder.map((s) => text.slice(s, rowSpan(text, s, delim).end)));
}

export function deleteRows(text: string, delim: Delimiter, starts: number[]): TextEdit[] {
  const out: TextEdit[] = [];
  for (const from of [...starts].sort((a, b) => a - b)) {
    const { next } = rowSpan(text, from, delim);
    const before = out.at(-1);
    if (before?.to === from) before.to = next;
    else out.push({ from, to: next, insert: '' });
  }
  // The last row of a text without a line break at its end: the break before it goes instead.
  const tail = out.at(-1);
  if (tail && tail.to === text.length && tail.from > 0 && !/[\r\n]/.test(text[text.length - 1])) {
    tail.from -= text[tail.from - 1] === '\n' && text[tail.from - 2] === '\r' ? 2 : 1;
  }
  return out;
}

/** The text after the edits (in order, apart from each other), and the edits that take it back. */
export function applyEdits(text: string, edits: TextEdit[]): { text: string; back: TextEdit[] } {
  let out = '';
  let at = 0;
  const back: TextEdit[] = [];
  for (const e of edits) {
    out += text.slice(at, e.from);
    back.push({ from: out.length, to: out.length + e.insert.length, insert: text.slice(e.from, e.to) });
    out += e.insert;
    at = e.to;
  }
  return { text: out + text.slice(at), back };
}

/** The most steps kept to take back. */
const MAX_STEPS = 200;

/**
 * The edits made in a file's table, to undo and redo. They fit only the text they were made on, so
 * a change from elsewhere (typing in the text, a reload) ends them; the text has its own undo.
 */
export class TableHistory {
  private text: string | null = null;
  private done: TextEdit[][] = [];
  private undone: TextEdit[][] = [];

  private fits(text: string): void {
    if (this.text === text) return;
    this.done = [];
    this.undone = [];
    this.text = text;
  }

  apply(text: string, edits: TextEdit[]): string {
    this.fits(text);
    const r = applyEdits(text, edits);
    this.done.push(r.back);
    if (this.done.length > MAX_STEPS) this.done.shift();
    this.undone = [];
    return (this.text = r.text);
  }

  /** The text a step back (or, with `redo`, forward again); null when there is none. */
  step(text: string, redo = false): string | null {
    this.fits(text);
    const edits = (redo ? this.undone : this.done).pop();
    if (!edits) return null;
    const r = applyEdits(text, edits);
    (redo ? this.done : this.undone).push(r.back);
    return (this.text = r.text);
  }
}

/** Kept per file while Kairo runs, so another tab in between loses nothing. */
const histories = new Map<string, TableHistory>();
export function historyOf(path: string): TableHistory {
  let h = histories.get(path);
  if (!h) histories.set(path, (h = new TableHistory()));
  return h;
}
