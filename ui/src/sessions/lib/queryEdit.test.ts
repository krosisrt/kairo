import { describe, expect, it } from 'vitest';
import type { Query } from './queries';
import { blankQuery, fromQueryDraft, queryProblems, toQueryDraft } from './queryEdit';

describe('a query in the editor', () => {
  it('comes back as it was', () => {
    const full: Query = { name: 'Orders', description: 'Of a day', icon: 'chart-bar', color: '#aa3355', word: 'oc', keys: 'Ctrl+Alt+O', bar: true, run: true, engine: 'postgres', hosts: ['shop-*', 'db1'], groups: ['Production'], sql: 'select 1' };
    expect(fromQueryDraft(toQueryDraft(full))).toEqual(full);
    const bare = { name: 'x', bar: false, run: false, sql: 'select 1' };
    expect(fromQueryDraft(toQueryDraft(bare))).toMatchObject({ ...bare, description: null, icon: null, engine: null, hosts: [], groups: [] });
  });
  it('says what is missing or wrong', () => {
    expect(Object.keys(queryProblems(blankQuery()))).toEqual(['name', 'sql']);
    const d = { ...blankQuery(), name: 'x', sql: 'select 1' };
    expect(queryProblems(d)).toEqual({});
    for (const word of ['2x', 'two words', 'a-b']) expect(queryProblems({ ...d, word }).word, word).toBeTruthy();
    expect(queryProblems({ ...d, word: 'été_2' })).toEqual({});
  });
});
