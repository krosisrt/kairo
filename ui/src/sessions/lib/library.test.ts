import { describe, expect, it } from 'vitest';
import { find, inOrder, kindsText, macroEntries, queryEntries, type Entry } from './library';
import type { MacroData } from './macroEdit';
import type { Query, QueryFile } from './queries';

const macro = (name: string, rest: Partial<MacroData> = {}) => ({ file: name, problem: null, macro: { name, bar: false, steps: [{ send: `${name}\r` }], ...rest } });
const query = (name: string, rest: Partial<Query> = {}, databases: QueryFile['databases'] = []): QueryFile => ({ file: name, problem: null, query: { name, bar: false, run: false, sql: 'select 1', ...rest }, databases });

const MACROS = [
  macro('tail', { description: 'Follow the app log', steps: [{ send: 'tail -f /var/log/app.log\r' }] }),
  macro('pg-activity', { hosts: ['db-*'], steps: [{ send: 'psql\r' }] }),
  { file: 'broken', problem: 'no name', macro: null },
  macro('disk', { keys: 'Ctrl+Alt+D', icon: 'hard-drive', steps: [{ send: 'df -h\r' }, { send: '{{secret:x}}\r' }] }),
];
const QUERIES = [
  query('Sizes', { engine: 'postgres', sql: 'select pg_total_relation_size(1)\nfrom x' }, [{ host: 'shop', fit: 'everywhere' }]),
  query('Orders', { groups: ['Production'], word: 'oc', run: true, icon: 'chart-bar', color: '#aa3355' }, [{ host: 'shop', fit: 'group' }]),
  query('Mine', { hosts: ['shop'] }, [{ host: 'shop', fit: 'host' }]),
  query('Logins', { hosts: ['logs'] }, [{ host: 'logs', fit: 'host' }]),
  { file: 'bad', query: null, problem: 'the first line: …', databases: [] },
];
const names = (es: readonly Entry[]) => es.map((e) => [e.name, e.here]);

describe('the Library', () => {
  it('a terminal in front: its macros, then the rest of both; what does not read is no entry', () => {
    const all = [...macroEntries(MACROS, ['tail', 'disk']), ...queryEntries(QUERIES, null)];
    expect(names(inOrder(all))).toEqual([
      ['disk', true],
      ['tail', true],
      ['Logins', false],
      ['Mine', false],
      ['Orders', false],
      ['pg-activity', false],
      ['Sizes', false],
    ]);
  });
  it('a database in front: the closest first', () => {
    const all = [...macroEntries(MACROS, []), ...queryEntries(QUERIES, 'shop')];
    expect(inOrder(all).filter((e) => e.here).map((e) => e.name)).toEqual(['Mine', 'Orders', 'Sizes']);
  });
  it('both say what they are in the same way', () => {
    const [disk] = macroEntries(MACROS, []).filter((e) => e.name === 'disk');
    const [orders, sizes] = [1, 0].map((i) => queryEntries(QUERIES, 'shop')[i]!);
    expect(disk).toMatchObject({ kind: 'macro', icon: 'hard-drive', color: null, runs: true, secret: true, line: 'df -h', where: 'everywhere' });
    expect(orders).toMatchObject({ kind: 'query', icon: 'chart-bar', color: '#aa3355', word: 'oc', runs: true, where: 'Production' });
    expect(sizes).toMatchObject({ runs: false, line: 'select pg_total_relation_size(1) from x', where: 'Any PostgreSQL' });
  });
  it('finds by name, word, keys and what it holds; the tab’s own first', () => {
    const all = [...macroEntries(MACROS, ['tail']), ...queryEntries(QUERIES, null)];
    const found = (t: string) => find(all, t).map((e) => e.name);
    expect(found('')).toHaveLength(7);
    expect(found('app log')).toEqual(['tail']);
    expect(found('ctrl+alt')).toEqual(['disk']);
    expect(found('psql')).toContain('pg-activity');
    expect(found('relation_size')).toEqual(['Sizes']);
    expect(found('oc')).toContain('Orders');
    // One that is here comes before a better one that is not.
    expect(find(macroEntries([macro('ls'), macro('lsblk')], ['lsblk']), 'ls').map((e) => e.name)).toEqual(['lsblk', 'ls']);
  });
  it('names what a group holds', () => {
    const [m, q] = [macroEntries(MACROS, []), queryEntries(QUERIES, null)];
    expect([kindsText(m), kindsText(q), kindsText([...m, ...q])]).toEqual(['macros', 'queries', 'macros and queries']);
  });
});
