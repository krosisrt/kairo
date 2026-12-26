import { describe, expect, it } from 'vitest';
import { againTitle, readLive, readSession, saveSession } from './tabInfo';

describe('a saved session', () => {
  it('comes back as it was', () => {
    for (const s of [
      { kind: 'local', target: null, title: 'zsh' },
      { kind: 'ssh', target: 'ops@db-1:2222', title: 'db-1' },
      { kind: 'files', target: 'nas', title: 'nas · Files' },
      { kind: 'database', target: 'orders', title: 'Orders' },
      { kind: 'database', target: null, title: 'a b.db', file: '/x/a b.db' },
    ] as const) expect(readSession(JSON.parse(JSON.stringify(saveSession(s))))).toEqual(s);
  });

  it('is refused when ssh could read its host as an option, or it has none', () => {
    for (const target of ['-oProxyCommand=x', 'a b', '', null, 3]) expect(readSession({ kind: 'ssh', target, title: 'x' }), String(target)).toBeNull();
    expect(readSession({ kind: 'local', target: '-x', title: 'x' })).toEqual({ kind: 'local', target: null, title: 'x' });
    expect(readSession({ kind: 'telnet', target: 'a', title: 'x' })).toBeNull();
    expect(readSession({ kind: 'local', target: null })).toBeNull();
    expect(readSession({ kind: 'database', target: null, title: 'x', file: 'x.db' })).toBeNull();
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
