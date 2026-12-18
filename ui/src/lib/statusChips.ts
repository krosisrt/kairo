/**
 * The title bar's status chips (OCU-50; theme-kit `BarChips`, STYLE.md "Top bar"; owner,
 * 2026-12-15: Kairo takes Skein's chips, not its warning tint). What needs you, shown only while
 * it does, in this order: something gone (amber), logs you Follow with lines no view has shown
 * (accent), a new version of Kairo (accent; OCU-56), documents with unsaved edits (quiet). Each
 * chip opens a menu of its own, except the update's, which opens the update dialog; the merged
 * chip, when the bar is narrow, opens one menu with every kind.
 */
import type { BarChip } from '@krosis/theme-kit';
import type { MenuEntry } from './contextMenu';

export interface StatusState {
  /** Followed logs with lines no view has shown, and how many. */
  newLines: { path: string; lines: number }[];
  /** Documents with unsaved edits. */
  unsaved: string[];
  /** A followed file that is gone, or an indexed folder. */
  gone: { path: string; kind: 'file' | 'folder' }[];
  /** A new version the daily check found, until it is installed or put off (OCU-56). */
  update: string | null;
}

export interface StatusActions {
  /** Open a followed log and go to its end. */
  openLog: (path: string) => void;
  /** Open a document. */
  open: (path: string) => void;
  saveAll: () => void;
  stopFollowing: (path: string) => void;
  removeFolder: (path: string) => void;
  /** Open the update dialog. */
  showUpdate: () => void;
}

/** A path's last part: a file's or folder's name (an untitled document's too). */
const nameOf = (path: string) => path.split('/').filter(Boolean).pop() ?? path;
const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function statusChips(s: StatusState): BarChip[] {
  const out: BarChip[] = [];
  if (s.gone.length) {
    const n = s.gone.length;
    const which = s.gone.map((g) => `${nameOf(g.path)} (${g.kind === 'folder' ? 'indexed folder' : 'followed file'})`);
    out.push({ kind: 'gone', icon: 'gone', tone: 'amber', full: `${n} missing`, short: String(n), count: n, title: `Gone: ${which.join(', ')}` });
  }
  if (s.newLines.length) {
    const n = s.newLines.length;
    const which = s.newLines.map((x) => `${nameOf(x.path)} (${x.lines})`);
    out.push({ kind: 'follow', icon: 'follow', tone: 'accent', full: `${plural(n, 'log', 'logs')} updated`, short: String(n), count: n, title: `New lines: ${which.join(', ')}` });
  }
  if (s.update) {
    // Narrow, the version alone: a number "1" would say nothing.
    out.push({ kind: 'update', icon: 'update', tone: 'accent', full: `Update ${s.update}`, short: s.update, title: `Kairo ${s.update} is available` });
  }
  if (s.unsaved.length) {
    const n = s.unsaved.length;
    out.push({ kind: 'unsaved', icon: 'unsaved', tone: 'quiet', full: `${n} unsaved`, short: String(n), count: n, title: `Unsaved: ${s.unsaved.map(nameOf).join(', ')}` });
  }
  return out;
}

/** A section's title: a greyed entry, as macOS menus head a group. */
const heading = (label: string): MenuEntry => ({ label, enabled: false, action: () => {} });

/** The menu of one chip, or of the merged chip (every kind it stands for), in the chips' order. */
export function statusMenu(kinds: readonly string[], s: StatusState, a: StatusActions): MenuEntry[] {
  const out: MenuEntry[] = [];
  const section = (entries: MenuEntry[]) => {
    if (out.length) out.push('separator');
    out.push(...entries);
  };
  const many = kinds.length > 1;
  if (kinds.includes('gone') && s.gone.length) {
    section([
      ...(many ? [heading('Gone')] : []),
      ...s.gone.map((g): MenuEntry =>
        g.kind === 'folder'
          ? { label: `${nameOf(g.path)} — Remove from Index`, action: () => a.removeFolder(g.path) }
          : { label: `${nameOf(g.path)} — Stop Following`, action: () => a.stopFollowing(g.path) },
      ),
    ]);
  }
  if (kinds.includes('follow') && s.newLines.length) {
    section([
      ...(many ? [heading('New Lines')] : []),
      ...s.newLines.map((x): MenuEntry => ({
        label: `${nameOf(x.path)} — ${plural(x.lines, 'new line', 'new lines')}`,
        action: () => a.openLog(x.path),
      })),
    ]);
  }
  if (kinds.includes('update') && s.update) {
    section([
      ...(many ? [heading('Update')] : []),
      { label: `Kairo ${s.update} — Install…`, action: () => a.showUpdate() },
    ]);
  }
  if (kinds.includes('unsaved') && s.unsaved.length) {
    section([
      ...(many ? [heading('Unsaved')] : []),
      ...s.unsaved.map((p): MenuEntry => ({ label: nameOf(p), action: () => a.open(p) })),
      'separator',
      { label: 'Save All', action: () => a.saveAll() },
    ]);
  }
  return out;
}
