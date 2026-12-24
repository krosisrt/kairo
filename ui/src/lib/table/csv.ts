/**
 * CSV text as a table (OCU-67). The rules are $lib/tools/csv's (RFC 4180, blank lines left out);
 * this reader also keeps the line each row starts on, to go from a row to its text, and takes a
 * run of plain characters at once, so a file of several megabytes opens quickly.
 */
import { sniffDelimiter, type Delimiter } from '$lib/tools/csv';
import { makeTable, looksTyped, type TableData } from './model';

/** Files shown as a table. */
const TABLE_FILE = /\.(csv|tsv)$/i;
export const isTableFile = (path: string | null | undefined): boolean => !!path && TABLE_FILE.test(path);

/** How much of a file is read to find its delimiter. */
const SNIFF_CHARS = 64 * 1024;
export const delimiterOf = (text: string): Delimiter => sniffDelimiter(text.slice(0, SNIFF_CHARS));

export interface CsvRows {
  rows: string[][];
  /** The line (from 1) each row starts on. */
  lines: number[];
  /** Where in the text each row starts. */
  starts: number[];
}

export function readCsv(text: string, delim: Delimiter): CsvRows {
  const rows: string[][] = [];
  const lines: number[] = [];
  const starts: number[] = [];
  const n = text.length;
  let i = text.charCodeAt(0) === 0xfeff ? 1 : 0;
  let line = 1;
  let start = 1;
  let startAt = i;
  let row: string[] = [];
  const end = () => {
    if (!(row.length === 1 && row[0] === '')) {
      rows.push(row);
      lines.push(start);
      starts.push(startAt);
    }
    row = [];
  };
  while (i < n) {
    let field = '';
    if (text[i] === '"') {
      let from = ++i;
      for (;;) {
        const q = text.indexOf('"', from);
        const stop = q < 0 ? n : q;
        field += text.slice(from, stop);
        if (q >= 0 && text[q + 1] === '"') {
          field += '"';
          from = q + 2;
          continue;
        }
        i = q < 0 ? n : q + 1;
        break;
      }
      for (let k = 0; k < field.length; k++) {
        const c = field.charCodeAt(k);
        if (c === 10 || (c === 13 && field.charCodeAt(k + 1) !== 10)) line++;
      }
    }
    // Up to the delimiter or the line's end (what follows a closing quote belongs to the field).
    let j = i;
    for (; j < n; j++) {
      const c = text[j];
      if (c === delim || c === '\n' || c === '\r') break;
    }
    if (j > i) field += text.slice(i, j);
    row.push(field);
    i = j;
    if (i >= n) break;
    if (text[i] === delim) {
      i++;
      if (i >= n) row.push('');
      continue;
    }
    i += text[i] === '\r' && text[i + 1] === '\n' ? 2 : 1;
    line++;
    end();
    start = line;
    startAt = i;
  }
  if (row.length) end();
  return { rows, lines, starts };
}

/** The first row names the columns, unless one of its cells is a number or a date. */
export function guessHeader(first: string[] | undefined): boolean {
  return !!first && first.some((c) => c.trim() !== '') && !first.some(looksTyped);
}

export function csvTable(text: string, header?: boolean): TableData {
  const { rows, lines, starts } = readCsv(text, delimiterOf(text));
  const named = header ?? guessHeader(rows[0]);
  const from = named ? 1 : 0;
  return { ...makeTable(named ? rows[0] ?? [] : null, rows.slice(from), lines.slice(from)), starts: starts.slice(from) };
}
