import { describe, it, expect, beforeEach } from 'vitest';
import { MAX_DEPTH } from '@krosis/theme-kit';
import { layout } from './layout.svelte';

const paths = (i = 0) => layout.panes[i].tabs.map((t) => t.path);
const tabId = (path: string, i = 0) => layout.panes[i].tabs.find((t) => t.path === path)!.id;

beforeEach(() => {
  layout.area = { w: 0, h: 0 };
  layout.restore({
    activePane: 0,
    panes: [{ active: 2, tabs: ['/a', '/b', '/c', '/d', '/e'].map((path) => ({ path })) }],
  });
});

describe('pinned tabs', () => {
  it('pinning moves a tab to the end of the pinned group, unpinning to just after it', () => {
    const p = layout.panes[0].id;
    layout.setPinned(p, tabId('/c'), true);
    layout.setPinned(p, tabId('/e'), true);
    expect(paths()).toEqual(['/c', '/e', '/a', '/b', '/d']);
    layout.setPinned(p, tabId('/c'), false);
    expect(paths()).toEqual(['/e', '/c', '/a', '/b', '/d']);
  });

  it('dragging keeps pinned and unpinned tabs on their own side', () => {
    const p = layout.panes[0].id;
    layout.setPinned(p, tabId('/d'), true);              // /d /a /b /c /e
    layout.moveTab(p, tabId('/e'), p, 0);                // unpinned can't go before /d
    expect(paths()).toEqual(['/d', '/e', '/a', '/b', '/c']);
    layout.moveTab(p, tabId('/d'), p, 5);                // pinned can't go after the group
    expect(paths()[0]).toBe('/d');
  });

  it('survives a save and restore of the layout', () => {
    layout.setPinned(layout.panes[0].id, tabId('/b'), true);
    layout.restore(JSON.parse(JSON.stringify(layout.serialize())));
    expect(layout.panes[0].tabs.filter((t) => t.pinned).map((t) => t.path)).toEqual(['/b']);
  });
});

describe('closing and reopening', () => {
  it('closeTabs keeps the nearest tab active, preferring the right', () => {
    const p = layout.panes[0];
    layout.closeTabs(p.id, [tabId('/b'), tabId('/c')]);
    expect(paths()).toEqual(['/a', '/d', '/e']);
    expect(layout.activePath(layout.panes[0])).toBe('/d');
  });

  it('reopens closed tabs newest first', () => {
    const p = layout.panes[0].id;
    layout.closeTab(p, tabId('/a'));
    layout.closeTabs(p, [tabId('/d'), tabId('/e')]);
    expect(layout.closedCount).toBeGreaterThanOrEqual(3);
    layout.reopenClosed();
    expect(paths().at(-1)).toBe('/e');
    expect(layout.activePath(layout.panes[0])).toBe('/e');
  });
});

describe('panes', () => {
  it('moves a tab into a new pane to the right, and focuses it', () => {
    layout.moveTabToNewPane(layout.panes[0].id, tabId('/b'));
    expect(layout.panes).toHaveLength(2);
    expect(paths(1)).toEqual(['/b']);
    expect(layout.activePane.id).toBe(layout.panes[1].id);
    expect(paths()).not.toContain('/b');
  });

  it('moves a tab into a new pane below', () => {
    layout.moveTabToNewPane(layout.panes[0].id, tabId('/b'), 'down');
    expect(layout.m.tree).toMatchObject({ dir: 'col' });
    expect(paths(1)).toEqual(['/b']);
  });

  it('duplicates a tab into a new pane, leaving the original', () => {
    layout.duplicateToNewPane(layout.panes[0].id, tabId('/c'));
    expect(paths(1)).toEqual(['/c']);
    expect(paths()).toContain('/c');
  });

  it('makes more than four panes: no count (OCU-39)', () => {
    const first = layout.panes[0].id;
    for (const p of ['/a', '/b', '/c', '/d']) layout.moveTabToNewPane(first, tabId(p));
    layout.duplicateToNewPane(first, tabId('/e'));
    expect(layout.panes).toHaveLength(6);
  });

  it('a split that would leave a pane under MIN_PANE is refused', () => {
    // 1000 px: 500, 250, then 125 would be under 220.
    layout.area = { w: 1000, h: 800 };
    for (let i = 0; i < 5; i++) layout.split('right');
    expect(layout.panes).toHaveLength(3);
    expect(layout.canSplit(layout.activePane.id, 'right')).toBe(false);
    expect(layout.canSplit(layout.activePane.id, 'down')).toBe(true);
  });

  it('without a measured area, only theme-kit\'s depth limit stops a split', () => {
    for (let i = 0; i < 20; i++) layout.split(i % 2 ? 'down' : 'right');
    expect(layout.panes).toHaveLength(MAX_DEPTH + 1);
  });

  it('every layout applies, and the panes past it keep their tabs', () => {
    layout.applyLayout('grid');
    expect(layout.panes).toHaveLength(4);
    layout.split();
    expect(layout.panes).toHaveLength(5);
    layout.applyLayout('single');
    expect(layout.panes).toHaveLength(1);
    expect(paths().sort()).toEqual(['/a', '/b', '/c', '/c', '/d', '/e']);
  });

  it('⌘\\ splits with a second view of the document; with nothing shown, an empty pane', () => {
    layout.split();
    expect(paths(1)).toEqual(['/c']);
    expect(layout.activePane.id).toBe(layout.panes[1].id);
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [] }] });
    layout.split('down');
    expect(layout.panes).toHaveLength(2);
    expect(layout.panes[1].tabs).toEqual([]);
  });

  it('⌘1–4 focus the panes in reading order', () => {
    layout.applyLayout('grid');
    expect(layout.focusPaneAt(3)).toBe(true);
    expect(layout.activePane.id).toBe(layout.panes[3].id);
    expect(layout.focusPaneAt(4)).toBe(false);
  });

  it('a preview opens in another pane and the focus stays in the source pane', () => {
    const src = layout.activePane.id;
    layout.openPreview('/c');
    expect(layout.panes).toHaveLength(2);
    expect(layout.panes[1].tabs.map((t) => `${t.path}:${t.mode}`)).toEqual(['/c:preview']);
    expect(layout.activePane.id).toBe(src);
    // Asked again, the same preview is shown, not opened twice.
    layout.openPreview('/c');
    expect(layout.panes[1].tabs).toHaveLength(1);
  });

  it('a preview opens in the same pane when there is no other and no room for one', () => {
    layout.area = { w: 300, h: 300 };
    layout.openPreview('/c');
    expect(layout.panes).toHaveLength(1);
    expect(layout.activeTab?.path).toBe('/c');
    expect(layout.activeTab?.mode).toBe('preview');
    layout.area = { w: 0, h: 0 };
  });

  it('opening beside uses the pane on the right, or makes one', () => {
    layout.openBeside('/x');
    expect(paths(1)).toEqual(['/x']);
    layout.setActivePane(layout.panes[0].id);
    layout.openBeside('/y');
    expect(paths(1)).toEqual(['/x', '/y']);
    expect(layout.panes).toHaveLength(2);
  });
});

describe('layouts', () => {
  it('a preset never closes a tab: tabs of panes that do not fit join the last pane', () => {
    const first = layout.panes[0].id;
    layout.moveTabToNewPane(first, tabId('/d'));
    layout.moveTabToNewPane(first, tabId('/e'));
    expect(layout.panes).toHaveLength(3);
    layout.applyLayout('single');
    expect(layout.panes).toHaveLength(1);
    expect([...paths()].sort()).toEqual(['/a', '/b', '/c', '/d', '/e']);
    expect(layout.currentLayout).toBe('single');
  });

  it('a preset with more panes adds empty ones, which stay until closed', () => {
    layout.applyLayout('grid');
    expect(layout.panes).toHaveLength(4);
    expect(layout.currentLayout).toBe('grid');
    expect(paths()).toEqual(['/a', '/b', '/c', '/d', '/e']);
    expect(layout.panes.slice(1).every((p) => p.tabs.length === 0)).toBe(true);
    // Closing a tab elsewhere does not take the empty panes with it.
    layout.closeTab(layout.panes[0].id, tabId('/a'));
    expect(layout.panes).toHaveLength(4);
  });
});

describe('closing an empty pane', () => {
  it('closes it; the last pane always stays', () => {
    layout.applyLayout('cols3');
    const [a, b, c] = layout.panes.map((p) => p.id);
    layout.setActivePane(b);
    layout.closePane(b);
    expect(layout.panes.map((p) => p.id)).toEqual([a, c]);
    expect(layout.panes.map((p) => p.id)).toContain(layout.activePane.id);
    layout.closePane(c);
    expect(layout.panes).toHaveLength(1);
    layout.closePane(a);
    expect(layout.panes).toHaveLength(1);
  });

  it('keeps a pane with documents', () => {
    layout.split();
    layout.closePane(layout.panes[1].id);
    expect(layout.panes).toHaveLength(2);
  });

  it('a pane goes when its last tab closes', () => {
    layout.moveTabToNewPane(layout.panes[0].id, tabId('/e'));
    layout.closeTab(layout.panes[1].id, layout.panes[1].tabs[0].id);
    expect(layout.panes).toHaveLength(1);
  });
});

describe('saving the layout', () => {
  it('saves the tree and loads it back the same', () => {
    layout.moveTabToNewPane(layout.panes[0].id, tabId('/e'), 'down');
    layout.setPinned(layout.panes[0].id, tabId('/b'), true);
    const snap = JSON.parse(JSON.stringify(layout.serialize()));
    expect(snap.v).toBe(2);
    layout.restore(snap);
    expect(layout.m.tree).toMatchObject({ dir: 'col' });
    expect(paths()).toEqual(['/b', '/a', '/c', '/d']);
    expect(layout.panes[0].tabs[0].pinned).toBe(true);
    expect(paths(1)).toEqual(['/e']);
  });

  it('leaves out a pane that held only in-memory tabs', () => {
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [{ path: '/a' }] }] });
    layout.openBeside('kairo:regex/1/Regex Checker');
    layout.openBeside('untitled:3/config.yaml');
    expect(layout.panes.length).toBe(3);
    const snap = JSON.parse(JSON.stringify(layout.serialize()));
    expect(Object.keys(snap.panes)).toHaveLength(1);
    layout.restore(snap);
    expect(layout.panes.length).toBe(1);
    expect(paths()).toEqual(['/a']);
  });

  it("reads 0.19.0's row of columns as a row of panes, keeping their widths", () => {
    layout.restore({
      activePane: 1,
      panes: [
        { active: 0, tabs: ['/a'], size: 2 },
        { active: 1, tabs: [{ path: '/b' }, { path: '/c', mode: 'preview', folds: [3] }], size: 1 },
        { active: 0, tabs: [{ path: '/d', pinned: true }], size: 1 },
      ],
    });
    expect(layout.panes.map((p) => p.tabs.map((t) => t.path))).toEqual([['/a'], ['/b', '/c'], ['/d']]);
    expect(layout.m.tree).toMatchObject({ dir: 'row', ratio: 0.5, b: { dir: 'row', ratio: 0.5 } });
    expect(layout.activePane.id).toBe(layout.panes[1].id);
    expect(layout.activePath(layout.panes[1])).toBe('/c');
    expect(layout.panes[1].tabs[1]).toMatchObject({ mode: 'preview', folds: [3] });
    expect(layout.panes[2].tabs[0].pinned).toBe(true);
  });

  it("keeps how a CSV's table was shown, without what is malformed in it", () => {
    const table = { sort: { col: 1, dir: -1 as const }, filters: { 0: { not: ['x'] } } };
    layout.openFile('/a.csv', 'preview');
    layout.setTable(layout.activePane.tabs[0].id, table);
    layout.restore(JSON.parse(JSON.stringify(layout.serialize())));
    expect(layout.activePane.tabs[0].table).toEqual(table);
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [
      { path: '/a.csv', mode: 'preview', table: { ...table, filters: { 0: { not: ['x'], min: 3 } }, hidden: ['a'] } as never },
    ] }] });
    expect(layout.activePane.tabs[0].table).toEqual(table);
  });

  it('opens a SQLite file as a database, wherever it comes from', () => {
    layout.openFile('/x/shop.db');
    layout.openFile('/x/shop.db');
    const [t] = layout.sessionTabs;
    expect(layout.sessionTabs.length).toBe(1);
    expect(t.session).toEqual({ kind: 'database', target: null, title: 'shop.db', file: '/x/shop.db' });
    layout.receiveTab('/y/shop.db', 'source', null);
    expect(layout.sessionTabs.map((x) => x.session.title)).toEqual(['shop.db', 'shop.db (2)']);
    layout.restore(JSON.parse(JSON.stringify(layout.serialize())));
    expect(layout.sessionTabs.map((x) => x.session.file)).toEqual(['/x/shop.db', '/y/shop.db']);
    layout.renamePath('/x', '/z');
    layout.renamePath('/y/shop.db', '/y/store.db');
    expect(layout.sessionTabs.map((x) => [x.session.file, x.session.title])).toEqual([['/z/shop.db', 'shop.db'], ['/y/store.db', 'store.db']]);
    layout.closePath('/z', true);
    expect(layout.sessionTabs.map((x) => x.session.file)).toEqual(['/y/store.db']);
  });

  it('shows a file that only has a database’s name as a file, in its place', () => {
    layout.openFile('/x/words.db');
    layout.openFile('/x/a.md');
    const id = layout.sessionTabs[0].id;
    layout.showAsFile(id);
    expect(layout.sessionTabs.length).toBe(0);
    expect(layout.activePane.tabs.map((t) => t.path).slice(-2)).toEqual(['/x/words.db', '/x/a.md']);
    expect(layout.selectedPath).toBe('/x/a.md');
  });

  it('shows an Excel file only as its table, and keeps its sheet and views', () => {
    layout.openFile('/a.xlsx');
    layout.openFile('/a.xlsx', 'preview');
    expect(layout.activePane.tabs.filter((t) => t.path === '/a.xlsx').map((t) => t.mode)).toEqual(['preview']);
    const book = { sheet: 'Rates', views: { Costs: { headerRow: 3, showHidden: true }, Rates: {} } };
    layout.setBook(layout.activePane.tabs.find((t) => t.path === '/a.xlsx')!.id, book);
    layout.restore(JSON.parse(JSON.stringify(layout.serialize())));
    expect(layout.activePane.tabs.find((t) => t.path === '/a.xlsx')).toMatchObject({ mode: 'preview', book });
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [{ path: '/a.xlsx', mode: 'source' }] }] });
    expect(layout.activePane.tabs[0].mode).toBe('preview');
  });

  it('heals an old snapshot that saved an empty column', () => {
    layout.restore({
      activePane: 1,
      panes: [{ active: 0, tabs: [{ path: '/a' }], size: 1 }, { active: 0, tabs: [], size: 1 }],
    });
    expect(layout.panes.length).toBe(1);
    expect(layout.activePane.tabs.map((t) => t.path)).toEqual(['/a']);
  });

  it('keeps one empty pane when nothing at all is saved', () => {
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [] }] });
    layout.openFile('kairo:regex/2/Regex Checker');
    const snap = layout.serialize();
    expect(Object.values(snap.panes)).toEqual([{ tabs: [], active: 0 }]);
  });

  it('ignores what is not a layout', () => {
    layout.restore('nonsense');
    layout.restore({ tree: { leaf: 'zz' }, panes: {} });
    expect(paths()).toEqual(['/a', '/b', '/c', '/d', '/e']);
  });
});

describe('tabs between windows', () => {
  it('a detached tab leaves without a Reopen Closed Tab record; a closed one leaves one', () => {
    const p = layout.panes[0].id;
    const before = layout.closedCount;
    layout.detachTab(p, tabId('/b'));
    expect(paths()).toEqual(['/a', '/c', '/d', '/e']);
    expect(layout.closedCount).toBe(before);
    layout.closeTab(p, tabId('/a'));
    expect(layout.closedCount).toBe(before + 1);
  });

  it('a received tab goes into the pane under the pointer, at that slot, and that pane becomes active', () => {
    layout.restore({
      activePane: 0,
      panes: [
        { active: 0, tabs: [{ path: '/a' }, { path: '/b' }] },
        { active: 0, tabs: [{ path: '/x' }, { path: '/y' }] },
      ],
    });
    const right = layout.panes[1];
    layout.receiveTab('/new', 'source', { paneId: right.id, index: 1 });
    expect(paths(1)).toEqual(['/x', '/new', '/y']);
    expect(layout.activePane.id).toBe(right.id);
    expect(layout.activePath(right)).toBe('/new');
  });

  it('a received tab never goes in among the pinned ones', () => {
    const p = layout.panes[0].id;
    layout.setPinned(p, tabId('/c'), true);             // /c /a /b /d /e
    layout.receiveTab('/new', 'source', { paneId: p, index: 0 });
    expect(paths()).toEqual(['/c', '/new', '/a', '/b', '/d', '/e']);
  });

  it('a received document already open there the same way is focused, not opened twice', () => {
    const p = layout.panes[0].id;
    layout.receiveTab('/d', 'source', { paneId: p, index: 0 });
    expect(paths()).toEqual(['/a', '/b', '/c', '/d', '/e']);
    expect(layout.activePath(layout.panes[0])).toBe('/d');
    // As a preview it is another tab.
    layout.receiveTab('/d', 'preview', { paneId: p, index: 5 });
    expect(layout.panes[0].tabs.map((t) => `${t.path}:${t.mode}`).at(-1)).toBe('/d:preview');
  });

  it('dropped where no pane is, a received tab goes to the end of the active pane', () => {
    layout.receiveTab('/new', 'source', null);
    expect(paths().at(-1)).toBe('/new');
    expect(layout.activePath(layout.panes[0])).toBe('/new');
  });
});

describe('sessions beside files', () => {
  const ssh = (target: string) => ({ kind: 'ssh' as const, target, title: target });
  const names = (i = 0) => layout.panes[i].tabs.map((t) => t.session?.title ?? t.path);

  it('a session is a tab like the others, and no file', () => {
    layout.openSession(ssh('db-1'));
    expect(names().at(-1)).toBe('db-1');
    expect(layout.activeTab?.session?.target).toBe('db-1');
    expect(layout.selectedPath).toBeNull();
    expect(layout.fileTabs.map((t) => t.path)).toEqual(['/a', '/b', '/c', '/d', '/e']);
    layout.openSession(ssh('db-1'), { index: 0 });
    expect(names()[0]).toBe('db-1 (2)');
  });

  it('is saved and comes back in its place, pinned, among the files', () => {
    layout.setPinned(layout.panes[0].id, layout.openSession(ssh('db-1')), true);
    layout.openSession({ kind: 'local', target: null, title: 'zsh' }, { side: 'right' });
    layout.openSession({ kind: 'replay', target: 'db-1', title: 'old', replay: { host: 'db-1', stem: 'x' } });
    const saved = JSON.parse(JSON.stringify(layout.serialize()));
    layout.restore(saved);
    expect(names()).toEqual(['db-1', '/a', '/b', '/c', '/d', '/e']);
    expect(layout.panes[0].tabs[0].pinned).toBe(true);
    expect(names(1)).toEqual(['zsh']);
    expect(new Set(layout.sessionTabs.map((t) => t.path)).size).toBe(2);
  });

  it('has no path when saved: a Kairo from before drops it and keeps the files', () => {
    layout.openSession(ssh('db-1'));
    const tabs = Object.values(layout.serialize().panes).flatMap((p) => p.tabs);
    // What 1.3.0 asks of a tab: a string path.
    expect(tabs.filter((t) => typeof t.path === 'string' && t.path)).toHaveLength(5);
    expect(tabs.find((t) => t.session)).toEqual({ session: ssh('db-1') });
  });

  it('a bad one is left out, the rest is kept', () => {
    layout.restore({ v: 2, tree: { leaf: 'p1' }, focus: 'p1', panes: { p1: { active: 0, tabs: [{ session: ssh('-oX') }, { path: '/a' }] } } });
    expect(names()).toEqual(['/a']);
  });

  it('split moves it to the new pane; alone in its pane, its host is opened again there', () => {
    const id = layout.openSession(ssh('db-1'));
    layout.split('right');
    expect(names()).toEqual(['/a', '/b', '/c', '/d', '/e']);
    expect(layout.panes[1].tabs.map((t) => t.id)).toEqual([id]);
    layout.split('down');
    expect(names(1)).toEqual(['db-1']);
    expect(names(2)).toEqual(['db-1 (2)']);
    expect(layout.panes[2].tabs[0].id).not.toBe(id);
  });

  it('is brought back by Reopen Closed Tab', () => {
    layout.closeTab('', layout.openSession(ssh('db-1')));
    layout.reopenClosed();
    expect(layout.activeTab?.session).toEqual(ssh('db-1'));
  });

  it('renaming and removing files leaves it alone', () => {
    layout.openSession(ssh('db-1'));
    layout.renamePath('/a', '/z');
    layout.closePath('/', true);
    expect(names()).toContain('db-1');
  });
});
