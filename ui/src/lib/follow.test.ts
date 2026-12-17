import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

// A file on "disk" that tests append to; the mock answers follow_read as the backend does.
const files = new Map<string, { text: string; id: number; mtime: number; tail?: { start: number; linesBefore: number } }>();
let failReads = false;

const bytes = (s: string) => new TextEncoder().encode(s).length;

vi.mock('./tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./tauri')>()),
  readFileContent: vi.fn(async (path: string) => {
    const f = files.get(path);
    if (!f) throw new Error('No such file');
    return { text: f.text, truncated: false, lossy: false, size: bytes(f.text), mtime: f.mtime };
  }),
  fileMtimes: vi.fn(async (paths: string[]) => paths.map((p) => files.get(p)?.mtime ?? null)),
  followRead: vi.fn(async (path: string, from: number | null = null, id: number | null = null) => {
    const f = files.get(path);
    if (!f || failReads) throw new Error('No such file');
    const all = new TextEncoder().encode(f.text);
    const size = all.length;
    const reset = from === null || from > size || (id !== null && id !== f.id);
    // `tail`: a large file whose end alone is shown, as the backend reads it (OCU-40).
    const start = reset ? (f.tail?.start ?? 0) : from!;
    const text = new TextDecoder().decode(all.slice(start));
    const lines_before = reset ? (f.tail?.linesBefore ?? 0) : 0;
    return { text, start: reset ? start : 0, next: size, size, mtime: f.mtime, id: f.id, reset, more: false, lossy: false, lines_before };
  }),
}));

const tauri = await import('./tauri');
const { documents, FOLLOW_MS, FOLLOW_MAX_CHARS, FOLLOW_GONE_MISSES } = await import('./documents.svelte');

let n = 0;
function file(text: string): string {
  const path = `/logs/f-${++n}.log`;
  files.set(path, { text, id: n, mtime: 1 });
  return path;
}
const append = (path: string, s: string) => {
  const f = files.get(path)!;
  f.text += s;
  f.mtime += 1;
};
async function opened(path: string) {
  documents.ensure(path);
  await vi.waitFor(() => expect(documents.docs[path].status).toBe('ready'));
}

beforeEach(() => {
  vi.useFakeTimers();
  failReads = false;
});
afterEach(() => {
  vi.useRealTimers();
});

describe('Follow a growing file (OCU-32)', () => {
  it("a large file's tail is numbered from the file's first line (OCU-40)", async () => {
    const path = file('line 1\nline 2\nline 3\nline 4\n');
    files.get(path)!.tail = { start: bytes('line 1\nline 2\n'), linesBefore: 2 };
    await opened(path);
    await documents.follow(path);
    const d = documents.docs[path];
    expect(d.text).toBe('line 3\nline 4\n');
    expect(d.follow?.lineBase).toBe(2);
    // Appends keep the base; a file cut and read again from the top has none.
    append(path, 'line 5\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(d.follow?.lineBase).toBe(2);
    files.set(path, { text: 'new 1\n', id: 999, mtime: 9 });
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(d.text).toBe('new 1\n');
    expect(d.follow?.lineBase).toBe(0);
    documents.unfollow(path);
  });

  it('a long follow that drops its start adds the lines it drops to the base (OCU-40)', async () => {
    const line = 'x'.repeat(63) + '\n';
    const n = Math.ceil(FOLLOW_MAX_CHARS / line.length) + 10;
    const path = file(line.repeat(n));
    await opened(path);
    await documents.follow(path);
    const d = documents.docs[path];
    const shown = d.text.length / line.length;
    expect(shown).toBeLessThan(n);
    expect(d.follow!.lineBase).toBe(n - shown);
    documents.unfollow(path);
  });

  it('starts only when asked, makes the document read-only and reads only what was appended', async () => {
    const path = file('one\n');
    await opened(path);
    expect(documents.isFollowing(path)).toBe(false);
    expect(await documents.follow(path)).toBe(true);
    const d = documents.docs[path];
    expect(d.readOnly).toBe('following');
    append(path, 'two\nthree\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(d.text).toBe('one\ntwo\nthree\n');
    expect(d.follow?.lines).toBe(2);
    expect(documents.isDirty(path)).toBe(false);
    // That read asked only from where the first one ended; the next asks from the new end.
    expect(vi.mocked(tauri.followRead)).toHaveBeenLastCalledWith(path, bytes('one\n'), d.follow?.id);
    expect(d.follow?.next).toBe(bytes('one\ntwo\nthree\n'));
  });

  it('typing is refused while following', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    documents.setText(path, 'edited');
    expect(documents.docs[path].text).toBe('a\n');
  });

  it('a document with unsaved edits, or an untitled one, cannot start following', async () => {
    const path = file('a\n');
    await opened(path);
    documents.setText(path, 'a\nmine\n');
    expect(documents.canFollow(path)).toBe(false);
    expect(await documents.follow(path)).toBe(false);
    const u = documents.createUntitled('x.log', 'text', { note: '', dir: null });
    expect(documents.canFollow(u)).toBe(false);
  });

  it('stopping makes it editable again, with the whole file, and the polling stops', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    documents.unfollow(path);
    const d = documents.docs[path];
    expect(d.follow).toBeNull();
    expect(d.readOnly).toBeNull();
    const calls = vi.mocked(tauri.followRead).mock.calls.length;
    append(path, 'b\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS * 3);
    expect(vi.mocked(tauri.followRead).mock.calls.length).toBe(calls);
    documents.setText(path, 'editable');
    expect(d.text).toBe('editable');
  });

  it('a file cut or replaced is read again from the top, and read whole again when following stops', async () => {
    const path = file('old one\nold two\n');
    await opened(path);
    await documents.follow(path);
    files.set(path, { text: 'new\n', id: 999, mtime: 50 });
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    const d = documents.docs[path];
    expect(d.text).toBe('new\n');
    expect(d.follow?.resets).toBe(1);
    const reads = vi.mocked(tauri.readFileContent).mock.calls.length;
    documents.unfollow(path);
    await vi.waitFor(() => expect(vi.mocked(tauri.readFileContent).mock.calls.length).toBe(reads + 1));
  });

  it('a file gone for a moment (a rotating log) is waited for, then followed again', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    failReads = true;
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(documents.docs[path].follow?.waiting).toBe(true);
    failReads = false;
    append(path, 'b\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS * 2);
    expect(documents.docs[path].follow?.waiting).toBe(false);
    expect(documents.docs[path].text).toBe('a\nb\n');
  });

  it('the disk check leaves a followed document alone', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    append(path, 'b\n'); // a newer mtime: the check would reload a document not followed
    const reads = vi.mocked(tauri.readFileContent).mock.calls.length;
    await documents.checkDisk();
    expect(vi.mocked(tauri.readFileContent).mock.calls.length).toBe(reads);
  });

  it('a followed document no tab shows is dropped, and its polling with it', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    documents.retain(new Set());
    expect(documents.docs[path]).toBeUndefined();
    const calls = vi.mocked(tauri.followRead).mock.calls.length;
    await vi.advanceTimersByTimeAsync(FOLLOW_MS * 3);
    expect(vi.mocked(tauri.followRead).mock.calls.length).toBe(calls);
  });

  it('counts the lines no view has shown, until a view shows the end (the title bar chip, OCU-50)', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    expect(documents.followUnseen.find((x) => x.path === path)).toBeUndefined();
    append(path, 'b\nc\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(documents.followUnseen.find((x) => x.path === path)?.lines).toBe(2);
    documents.followSeen(path);
    expect(documents.followUnseen.find((x) => x.path === path)).toBeUndefined();
    append(path, 'd\n');
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(documents.followUnseen.find((x) => x.path === path)?.lines).toBe(1);
    // The chip's menu asks the views for the end.
    const jump = documents.docs[path].follow!.jump;
    documents.followJump(path);
    expect(documents.docs[path].follow!.jump).toBe(jump + 1);
    documents.unfollow(path);
  });

  it('a followed file unreadable for several reads in a row is gone; one read back clears it (OCU-50)', async () => {
    const path = file('a\n');
    await opened(path);
    await documents.follow(path);
    failReads = true;
    // A rotating log misses a read or two: not gone yet.
    await vi.advanceTimersByTimeAsync(FOLLOW_MS);
    expect(documents.followGone).not.toContain(path);
    await vi.advanceTimersByTimeAsync(FOLLOW_MS * 2 * FOLLOW_GONE_MISSES);
    expect(documents.followGone).toContain(path);
    failReads = false;
    await vi.advanceTimersByTimeAsync(FOLLOW_MS * 2);
    expect(documents.followGone).not.toContain(path);
    documents.unfollow(path);
  });
});
