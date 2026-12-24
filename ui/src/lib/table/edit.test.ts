import { describe, expect, it } from 'vitest';
import { csvTable, readCsv } from './csv';
import { addRow, applyEdits, deleteRows, duplicateRows, lineBreak, rowSpan, setCells, TableHistory } from './edit';

const CSV = 'a,b,c\n1,"x, y",3\n"two\nlines",5\n7,"said ""hi""",9';
const starts = readCsv(CSV, ',').starts;
const set = (row: number, cells: [number, string][], text = CSV) =>
  applyEdits(text, setCells(text, ',', readCsv(text, ',').starts[row], new Map(cells))).text;

describe('editing a CSV from its table', () => {
  it('finds the fields the reader reads', () => {
    for (const text of [CSV, 'a,b\r\n1,"x"\r\n', '\ufeffa,b\n1,\n', ',\n,,\n', '"a"b,c\n\n1,2\r3,4', '"open,1\n2']) {
      const { rows, starts: at } = readCsv(text, ',');
      expect(at.length).toBe(rows.length);
      rows.forEach((r, i) => {
        const got = rowSpan(text, at[i], ',').fields.map((f) => text.slice(f.from, f.to));
        expect(got.length).toBe(r.length);
        expect(readCsv(got.join(','), ',').rows[0]).toEqual(r);
      });
    }
  });

  it('changes one cell and nothing else, quoting when needed', () => {
    expect(set(1, [[0, '2']])).toBe(CSV.replace('\n1,', '\n2,'));
    expect(set(1, [[0, 'p,q']])).toBe(CSV.replace('\n1,', '\n"p,q",'));
    expect(set(1, [[0, 'say "x"']])).toBe(CSV.replace('\n1,', '\n"say ""x""",'));
    // A quoted cell stays quoted; the same value is no change.
    expect(set(1, [[1, 'z']])).toBe(CSV.replace('"x, y"', '"z"'));
    expect(setCells(CSV, ',', starts[1], new Map([[1, 'x, y']]))).toEqual([]);
  });

  it('adds the missing cells of a short row, only when something goes in them', () => {
    expect(set(2, [[2, 'z']])).toBe(CSV.replace('lines",5', 'lines",5,z'));
    expect(set(2, [[1, 'q'], [4, 'z']])).toBe(CSV.replace('lines",5', 'lines",q,,,z'));
    expect(set(2, [[2, '']])).toBe(CSV);
  });

  it('adds, copies and deletes rows, with the line breaks the file has', () => {
    const lf = 'a,b\n1,2\n3,4\n';
    const crlf = lf.replaceAll('\n', '\r\n');
    const at = readCsv(lf, ',').starts;
    expect(applyEdits(lf, addRow(lf, ',', at[1], 2)).text).toBe('a,b\n1,2\n,\n3,4\n');
    expect(applyEdits(lf, addRow(lf, ',', undefined, 2)).text).toBe('a,b\n1,2\n3,4\n,\n');
    expect(applyEdits(crlf, addRow(crlf, ',', 5, 2)).text).toBe('a,b\r\n1,2\r\n,\r\n3,4\r\n');
    expect(applyEdits(CSV, addRow(CSV, ',', starts[3], 3)).text).toBe(`${CSV}\n,,`);
    expect(applyEdits(lf, duplicateRows(lf, ',', [at[2], at[1]])).text).toBe('a,b\n1,2\n3,4\n1,2\n3,4\n');
    expect(applyEdits(lf, deleteRows(lf, ',', [at[1]])).text).toBe('a,b\n3,4\n');
    expect(applyEdits(lf, deleteRows(lf, ',', [at[2], at[1]])).text).toBe('a,b\n');
    expect(applyEdits(CSV, deleteRows(CSV, ',', [starts[3], starts[1]])).text).toBe('a,b,c\n"two\nlines",5');
    expect(applyEdits('x', deleteRows('x', ',', [0])).text).toBe('');
    expect(lineBreak(crlf)).toBe('\r\n');
  });

  it('keeps the byte order mark', () => {
    const text = '\ufeffa,b\n1,2\n';
    expect(applyEdits(text, setCells(text, ',', readCsv(text, ',').starts[0], new Map([[0, 'z']]))).text).toBe('\ufeffz,b\n1,2\n');
  });

  it('gives each table row its place in the text', () => {
    const t = csvTable('a,b\n1,2\n\n3,4\n');
    expect(t.starts).toEqual([4, 9]);
  });

  it('undoes and redoes, until the text changes elsewhere', () => {
    const h = new TableHistory();
    const one = h.apply('a,b\n1,2\n', [{ from: 4, to: 5, insert: '10' }]);
    const two = h.apply(one, [{ from: 0, to: 1, insert: 'x' }, { from: 7, to: 8, insert: '' }]);
    expect(two).toBe('x,b\n10,\n');
    expect(h.step(two)).toBe(one);
    expect(h.step(one)).toBe('a,b\n1,2\n');
    expect(h.step('a,b\n1,2\n')).toBeNull();
    expect(h.step('a,b\n1,2\n', true)).toBe(one);
    expect(h.step('typed elsewhere', true)).toBeNull();
    expect(h.step(one)).toBeNull();
  });
});
