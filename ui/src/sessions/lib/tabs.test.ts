import { createPanes } from '@krosis/theme-kit';
import { beforeEach, describe, expect, it } from 'vitest';
import { layout, type Tab as LayoutTab } from '$lib/layout.svelte';
import { broadcastTargets, isOpen, openHere, stateWords, tabs, type Tab } from './tabs.svelte';

describe('broadcastTargets', () => {
  const t = (key: number, inBroadcast: boolean, state: Tab['state'] = 'running') => ({ key, inBroadcast, state }) as Tab;
  it('included running tabs other than the one typed in', () => {
    const all = [t(1, true), t(2, true), t(3, false), t(4, true, 'disconnected')];
    expect(broadcastTargets(all, 1).map((x) => x.key)).toEqual([2]);
  });
});

describe('what counts as open', () => {
  const t = (more: Partial<Tab>) => ({ kind: 'ssh', state: 'idle', ...more }) as Tab;
  it('sessions, ended ones too until their tab goes, files and databases', () => {
    expect([t({ state: 'starting' }), t({ state: 'running' }), t({ state: 'disconnected' }), t({ kind: 'files' }), t({ kind: 'database', db: { state: 'open' } as Tab['db'] })].every(isOpen)).toBe(true);
    // Restored and not shown yet; a replay; a database not connected.
    expect([t({ deferred: true }), t({ kind: 'replay' }), t({ kind: 'database' })].some(isOpen)).toBe(false);
    expect([t({ state: 'running' }), t({ state: 'disconnected' })].map(stateWords)).toEqual(['', 'Disconnected']);
  });
});

describe('the count beside a host', () => {
  const t = (target: string | null, more: Partial<Tab>) => ({ kind: 'ssh', state: 'idle', target, ...more }) as Tab;
  it('is green while connected, amber when one dropped, plain before that', () => {
    const here = openHere([
      t('web', { state: 'running' }), t('web', { state: 'running' }), t('db', { state: 'running' }), t('db', { state: 'disconnected' }),
      t('new', { state: 'starting' }), t('old', { state: 'closed' }), t('ftp', { kind: 'files' }), t('later', { deferred: true }), t(null, { state: 'running' }),
    ]);
    expect(here).toEqual({
      web: { count: 2, look: 'up', words: '2 open tabs' },
      db: { count: 2, look: 'dropped', words: '2 open tabs, 1 not connected' },
      new: { count: 1, look: null, words: '1 open tab' },
      old: { count: 1, look: null, words: '1 open tab' },
      ftp: { count: 1, look: 'up', words: '1 open tab' },
    });
  });
});

describe('the records of the session tabs', () => {
  beforeEach(() => {
    layout.m = createPanes<LayoutTab>();
    tabs.sync();
    tabs.broadcast = false;
  });
  const titles = (pane: string) => layout.paneById(pane)?.tabs.map((t) => t.session?.title ?? t.path);

  it('opens a session as a tab of the focused pane, after a file', () => {
    layout.openFile('/a.md');
    const shell = tabs.open('local', null, 'shell');
    expect(titles('p1')).toEqual(['/a.md', 'shell']);
    expect(tabs.current?.key).toBe(shell.key);
    expect(tabs.paneOf(shell.key)).toBe('p1');
    expect(shell).toMatchObject({ state: 'starting', deferred: false });
  });

  it('names are unique, and a rename reaches the layout', () => {
    const a = tabs.open('local', null, 'shell');
    const b = tabs.open('local', null, 'shell');
    expect([a.title, b.title]).toEqual(['shell', 'shell (2)']);
    tabs.rename(a, 'zsh');
    tabs.rename(b, 'zsh');
    expect(titles('p1')).toEqual(['zsh', 'zsh (2)']);
    expect(tabs.tabs.map((t) => t.title)).toEqual(['zsh', 'zsh (2)']);
  });

  it('a file in front leaves no session with the keys', () => {
    tabs.open('ssh', 'web1', 'web1');
    layout.openFile('/a.md');
    expect(tabs.current).toBeUndefined();
    expect(tabs.shown.size).toBe(0);
  });

  it('moving and splitting a tab keeps its record', () => {
    const a = tabs.open('local', null, 'shell');
    const b = tabs.open('ssh', 'web1', 'web1');
    layout.moveTabToNewPane('p1', b.id, 'right');
    tabs.sync();
    layout.moveTab('p1', a.id, 'p2', 0);
    tabs.sync();
    expect(tabs.tabs.map((t) => t.key)).toEqual([a.key, b.key]);
    expect(tabs.tabsOf('p2').map((t) => t.key)).toEqual([a.key, b.key]);
    expect([...tabs.shown.keys()]).toEqual([a.key]);
  });

  it('a tab opened by the layout alone gets a record that connects when shown', () => {
    const a = tabs.open('ssh', 'web1', 'web1');
    layout.duplicateToNewPane('p1', a.id);
    expect(tabs.sync()).toBe(true);
    expect(tabs.sync()).toBe(false);
    expect(tabs.tabs[1]).toMatchObject({ kind: 'ssh', target: 'web1', title: 'web1 (2)', deferred: true, state: 'idle' });
  });

  it('a closed tab takes its record with it, and comes back as a new one', () => {
    const a = tabs.open('ssh', 'web1', 'web1');
    a.state = 'running';
    layout.closeTab('p1', a.id);
    tabs.sync();
    expect(tabs.tabs).toEqual([]);
    layout.reopenClosed();
    tabs.sync();
    expect(tabs.tabs).toHaveLength(1);
    expect(tabs.tabs[0]).toMatchObject({ target: 'web1', deferred: true, sessionId: null });
    expect(tabs.tabs[0].key).not.toBe(a.key);
  });

  it('a saved layout brings the sessions back in their places', () => {
    layout.openFile('/a.md');
    tabs.open('ssh', 'web1', 'web1', null, { side: 'right' });
    const saved = JSON.parse(JSON.stringify(layout.serialize()));
    layout.restore(saved);
    tabs.sync();
    expect(layout.panes.map((p) => titles(p.id))).toEqual([['/a.md'], ['web1']]);
    expect(tabs.tabs).toHaveLength(1);
    expect(tabs.tabs[0].deferred).toBe(true);
  });

  it('live: connected or connecting, of the tabs asked about', () => {
    const [a, b, c] = ['a', 'b', 'c'].map((h) => tabs.open('ssh', h, h));
    a.state = 'running';
    c.state = 'disconnected';
    expect(tabs.live([a.id, c.id]).map((t) => t.title)).toEqual(['a']);
    expect(tabs.live([a.id, b.id, c.id]).map((t) => t.title)).toEqual(['a', 'b']);
  });

  it('gives tabs without a colour their host’s', () => {
    tabs.open('database', 'shop', 'shop');
    tabs.open('local', null, 'shell');
    tabs.open('ssh', 'web1', 'web1', '#00ff00');
    tabs.colour(() => '#ff0000');
    expect(tabs.tabs.map((t) => t.color)).toEqual(['#ff0000', null, '#00ff00']);
  });

  it('leaves a session opened while broadcasting out', () => {
    tabs.open('local', null, 'a');
    tabs.setBroadcast(true);
    const b = tabs.open('local', null, 'b');
    expect(b.inBroadcast).toBe(false);
  });

  it('a replay keeps which session it replays', () => {
    const t = tabs.open('replay', 'web1', 'web1 · 10:00', null, {}, { host: 'web1', stem: 's1' });
    expect(t.replay).toEqual({ host: 'web1', stem: 's1' });
    expect(layout.serialize().panes.p1.tabs).toEqual([]);
  });
});
