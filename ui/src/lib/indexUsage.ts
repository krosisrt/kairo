/** What Settings › Index usage shows: pure helpers, apart from the backend's rows. */

/** A folder, a repeated folder name or a file type, with its share of the index. */
export interface UsageRow {
  key: string;
  files: number;
  bytes: number;
  /** Folders inside it, or how many folders share the name. */
  folders: number;
}

export interface IndexUsage {
  bytes: number;
  files: number;
  heavy: UsageRow[];
  names: UsageRow[];
  types: UsageRow[];
  /** The index is still being converted: no sizes yet. */
  pending: boolean;
}

export type UsageView = 'heavy' | 'folders' | 'names' | 'types';

/** A bar's colour, as a traffic light: by the share of the whole index, as `formatShare` writes it. */
export function usageLevel(bytes: number, total: number): 'low' | 'mid' | 'high' {
  const pct = total ? Math.round((bytes / total) * 100) : 0;
  return pct >= 10 ? 'high' : pct >= 5 ? 'mid' : 'low';
}

export function formatShare(bytes: number, total: number): string {
  const pct = total ? (bytes / total) * 100 : 0;
  return pct > 0 && pct < 1 ? '<1%' : `${Math.round(pct)}%`;
}

/** Sizes as Finder gives them (1 MB = 1,000,000 bytes). */
export function formatBytes(bytes: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  while (bytes >= 999.5 && i < units.length - 1) {
    bytes /= 1000;
    i++;
  }
  return `${i > 1 && bytes < 99.95 ? bytes.toFixed(1) : Math.round(bytes)} ${units[i]}`;
}

export const countOf = (n: number, one: string): string => `${n.toLocaleString()} ${one}${n === 1 ? '' : 's'}`;

/** `name` as a pattern for just that name (`escape` in src/exclude.rs). */
export function escapePattern(name: string): string {
  return name
    .replace(/[*?[\]{}\\]/g, '\\$&')
    .replace(/^[!#]/, '\\$&')
    .replace(/ $/, '\\ ');
}

/** The pattern that leaves a row out of the index; null if a row has none. */
export function rowPattern(view: UsageView, row: UsageRow, roots: string[]): string | null {
  if (view === 'names') return row.key; // a pattern already
  if (view === 'types') return row.key ? `*.${escapePattern(row.key)}` : null;
  return roots.includes(row.key) ? null : escapePattern(row.key);
}

/** The indexed folder `path` is in: the outermost one. */
export function topOf(path: string, roots: string[]): string | null {
  const holding = roots.filter((r) => path === r || path.startsWith(`${r}/`));
  return holding.sort((a, b) => a.length - b.length)[0] ?? null;
}

/** The steps from the indexed folder down to `path`, for the line above the list. */
export function crumbs(path: string | null, roots: string[]): { label: string; path: string }[] {
  const top = path && topOf(path, roots);
  if (!path || !top) return [];
  const out = [{ label: top.split('/').pop() || top, path: top }];
  let at = top;
  for (const part of path.slice(top.length).split('/').filter(Boolean)) {
    at += `/${part}`;
    out.push({ label: part, path: at });
  }
  return out;
}
