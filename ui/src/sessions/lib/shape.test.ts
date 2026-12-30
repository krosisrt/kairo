import { describe, expect, it } from 'vitest';
import type { Column } from './resultGrid';
import { AS_IT_CAME, canShape, canSort, filterWords, isTicked, kindOf, listed, nextSort, tick, toCount, toShape, withFilter, type ColumnFilter } from './shape';

const col = (name: string, typeName: string, numeric = false): Column => ({ name, typeName, numeric });
const f = (column: number, more: Partial<ColumnFilter> = {}): ColumnFilter => ({ column, kind: 'text', ...more });

describe('what can be sorted and filtered', () => {
  it('is what a query reads', () => {
    for (const yes of ['select 1', ' -- a\n/* b /* c */ */ (SELECT 1)', 'with a as (select 1) select * from a', 'values (1)', 'table t']) expect(canShape(yes, 'postgres'), yes).toBe(true);
    for (const no of ['', '-- select', 'show all', 'explain select 1', 'update t set a = 1', 'selected']) expect(canShape(no, 'postgres'), no).toBe(false);
    expect(canShape('/* /* */ select 1', 'sqlite')).toBe(true);
  });
  it('by the kind of its column', () => {
    expect([col('a', 'int4', true), col('a', 'money', true), col('a', 'timestamptz'), col('a', 'date'), col('a', 'daterange'), col('a', 'varchar(20)'), col('a', '')].map(kindOf)).toEqual(['number', 'text', 'date', 'date', 'text', 'text', 'text']);
    expect([canSort(col('a', 'json'), 'postgres'), canSort(col('a', 'jsonb'), 'postgres'), canSort(col('a', 'point[]'), 'postgres'), canSort(col('a', 'json'), 'sqlite')]).toEqual([false, true, false, true]);
  });
});

describe('the order and the filters', () => {
  it('a name clicked again turns the order, then ends it', () => {
    const up = nextSort(null, 2);
    const down = nextSort(up, 2);
    expect([up, down, nextSort(down, 2), nextSort(down, 1)]).toEqual([{ column: 2, down: false }, { column: 2, down: true }, null, { column: 1, down: false }]);
  });
  it('one filter for each column, in its place; an empty one goes', () => {
    let s = withFilter(withFilter(AS_IT_CAME, f(0, { has: 'a' })), f(3, { only: [] }));
    s = withFilter(s, f(0, { has: 'b' }));
    expect(s.filters).toEqual([f(0, { has: 'b' }), f(3, { only: [] })]);
    expect(withFilter(s, f(0, { from: ' ' })).filters).toEqual([f(3, { only: [] })]);
  });
  it('a column is counted without its own filter, and in no order', () => {
    const columns = [col('a', 'text'), col('b', 'text')];
    const s = { sort: { column: 0, down: true }, filters: [f(0, { has: 'x' }), f(1, { not: [null] })] };
    expect(toShape(columns, s)).toEqual({ columns: ['a', 'b'], ...s });
    expect(toCount(columns, s, 1)).toEqual({ columns: ['a', 'b'], sort: null, filters: [f(0, { has: 'x' })], count: 1 });
  });
});

describe('the values of a column', () => {
  it('ticked and unticked, NULL and an empty text apart', () => {
    const all = ['a', '', null];
    const not = tick(f(0), null, false, all);
    expect([not, isTicked(not, null), isTicked(not, '')]).toEqual([f(0, { not: [null] }), false, true]);
    expect(tick(not, null, true, all)).toEqual(f(0));
    const none = f(0, { only: [] });
    expect(tick(none, '', true, all)).toEqual(f(0, { only: [''] }));
    expect(tick(f(0, { only: ['', null] }), 'a', true, all)).toEqual(f(0));
    // There are others, which stay out.
    expect(tick(f(0, { only: ['', null] }), 'a', true, null)).toEqual(f(0, { only: ['', null, 'a'] }));
  });
  it('a value too long to be found again is not offered', () => {
    expect(listed([['a', '3'], [null, '2'], ['x'.repeat(5000), '1']], false)).toEqual({ values: [['a', 3], [null, 2]], more: true });
    expect(listed([['a', '3']], false).more).toBe(false);
  });
  it('in words', () => {
    expect(filterWords(f(0, { has: 'x', not: [null, '', 'c'] }))).toBe('contains “x” · not (null), (empty) +1');
    expect(filterWords(f(0, { from: '1 ', to: '5' }))).toBe('from 1 · to 5');
    expect(filterWords(f(0, { only: [] }))).toBe('none');
  });
});
