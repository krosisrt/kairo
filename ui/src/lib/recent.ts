/**
 * The sidebar's Recent section (OCU-62; owner, 2026-12-23): the newest documents, by creation
 * date, for what was just written or downloaded. Only the folders chosen in the settings, and
 * without the files in git repositories unless asked for. The list comes from src/recent.rs.
 */
export const DEFAULT_RECENT_FOLDERS: readonly string[] = ['~/Downloads', '~/Documents'];

export const RECENT_COUNTS: readonly number[] = [5, 8, 12, 20];

/** A stored count, or 8. */
export function recentCountFrom(raw: unknown): number {
  return RECENT_COUNTS.includes(raw as number) ? (raw as number) : 8;
}

/** The stored folders, each once; the defaults when none were ever stored. An empty list stays. */
export function recentFoldersFrom(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [...DEFAULT_RECENT_FOLDERS];
  return [...new Set(raw.filter((p): p is string => typeof p === 'string' && p !== ''))];
}

/** The folder a file is in, by name. */
export function folderName(path: string): string {
  const dir = path.slice(0, path.lastIndexOf('/'));
  return dir.slice(dir.lastIndexOf('/') + 1) || '/';
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** How long ago, in few characters: "now", "5 min", "3 h", "2 d", "4 w", "7 mo", "2 y". */
export function ageOf(created: number, now: number): string {
  const ms = now - created;
  if (ms < MINUTE) return 'now';
  if (ms < HOUR) return `${Math.floor(ms / MINUTE)} min`;
  if (ms < DAY) return `${Math.floor(ms / HOUR)} h`;
  const days = Math.floor(ms / DAY);
  if (days < 14) return `${days} d`;
  if (days < 60) return `${Math.floor(days / 7)} w`;
  if (days < 365) return `${Math.floor(days / 30)} mo`;
  return `${Math.floor(days / 365)} y`;
}
