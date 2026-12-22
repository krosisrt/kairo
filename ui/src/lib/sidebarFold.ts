/**
 * Folding the sidebar from its right-click menu (OCU-47; theme-kit STYLE.md "Sidebar", owner
 * 2026-12-13, the same words in Skein). Every menu in the sidebar's content ends with "Expand
 * All" and "Collapse All", for the whole sidebar; a folder, an indexed folder or the Pinned
 * section starts its own with "Expand" and "Collapse", for it and everything in it. "Collapse
 * All" closes everything, the indexed folders and Recent included (owner, 2026-12-23), but the
 * Pinned section, whose folders alone close. An entry that would change nothing is greyed.
 *
 * Each part of the sidebar (the tree, Pinned, Recent) says here what it can do, while it is mounted.
 */
import type { MenuEntry } from './contextMenu';

export interface FoldPart {
  /** Something it shows could still open. */
  canExpand(): boolean;
  /** Something "Collapse All" closes is open. */
  canCollapse(): boolean;
  expandAll(): void;
  collapseAll(): void;
}

const parts = new Map<string, FoldPart>();

/** Add a part of the sidebar; the function returned takes it away again. */
export function addFoldPart(name: string, part: FoldPart): () => void {
  parts.set(name, part);
  return () => {
    if (parts.get(name) === part) parts.delete(name);
  };
}

/** "Expand All" and "Collapse All", for every part of the sidebar. */
export function allEntries(): MenuEntry[] {
  const list = [...parts.values()];
  return [
    { label: 'Expand All', enabled: list.some((p) => p.canExpand()), action: () => list.forEach((p) => p.expandAll()) },
    { label: 'Collapse All', enabled: list.some((p) => p.canCollapse()), action: () => list.forEach((p) => p.collapseAll()) },
  ];
}

/** A sidebar menu: its own entries, then the whole sidebar's after a separator. */
export function withAll(entries: MenuEntry[]): MenuEntry[] {
  return [...entries, 'separator', ...allEntries()];
}

/** "Expand" and "Collapse" for one folder or section: it and everything in it. */
export function foldEntries(can: { expand: boolean; collapse: boolean }, expand: () => void, collapse: () => void): MenuEntry[] {
  return [
    { label: 'Expand', enabled: can.expand, action: expand },
    { label: 'Collapse', enabled: can.collapse, action: collapse },
  ];
}

/** `dir` and every folder between it and the files under it: what "Expand" opens. */
export function foldersUnder(dir: string, files: Iterable<string>): string[] {
  const out = new Set<string>([dir]);
  const prefix = dir + '/';
  for (const f of files) {
    if (!f.startsWith(prefix)) continue;
    for (let at = f.indexOf('/', prefix.length); at !== -1; at = f.indexOf('/', at + 1)) out.add(f.slice(0, at));
  }
  return [...out];
}

/** The open folders less `dir` and every folder in it: what "Collapse" leaves. */
export function closeUnder(open: Iterable<string>, dir: string): string[] {
  const prefix = dir + '/';
  return [...open].filter((p) => p !== dir && !p.startsWith(prefix));
}
