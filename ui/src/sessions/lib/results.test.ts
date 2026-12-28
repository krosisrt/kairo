import { ChangeSet } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import type { Rows } from './databases';
import { attach, gaveText, inOrder, keep, moved, MOST, placeText, saidText, type Kept, type Outcome } from './results';
import { statements } from './sqlText';

const rows = (n: number, value = 'x'): Rows => ({ columns: [{ name: 'a', typeName: 'text' }] as Rows['columns'], rows: Array.from({ length: n }, () => [value]), more: false, cut: 0, elapsedMs: 12 });
const ran = (text: string, more: Partial<Outcome> = {}): Outcome => ({ text, part: false, rows: rows(4), did: null, failure: null, source: null, readAt: '', ...more });

/** A text with every query run, and what editing does to it. */
function tab(text: string) {
  let list: Kept[] = [];
  const t = {
    get text() { return text; },
    get list() { return list; },
    run(n: number, more: Partial<Outcome> = {}) {
      const s = statements(text)[n];
      const r = keep(list, s, ran(text.slice(s.from, s.to), more), null);
      list = attach(r.list, text, statements(text));
      return r.id;
    },
    edit(from: number, to: number, insert: string) {
      const c = ChangeSet.of({ from, to, insert }, text.length);
      text = text.slice(0, from) + insert + text.slice(to);
      list = list.map((k) => (k.at ? { ...k, at: moved(k.at, c) } : k));
      list = attach(list, text, statements(text));
    },
    names: () => inOrder(list).map((k) => `${placeText(k, text)}${k.older ? ' (older)' : ''}`),
  };
  return t;
}

describe('each query keeps its result', () => {
  it('named by its lines, in the order of the text', () => {
    const t = tab('select 1\nfrom a;\n\nselect 2;');
    t.run(1);
    t.run(0);
    expect(t.names()).toEqual(['Lines 1 to 2', 'Line 4']);
  });
  it('and gives it up for its next one, edited or not', () => {
    const t = tab('select 1;\nselect 2;');
    const first = t.run(0);
    t.run(1);
    expect(t.run(0)).toBe(first);
    t.edit(8, 8, '1');
    expect(t.names()).toEqual(['Line 1 (older)', 'Line 2']);
    expect(t.run(0)).toBe(first);
    expect(t.names()).toEqual(['Line 1', 'Line 2']);
  });
  it('follows it as the text above changes', () => {
    const t = tab('select 1;\nselect 2;');
    t.run(1);
    t.edit(0, 0, '-- new\n\n');
    expect(t.names()).toEqual(['Line 4']);
    t.edit(0, 18, '');
    expect(t.names()).toEqual(['Line 1']);
  });
  it('an edit undone is no edit', () => {
    const t = tab('select 1;');
    t.run(0);
    t.edit(8, 8, ' as b');
    expect(t.names()).toEqual(['Line 1 (older)']);
    t.edit(8, 13, '');
    expect(t.names()).toEqual(['Line 1']);
  });
  it('taken out, it goes by its first words, and is found again', () => {
    const t = tab('select a_long_name, another_name from somewhere;\nselect 2;');
    t.run(0);
    t.run(1);
    const was = t.text;
    t.edit(0, was.length, 'select 3');
    expect(t.names()).toEqual(['select a_long_name, another…', 'select 2']);
    t.run(0);
    expect(t.list).toHaveLength(3);
    t.edit(0, t.text.length, `\n${was}`);
    expect(t.names()).toEqual(['Line 2', 'Line 3', 'select 3']);
  });
  it('two of the same text each have their own', () => {
    const t = tab('select 1;\nselect 1;');
    t.run(0);
    t.run(1);
    expect(t.names()).toEqual(['Line 1', 'Line 2']);
    t.edit(0, 10, '');
    expect(t.names()).toEqual(['Line 1', 'select 1']);
  });
  it('a selection has its own, beside the whole query’s', () => {
    const t = tab('select 1 from a');
    t.run(0);
    const part = keep(t.list, { from: 0, to: 8 }, ran('select 1', { part: true }), null).list;
    expect(part).toHaveLength(2);
    expect(keep(part, { from: 0, to: 8 }, ran('select 1', { part: true }), null).list).toHaveLength(2);
    expect(attach(part, 'select 1 from b', statements('select 1 from b')).map((k) => k.older)).toEqual([true, false]);
  });
  it('what an edit does not touch stays the same object', () => {
    const t = tab('select 1;\nselect 2;');
    t.run(0);
    const [k] = t.list;
    t.edit(18, 18, '3');
    expect(t.list[0].run).toBe(k.run);
    expect(attach(t.list, t.text, statements(t.text))[0]).toBe(t.list[0]);
  });
});

describe('the last ones are kept', () => {
  const many = (n: number, size = 1, watched: number | null = null) => {
    let list: Kept[] = [];
    for (let i = 0; i < n; i++) list = keep(list, null, ran(`select ${i}`, { rows: rows(size, 'x'.repeat(size > 1 ? 1024 : 1)) }), watched).list;
    return list.map((k) => k.run.text);
  };
  it('ten', () => {
    expect(many(12)).toHaveLength(MOST);
    expect(many(12)[0]).toBe('select 2');
  });
  it('not closing the one on screen', () => expect(many(12, 1, 1).slice(0, 2)).toEqual(['select 0', 'select 3']));
  it('fewer when they are large, and always the newest', () => {
    expect(many(3, 60 * 1024)).toEqual(['select 1', 'select 2']);
    expect(many(2, 140 * 1024)).toEqual(['select 1']);
  });
  it('and fewer when they have many short values', () => {
    const wide: Rows = { ...rows(0), rows: Array<string[]>(10_000).fill(Array<string>(100).fill('x')) };
    let list: Kept[] = [];
    for (let i = 0; i < MOST; i++) list = keep(list, null, ran(`select ${i}`, { rows: wide }), null).list;
    expect(list.map((k) => k.run.text)).toEqual([5, 6, 7, 8, 9].map((i) => `select ${i}`));
  });
});

it('says what it gave', () => {
  const error = { kind: 'other', message: 'x' } as const;
  expect(saidText(ran('a'))).toBe('4 rows in 12 ms');
  expect(gaveText(ran('a', { rows: { ...rows(0), columns: [] }, did: '1 row changed' }))).toBe('1 row changed');
  expect(gaveText(ran('a', { rows: { ...rows(0), columns: [] }, did: 'Done' }))).toBe('done');
  expect(gaveText(ran('a', { rows: null, did: 'The change is rolled back.' }))).toBe('rolled back');
  expect(saidText(ran('a', { rows: null, failure: { error, ms: 5, at: null } }))).toBe('failed in 5 ms');
  expect(saidText(ran('a', { rows: null, failure: { error: { kind: 'stopped' }, ms: 1500, at: null } }))).toBe('stopped after 1.5 s');
});
