import { describe, expect, it } from 'vitest';
import { parseCsv } from '$lib/tools/csv';
import { buildMatcher, DEFAULT_SEARCH_OPTIONS } from '$lib/searchQuery';
import { csvTable, delimiterOf, readCsv } from './csv';
import { entryLines, jsonTable } from './json';
import {
  cardParts, cellParts, copyText, duplicateSets, filterRows, filterWords, findCells, fitView, groupTable, isTicked, letters, matchingRows, readView, sortRows,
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

  it('finds the delimiter', () => {
    expect(delimiterOf('a\tb\n1\t2\n')).toBe('\t');
    expect(csvTable('a;b\n1;2\n').rows).toEqual([['1', '2']]);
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

  it('colours what a highlight rule matches in a cell, a search hit across it included', () => {
    const rules = [{ re: /\berror\b/gi, color: '#ff0000' }];
    expect(cellParts('ERROR: refused', null, rules)).toEqual([{ text: 'ERROR', hit: false, color: '#ff0000' }, { text: ': refused', hit: false }]);
    expect(cellParts('an ERROR here', find('ror'), rules)).toEqual([
      { text: 'an ', hit: false }, { text: 'ER', hit: false, color: '#ff0000' }, { text: 'ROR', hit: true, color: '#ff0000' }, { text: ' here', hit: false },
    ]);
    expect(cellParts('fine', null, rules)).toEqual([{ text: 'fine', hit: false }]);
  });

  it('takes a cell of megabytes, coloured at its start', () => {
    const cell = 'an error and more, '.repeat(100_000);
    const from = performance.now();
    const [parts] = cardParts([cell], find('more'), [{ re: /error/g, color: '#ff0000' }]);
    expect(performance.now() - from).toBeLessThan(2000);
    expect(parts.map((p) => p.text).join('')).toBe(cell);
    expect([parts.filter((p) => p.hit).length, parts.filter((p) => p.color).length]).toEqual([100_000, 5263]);
  });

  it('draws no more than so many colours, whatever is in the file: a few in each cell, and one card has as many as one long cell', () => {
    const rules = [{ re: /ok/gi, color: '#00ff00' }];
    const coloured = (parts: { color?: string }[]) => parts.filter((p) => p.color).length;
    const ok = (n: number) => 'OK '.repeat(n);
    const cell = cellParts(ok(130), null, rules);
    expect([coloured(cell), cell.map((p) => p.text).join('')]).toEqual([20, ok(130)]);
    const card = cardParts([ok(30), undefined, ...Array<string>(80).fill(ok(10_000))], null, rules);
    expect(coloured(card[0])).toBe(30);
    expect(card.flat().filter((p) => p.color).length).toBeLessThan(33_400);
    expect([card.length, card[81]]).toEqual([82, [{ text: ok(10_000), hit: false }]]);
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

describe('JSON as a table', () => {
  it('makes a row of each entry and knows its line', () => {
    const text = '[\n  {"id": 1, "db": {"host": "a\\"]"}, "on": true},\n  {\n    "id": 2, "tags": ["x, y"]\n  }, {"id": 3.5, "note": null}\n]\n';
    const j = jsonTable(text, false);
    expect(j.columns).toEqual(['id', 'db.host', 'on', 'tags', 'note']);
    expect(j.rows).toEqual([['1', 'a"]', 'true', '', ''], ['2', '', '', '["x, y"]', ''], ['3.5', '', '', '', '']]);
    expect([j.kinds[0], j.lines, j.starts, j.error]).toEqual(['number', [2, 3, 5], undefined, undefined]);
  });

  it('counts the lines of entries of every kind', () => {
    expect(entryLines('[1,\n"a,[",\n[2,3], {"a":[{}]},\nnull]')).toEqual([1, 2, 3, 3, 4]);
    expect(entryLines('[]')).toEqual([]);
  });

  it('reads JSON Lines, keeping a line that is none', () => {
    const j = jsonTable('{"a":1}\n\nstarting up\r\n{"a":2}\n{"a"', true, true);
    expect([j.columns, j.rows, j.lines]).toEqual([['a', 'value'], [['1', ''], ['', 'starting up'], ['2', '']], [1, 3, 4]]);
  });

  it('says why there is no table', () => {
    const why = (s: string, cut = false) => { const j = jsonTable(s, false, cut); return [j.columns.length, j.error?.split(':')[0]]; };
    expect(why('[{"a":1},')).toEqual([0, 'This is not valid JSON']);
    expect(why('{"a":1}')[1]).toBe('This JSON is not a list, so there are no rows to show');
    expect(why('[]')[1]).toBe('This list is empty');
    expect(why('[{"a":1}]', true)[1]).toBe('This list is larger than 8 MB');
    // 3,000 entries with a key of their own each: 9 million cells.
    expect(why(JSON.stringify(Array.from({ length: 3000 }, (_, i) => ({ [`k${i}`]: i }))))[1]).toMatch(/too many different keys/);
  });
});

describe('grouping', () => {
  const g = csvTable('host,mb,kind,s\nb,0.1,x,4\na,3,x,\nb,0.2,y,5\n,1,y,1\nb,n/a,x,6\n');

  it('counts, sums and averages each other number column', () => {
    const t2 = groupTable(g, all(g), 0, [0, 1, 2, 3]);
    expect(t2.columns).toEqual(['host', 'rows', 'mb sum', 'mb average', 's sum', 's average']);
    expect(t2.rows).toEqual([
      ['b', '3', '0.3', '0.15', '15', '5'],
      ['a', '1', '3', '3', '', ''],
      ['', '1', '1', '1', '1', '1'],
    ]);
    expect(t2.kinds).toEqual(['text', 'number', 'number', 'number', 'number', 'number']);
  });

  it('takes only the rows and columns given', () => {
    expect(groupTable(g, filterRows(g, { 2: { in: ['x'] } }), 0, [0, 3]).rows).toEqual([['b', '2', '10', '5'], ['a', '1', '', '']]);
    // Grouped by a number: that column is the groups, not a total.
    expect(groupTable(g, [0, 1], 1, [0, 1]).columns).toEqual(['mb', 'rows']);
  });

  it('keeps every digit of a large sum', () => {
    const big = csvTable('a,n\nx,12345678901.25\nx,0.5\n');
    expect(groupTable(big, [0, 1], 0, [0, 1]).rows[0].slice(2)).toEqual(['12345678901.75', '6172839450.875']);
  });
});

describe('duplicates', () => {
  const d = csvTable('id,a,b\n1,x,y\n2,x,\n3,x,y\n4,z,\n5,x,\n6,x\n7,x,y\n');

  it('puts the copies of a row together, in the columns asked', () => {
    expect(duplicateSets(d, all(d), [0, 1, 2]).rows).toEqual([]);
    const two = duplicateSets(d, all(d), [1, 2]);
    // Row 6 has no second cell: not the same as an empty one.
    expect([two.rows, two.sets, two.set.get(4)]).toEqual([[0, 2, 6, 1, 4], 2, 1]);
  });

  it('looks only among the rows given, in their order', () => {
    expect(duplicateSets(d, [6, 4, 3, 1, 0], [1, 2]).rows).toEqual([6, 0, 4, 1]);
  });

  it('does not take empty cells of one column for a value', () => {
    expect(duplicateSets(d, all(d), [2], true).rows).toEqual([0, 2, 6]);
  });

  it('keeps cells apart', () => {
    const e = csvTable('a,b\nx:1,y\nx,1:y\n', true);
    expect(duplicateSets(e, all(e), [0, 1]).rows).toEqual([]);
  });
});

describe('a saved view', () => {
  it('keeps what is well formed', () => {
    expect(readView({ sort: { col: 1, dir: -1 }, filters: { 0: { has: 'x', in: 3 }, z: { has: 'y' } }, hidden: ['a', 2], widths: { 1: 'x' } }))
      .toEqual({ sort: { col: 1, dir: -1 }, filters: { 0: { has: 'x' } }, hidden: [2] });
    expect(readView({ group: { col: 2, sort: { col: 1, dir: 5 } } })).toEqual({ group: { col: 2, sort: { col: 1, dir: 1 } } });
    expect(readView({ group: { col: 'x' } })).toBeUndefined();
    expect(readView({ names: ['a'] })).toBeUndefined();
    expect(readView('x')).toBeUndefined();
  });

  it('follows its columns when the file changed', () => {
    const v = { names: ['a', 'b', 'c'], sort: { col: 1, dir: 1 as const }, filters: { 2: { has: 'x' } }, hidden: [0] };
    expect(fitView(v, ['c', 'b'])).toMatchObject({ sort: { col: 1 }, filters: { 0: { has: 'x' } }, hidden: [] });
    expect(fitView(v, ['a', 'b', 'c'])).toBe(v);
    expect(fitView({ names: ['a', 'b'], group: { col: 1, sort: { col: 3, dir: 1 } } }, ['b', 'c']).group).toEqual({ col: 0 });
    expect(fitView({ names: ['a', 'b'], group: { col: 1 } }, ['a', 'c']).group).toBeUndefined();
  });
});
