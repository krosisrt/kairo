/**
 * An Excel sheet as a table (OCU-67), read-only. src/workbook.rs reads the file; here its rows get
 * their names and lose those hidden in Excel (until asked for) or above the header.
 */
import { guessHeader } from './csv';
import { columnKind, letters, type TableData, type TableView } from './model';

/** What `read_sheet` returns (see `Sheet` in src/workbook.rs). Rows end at their last cell. */
export interface SheetData {
  /** The first column's place in the sheet, from 0 (A). */
  first_col: number;
  rows: string[][];
  /** Each row's number in Excel. */
  numbers: number[];
  /** What Excel shows, and the formulas: laid out as `rows`, or empty when there are none. */
  shown: (string | null)[][];
  formulas: (string | null)[][];
  /** Places in `rows` and in the columns. */
  hidden_rows: number[];
  hidden_cols: number[];
  truncated: boolean;
}

export type SheetView = Pick<TableView, 'header' | 'headerRow' | 'showHidden'>;

/** A workbook's sheet in a tab, and how each of its sheets was left. */
export interface BookView {
  sheet?: string;
  views?: Record<string, TableView>;
}

/** `headerRow`: the number of the row that names the columns; those above it are left out. */
export function sheetTable(s: SheetData, { header, headerRow, showHidden }: SheetView = {}): TableData {
  const hidden = new Set(showHidden ? [] : s.hidden_rows);
  // The header chosen may be a hidden row: it still names the columns.
  const from = headerRow ? s.numbers.indexOf(headerRow) : -1;
  const keep: number[] = [];
  let left = 0;
  for (let i = Math.max(0, from); i < s.rows.length; i++) {
    if (hidden.has(i) && i !== from) left++;
    else keep.push(i);
  }
  const named = from >= 0 || (header ?? guessHeader(s.rows[keep[0]]));
  const top = named ? keep.shift() : undefined;
  const names = top === undefined ? [] : s.rows[top].map((v, c) => s.shown[top]?.[c] ?? v);
  const rows = keep.map((i) => s.rows[i]);
  const width = rows.reduce((w, r) => Math.max(w, r.length), names.length);
  const columns = Array.from({ length: width }, (_, c) => names[c]?.trim() || letters(c + s.first_col));
  return {
    columns,
    kinds: columns.map((_, c) => columnKind(rows, c)),
    rows,
    lines: keep.map((i) => s.numbers[i]),
    header: named,
    width,
    // A row that ends early has empty cells: in Excel no row is uneven.
    uneven: new Set(),
    loose: true,
    ...(s.shown.length ? { shown: keep.map((i) => s.shown[i] ?? []) } : {}),
    ...(s.formulas.length ? { formulas: keep.map((i) => s.formulas[i] ?? []) } : {}),
    hiddenRows: left,
    ...(width ? {} : { error: 'This sheet is empty' }),
  };
}

/** How a sheet is shown first: with the columns hidden that Excel hides (never all of them). */
export function firstView(s: SheetData): TableView {
  const width = s.rows.reduce((w, r) => Math.max(w, r.length), 0);
  return s.hidden_cols.length && s.hidden_cols.length < width ? { hidden: s.hidden_cols } : {};
}
