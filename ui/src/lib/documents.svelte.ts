/**
 * Open documents: one buffer per file, shared by every tab that shows it.
 *
 * Each pane used to load its own copy of a file whenever the tab became
 * active, so switching tabs threw away unsaved edits, and two panes on one
 * file edited two separate copies (the last save won). Here a document is
 * loaded once and kept while any tab shows it — or while it has unsaved edits;
 * tabs, panes and previews only point at it by path.
 */
import { collectSoon } from './collect';
import { isWorkbook } from './preview';
import { openWorkbook, readFileContent, saveFile, saveFileAs, fileMtimes, followRead, isSaveConflict, errorMessage, type FollowRead, type SheetInfo } from './tauri';

/**
 * Why a document can't be edited. `handed`: another app handed the file over to view, and Kairo
 * may only read it (OCU-37). `workbook`: an Excel file, which has no text here (OCU-67).
 */
export type ReadOnlyReason = 'truncated' | 'lossy' | 'error' | 'following' | 'handed' | 'workbook';

/** A document followed as its file grows, like `tail -f` (OCU-32). */
export interface FollowState {
  /** Where the next read starts in the file (bytes). */
  next: number;
  /** The file's identity at the last read: a file replaced under its name is read again. */
  id: number | null;
  /** Where the text begins in the file (bytes): more than 0 when only its end is shown. */
  start: number;
  /**
   * The file's lines before the text shown (OCU-40): the text's first line is line `lineBase + 1`
   * of the file, so the editor numbers lines as the file does. More than 0 when only the end is
   * shown, or a long follow dropped its start.
   */
  lineBase: number;
  /** Lines appended since following began: each view counts the ones it has not shown yet. */
  lines: number;
  /**
   * `lines` when a view last showed the end (OCU-50): fewer means lines nobody has seen, which
   * the title bar's chip counts.
   */
  seen: number;
  /** Reads that failed in a row; a few mean the file is gone, not just rotating (OCU-50). */
  misses: number;
  /** Bumped to ask the views showing it to go to its end (the title bar chip's menu). */
  jump: number;
  /** Times the file was cut or replaced, and read again from the top. */
  resets: number;
  /** The file can't be read just now (between a rotated log's move and its new file). */
  waiting: boolean;
  /** Why it was read-only before (it is again after). */
  before: ReadOnlyReason | null;
}

/** How often a followed file is read. */
export const FOLLOW_MS = 1000;
/** Failed reads in a row after which a followed file counts as gone (about 6 s): a rotated log's
 *  new file normally appears within one. */
export const FOLLOW_GONE_MISSES = 3;
/** A followed document longer than this (characters) keeps only its last `FOLLOW_KEEP`. */
export const FOLLOW_MAX_CHARS = 16 * 1024 * 1024;
export const FOLLOW_KEEP_CHARS = 8 * 1024 * 1024;

/** Typing in a text longer than this hands it over at a pause of `TYPED_PAUSE_MS`, and every `TYPED_MOST_MS` while it
 *  goes on; not at each letter, which copied all of it each time (8 MB: 600 MB more for the page; OCU-137). */
export const TYPED_LARGE = 1_000_000;
export const TYPED_PAUSE_MS = 1000;
export const TYPED_MOST_MS = 5000;

const utf8Length = (s: string): number => new TextEncoder().encode(s).length;
const countLines = (s: string): number => {
  let n = 0;
  for (let i = s.indexOf('\n'); i !== -1; i = s.indexOf('\n', i + 1)) n++;
  return n;
};

export interface Doc {
  path: string;
  status: 'loading' | 'ready' | 'error';
  /** Text as last read from, or written to, disk. */
  diskText: string;
  /** The editable buffer. Differs from `diskText` exactly when there are unsaved edits. */
  text: string;
  /** Disk mtime (ms) at load or last save; a save sends it to detect external changes. */
  mtime: number | null;
  /** File size on disk, in bytes. */
  size: number;
  readOnly: ReadOnlyReason | null;
  error: string | null;
  /** Bumped whenever the buffer is replaced wholesale from disk (first load, reload). */
  generation: number;
  /**
   * What `checkDisk` last found: the file is as loaded or saved, it was changed
   * by something else while this buffer has unsaved edits, or it was deleted.
   * (A changed file without unsaved edits is simply reloaded.)
   */
  disk: 'same' | 'changed' | 'deleted';
  /** The mtime behind `disk: 'changed'`. */
  diskMtime: number | null;
  /** Followed as its file grows (OCU-32): read-only meanwhile. */
  follow: FollowState | null;
  /**
   * The unsaved edits came back from a backup after Kairo closed without saving them
   * (lib/backups.svelte.ts). The document says so until it is saved, reverted or reloaded;
   * closing it drops the document and this with it.
   */
  restored: boolean;
  /** An Excel file's sheets; its `text` stays empty, and each view reads the sheet it shows. */
  sheets: SheetInfo[] | null;
}

/**
 * Untitled documents (a conversion's result, say) live only in memory until
 * saved: their path is `untitled:<n>/<name>`, which no file has.
 */
export const UNTITLED_PREFIX = 'untitled:';
export const isUntitled = (path: string | null | undefined): boolean => !!path && path.startsWith(UNTITLED_PREFIX);

export interface UntitledInfo {
  /** Shown above the text: where it came from. */
  note: string;
  /** Folder the Save dialog opens in (the source document's), if known. */
  dir: string | null;
}

let untitledSeq = 0;

export type SaveOutcome =
  | { ok: true }
  | { ok: false; conflict: true }
  | { ok: false; conflict?: false; error: string };

function blank(path: string): Doc {
  return {
    path, status: 'loading', diskText: '', text: '', mtime: null, size: 0,
    readOnly: null, error: null, generation: 0, disk: 'same', diskMtime: null, follow: null, restored: false,
    sheets: null,
  };
}

export class DocumentStore {
  docs = $state<Record<string, Doc>>({});
  /** Untitled documents: where each came from. */
  untitled = $state<Record<string, UntitledInfo>>({});
  /** Loads wait for this — see `waitFor`. */
  private ready: Promise<unknown> = Promise.resolve();
  /** Saves in flight, per path — see `save`. */
  private saving = new Map<string, Promise<SaveOutcome>>();
  /** Reads in flight, per path. */
  private reading = new Set<string>();
  /** The load in flight for a path, so a restore can wait for it (see `restoreUnsaved`). */
  private loads = new Map<string, Promise<void>>();
  private checking = false;
  /** Typed and not yet in `text`, per path: how to read it (see `typed`). */
  private late = new Map<string, () => string>();
  private pause: ReturnType<typeof setTimeout> | undefined;
  private most: ReturnType<typeof setTimeout> | undefined;
  /** Reloads of an Excel file that failed in a row (see `read`). */
  private misses = new Map<string, number>();

  /**
   * Hold every load until `p` settles. App uses it to finish registering the
   * paths a restored session may open before the first read is attempted.
   */
  waitFor(p: Promise<unknown>): void {
    this.ready = p.catch(() => {});
  }

  /**
   * A new document that exists only in memory until it is saved. It counts as
   * unsaved while it has text, so closing it (or quitting) asks first.
   */
  createUntitled(name: string, text: string, info: UntitledInfo): string {
    untitledSeq += 1;
    const path = `${UNTITLED_PREFIX}${untitledSeq}/${name.replace(/\//g, '-') || 'untitled.txt'}`;
    this.docs[path] = {
      ...blank(path), status: 'ready', text, diskText: '', generation: 1,
      size: new TextEncoder().encode(text).length,
    };
    this.untitled[path] = info;
    return path;
  }

  /** Start loading `path` unless it is already open. */
  ensure(path: string): void {
    if (this.docs[path]) return;
    if (isUntitled(path)) {
      // An untitled document that was closed (or a stale link to one): it is gone.
      this.docs[path] = { ...blank(path), status: 'error', error: 'This untitled document was closed without saving.', readOnly: 'error', generation: 1 };
      return;
    }
    this.docs[path] = blank(path);
    void this.load(path);
  }

  private load(path: string): Promise<void> {
    const run = this.read(path);
    this.loads.set(path, run);
    void run.finally(() => { if (this.loads.get(path) === run) this.loads.delete(path); });
    return run;
  }

  private async read(path: string): Promise<void> {
    await this.ready;
    this.reading.add(path);
    try {
      const book = isWorkbook(path) ? await openWorkbook(path) : null;
      const f = book ? { ...book, text: '', truncated: false, lossy: false, read_only: false } : await readFileContent(path);
      const d = this.docs[path];
      if (!d) return; // closed while loading
      this.misses.delete(path);
      this.late.delete(path);
      d.sheets = book?.sheets ?? null;
      d.diskText = f.text;
      d.text = f.text;
      d.mtime = f.mtime;
      d.size = f.size;
      d.readOnly = book ? 'workbook' : f.truncated ? 'truncated' : f.lossy ? 'lossy' : f.read_only ? 'handed' : null;
      d.error = null;
      d.status = 'ready';
      d.disk = 'same';
      d.diskMtime = null;
      d.restored = false;
      d.generation += 1;
    } catch (e) {
      const d = this.docs[path];
      if (!d) return;
      // An Excel file caught while it is being written: what was read stays, and as its time is
      // still the old one, the next check reads it again. A few times, then it is damaged.
      const misses = (this.misses.get(path) ?? 0) + 1;
      if (d.sheets && d.status === 'ready' && misses < 4) { this.misses.set(path, misses); return; }
      this.misses.delete(path);
      d.status = 'error';
      d.error = String(e);
      d.readOnly = 'error';
      d.generation += 1;
    } finally {
      this.reading.delete(path);
    }
  }

  /**
   * Notice edits made outside the app. A changed document without unsaved
   * edits is reloaded; one with edits is flagged (`disk`) for the user to
   * decide, and its next save asks before overwriting.
   */
  async checkDisk(): Promise<void> {
    if (this.checking) return;
    // A followed document reads its own file (followTick).
    const docs = Object.values(this.docs).filter((d) => d.status === 'ready' && !isUntitled(d.path) && !d.follow);
    if (!docs.length) return;
    this.checking = true;
    try {
      const paths = docs.map((d) => d.path);
      // A save or reload that lands while the check is in flight makes its
      // answer stale for that file: skip it this round.
      const before = docs.map((d) => d.mtime);
      const mtimes = await fileMtimes(paths);
      paths.forEach((p, i) => {
        const d = this.docs[p];
        if (!d || d.status !== 'ready' || d.mtime !== before[i] || d.follow) return;
        if (this.saving.has(p) || this.reading.has(p)) return;
        const m = mtimes[i];
        if (m === null) {
          // mtime null: already acknowledged as gone (see keepMine).
          if (d.mtime !== null) d.disk = 'deleted';
        } else if (m === d.mtime) {
          if (d.disk === 'deleted') d.disk = 'same';
        } else if (this.isDirty(p)) {
          d.disk = 'changed';
          d.diskMtime = m;
        } else {
          void this.load(p);
        }
      });
    } catch {
      // Best effort: the next check tries again.
    } finally {
      this.checking = false;
    }
  }

  /**
   * Keep the buffer over a change made on disk: the next save overwrites the
   * file without asking (or, for a deleted file, creates it again).
   */
  keepMine(path: string): void {
    const d = this.docs[path];
    if (!d) return;
    d.mtime = d.disk === 'deleted' ? null : d.diskMtime;
    d.disk = 'same';
    d.diskMtime = null;
  }

  isDirty(path: string): boolean {
    const d = this.docs[path];
    return !!d && d.status === 'ready' && d.text !== d.diskText;
  }

  /** Paths with unsaved edits. */
  get dirtyPaths(): string[] {
    return Object.values(this.docs)
      .filter((d) => d.status === 'ready' && d.text !== d.diskText)
      .map((d) => d.path);
  }

  setText(path: string, text: string): void {
    const d = this.docs[path];
    this.late.delete(path);
    if (d && d.status === 'ready' && !d.readOnly) d.text = text;
  }

  /**
   * Typed in an editor: `read` gives the whole text as it is after this letter. A large one is read later, so `text`
   * runs behind while someone types; `isDirty` does not, as the first change of a saved text is taken at once.
   * Whoever needs the text now calls `settleTyped` first: the store itself does, and App before any key or press that is
   * not typing.
   */
  typed(path: string, read: () => string, length: number): void {
    const d = this.docs[path];
    if (length <= TYPED_LARGE || !d || d.text === d.diskText) {
      this.setText(path, read());
      return;
    }
    this.late.set(path, read);
    clearTimeout(this.pause);
    this.pause = setTimeout(() => {
      this.settleTyped();
      collectSoon(); // the copies before it
    }, TYPED_PAUSE_MS);
    this.most ??= setTimeout(() => this.settleTyped(), TYPED_MOST_MS);
  }

  /** What was typed is in `text` now. */
  settleTyped(): void {
    clearTimeout(this.pause);
    clearTimeout(this.most);
    this.most = undefined;
    for (const [path, read] of [...this.late]) this.setText(path, read());
  }

  /**
   * Write the buffer to disk. Unless `force`, refuses with a conflict when the
   * file changed on disk since it was loaded or last saved.
   *
   * Saves of one file queue behind each other. Two at once (auto-save on blur
   * racing a close, say) would send the same expected mtime, and the second
   * would see the first's write as a change on disk: a false conflict.
   */
  async save(path: string, opts: { force?: boolean } = {}): Promise<SaveOutcome> {
    this.settleTyped();
    const inflight = this.saving.get(path);
    if (inflight) {
      await inflight;
      this.settleTyped();
      if (!this.isDirty(path)) return { ok: true };
    }
    const run = this.write(path, opts);
    this.saving.set(path, run);
    try {
      return await run;
    } finally {
      if (this.saving.get(path) === run) this.saving.delete(path);
    }
  }

  private async write(path: string, { force = false }: { force?: boolean }): Promise<SaveOutcome> {
    const d = this.docs[path];
    if (!d || d.status !== 'ready') return { ok: false, error: 'The document is not loaded.' };
    if (d.readOnly) return { ok: false, error: 'The document is read-only.' };
    if (isUntitled(path)) return { ok: false, error: 'An untitled document is saved with Save As.' };
    // Snapshot: anything typed while the write is in flight stays unsaved.
    const text = d.text;
    try {
      const saved = await saveFile(path, text, force ? null : d.mtime);
      this.settleTyped(); // typed meanwhile: it must not look saved
      const cur = this.docs[path];
      if (cur) {
        cur.diskText = text;
        cur.mtime = saved.mtime;
        cur.disk = 'same';
        cur.diskMtime = null;
        cur.restored = false;
        cur.size = new TextEncoder().encode(text).length;
      }
      return { ok: true };
    } catch (e) {
      if (isSaveConflict(e)) return { ok: false, conflict: true };
      return { ok: false, error: errorMessage(e) };
    }
  }

  /**
   * Save the buffer under a new name chosen in the native dialog. The new file
   * becomes a clean document holding the buffer, and the original falls back to
   * what is on disk. Returns the new path, or null if cancelled.
   */
  async saveAs(path: string): Promise<string | null> {
    this.settleTyped();
    const d = this.docs[path];
    if (!d || d.status !== 'ready') return null;
    const text = d.text;
    const info = this.untitled[path];
    const name = path.split('/').pop() ?? 'untitled.txt';
    const suggested = isUntitled(path) ? (info?.dir ? `${info.dir}/${name}` : name) : path;
    const saved = await saveFileAs(suggested, text);
    if (!saved) return null;
    this.docs[saved.path] = {
      ...blank(saved.path),
      status: 'ready',
      diskText: text,
      text,
      mtime: saved.mtime,
      size: new TextEncoder().encode(text).length,
      generation: (this.docs[saved.path]?.generation ?? 0) + 1,
    };
    if (isUntitled(path)) {
      // It has a file now: the untitled one is gone.
      delete this.docs[path];
      delete this.untitled[path];
    } else if (saved.path !== path) {
      d.text = d.diskText;
      d.restored = false;
    }
    return saved.path;
  }

  /**
   * Put back unsaved edits kept by a backup (lib/backups.svelte.ts) after a crash or kill. The
   * file is read first (or the read already under way is waited for, so it cannot overwrite the
   * edits), then the edits replace the buffer:
   * - the file as it was when the edits began (`baseMtime`): they are simply unsaved again;
   * - the file changed on disk since: they come back flagged (`disk: 'changed'`), so the user
   *   chooses between them and the file, as when it changes while open;
   * - the file gone or unreadable: they come back as a document whose file is gone, which a
   *   save creates again.
   */
  async restoreUnsaved(path: string, text: string, baseMtime: number | null): Promise<void> {
    this.settleTyped();
    if (isUntitled(path)) return;
    const inflight = this.loads.get(path);
    if (inflight) await inflight;
    else {
      if (!this.docs[path]) this.docs[path] = blank(path);
      await this.load(path);
    }
    const d = this.docs[path];
    if (!d) return;
    if (d.status !== 'ready') {
      Object.assign(d, { status: 'ready', error: null, readOnly: null, diskText: '', mtime: null, disk: 'deleted', diskMtime: null });
    } else if (d.readOnly) {
      return; // a document that can't be edited (too large, not text) can't hold edits
    } else if (baseMtime !== null && d.mtime !== baseMtime && text !== d.diskText) {
      d.disk = 'changed';
      d.diskMtime = d.mtime;
      d.mtime = baseMtime;
    }
    d.text = text;
    d.restored = true;
    d.generation += 1;
  }

  /** An untitled document that a backup brought back (see `Doc.restored`). */
  markRestored(path: string): void {
    const d = this.docs[path];
    if (d) d.restored = true;
  }

  /** Is `path` showing unsaved edits that a backup brought back? */
  isRestored(path: string): boolean {
    const d = this.docs[path];
    return !!d && d.restored && this.isDirty(path);
  }

  // ── Follow (OCU-32): a growing file, like `tail -f` ──────────────────────
  // Started only by the user (the view's Follow button), never by itself. Each read takes only
  // what was appended (the backend's follow_read); the document is read-only meanwhile, and a
  // view scrolled up keeps its place (MainPanel).

  /** The polls, by path. */
  private followTimers = new Map<string, ReturnType<typeof setTimeout>>();

  isFollowing(path: string | null | undefined): boolean {
    return !!path && !!this.docs[path]?.follow;
  }

  /** Can `path` be followed? A file on disk, read, without unsaved edits. */
  canFollow(path: string | null | undefined): boolean {
    if (!path || isUntitled(path)) return false;
    const d = this.docs[path];
    return !!d && d.status === 'ready' && d.readOnly !== 'error' && d.readOnly !== 'workbook' && d.disk !== 'deleted' && !this.isDirty(path);
  }

  /** Start following: the file as it is now (its end, when large), then what is appended. */
  async follow(path: string): Promise<boolean> {
    if (!this.canFollow(path) || this.docs[path].follow) return false;
    let r: FollowRead;
    try {
      r = await followRead(path);
    } catch {
      return false;
    }
    const d = this.docs[path];
    if (!d || d.follow || !this.canFollow(path)) return false;
    d.follow = { next: r.next, id: r.id, start: r.start, lineBase: 0, lines: 0, seen: 0, misses: 0, jump: 0, resets: 0, waiting: false, before: d.readOnly };
    d.readOnly = 'following';
    this.takeFollowed(d, r);
    this.scheduleFollow(path, FOLLOW_MS);
    return true;
  }

  /** One read of a followed file: what was appended, or the file again if it was cut or replaced. */
  async followTick(path: string): Promise<void> {
    this.followTimers.delete(path);
    const d = this.docs[path];
    if (!d?.follow) return;
    let r: FollowRead | null = null;
    try {
      r = await followRead(path, d.follow.next, d.follow.id);
    } catch {
      // Gone for now (a rotated log between its move and its new file): keep looking.
    }
    const cur = this.docs[path];
    if (!cur?.follow) return; // stopped (or closed) meanwhile
    if (!r) {
      cur.follow.waiting = true;
      cur.follow.misses += 1;
      this.scheduleFollow(path, FOLLOW_MS * 2);
      return;
    }
    cur.follow.waiting = false;
    cur.follow.misses = 0;
    if (r.reset) cur.follow.resets += 1;
    this.takeFollowed(cur, r);
    this.scheduleFollow(path, r.more ? 0 : FOLLOW_MS);
  }

  /** A view shows the end of a followed document: every line so far is seen (OCU-50). */
  followSeen(path: string): void {
    const f = this.docs[path]?.follow;
    if (f && f.seen !== f.lines) f.seen = f.lines;
  }

  /** Ask the views showing a followed document to go to its end (OCU-50). */
  followJump(path: string): void {
    const f = this.docs[path]?.follow;
    if (f) f.jump += 1;
  }

  /** Followed documents with lines no view has shown, and how many (the title bar's chip). */
  get followUnseen(): { path: string; lines: number }[] {
    return Object.values(this.docs)
      .filter((d) => d.follow && d.follow.lines > d.follow.seen)
      .map((d) => ({ path: d.path, lines: d.follow!.lines - d.follow!.seen }));
  }

  /** Followed documents whose file has not been readable for several reads in a row (gone). */
  get followGone(): string[] {
    return Object.values(this.docs)
      .filter((d) => d.follow && d.follow.misses >= FOLLOW_GONE_MISSES)
      .map((d) => d.path);
  }

  /**
   * Stop following. The document is editable again as before; one that showed only the end of
   * its file (or was cut, or replaced) is read again, so a save can never write a part over the
   * whole.
   */
  unfollow(path: string): void {
    this.stopTimer(path);
    const d = this.docs[path];
    if (!d?.follow) return;
    const { start, before, resets } = d.follow;
    d.follow = null;
    d.readOnly = before;
    if (start > 0 || before !== null || resets > 0) void this.load(path);
  }

  private scheduleFollow(path: string, ms: number): void {
    this.stopTimer(path);
    this.followTimers.set(path, setTimeout(() => void this.followTick(path), ms));
  }

  private stopTimer(path: string): void {
    const t = this.followTimers.get(path);
    if (t !== undefined) clearTimeout(t);
    this.followTimers.delete(path);
  }

  /** Put a follow read into the document: one string for text and disk text (never unsaved). */
  private takeFollowed(d: Doc, r: FollowRead): void {
    const f = d.follow!;
    let text: string;
    if (r.reset) {
      text = r.text;
      f.start = r.start;
      f.lineBase = r.lines_before ?? 0;
      if (text !== d.text) d.generation += 1;
    } else {
      text = r.text ? d.text + r.text : d.text;
      f.lines += countLines(r.text);
    }
    if (text.length > FOLLOW_MAX_CHARS) {
      // Keep the last part, from a whole line: a log followed for days stays light.
      const cut = text.length - FOLLOW_KEEP_CHARS;
      const nl = text.indexOf('\n', cut);
      const from = nl === -1 ? cut : nl + 1;
      f.start += utf8Length(text.slice(0, from));
      f.lineBase += countLines(text.slice(0, from));
      text = text.slice(from);
    }
    d.text = text;
    d.diskText = text;
    f.next = r.next;
    f.id = r.id;
    d.size = r.size;
    d.mtime = r.mtime;
    d.disk = 'same';
    d.diskMtime = null;
  }

  /** Throw away unsaved edits. */
  revert(path: string): void {
    const d = this.docs[path];
    if (!d) return;
    this.late.delete(path);
    d.text = d.diskText;
    d.restored = false;
  }

  /** Re-read from disk, replacing the buffer. */
  async reload(path: string): Promise<void> {
    if (this.docs[path]) await this.load(path);
  }

  /** Another window saved `path`: pick up its text unless ours has edits. */
  savedElsewhere(path: string, mtime: number | null): void {
    const d = this.docs[path];
    if (!d || d.status !== 'ready' || d.follow || (mtime !== null && d.mtime === mtime)) return;
    if (!this.isDirty(path)) void this.load(path);
  }

  /** Drop the documents no tab shows any more, unless they have unsaved edits. */
  retain(open: Set<string>): void {
    for (const p of Object.keys(this.docs)) {
      if (!open.has(p) && !this.isDirty(p)) {
        this.stopTimer(p);
        delete this.docs[p];
        delete this.untitled[p];
      }
    }
  }

  /** Forget a document (or every document under a folder) whatever its state — the file is gone. */
  discard(path: string, isDir = false): void {
    const prefix = path + '/';
    for (const p of Object.keys(this.docs)) {
      if (p === path || (isDir && p.startsWith(prefix))) delete this.docs[p];
    }
  }

  /** Follow a rename on disk (a folder rename moves everything under it). */
  rename(oldPath: string, newPath: string): void {
    this.settleTyped();
    const prefix = oldPath + '/';
    for (const p of Object.keys(this.docs)) {
      let to: string | null = null;
      if (p === oldPath) to = newPath;
      else if (p.startsWith(prefix)) to = newPath + p.slice(oldPath.length);
      if (to === null) continue;
      this.docs[to] = { ...this.docs[p], path: to };
      delete this.docs[p];
      if (this.followTimers.has(p)) {
        this.stopTimer(p);
        this.scheduleFollow(to, 0);
      }
    }
  }
}

export const documents = new DocumentStore();
