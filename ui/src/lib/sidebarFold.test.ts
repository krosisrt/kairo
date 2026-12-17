import { describe, expect, it, vi } from 'vitest';
import { addFoldPart, allEntries, closeUnder, foldEntries, foldersUnder, withAll } from './sidebarFold';
import type { MenuEntry } from './contextMenu';

type Item = Extract<MenuEntry, { action: () => void }>;
const item = (entries: MenuEntry[], label: string) => entries.find((e): e is Item => typeof e === 'object' && 'label' in e && e.label === label)!;

describe('sidebar folding (OCU-47)', () => {
  it('finds every folder between a folder and its files, the folder included', () => {
    const files = ['/r/a/x.md', '/r/a/b/c/y.md', '/r/a/b/z.md', '/r/ab/w.md', '/r/q.md'];
    expect(foldersUnder('/r/a', files).sort()).toEqual(['/r/a', '/r/a/b', '/r/a/b/c']);
    // A sibling whose name starts the same is not inside it.
    expect(foldersUnder('/r/a', files)).not.toContain('/r/ab');
    expect(foldersUnder('/r/empty', files)).toEqual(['/r/empty']);
  });

  it('closes a folder and everything in it, and nothing beside it', () => {
    expect(closeUnder(['/r', '/r/a', '/r/a/b', '/r/ab', '/r/c'], '/r/a')).toEqual(['/r', '/r/ab', '/r/c']);
  });

  it('greys Expand or Collapse when it would change nothing', () => {
    const expand = vi.fn();
    const collapse = vi.fn();
    const entries = foldEntries({ expand: false, collapse: true }, expand, collapse);
    expect(item(entries, 'Expand').enabled).toBe(false);
    expect(item(entries, 'Collapse').enabled).toBe(true);
    item(entries, 'Collapse').action();
    expect(collapse).toHaveBeenCalledOnce();
    expect(expand).not.toHaveBeenCalled();
  });

  it('ends every menu with Expand All and Collapse All, for every part of the sidebar', () => {
    const tree = { canExpand: () => true, canCollapse: () => false, expandAll: vi.fn(), collapseAll: vi.fn() };
    const pinned = { canExpand: () => false, canCollapse: () => false, expandAll: vi.fn(), collapseAll: vi.fn() };
    const offTree = addFoldPart('tree', tree);
    const offPinned = addFoldPart('pinned', pinned);
    try {
      const menu = withAll([{ label: 'Open', action: () => {} }]);
      expect(menu.map((e) => (typeof e === 'object' && 'label' in e ? e.label : e))).toEqual(['Open', 'separator', 'Expand All', 'Collapse All']);
      expect(item(menu, 'Expand All').enabled).toBe(true);
      // Nothing open anywhere: Collapse All is greyed.
      expect(item(menu, 'Collapse All').enabled).toBe(false);
      item(menu, 'Expand All').action();
      expect(tree.expandAll).toHaveBeenCalledOnce();
      expect(pinned.expandAll).toHaveBeenCalledOnce();
    } finally {
      offTree();
      offPinned();
    }
    // A part that went away (Pinned while searching) is no longer asked.
    expect(allEntries().every((e) => typeof e === 'object' && 'enabled' in e && e.enabled === false)).toBe(true);
  });

  it('keeps a part added again under the same name when the old one goes', () => {
    const a = { canExpand: () => true, canCollapse: () => true, expandAll: vi.fn(), collapseAll: vi.fn() };
    const b = { ...a, expandAll: vi.fn() };
    const offA = addFoldPart('tree', a);
    const offB = addFoldPart('tree', b);
    offA();
    item(allEntries(), 'Expand All').action();
    expect(b.expandAll).toHaveBeenCalledOnce();
    expect(a.expandAll).not.toHaveBeenCalled();
    offB();
  });
});
