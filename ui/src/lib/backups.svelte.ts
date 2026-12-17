/**
 * Backups of unsaved edits (owner, 2026-12-13: "an abrupt quit/exit should not lose data").
 *
 * While a document has unsaved edits, or is an untitled one with text, its text is sent to the
 * backend (src-tauri/src/backups.rs) at most once a second, and at once when the window loses
 * focus. A backup goes when its edits are saved or undone, and all of a window's go when its
 * edits are given up on purpose (Don't Save on close or quit). After a crash, a kill or a power
 * cut, the window restores them as it opens (App.svelte, `restoreBackups`).
 */
import type { Doc, UntitledInfo } from './documents.svelte';
import { backupDrop, backupDropAll, backupWrite, type BackupRecord } from './tauri';

/** How often, at most, the backups follow the typing. */
export const BACKUP_EVERY_MS = 1000;

/** What should be kept now: every loaded document whose text differs from the file's. */
export function wantedBackups(docs: Record<string, Doc>, untitled: Record<string, UntitledInfo>): BackupRecord[] {
  const out: BackupRecord[] = [];
  for (const d of Object.values(docs)) {
    if (d.status !== 'ready' || d.text === d.diskText) continue;
    const info = untitled[d.path];
    out.push({
      path: d.path,
      text: d.text,
      mtime: d.mtime,
      untitled: info ? { name: d.path.slice(d.path.lastIndexOf('/') + 1), note: info.note, dir: info.dir } : null,
    });
  }
  return out;
}

export class BackupKeeper {
  /** What this window wrote, by path: the text, so an unchanged one is not written again. */
  private written = new Map<string, string>();
  private pending: BackupRecord[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private running: Promise<void> = Promise.resolve();

  constructor(private every = BACKUP_EVERY_MS) {}

  /** The documents changed: follow them within `every` ms (a throttle: steady typing is kept too). */
  note(wanted: BackupRecord[]): void {
    this.pending = wanted;
    if (!this.timer) this.timer = setTimeout(() => void this.flush(), this.every);
  }

  /** Write what changed and drop what no longer needs keeping, now. */
  flush(): Promise<void> {
    if (this.timer) { clearTimeout(this.timer); this.timer = null; }
    const now = this.pending;
    this.running = this.running.then(async () => {
      const keep = new Set(now.map((b) => b.path));
      for (const b of now) {
        if (this.written.get(b.path) === b.text) continue;
        try {
          await backupWrite(b);
          this.written.set(b.path, b.text);
        } catch { /* best effort: the next round tries again */ }
      }
      // Only what this window wrote: a backup not yet restored is never dropped from here.
      for (const path of [...this.written.keys()]) {
        if (keep.has(path)) continue;
        try {
          await backupDrop(path);
          this.written.delete(path);
        } catch { /* tried again next round */ }
      }
    });
    return this.running;
  }

  /** The window's unsaved edits were given up on purpose: keep nothing. */
  async dropAll(): Promise<void> {
    if (this.timer) { clearTimeout(this.timer); this.timer = null; }
    this.pending = [];
    await this.running;
    this.written.clear();
    await backupDropAll().catch(() => {});
  }
}

export const backups = new BackupKeeper();
