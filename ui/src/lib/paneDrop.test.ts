import { describe, it, expect, beforeEach } from 'vitest';
import { layout } from './layout.svelte';
import { checkTabDrop, checkFileDrop, dropFile, dropTab, focusFileDrop, isSide } from './paneDrop';

const paths = (i = 0) => layout.panes[i].tabs.map((t) => t.path);
const tabId = (path: string, i = 0) => layout.panes[i].tabs.find((t) => t.path === path)!.id;

beforeEach(() => {
  layout.area = { w: 1200, h: 800 };
  layout.restore({
    activePane: 0,
    panes: [
      { active: 0, tabs: [{ path: '/a' }, { path: '/b' }] },
      { active: 0, tabs: [{ path: '/x' }] },
    ],
  });
});

describe('a tab dragged over the split view', () => {
  it('any tab row takes it, at the slot under the pointer', () => {
    const [p0, p1] = layout.panes.map((p) => p.id);
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p1, zone: 'row', index: 0 })).toEqual({ ok: true });
    dropTab(tabId('/a'), p0, { paneId: p1, zone: 'row', index: 0 });
    expect(paths(1)).toEqual(['/a', '/x']);
    expect(layout.activePane.id).toBe(p1);
  });

  it("another pane's body takes it at the end of its row; its own body is no target", () => {
    const [p0, p1] = layout.panes.map((p) => p.id);
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p0, zone: 'centre' })).toBeNull();
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p1, zone: 'centre' })).toEqual({ ok: true });
    dropTab(tabId('/a'), p0, { paneId: p1, zone: 'centre' });
    expect(paths(1)).toEqual(['/x', '/a']);
  });

  it('an edge makes a new pane on that side, and says so', () => {
    const [p0, p1] = layout.panes.map((p) => p.id);
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p1, zone: 'down' })).toEqual({ ok: true, label: 'New pane below' });
    dropTab(tabId('/a'), p0, { paneId: p1, zone: 'down' });
    expect(layout.panes).toHaveLength(3);
    expect(layout.m.tree).toMatchObject({ dir: 'row', b: { dir: 'col' } });
    expect(paths(2)).toEqual(['/a']);
  });

  it("a pane's only tab on its own edge is no target", () => {
    const p1 = layout.panes[1].id;
    expect(checkTabDrop(tabId('/x', 1), p1, { paneId: p1, zone: 'left' })).toBeNull();
  });

  it('an edge with no room (a pane would be too small) is refused with its reason', () => {
    const p0 = layout.panes[0].id;
    layout.area = { w: 400, h: 800 };
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p0, zone: 'right' })).toEqual({ ok: false, label: 'No room' });
    // Four panes are no limit any more (OCU-39): only the size is.
    layout.area = { w: 1200, h: 800 };
    layout.applyLayout('grid');
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p0, zone: 'right' })).toEqual({ ok: true, label: 'New pane on the right' });
    layout.area = { w: 800, h: 800 };
    expect(checkTabDrop(tabId('/a'), p0, { paneId: p0, zone: 'right' })).toEqual({ ok: false, label: 'No room' });
  });
});

describe('files dropped from Finder', () => {
  it('a pane takes them: it gets the focus, and they open there', () => {
    const p1 = layout.panes[1].id;
    expect(checkFileDrop({ paneId: p1, zone: 'centre' })).toEqual({ ok: true });
    focusFileDrop({ paneId: p1, zone: 'centre' });
    expect(layout.activePane.id).toBe(p1);
  });

  it('an edge makes a new, empty, focused pane for them', () => {
    const p0 = layout.panes[0].id;
    expect(checkFileDrop({ paneId: p0, zone: 'up' })).toEqual({ ok: true, label: 'New pane above' });
    focusFileDrop({ paneId: p0, zone: 'up' });
    expect(layout.panes).toHaveLength(3);
    expect(layout.activePane.tabs).toEqual([]);
    expect(layout.panes[0].id).toBe(layout.activePane.id);
  });

  it('no room on an edge: they open in the pane itself', () => {
    layout.area = { w: 300, h: 200 };
    const p0 = layout.panes[0].id;
    expect(checkFileDrop({ paneId: p0, zone: 'left' }).ok).toBe(false);
    focusFileDrop({ paneId: p0, zone: 'left' });
    expect(layout.panes).toHaveLength(2);
    expect(layout.activePane.id).toBe(p0);
  });

  it('knows an edge from the row and the centre', () => {
    expect(['left', 'right', 'up', 'down'].every((z) => isSide(z as never))).toBe(true);
    expect(isSide('row')).toBe(false);
    expect(isSide('centre')).toBe(false);
  });
});

describe('a file dragged from the sidebar onto the split view', () => {
  it('opens at the slot on a tab row, focused there', () => {
    const p1 = layout.panes[1].id;
    dropFile('/new', { paneId: p1, zone: 'row', index: 0 });
    expect(paths(1)).toEqual(['/new', '/x']);
    expect(layout.activePane.id).toBe(p1);
  });

  it('on a body, at the end; already open there, shown instead', () => {
    const p0 = layout.panes[0].id;
    dropFile('/a', { paneId: p0, zone: 'centre' });
    expect(paths()).toEqual(['/a', '/b']);
    expect(layout.activePath(layout.panes[0])).toBe('/a');
  });

  it('on an edge, in a new pane there', () => {
    const p1 = layout.panes[1].id;
    dropFile('/new', { paneId: p1, zone: 'down' });
    expect(layout.panes).toHaveLength(3);
    expect(layout.activePane.tabs.map((t) => t.path)).toEqual(['/new']);
  });
});
