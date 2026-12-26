import { describe, expect, it } from 'vitest';
import { listRows, objectText, pageText, roughly, stepRow, type DbObject, type Schema } from './browse';

const schema = (name: string): Schema => ({ name, system: false, first: false });
const table = (name: string, rows: number | null = null): DbObject => ({ schema: 'sales', name, kind: 'table', partition: false, rows });

describe('the list of tables', () => {
  it('says estimates as estimates', () => {
    expect([0, 840, 999, 1000, 18_400, 999_700, 1_240_000, 3e9].map(roughly)).toEqual(['~0', '~840', '~999', '~1k', '~18k', '~1M', '~1.2M', '~3B']);
    expect(objectText(table('orders', 412_000))).toBe('sales.orders: table, about 412,000 rows (the database’s estimate)');
    expect(objectText({ ...table('v'), kind: 'view' })).toBe('sales.v: view');
  });
  it('shows what is open, and why nothing is', () => {
    const schemas = ['a', 'b', 'c', 'd'].map(schema);
    const rows = listRows(schemas, { a: { shown: true, objects: { items: [table('x')], more: true }, error: null }, b: { shown: false, objects: { items: [table('y')], more: false }, error: null }, c: { shown: true, objects: null, error: null }, d: { shown: true, objects: null, error: 'refused' } }, null);
    expect(rows.map((r) => (r.kind === 'schema' ? r.schema.name : r.kind === 'object' ? r.object.name : r.text))).toEqual(['a', 'x', 'There are more: find them by name.', 'b', 'c', 'Reading…', 'd', 'refused']);
    expect(stepRow(rows, 1, 1)).toBe(3);
    expect(stepRow(rows, 6, 1)).toBe(6);
    expect(stepRow(rows, 3, -1)).toBe(1);
  });
  it('shows what a search found instead', () => {
    expect(listRows([schema('a')], {}, { items: [], more: false })).toMatchObject([{ kind: 'say' }]);
    expect(listRows([schema('a')], {}, { items: [table('x')], more: true }).map((r) => r.kind)).toEqual(['object', 'say']);
  });
  it('says which rows a page holds', () => {
    expect([pageText(0, 500), pageText(500, 500), pageText(0, 0), pageText(500, 0)]).toEqual(['rows 1 to 500', 'rows 501 to 1,000', 'no rows', 'no more rows']);
  });
});
