import { describe, expect, it } from 'vitest';
import { action, applies, findQueries, keysTaken, scopeOf, scopes, sections, useQuery, WAYS, whereOf, withKeys, withWord, type Query, type QueryFile, type QueryTab, type Saved } from './queries';

const query = (q: Partial<Query> = {}): Query => ({ name: 'Orders', bar: false, run: false, sql: 'select 1', ...q });
const saved = (q: Partial<Query> = {}, databases: QueryFile['databases'] = []): Saved => ({ file: (q.name ?? 'orders').toLowerCase().replace(/ /g, '-'), query: query(q), problem: null, databases });

/** A tab that writes down what is done to it. */
function tab(o: Partial<{ busy: boolean; answer: boolean; connected: boolean; retyped: boolean }> = {}) {
  const did: string[] = [];
  let text = 'mine';
  const t: QueryTab = {
    dialect: () => 'postgres',
    busy: () => !!o.busy,
    load(q) {
      did.push('load');
      text = q.query.sql;
    },
    async ask(labels) {
      did.push(`ask ${labels.join()}`);
      return o.answer ?? true;
    },
    async connected() {
      did.push('connected?');
      if (o.retyped) text += ' and more';
      return o.connected ?? true;
    },
    text: () => text,
    async read() {
      did.push('read');
    },
    say: () => void did.push('say'),
  };
  return { t, did };
}

describe('loading never runs', () => {
  it('only play and ⌘Enter run; a shortcut and the bar when the query says so', () => {
    const runs = (run: boolean) => WAYS.filter((w) => action({ run }, w) === 'run');
    expect(runs(false)).toEqual(['play', 'mod-enter', 'palette-mod-enter']);
    expect(runs(true)).toEqual(['bar', 'shortcut', 'play', 'mod-enter', 'palette-mod-enter']);
  });
  it('from every way that loads, whatever the query and the tab', async () => {
    for (const run of [false, true])
      for (const sql of ['select 1', 'select {{ask:x}}', 'delete from a; select 2', '-- nothing', "select '{{ask:x}}'"])
        for (const connected of [true, false])
          for (const way of WAYS.filter((w) => action({ run }, w) === 'load')) {
            const { t, did } = tab({ connected });
            await useQuery(saved({ run, sql }), action({ run }, way), t);
            expect(did, `${way} ${sql}`).toEqual(['load']);
          }
  });
  it('a `run` that is not true is not one', () => {
    expect(action({ run: 'false' as unknown as boolean }, 'shortcut')).toBe('load');
    expect(action({ run: undefined as unknown as boolean }, 'bar')).toBe('load');
  });
});

describe('running directly', () => {
  const run = async (sql: string, o = {}) => {
    const { t, did } = tab(o);
    await useQuery(saved({ sql }), 'run', t);
    return did;
  };
  it('loads, waits for the connection, then reads', async () => {
    expect(await run('select 1')).toEqual(['load', 'connected?', 'read']);
    expect(await run('select {{ask:x}}, {{ask:y}}')).toEqual(['ask x,y', 'load', 'connected?', 'read']);
  });
  it('does nothing when the values are not given', async () => {
    expect(await run('select {{ask:x}}', { answer: false })).toEqual(['ask x']);
  });
  it('only loads several statements, or one with something wrong', async () => {
    expect(await run('select 1; select 2')).toEqual(['load', 'say']);
    expect(await run('-- nothing')).toEqual(['load']);
    expect(await run("select '{{ask:x}}'")).toEqual(['load']);
    expect(await run('select {{secret:x}}')).toEqual(['load']);
  });
  it('not without a connection, nor when the text was changed meanwhile', async () => {
    expect(await run('select 1', { connected: false })).toEqual(['load', 'connected?', 'say']);
    expect(await run('select 1', { retyped: true })).toEqual(['load', 'connected?']);
  });
  it('leaves a running statement alone', async () => {
    expect(await run('select 1', { busy: true })).toEqual(['say']);
    const { t, did } = tab({ busy: true });
    await useQuery(saved(), 'load', t);
    expect(did).toEqual(['say']);
  });
});

describe('the list', () => {
  const files: QueryFile[] = [
    saved({ name: 'Sizes', engine: 'postgres', sql: 'select pg_total_relation_size(1)' }, [{ host: 'shop', fit: 'everywhere' }, { host: 'logs', fit: 'everywhere' }]),
    saved({ name: 'Orders', groups: ['Production'], word: 'oc', keys: 'Ctrl+Alt+O' }, [{ host: 'shop', fit: 'group' }]),
    saved({ name: 'Mine', hosts: ['shop'] }, [{ host: 'shop', fit: 'host' }]),
    saved({ name: 'Logins', hosts: ['logs'], word: 'oc', keys: 'Ctrl+Alt+O' }, [{ host: 'logs', fit: 'host' }]),
    { file: 'broken', query: null, problem: 'the first line: …', databases: [] },
  ];
  it('puts the closest first, and the rest apart', () => {
    const s = sections(files, 'shop');
    expect(s.here.map((x) => [x.title, x.items.map((i) => i.query.name)])).toEqual([
      ['shop', ['Mine']],
      ['Production', ['Orders']],
      ['Any PostgreSQL', ['Sizes']],
    ]);
    expect(s.others.map((q) => q.query.name)).toEqual(['Logins']);
    expect(sections(files, null).others).toEqual([]);
    expect(sections(files, null).here.flatMap((x) => x.items)).toHaveLength(4);
    expect(whereOf(query())).toBe('Every database');
  });
  it('a file opened by itself takes what is for every database, or every SQLite one', () => {
    const some = [...files, saved({ name: 'Any' }), saved({ name: 'Lite', engine: 'sqlite' })];
    expect(sections(some, '/x/shop.db').here.flatMap((x) => x.items.map((q) => q.query.name)).sort()).toEqual(['Any', 'Lite']);
    expect(applies(files[4], '/x/shop.db')).toBe(false);
  });
  it('finds by name, word and text', () => {
    const names = (t: string) => findQueries(files, t).map((f) => f.file);
    expect(names('')).toHaveLength(5);
    expect(names('size')).toEqual(['sizes']);
    expect(names('relation_size')).toEqual(['sizes']);
    expect(names('oc')).toContain('orders');
  });
  it('a shortcut and a word take the one of the database in front', () => {
    const e = { code: 'KeyO', ctrlKey: true, altKey: true, shiftKey: false, metaKey: false };
    expect(withKeys(files, e, 'logs')?.query.name).toBe('Logins');
    expect(withKeys(files, e, null)?.query.name).toBe('Orders');
    expect(withKeys(files, { ...e, altKey: false }, 'shop')).toBeNull();
    expect(withWord(files, 'oc', 'logs')?.query.name).toBe('Logins');
    expect(withWord(files, 'o', 'logs')).toBeNull();
  });
});

describe('saving', () => {
  const host = { alias: 'shop', group: 'Production', kind: 'postgres' as const };
  it('offers this database, its folder, its kind and every one', () => {
    expect(scopes(host, null, ['postgres']).map((s) => s.id)).toEqual(['host', 'group', 'postgres', 'all']);
    expect(scopes(null, null, ['postgres']).map((s) => s.id)).toEqual(['postgres', 'all']);
  });
  it('keeps what a file says', () => {
    const q = query({ hosts: ['a', 'b'] });
    const all = scopes(host, q, []);
    expect(scopeOf(q, all)?.id).toBe('file');
    const g = query({ groups: ['Production'], engine: 'postgres' });
    expect(scopeOf(g, scopes(host, g, []))?.id).toBe('group');
  });
  it('refuses the keys that have a use', () => {
    const e = (code: string, m = {}) => ({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...m });
    expect(keysTaken(e('KeyT', { metaKey: true }), 'mac')).toMatch(/Kairo/);
    expect(keysTaken(e('KeyC', { metaKey: true }), 'mac')).toMatch(/edit/);
    expect(keysTaken(e('KeyO', { altKey: true }), 'mac')).toMatch(/types/);
    expect(keysTaken(e('KeyO', { ctrlKey: true, altKey: true }), 'mac')).toBeNull();
  });
});
