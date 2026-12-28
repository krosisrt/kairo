import { describe, expect, it } from 'vitest';
import { againTitle, readLive, readSession, saveSession, whyNotKept } from './tabInfo';

describe('a saved session', () => {
  it('a password that an older Kairo kept in an address goes', () => {
    const typed = 'ftp://bob:hunter2@files.example/in';
    expect(readSession({ kind: 'files', target: typed, title: `${typed} · Files` })).toEqual({ kind: 'files', target: 'ftp://bob@files.example/in', title: 'ftp://bob@files.example/in · Files' });
  });

  it('comes back as it was', () => {
    for (const s of [
      { kind: 'local', target: null, title: 'zsh' },
      { kind: 'ssh', target: 'ops@db-1:2222', title: 'db-1' },
      { kind: 'files', target: 'nas', title: 'nas · Files' },
      { kind: 'database', target: 'orders', title: 'Orders' },
      { kind: 'database', target: null, title: 'a b.db', file: '/x/a b.db' },
      { kind: 'database', target: 'orders', title: 'Orders', sql: 'select 1', query: 'totals.sql', was: 'select 2' },
    ] as const) expect(readSession(JSON.parse(JSON.stringify(saveSession(s))))).toEqual(s);
  });

  it('is refused when ssh could read its host as an option, or it has none', () => {
    for (const target of ['-oProxyCommand=x', 'a b', '', null, 3, 'bob:p@ss/word@web']) expect(readSession({ kind: 'ssh', target, title: 'x' }), String(target)).toBeNull();
    expect(readSession({ kind: 'local', target: '-x', title: 'x' })).toEqual({ kind: 'local', target: null, title: 'x' });
    expect(readSession({ kind: 'telnet', target: 'a', title: 'x' })).toBeNull();
    expect(readSession({ kind: 'local', target: null })).toBeNull();
    expect(readSession({ kind: 'database', target: null, title: 'x', file: 'x.db' })).toBeNull();
  });

  it('a text that is none, or far too long, is not taken', () => {
    for (const sql of [3, 'x'.repeat(300_000)]) expect(readSession({ kind: 'database', target: 'a', title: 'a', sql })).toEqual({ kind: 'database', target: 'a', title: 'a' });
  });

  it('a text with a password in it is not written to a file', () => {
    const at = { kind: 'database', target: 'a', title: 'a' } as const;
    for (const sql of ["alter role app PassWord 'x'", "select dblink('postgresql://app:x@db1/shop', 'select 1')"]) expect(saveSession({ ...at, sql })).toEqual(at);
    const sql = "select 'https://example.com/a', now()::date, 'anna@example.com'";
    expect(saveSession({ ...at, sql })).toEqual({ ...at, sql });
  });

  it('and the tab can say why', () => {
    expect([{ sql: 'select 1' }, { sql: "set app.token to 'x'" }, { sql: 'select 1', was: "set app.token to 'x'" }, { sql: 'x'.repeat(300_000) }, {}].map(whyNotKept)).toEqual([null, 'secret', 'secret', 'long', null]);
  });

  it('of a saved query without the text it had, only the typed text is taken', () => {
    expect(readSession({ kind: 'database', target: 'a', title: 'a', sql: 'select 1', query: 'q.sql' })).toEqual({ kind: 'database', target: 'a', title: 'a', sql: 'select 1' });
  });

  it('a long address takes no time', () => {
    const from = performance.now();
    saveSession({ kind: 'database', target: 'a', title: 'a', sql: '://' + 'a:'.repeat(90_000) });
    expect(performance.now() - from).toBeLessThan(500);
  });

  it('a replay is not kept', () => {
    expect(saveSession({ kind: 'replay', target: 'a', title: 'a', replay: { host: 'a', stem: 's' } })).toBeNull();
  });
});

it('a session opened again has its host’s name', () => {
  expect(againTitle({ kind: 'ssh', target: 'ops@db-1:2222', title: 'db-1 (3)' })).toBe('db-1');
  expect(againTitle({ kind: 'local', target: null, title: 'zsh (2)' })).toBe('shell');
  expect(againTitle({ kind: 'database', target: 'orders', title: 'Orders (2)' })).toBe('Orders');
});

describe('a session handed over', () => {
  it('needs its number and its screen', () => {
    const live = { id: 4, screen: '$ ls', logPath: null, logError: null, user: 'me' };
    expect(readLive(live)).toEqual(live);
    for (const bad of [null, undefined, 4, { ...live, id: '4' }, { id: 4 }]) expect(readLive(bad)).toBeNull();
  });
});
