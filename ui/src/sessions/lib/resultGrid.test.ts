import { describe, expect, it } from 'vitest';
import { colCount, colWindow, copyText, edges, firstWidths, fitText, OVER, ROW, rowAt, rowWindow } from './resultGrid';

const col = (name: string, numeric = false) => ({ name, typeName: 'text', numeric });

describe('the rows drawn', () => {
  it('are the same number wherever the view is, and cover it', () => {
    const height = 600;
    const n = rowWindow(0, height, 10_000).n;
    for (const top of [0, 7, 5000, 100_001, 10_000 * ROW - height]) {
      const w = rowWindow(top, height, 10_000);
      expect(w.n).toBe(n);
      expect(w.from * ROW).toBeLessThanOrEqual(top);
      expect((w.from + w.n) * ROW).toBeGreaterThanOrEqual(top + height);
      expect(w.from + w.n).toBeLessThanOrEqual(10_000);
    }
    expect(rowWindow(5000, height, 10_000).from).toBe(Math.floor(5000 / ROW) - OVER);
  });
  it('are all of a short result', () => {
    expect(rowWindow(0, 600, 3)).toEqual({ from: 0, n: 3 });
    expect(rowWindow(0, 600, 0)).toEqual({ from: 0, n: 0 });
  });
  it('keep their place while they are drawn', () => {
    const n = 10;
    const held = (from: number) => Array.from({ length: n }, (_, s) => rowAt(s, from, n));
    expect([...held(23)].sort((a, b) => a - b)).toEqual([23, 24, 25, 26, 27, 28, 29, 30, 31, 32]);
    const [a, b] = [held(23), held(25)];
    expect(a.filter((r, i) => r !== b[i])).toHaveLength(2);
  });
});

describe('columns', () => {
  it('drawn are the same number wherever the view is, and cover it', () => {
    const at = edges(Array.from({ length: 30 }, (_, i) => 48 + ((i * 97) % 270)));
    const n = colCount(400, at);
    expect(n).toBeLessThan(20);
    for (let left = 0; left <= at[30] - 400; left += 13) {
      const w = colWindow(left, 400, at, n);
      expect(w.from).toBeGreaterThanOrEqual(0);
      expect(w.from + w.n).toBeLessThanOrEqual(30);
      expect(at[w.from]).toBeLessThanOrEqual(left);
      expect(at[w.from + w.n]).toBeGreaterThanOrEqual(left + 400);
    }
    expect(colWindow(0, 400, [0], colCount(400, [0]))).toEqual({ from: 0, n: 0 });
    expect(colCount(4000, edges([50, 50]))).toBe(2);
  });
  it('start as wide as their content, within limits', () => {
    const w = firstWidths([col('id'), col('note'), col('a_long_column_name')], [['1', 'x'.repeat(900), null]], 7);
    expect(w[0]).toBeLessThan(w[2]);
    expect(w[1]).toBe(320);
  });
});

describe('a value', () => {
  // A font whose CJK characters are two wide.
  const measure = (t: string) => [...t].reduce((n, c) => n + (c > '\u2e80' ? 14 : 7), 0);
  const fit = (v: string, width: number) => fitText(v, width, 7, measure);
  it('is one line', () => {
    expect(fit('a\r\nb\nc\td', 100)).toBe('a↵b↵c d');
    expect(fit('', 100)).toBe('');
  });
  it('is cut to its cell', () => {
    expect(fit('abcdefghij', 70)).toBe('abcdefghij');
    expect(fit('abcdefghijk', 70)).toBe('abcdefghi…');
    expect(fit('x'.repeat(200_000), 70)).toBe('xxxxxxxxx…');
    for (const v of ['東京都千代田区', 'naïve café Zürich', 'a😀b😀c😀d😀e', 'line\nline\nline\n']) expect(measure(fit(v, 70)), v).toBeLessThanOrEqual(70);
    expect(fit('東京', 70)).toBe('東京');
    expect(fit('東京都千代田区', 70)).toBe('東京都千…');
  });
});

describe('copying', () => {
  const columns = [col('id', true), col('note')];
  const rows = [
    ['1', 'a\tb'],
    ['2', null],
    ['3', 'say "hi"\n'],
  ];
  it('gives one cell as it is', () => {
    expect(copyText(columns, rows, { r0: 0, c0: 1, r1: 0, c1: 1 })).toBe('a\tb');
    expect(copyText(columns, rows, { r0: 1, c0: 1, r1: 1, c1: 1 })).toBe('');
  });
  it('gives several as a spreadsheet takes them, whichever corner came first', () => {
    expect(copyText(columns, rows, { r0: 1, c0: 0, r1: 0, c1: 0 })).toBe('1\n2');
    expect(copyText(columns, rows, { r0: 0, c0: 0, r1: 2, c1: 1 })).toBe('id\tnote\n1\t"a\tb"\n2\t\n3\t"say ""hi""\n"');
  });
});
