// @vitest-environment jsdom
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { layout } from '../layout.svelte';
import { renderPieces, sanitizeHtml } from '../render';
import { guide } from './pages';
import { GUIDE_TAB, guideState, HELP_TOPICS, openGuide, partTopics, topicFor } from './store.svelte';
import app from '../../settings/SettingsApp.svelte?raw';
import { SETTINGS_TOPICS } from './settingsTopics';
import { anchor, dress, find, follow, textFor } from './view';

vi.mock('../tauri', async (real) => ({ ...(await real<typeof import('../tauri')>()), readFileContent: vi.fn(async () => ({ text: '', mtime: 0, size: 0, truncated: false, lossy: false, read_only: false })) }));

const show = (path: string, os: 'mac' | 'linux') => {
  const page = guide.pages.find((p) => p.path === path)!;
  const d = document.createElement('div');
  d.innerHTML = sanitizeHtml(dress(renderPieces(textFor(page, os)).pieces.join(''), guide, os, () => [['path', { d: 'M5 12h14' }]]));
  return d;
};

describe('a page of the guide', () => {
  it('has its topics, keys, icons and links as this system has them', () => {
    for (const page of guide.pages) {
      for (const os of ['mac', 'linux'] as const) {
        const d = show(page.path, os);
        for (const s of page.sections) expect(!!d.querySelector(`[id="${anchor(s.topic)}"]`), `${page.path} ${s.topic} ${os}`).toBe(!s.os || s.os === os);
        expect(d.querySelector('[data-key], [data-icon]'), page.path).toBeNull();
        expect([...d.querySelectorAll('i')].filter((i) => !i.textContent), page.path).toEqual([]);
        for (const a of d.querySelectorAll('a')) expect(follow(guide, page.path, a.getAttribute('href')!), a.outerHTML).toBeTruthy();
        // Pages by their names, not their files'.
        for (const a of d.querySelectorAll('a')) expect(a.textContent, page.path).not.toMatch(/\.md$/);
      }
    }
  });

  it('writes a key as it is on this system', () => {
    const key = (os: 'mac' | 'linux') => dress('<kbd data-key="split">⌘\\</kbd> <kbd data-key="terminalFind" data-in="terminal">⌘F</kbd> <kbd>Esc</kbd>', guide, os, () => null);
    expect(key('mac')).toBe('<kbd>⌘\\</kbd> <kbd>⌘F</kbd> <kbd>Esc</kbd>');
    expect(key('linux')).toBe('<kbd>Ctrl+\\</kbd> <kbd>Ctrl+Shift+F</kbd> <kbd>Esc</kbd>');
  });

  it('leads from the appendices back', () => {
    expect(follow(guide, 'appendices/01-shortcuts.md', '../03-the-window.md#window.tabs')).toEqual({ page: '03-the-window.md', topic: 'window.tabs' });
    expect(follow(guide, '01-concepts.md', 'https://example.com')).toBeNull();
  });
});

describe('the search in the guide', () => {
  const topics = (q: string, os: 'mac' | 'linux' = 'mac') => find(guide, q, os).map((h) => h.section.topic);
  it('finds titles first, then words, on this system only', () => {
    expect(topics('replace')[0]).toMatch(/^search\.replace/);
    expect(topics('jump hosts')).toContain('hosts.jump-hosts');
    expect(topics('start.updates')).toEqual([]);
    expect(topics('apt install', 'linux')).toContain('start.install.linux');
    expect(topics('apt install', 'mac')).not.toContain('start.install.linux');
    expect(topics('')).toEqual([]);
    const hit = find(guide, 'keychain', 'mac').find((h) => h.around);
    expect(hit?.around.toLowerCase()).toContain('keychain');
    // As it reads: no marks of Markdown, and this system's keys. The page on Markdown itself shows some.
    for (const h of find(guide, 'the', 'linux')) if (!/^appendices\/|^05-/.test(h.section.page)) expect(h.around, h.section.topic).not.toMatch(/---|\*\*|<|data-key|(?:^|\s)- /);
  });
});

describe('help for what is in front', () => {
  it('names topics as the guide writes them', () => {
    const named = [...Object.values(HELP_TOPICS), ...Object.values(SETTINGS_TOPICS), 'guide.index', 'whats-new.latest', 'reference.shortcuts'];
    expect(named.filter((t) => !guide.topics.has(t))).toEqual([]);
  });

  it('has a topic for every page of Settings', () => {
    const ids = [...app.matchAll(/\{ id: '(\w+)',\s+label:/g)].map((m) => m[1]);
    expect(ids.length).toBeGreaterThan(9);
    expect(Object.keys(SETTINGS_TOPICS).sort()).toEqual(ids.sort());
  });

  it('knows what is in front', () => {
    const file = (path: string) => topicFor({ id: 'x', path, mode: 'source' } as never);
    expect([null, undefined].map((t) => topicFor(t))).toEqual([HELP_TOPICS.nothing, HELP_TOPICS.nothing]);
    expect(['/a/b.md', '/a/b.mmd', '/a/b.log', '/a/b.csv', '/a/b.xlsx', '/a/b.py', GUIDE_TAB].map(file)).toEqual([
      HELP_TOPICS.markdown, HELP_TOPICS.diagram, HELP_TOPICS.log, HELP_TOPICS.table, HELP_TOPICS.excel, HELP_TOPICS.text, null]);
    for (const kind of ['files', 'database', 'replay', 'ssh'] as const) expect(topicFor({ id: 'x', path: '', session: { kind } } as never)).toBeTruthy();
  });
});

describe('help for a part of what is in front', () => {
  const tab = { id: 'x', path: '', session: { kind: 'database' } } as never;
  it('is of the part a tab shows', () => {
    partTopics.set('x', HELP_TOPICS.relations);
    expect(topicFor(tab)).toBe('databases.relations');
    partTopics.delete('x');
    expect(topicFor(tab)).toBe('databases.overview');
  });
  it('is of the panel that has the keyboard', () => {
    document.body.innerHTML = '<aside data-help="databases.queries"><input></aside><button></button>';
    expect(topicFor(tab, document.querySelector('input'))).toBe('databases.queries');
    expect(topicFor(null, document.querySelector('input'))).toBe('databases.queries');
    expect(topicFor(tab, document.querySelector('button'))).toBe('databases.overview');
    document.body.innerHTML = '';
  });
});

describe('the guide’s tab', () => {
  const tabs = () => layout.panes.flatMap((p) => p.tabs.map((t) => t.path));
  beforeEach(() => { for (const p of layout.panes) for (const t of [...p.tabs]) layout.closeTab(p.id, t.id); });

  it('is one, beside the work, and goes back and forward', () => {
    openGuide();
    expect(tabs()).toEqual([GUIDE_TAB]);
    for (const p of layout.panes) for (const t of [...p.tabs]) layout.closeTab(p.id, t.id);
    layout.openFile('/a/b.md');
    openGuide('window.tabs');
    expect(layout.panes).toHaveLength(2);
    layout.selectTab('', layout.panes[0].tabs[0].id);
    openGuide('search.find');
    expect(tabs().filter((t) => t === GUIDE_TAB)).toHaveLength(1);
    expect(layout.activeTab?.path).toBe(GUIDE_TAB);
    guideState.goBack();
    expect(guideState.at.topic).toBe('window.tabs');
    guideState.goForward();
    expect(guideState.at.topic).toBe('search.find');
    openGuide('search.find');
    expect(guideState.back).toHaveLength(1);
  });
});
