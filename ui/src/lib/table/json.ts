/**
 * A JSON list, or JSON Lines, as a table (OCU-67): one row per entry, through the converter the
 * Toolbox uses ($lib/tools/csv `objectsToRows`: nested objects as "db.host", lists as JSON text).
 */
import { objectsToRows } from '$lib/tools/csv';
import { parseExact } from '$lib/tools/exactJson';
import { makeTable, type TableData } from './model';

/** More cells than this are not drawn: a list whose entries share few keys makes a column of each. */
const MAX_CELLS = 5_000_000;

const none = (error: string): TableData => ({ ...makeTable([], [], []), error });

/** The line (from 1) each entry of a JSON list starts on. The text is known to parse. */
export function entryLines(text: string): number[] {
  const lines: number[] = [];
  let line = 1;
  let depth = 0;
  /** An entry comes next: after the list's bracket or a comma of its own. */
  let next = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (c === '\n') { line++; continue; }
    if (c === ' ' || c === '\t' || c === '\r' || c === '\ufeff') continue;
    if (depth === 1 && c === ',') { next = true; continue; }
    if (depth === 1 && next && c !== ']') { lines.push(line); next = false; }
    if (c === '"') {
      // To the closing quote: a string holds no line break.
      for (i++; i < text.length && text[i] !== '"'; i++) if (text[i] === '\\') i++;
    } else if (c === '[' || c === '{') {
      if (depth++ === 0) next = true;
    } else if (c === ']' || c === '}') depth--;
  }
  return lines;
}

/** `lines`: JSON Lines, an entry on each line. `truncated`: only the file's start was read. */
export function jsonTable(text: string, lines: boolean, truncated = false): TableData {
  // Long numbers keep their digits. JSON.parse is faster, for a text that has none.
  const parse = /\d[\d.]{15}/.test(text) ? (s: string) => parseExact(s).value : (s: string): unknown => JSON.parse(s);
  let list: unknown[];
  let at: number[];
  if (lines) {
    list = [];
    at = [];
    const all = text.replace(/^\ufeff/, '').split('\n');
    if (truncated) all.pop(); // cut off in the middle
    all.forEach((l, i) => {
      if (!l.trim()) return;
      at.push(i + 1);
      // A line that is not JSON is shown as it is, in the column "value".
      try { list.push(parse(l)); } catch { list.push(l.trim()); }
    });
  } else {
    if (truncated) return none('This list is larger than 8 MB: too large to show as a table');
    let data: unknown;
    try {
      data = parse(text.replace(/^\ufeff/, ''));
    } catch (e) {
      return none(`This is not valid JSON: ${e instanceof Error ? e.message : String(e)}`);
    }
    if (!Array.isArray(data)) return none('This JSON is not a list, so there are no rows to show');
    list = data;
    at = entryLines(text);
  }
  if (!list.length) return none('This list is empty');
  let rows: string[][];
  try {
    rows = objectsToRows(list, MAX_CELLS);
  } catch {
    return none('The entries have too many different keys to show as a table');
  }
  return makeTable(rows[0], rows.slice(1), at);
}
