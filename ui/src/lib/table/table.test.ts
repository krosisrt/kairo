import { describe, expect, it } from 'vitest';
import { parseCsv } from '$lib/tools/csv';
import { buildMatcher, DEFAULT_SEARCH_OPTIONS } from '$lib/searchQuery';
import { csvTable, delimiterOf, isTableFile, readCsv } from './csv';
import {
  cellParts, copyText, filterRows, filterWords, findCells, fitView, isTicked, letters, matchingRows, readView, sortRows,
  spread, toggleValue, totals, valueCounts,
} from './model';

const CSV = `host,started,mb,code,note
atlas,2026-01-02 10:00,12.5,007,"Full, again"
borealis,2026-01-01,3,010,
cobalt,2026-01-03T09:00:00Z,n/a,011,"two
lines"

delta,2026-01-02,100,012,ok
`;
const all = (t: { rows: string[][] }) => t.rows.map((_, i) => i);
const find = (q: string) => buildMatcher(q, DEFAULT_SEARCH_OPTIONS);

describe('reading a CSV', () => {
  it('reads what the converters read', () => {
    for (const s of [CSV, 'a,b\r\n1,"x ""y"""\r\n', 'a,b\n1,', 'a,b\n,\n', '"a"b,c\n', 'x', '', 'a,b\r1,2\r', '"open,1\n2']) {
      expect(readCsv(s, ',').rows).toEqual(parseCsv(s, ','));
    }
  });

  it('knows the line each row starts on, over line breaks in cells and blank lines', () => {
    expect(readCsv(CSV, ',').lines).toEqual([1, 2, 3, 4, 7]);
    expect(readCsv('a,"x\r\ny"\r\nb,1\r\n', ',').lines).toEqual([1, 3]);
  });

  it('leaves the byte order mark out of the first name', () => {
    expect(csvTable('\ufeffid,b\n1,2\n').columns).toEqual(['id', 'b']);
  });

  it('finds the delimiter and the file types', () => {
    expect(delimiterOf('a\tb\n1\t2\n')).toBe('\t');
    expect(csvTable('a;b\n1;2\n').rows).toEqual([['1', '2']]);
    expect(isTableFile('/x/A.TSV')).toBe(true);
    expect(isTableFile('/x/a.csv.md')).toBe(false);
  });

  it('guesses the header, and takes a choice over the guess', () => {
    expect(csvTable('1,2\n3,4\n')).toMatchObject({ header: false, columns: ['A', 'B'], rows: [['1', '2'], ['3', '4']] });
    expect(csvTable('1,2\n3,4\n', true)).toMatchObject({ columns: ['1', '2'], lines: [2] });
    expect(letters(27)).toBe('AB');
  });

  it('tells rows of another length, and gives extra cells a column', () => {
    const t = csvTable('a,b\n1\n1,2\n1,2,3\n');
    expect([...t.uneven]).toEqual([0, 2]);
    expect(t.columns).toEqual(['a', 'b', 'C']);
  });
});

describe('the table', () => {
  const t = csvTable(CSV);

  it('knows numbers and ISO dates; codes stay text', () => {
    expect(t.kinds).toEqual(['text', 'date', 'number', 'text', 'text']);
    expect(csvTable('d\n03/04/2026\n').kinds).toEqual(['text']);
  });

  it('sorts by value, with no value last both ways', () => {
    expect(sortRows(t, all(t), { col: 2, dir: 1 })).toEqual([1, 0, 3, 2]);
    expect(sortRows(t, all(t), { col: 2, dir: -1 })).toEqual([3, 0, 1, 2]);
    expect(sortRows(t, all(t), { col: 1, dir: 1 })[0]).toBe(1);
    expect(sortRows(t, all(t), { col: 4, dir: -1 }).at(-1)).toBe(1);
  });

  it('filters by text, values and ranges, together', () => {
    expect(filterRows(t, { 0: { has: 'AL' } })).toEqual([1, 2].filter((i) => t.rows[i][0].includes('al')));
    expect(filterRows(t, { 0: { not: ['atlas'] }, 2: { min: '3' } })).toEqual([1, 3]);
    expect(filterRows(t, { 2: { min: '3', max: '12.5' } })).toEqual([0, 1]);
    expect(filterRows(t, { 0: { in: ['delta'] } }, 0)).toHaveLength(4);
  });

  it('takes the whole last day of a date range', () => {
    expect(filterRows(t, { 1: { min: '2026-01-02', max: '2026-01-02' } })).toEqual([0, 3]);
  });

  it('ticks and unticks values', () => {
    let f = toggleValue(undefined, 'a', false, 3);
    expect(f).toEqual({ not: ['a'] });
    expect(isTicked(f, 'a')).toBe(false);
    f = toggleValue(f, 'a', true, 3);
    expect(f).toEqual({});
    expect(toggleValue({ in: ['a', 'b'] }, 'c', true, 3)).toEqual({});
    expect(filterWords({ in: ['a', '', 'c'], min: '2' })).toBe('a, (empty) +1 · from 2');
  });

  it('finds cells, and rows with every word', () => {
    expect(findCells(t, all(t), [0, 1, 2, 3, 4], find('full'))).toEqual([{ r: 0, c: 4 }]);
    expect(matchingRows(t, all(t), [0, 4], find('atlas again'))).toEqual([0]);
    expect(matchingRows(t, all(t), [0, 4], find('atlas lines'))).toEqual([]);
    expect(cellParts('a <b> a', find('<b>'))).toEqual([{ text: 'a ', hit: false }, { text: '<b>', hit: true }, { text: ' a', hit: false }]);
  });

  it('counts, spreads and adds up', () => {
    expect(valueCounts(csvTable('x\na\nb\nb\n'), [0, 1, 2], 0)).toEqual([['b', 2], ['a', 1]]);
    expect(spread(t, all(t), 2, 2)).toEqual({ min: 3, max: 100, bins: [2, 1] });
    expect(totals(t, all(t), [2, 3])).toEqual({ cells: 8, numbers: 3, sum: 115.5, min: 3, max: 100 });
  });

  it('copies for Excel, as CSV, Markdown and JSON', () => {
    expect(copyText(t, [0, 1], [0, 2], 'cells')).toBe('atlas\t12.5\nborealis\t3');
    expect(copyText(t, [0], [0, 4], 'csv')).toBe('host,note\natlas,"Full, again"\n');
    expect(copyText(t, [1], [0, 2], 'markdown')).toBe('| host | mb |\n| --- | --- |\n| borealis | 3 |\n');
    expect(JSON.parse(copyText(t, [0, 1], [2, 3, 4], 'json'))).toEqual([
      { mb: 12.5, code: '007', note: 'Full, again' }, { mb: 3, code: '010', note: null },
    ]);
  });
});

describe('a saved view', () => {
  it('keeps what is well formed', () => {
    expect(readView({ sort: { col: 1, dir: -1 }, filters: { 0: { has: 'x', in: 3 }, z: { has: 'y' } }, hidden: ['a', 2], widths: { 1: 'x' } }))
      .toEqual({ sort: { col: 1, dir: -1 }, filters: { 0: { has: 'x' } }, hidden: [2] });
    expect(readView({ names: ['a'] })).toBeUndefined();
    expect(readView('x')).toBeUndefined();
  });

  it('follows its columns when the file changed', () => {
    const v = { names: ['a', 'b', 'c'], sort: { col: 1, dir: 1 as const }, filters: { 2: { has: 'x' } }, hidden: [0] };
    expect(fitView(v, ['c', 'b'])).toMatchObject({ sort: { col: 1 }, filters: { 0: { has: 'x' } }, hidden: [] });
    expect(fitView(v, ['a', 'b', 'c'])).toBe(v);
  });
});
