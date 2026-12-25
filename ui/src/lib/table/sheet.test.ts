import { describe, expect, it } from 'vitest';
import { firstView, sheetTable, type SheetData } from './sheet';
import { filterRows, shownText, totals } from './model';

/** A title, a gap, the header in row 3, then rows of which the fifth is hidden. */
const SHEET: SheetData = {
  first_col: 1,
  rows: [['Costs'], ['host', 'mb'], ['atlas', '1200.5', '2401'], ['borealis', '3'], ['cobalt', '0.25']],
  numbers: [1, 3, 4, 5, 6],
  shown: [[], [], [null, '1,200.50', null], [], [null, '25%']],
  formulas: [[], [], [null, null, '=C4*2'], [], []],
  hidden_rows: [3],
  hidden_cols: [2],
  truncated: false,
};

describe('an Excel sheet as a table', () => {
  it('names the columns from the row chosen, and leaves out what is above it and what is hidden', () => {
    const t = sheetTable(SHEET, { headerRow: 3 });
    expect([t.columns, t.lines, t.hiddenRows]).toEqual([['host', 'mb', 'D'], [4, 6], 1]);
    expect([shownText(t, 0, 1), t.rows[0][1], t.formulas?.[0][2]]).toEqual(['1,200.50', '1200.5', '=C4*2']);
    expect(shownText(t, 1, 1)).toBe('25%');
  });

  it('shows the hidden rows when asked, each with its own number', () => {
    const t = sheetTable(SHEET, { headerRow: 3, showHidden: true });
    expect([t.lines, t.hiddenRows, t.rows[1][0]]).toEqual([[4, 5, 6], 0, 'borealis']);
  });

  it('takes a hidden row as the header too', () => {
    const t = sheetTable(SHEET, { headerRow: 5 });
    expect([t.columns.slice(0, 2), t.lines]).toEqual([['borealis', '3'], [6]]);
  });

  it('without a header, names the columns by their letters in the sheet', () => {
    const t = sheetTable(SHEET, { header: false });
    expect([t.columns, t.lines]).toEqual([['B', 'C', 'D'], [1, 3, 4, 6]]);
  });

  it('filters and adds the exact values, not what is shown', () => {
    const t = sheetTable(SHEET, { headerRow: 3 });
    expect(filterRows(t, { 1: { min: '1000' } })).toEqual([0]);
    expect(totals(t, [0, 1], [1]).sum).toBe(1200.75);
  });

  it('no row is uneven, an empty sheet says so', () => {
    expect(sheetTable(SHEET).uneven.size).toBe(0);
    const empty = { ...SHEET, rows: [], numbers: [], shown: [], formulas: [], hidden_rows: [], hidden_cols: [] };
    expect(sheetTable(empty).error).toBe('This sheet is empty');
  });

  it('starts with the columns hidden that Excel hides, unless that is all of them', () => {
    expect(firstView(SHEET)).toEqual({ hidden: [2] });
    expect(firstView({ ...SHEET, hidden_cols: [0, 1, 2] })).toEqual({});
  });
});
