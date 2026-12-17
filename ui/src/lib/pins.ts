/**
 * The sidebar's Pinned section (TK11, theme-kit docs/tk9/SPEC.md; owner, 2026-12-13): shortcuts
 * to files at the top of the sidebar. A pinned file stays in its folder below too. The list is
 * kept in the settings (per machine, shared by every window), as paths in the user's order.
 */

/** More would no longer be shortcuts. */
export const MAX_PINS = 50;

/**
 * `path` pinned at `index` (the end by default). An already pinned path moves there: the
 * index is where it lands in the list as it was before the move (as a drop line shows it).
 */
export function pinAt(list: readonly string[], path: string, index = list.length): string[] {
  const from = list.indexOf(path);
  const rest = list.filter((p) => p !== path);
  let at = Math.max(0, Math.min(index, list.length));
  if (from !== -1 && from < at) at -= 1;
  rest.splice(Math.min(at, rest.length), 0, path);
  return rest.slice(0, MAX_PINS);
}

export function unpin(list: readonly string[], path: string): string[] {
  return list.filter((p) => p !== path);
}

/** The list after a rename on disk: the file itself, or everything under a renamed folder. */
export function renamePins(list: readonly string[], oldPath: string, newPath: string): string[] {
  const prefix = oldPath + '/';
  return list.map((p) => (p === oldPath ? newPath : p.startsWith(prefix) ? newPath + p.slice(oldPath.length) : p));
}

/** The pins as the settings may hold them: strings, no blanks, no repeats, at most MAX_PINS. */
export function cleanPins(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const p of raw) if (typeof p === 'string' && p && !out.includes(p)) out.push(p);
  return out.slice(0, MAX_PINS);
}

/** Paths whose file name another pin shares: those show their folder after the name. */
export function sharedNames(list: readonly string[]): Set<string> {
  const name = (p: string) => p.slice(p.lastIndexOf('/') + 1);
  const count = new Map<string, number>();
  for (const p of list) count.set(name(p), (count.get(name(p)) ?? 0) + 1);
  return new Set(list.filter((p) => (count.get(name(p)) ?? 0) > 1));
}

/** An entry of a pinned folder, as Pinned lists it. */
export interface PinEntry {
  path: string;
  name: string;
  isDir: boolean;
}

/** Numeric, as in Finder and the tree: file2 before file10. */
const collator = new Intl.Collator(undefined, { numeric: true });

/**
 * What a pin is now: a folder (an indexed folder, or one holding an indexed file), a file (an
 * indexed file), or missing (neither: deleted, moved outside Kairo, or a folder left empty).
 */
export function pinKind(path: string, files: ReadonlySet<string>, roots: readonly string[]): 'file' | 'folder' | 'missing' {
  if (files.has(path)) return 'file';
  if (roots.includes(path)) return 'folder';
  const prefix = path + '/';
  for (const f of files) if (f.startsWith(prefix)) return 'folder';
  return 'missing';
}

/**
 * The direct entries of folder `dir` among the indexed files: its folders (seen in deeper
 * paths) first, then its files, each by name.
 */
export function childrenOf(dir: string, files: Iterable<string>): PinEntry[] {
  const prefix = dir + '/';
  const dirs = new Set<string>();
  const out: PinEntry[] = [];
  for (const f of files) {
    if (!f.startsWith(prefix)) continue;
    const rest = f.slice(prefix.length);
    const slash = rest.indexOf('/');
    if (slash === -1) out.push({ path: f, name: rest, isDir: false });
    else dirs.add(rest.slice(0, slash));
  }
  const folders = [...dirs].sort(collator.compare).map((name) => ({ path: prefix + name, name, isDir: true }));
  return [...folders, ...out.sort((a, b) => collator.compare(a.name, b.name))];
}
