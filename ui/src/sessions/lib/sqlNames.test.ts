import { describe, expect, it } from 'vitest';
import { namePlace } from './sqlNames';

/** The place at `|`. */
function at(marked: string, dialect = 'postgres') {
  const pos = marked.indexOf('|');
  return namePlace(marked.slice(0, pos) + marked.slice(pos + 1), pos, dialect);
}
const tables = (marked: string) => at(marked)?.tables.map((t) => t.path.join('.') + (t.alias ? `=${t.alias}` : ''));

describe('the place of a name', () => {
  it('knows where a table goes', () => {
    for (const sql of ['select * from or|', 'select * from |', 'select * from a, or|', 'select * from a join or|', 'select * from a x left join only or|', 'select * from (or|', 'update or|', 'insert into or|', 'select 1 where exists (select 1 from or|)']) expect(at(sql)?.table, sql).toBe(true);
    for (const sql of ['select or|', 'select * from a or|', 'select * from a where or|', 'select a, or| from t', 'select * from a join b on or|', 'select * from a order by or|', 'select * from f(or|', 'select * from a for update or|', 'insert into a (or|']) expect(at(sql)?.table, sql).toBe(false);
  });
  it('knows what is before the dot', () => {
    expect(at('select * from sales.or|')).toMatchObject({ of: ['sales'], word: 'or', table: true, from: 20 });
    expect(at('select o.| from orders o')).toMatchObject({ of: ['o'], word: '', table: false, tables: [{ path: ['orders'], alias: 'o' }] });
    expect(at('select sales."Order Lines".to| from t')).toMatchObject({ of: ['sales', '"Order Lines"'], word: 'to' });
    expect(at('select o . | from orders o')?.of).toEqual([]);
  });
  it('knows SQLite’s brackets', () => {
    expect(at('select [Order Lines].to| from [Order Lines]', 'sqlite')).toMatchObject({ of: ['[Order Lines]'], word: 'to', tables: [{ path: ['[Order Lines]'], alias: null }] });
    expect(at('select [a b|', 'sqlite')).toBeNull();
    expect(at('select a[| from t')?.of).toEqual([]);
  });
  it('finds the statement’s tables, before and after the caret', () => {
    expect(tables('select | from orders o join sales."Order Lines" as l on l.id = o.id, c')).toEqual(['orders=o', 'sales."Order Lines"=l', 'c']);
    expect(tables('select * from orders where |')).toEqual(['orders']);
    expect(tables('select * from generate_series(1, 2) g, orders where |')).toEqual(['orders']);
    expect(tables('select | from (select id from inner_one) x, orders')).toEqual(['inner_one', 'orders']);
    // What is being typed is not one of them.
    expect(tables('select * from orders o, cus|')).toEqual(['orders=o']);
    expect(tables('select * from orders wh|')).toEqual(['orders']);
    // Only the statement under the caret.
    expect(tables('select 1 from a; select | from b; select 1 from c')).toEqual(['b']);
  });
  it('finds the names a statement makes', () => {
    expect(at('with recent as (select 1), old(a) as materialized (select 2) select * from |')?.made).toEqual(['recent', 'old']);
    expect(at('select cast(a as (b)) from |')?.made).toEqual([]);
  });
  it('is nowhere in strings, comments, quotes, numbers and the middle of a word', () => {
    for (const sql of ["select 'or|'", "select 'or|", 'select 1 -- or|', 'select /* or| */ 1', 'select "or|', 'select "o|r"', 'select 12|', 'select 1.|', 'select o|r', 'select $$ or| $$', 'select {{ask:or|}}', 'select 1; |', '|']) expect(at(sql), sql).toBeNull();
    expect(at("select 'a' or|")?.word).toBe('or');
  });
});
