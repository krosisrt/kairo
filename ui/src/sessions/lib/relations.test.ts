import { describe, expect, it } from 'vitest';
import { diagramText as diagram, drawnSize, label, relationsFile, relationsNote, relationsText, tableAt, type Related, type Relations } from './relations';

const table = (name: string, columns: string[] = ['id integer pk'], schema = 'public'): Related => ({
  schema,
  name,
  kind: 'table',
  columns: columns.map((c) => {
    const [n, typeName, ...marks] = c.split(' ');
    return { name: n, typeName, key: marks.includes('pk'), foreign: marks.includes('fk') };
  }),
});
const shop: Relations = {
  tables: [table('orders', ['id integer pk', 'customer_id integer fk', 'total real']), table('customers', ['id integer pk', 'name text']), table('passport', ['customer integer pk fk'], 'papers')],
  links: [
    { name: '', from: 0, to: 1, fromColumns: ['customer_id'], toColumns: ['id'], unique: false, optional: true },
    { name: '', from: 2, to: 1, fromColumns: ['customer'], toColumns: ['id'], unique: true, optional: false },
  ],
  found: 3,
  alone: 0,
};

const diagramText = (...of: Parameters<typeof diagram>) => diagram(...of)!;

describe('the diagram of relations', () => {
  it('joins the columns of the keys', () => {
    expect(diagramText(shop, 'public', false).replaceAll('\u200b', '')).toBe(`@startuml
left to right direction
hide circle
hide methods
hide empty members
entity "orders" as t0 {
  {field} id : integer <<PK>>
  {field} customer_id : integer <<FK>>
}
entity "customers" as t1 {
  {field} id : integer <<PK>>
}
entity "papers<U+002E>passport" as t2 {
  {field} customer : integer <<PK,FK>>
}
t1::id |o--o{ t0::customer_id
t1::id ||--o| t2::customer
@enduml
`);
    const all = diagramText(shop, 'public', true, '#1e1f22');
    expect(all).toContain('{field} total : real\n');
    expect(all).toContain('@startuml\nskinparam backgroundColor #1e1f22\n');
  });
  it('shows what a key points to when that is not the primary key', () => {
    const r = { ...shop, links: [{ ...shop.links[0], toColumns: ['name'] }] };
    expect(diagramText(r, 'public', false)).toContain('{field} name : text\n');
  });
  it('has a line for each column of a key', () => {
    const r: Relations = { tables: [table('a', ['k int fk', 'n int fk']), table('b', ['k int pk', 'n int pk'])], links: [{ ...shop.links[0], fromColumns: ['k', 'n'], toColumns: ['k', 'n'], optional: false }], found: 2, alone: 0 };
    expect(diagramText(r, 'public', false)).toContain('t1::k ||--o{ t0::k\nt1::n ||--o{ t0::n\n');
  });
  it('names the columns of a table that points to itself', () => {
    const r: Relations = { tables: [table('staff', ['id int pk', 'boss-id int fk'])], links: [{ ...shop.links[0], from: 0, to: 0, fromColumns: ['boss-id'], toColumns: ['id'] }], found: 1, alone: 0 };
    const text = diagramText(r, 'public', false);
    expect(text).toContain('\nt0 |o--o{ t0 : boss<U+002D>id <U+2192> id\n');
    expect(text).not.toContain('<size:1>');
  });
  it('marks a column whose name alone would lead to another row', () => {
    const c = (name: string, typeName: string, foreign = false) => ({ name, typeName, key: false, foreign });
    const to = (column: string) => ({ ...shop.links[0], fromColumns: [column], toColumns: ['id'] });
    const t = { ...table('t'), columns: [c('made', 'date'), c('date', 'int', true), c('order id', 'int', true), c('key1', 'int'), c('PK', 'int', true), c('plain', 'int', true)] };
    const text = diagramText({ tables: [t, table('customers'), ], links: ['date', 'order id', 'PK', 'plain'].map(to), found: 2, alone: 0 }, 'public', true);
    const mark = (m: string) => `<size:1><color:#00000000>${m}</color></size>`;
    expect(text).toContain(`{field} ${mark('0000')}made : date\n  {field} ${mark('key2')}date : int <<FK>>\n  {field} ${mark('key3')}order id : int <<FK>>\n`);
    expect([...text.matchAll(/ t0(\S*)$/gm)].map((m) => m[1])).toEqual(['::key2', '::key3', '::PK', '::plain']);
  });
  it('takes any name', () => {
    expect(label('Order Lines_é')).toBe('Order Lines_é');
    expect(label('a"b\n!x')).toBe('a<U+0022>b <U+0021>x');
    expect(label('<b>')).toBe('<U+003C>b<U+003E>');
    const bare = diagramText({ ...shop, tables: [{ ...table('t'), columns: [{ name: 'a', typeName: '', key: false, foreign: false }] }], links: [] }, 'public', true);
    expect(bare).toContain('{field} a\n');
  });
  it('has an end, however large the schema, and keeps the keys', () => {
    const wide = [...Array.from({ length: 200 }, (_, i) => `a_rather_long_column_name_${i} character_varying(255)`), 'far integer fk'];
    const r: Relations = { tables: Array.from({ length: 60 }, (_, i) => table(`table_${i}`, wide)), links: [], found: 60, alone: 0 };
    const text = diagramText(r, 'public', true);
    expect(text.length).toBeLessThanOrEqual(48_000);
    expect(text).toMatch(/far : integer <<FK>>\n {2}\{field\} \d+ more\n/);
    expect(diagramText({ ...r, tables: r.tables.slice(0, 1) }, 'public', true)).toContain('{field} 161 more');
  });
  it('has an end, however long the names and however many the keys', () => {
    const long = '('.repeat(100_000);
    const r: Relations = { tables: Array.from({ length: 5 }, () => ({ ...table(long), columns: [{ name: long, typeName: long, key: true, foreign: true }] })), links: [{ ...shop.links[0], fromColumns: [long], toColumns: [long] }], found: 5, alone: 0 };
    const text = diagramText(r, 'public', true);
    expect(text.length).toBeLessThan(48_000);
    expect(text).toMatch(/^t1::key1 \|o--o\{ t0::key1$/m);
    expect(diagram({ ...shop, links: Array.from({ length: 4000 }, () => shop.links[0]) }, 'public', false)).toBeNull();
    expect(diagram({ ...shop, links: Array.from({ length: 50_000 }, () => shop.links[0]) }, 'public', false)).toBeNull();
  });
  it('knows the table of a box', () => {
    expect([tableAt('t0'), tableAt('t12'), tableAt('orders'), tableAt(null)]).toEqual([0, 12, null, null]);
  });
  it('says what it leaves out', () => {
    expect(relationsText(shop)).toEqual({ short: '3 tables', long: '' });
    expect(relationsText({ ...shop, alone: 1 }).long).toBe('1 table without relations is not in the drawing.');
    expect(relationsText({ ...shop, found: 1214, alone: 7 })).toEqual({
      short: '3 of 1,214 tables',
      long: 'The 3 tables with the most relations, of 1,214: choose a table to see what is around it. 7 tables without relations are not in the drawing.',
    });
  });
  it('goes into a note', () => {
    expect(relationsNote('Around orders', shop, '@startuml\n')).toBe('# Around orders\n\n```plantuml\n@startuml\n```\n');
  });
  it('takes no Markdown from a name into a note, nor a path into its file', () => {
    const heading = (name: string) => relationsNote(`Relations around ${name}`, shop, '').split('\n')[0].slice('# Relations around '.length);
    expect(heading('![x](https://x.example/a.png)')).toBe('\\!\\[x\\]\\(https\\:\\/\\/x\\.example\\/a\\.png\\)');
    expect(heading('<img src=x>\n\n`b` _c_ $d$')).toBe('\\<img src\\=x\\> \\`b\\` \\_c\\_ \\$d\\$');
    expect(heading('order_lines-2 Größe')).toBe('order_lines-2 Größe');
    expect(relationsFile('Relations around ../a\\b:c\n\u202egnp', 'md')).toBe('Relations around ..-a-b-c--gnp.md');
    expect(relationsFile('x'.repeat(300), 'svg')).toBe(`${'x'.repeat(80)}.svg`);
  });
  it('has a size', () => {
    expect(drawnSize('<svg id="a" viewBox="0 0 640.5 480" width="100%">')).toEqual({ w: 640.5, h: 480 });
    expect(drawnSize('<svg>')).toBeNull();
  });
});
