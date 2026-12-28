import { describe, expect, it } from 'vitest';
import { factsOf, leadsTo, prettyJson, SHOWN, shownValue } from './record';
import type { Relations } from './relations';

describe('JSON in a record', () => {
  const pretty = (text: string) => prettyJson(text)?.text ?? null;
  it('has a line for each member', () => {
    expect(pretty('{"city":"Porto","lines":["Rua, 1",{"a":null}],"none":[],"no": {}}')).toBe(
      '{\n  "city": "Porto",\n  "lines": [\n    "Rua, 1",\n    {\n      "a": null\n    }\n  ],\n  "none": [],\n  "no": {}\n}',
    );
  });
  it('keeps what is in it to the letter', () => {
    const odd = '{"id":12345678901234567890,"x":1.0,"q":"a \\" { [ , : \\\\","e":1E+2,"open":"["}';
    expect(pretty(odd)!.replace(/\n\s*/g, '').replace(/: /g, ':')).toBe(odd.replace(/: /g, ':'));
    expect(pretty('["[",[]]')).toBe('[\n  "[",\n  []\n]');
  });
  it('is only what parses', () => {
    for (const t of ['{not json}', '[1,', 'plain', '12', '{1,2}']) expect(pretty(t), t).toBeNull();
  });
  it('a long value is cut, and says by how much', () => {
    expect(shownValue('x'.repeat(SHOWN + 5))).toEqual({ text: 'x'.repeat(SHOWN), left: 5 });
    expect(shownValue('short')).toEqual({ text: 'short', left: 0 });
  });
  it('long JSON is cut where the whole of it would be', () => {
    const long = JSON.stringify(Array.from({ length: 4000 }, (_, i) => ({ id: i, no: [], 'a "name"': { of: '\\' } })));
    const whole = prettyJson(long)!;
    expect(whole.left).toBe(0);
    expect(JSON.parse(whole.text)).toEqual(JSON.parse(long));
    expect(shownValue(long)).toEqual({ text: whole.text.slice(0, SHOWN), left: whole.text.length - SHOWN });
  });
  it('many empty members, and a long string, take no time of their own', () => {
    // Each empty member read all the text before it again: 13 seconds.
    const start = performance.now();
    expect(shownValue(`[${'{},'.repeat(60_000)}{}]`).left).toBeGreaterThan(300_000);
    expect(shownValue(`["${'\\n'.repeat(90_000)}"]`).left).toBeGreaterThan(100_000);
    expect(performance.now() - start).toBeLessThan(2000);
  });
});

describe('where a foreign key leads', () => {
  const column = (name: string, key = false, foreign = false) => ({ name, typeName: 'integer', key, foreign });
  const relations: Relations = {
    tables: [
      { schema: 'main', name: 'customers', kind: 'table', columns: [column('id', true)] },
      { schema: 'main', name: 'orders', kind: 'table', columns: [column('id', true), column('customer', false, true)] },
    ],
    links: [
      { name: 'fk', from: 1, to: 0, fromColumns: ['customer'], toColumns: ['id'], unique: false, optional: true },
      { name: 'other', from: 0, to: 1, fromColumns: ['id'], toColumns: ['id'], unique: false, optional: true },
    ],
    found: 2,
    alone: 0,
  };
  const columns = [
    { name: 'id', typeName: 'integer', numeric: true },
    { name: 'customer', typeName: 'integer', numeric: true },
  ];
  it('takes the table’s own keys only', () => {
    const f = factsOf(relations, { schema: 'main', name: 'orders' });
    expect([...f.key]).toEqual(['id']);
    expect(f.links).toEqual([{ columns: ['customer'], to: { schema: 'main', name: 'customers', kind: 'table', partition: false, rows: null }, toColumns: ['id'] }]);
    expect(factsOf(relations, { schema: 'main', name: 'gone' })).toEqual({ key: new Set(), links: [], escapes: false });
  });
  it('as a filter of the other table', () => {
    const [link] = factsOf(relations, { schema: 'main', name: 'orders' }).links;
    expect(leadsTo(link, columns, ['1', '310'])).toBe('"id" = 310');
    expect(leadsTo(link, columns, ['1', null])).toBeNull();
    expect(leadsTo(link, columns.slice(0, 1), ['1'])).toBeNull();
  });
  it('quotes names and text', () => {
    const link = { columns: ['a', 'b'], to: { schema: 's', name: 't', kind: 'table' as const, partition: false, rows: null }, toColumns: ['we"ird', 'b'] };
    const text = ['a', 'b'].map((name) => ({ name, typeName: 'text', numeric: false }));
    expect(leadsTo(link, text, ["O'Neil", '007'])).toBe(`"we""ird" = 'O''Neil' and "b" = '007'`);
  });
  it('a backslash ends no text, however the server reads one', () => {
    const { links, escapes } = factsOf(relations, { schema: 'main', name: 'orders' }, 'postgres');
    const text = [{ name: 'customer', typeName: 'text', numeric: false }];
    // skein/tests/postgres_server.rs runs these on real servers.
    expect(leadsTo(links[0], text, ["\\' or true --"], escapes)).toBe(`"id" = E'\\\\'' or true --'`);
    expect(leadsTo(links[0], text, ["O'Neil"], escapes)).toBe(`"id" = 'O''Neil'`);
    // SQLite has no such text, and no such setting.
    expect(leadsTo(links[0], text, ['C:\\a'], factsOf(relations, { schema: 'main', name: 'orders' }, 'sqlite').escapes)).toBe(`"id" = 'C:\\a'`);
  });
});
