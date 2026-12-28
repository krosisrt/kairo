import { describe, expect, it } from 'vitest';
import { placeOf, putBelow } from './sqlPut';
import { statements } from './sqlText';

const q = { name: 'Totals', description: 'By state', sql: 'select 2' };
const put = (text: string, x: Parameters<typeof putBelow>[1] = q, d = 'postgres') => putBelow(text, x, d)?.text ?? null;

describe('a query put into the editor', () => {
  it('goes below what is there, under its name', () => {
    expect(put('select 1;')).toBe('select 1;\n\n-- Totals: By state\nselect 2');
    expect(put('select 1;\n\n\n', { ...q, description: null })).toBe('select 1;\n\n-- Totals\nselect 2');
    expect(put('select 1;', { sql: 'select 2;\n' })).toBe('select 1;\n\nselect 2;');
  });
  it('ends the statement before it, or the two would be one', () => {
    expect(put('select 1')).toBe('select 1;\n\n-- Totals: By state\nselect 2');
    expect(put('select 1 -- one')).toBe('select 1; -- one\n\n-- Totals: By state\nselect 2');
    expect(put('select 1\n/* one */ \n')).toBe('select 1;\n/* one */\n\n-- Totals: By state\nselect 2');
    expect(put("select ';' ;")).toBe("select ';' ;\n\n-- Totals: By state\nselect 2");
    expect(put('-- a note')).toBe('-- a note\n\n-- Totals: By state\nselect 2');
  });
  it('is a statement of its own, and the changes give the same text', () => {
    for (const text of ['select 1', 'select 1 -- x', 'select 1;  ', 'select 1; select 3 /* y */', '-- z', "select {{ask:A:`;`}}"]) {
      const p = putBelow(text, q, 'sqlite')!;
      const all = statements(p.text, 'sqlite');
      expect(p.text.slice(p.at)).toBe('select 2');
      expect(all.at(-1)!.to, text).toBe(p.text.length);
      expect(all.length, text).toBe(statements(text, 'sqlite').length + 1);
      const done = [...p.changes].reverse().reduce((t, c) => t.slice(0, c.from) + c.insert + t.slice(c.to), text);
      expect(done, text).toBe(p.text);
    }
  });
  it('not where a quote or a comment is never closed', () => {
    for (const text of ["select 'a", 'select 1 /* b', 'select "c']) expect(put(text), text).toBeNull();
  });
  it('holds values and several statements as they are', () => {
    expect(put('select 1', { name: 'Two', sql: "select {{ask:A:`x`}};\nselect 3" })).toBe('select 1;\n\n-- Two\nselect {{ask:A:`x`}};\nselect 3');
  });
});

describe('a query that is there already', () => {
  it('is found, with its comment or without', () => {
    expect(placeOf('select 1; select 2', q, null)).toEqual({ from: 10, to: 18 });
    const text = put('select 1')!;
    const at = placeOf(text, q, 'postgres')!;
    expect(text.slice(at.from, at.to)).toBe('-- Totals: By state\nselect 2');
  });
  it('not when it was changed, nor one of several', () => {
    expect(placeOf('select 2 where true', q, null)).toBeNull();
    expect(placeOf('select 1; select 2', { ...q, sql: 'select 1; select 2' }, null)).toBeNull();
  });
});
