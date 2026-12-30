import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';

const disk = new Map<string, { text: string; mtime: number }>();

vi.mock('./tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./tauri')>()),
  readFileContent: vi.fn(async (path: string) => {
    const f = disk.get(path);
    if (!f) throw new Error('No such file');
    return { text: f.text, truncated: false, lossy: false, size: f.text.length, mtime: f.mtime };
  }),
  saveFile: vi.fn(async (path: string, text: string) => {
    const mtime = (disk.get(path)?.mtime ?? 0) + 1;
    disk.set(path, { text, mtime });
    return { mtime };
  }),
  backupWrite: vi.fn(async () => {}),
  backupDrop: vi.fn(async () => {}),
  backupDropAll: vi.fn(async () => {}),
}));

const tauri = await import('./tauri');
const { documents } = await import('./documents.svelte');
const { BackupKeeper, wantedBackups } = await import('./backups.svelte');

let n = 0;
const fresh = (text = 'original', mtime = 1) => {
  const path = `/r/b-${++n}.md`;
  disk.set(path, { text, mtime });
  return path;
};

async function loaded(path: string) {
  documents.ensure(path);
  await vi.waitFor(() => expect(documents.docs[path].status).toBe('ready'));
}

beforeEach(() => {
  vi.mocked(tauri.backupWrite).mockClear();
  vi.mocked(tauri.backupDrop).mockClear();
  vi.mocked(tauri.backupDropAll).mockClear();
});

describe('what is kept', () => {
  it('documents with unsaved edits and untitled ones with text; not clean ones', async () => {
    const clean = fresh();
    const edited = fresh();
    await loaded(clean);
    await loaded(edited);
    documents.setText(edited, 'changed');
    const untitled = documents.createUntitled('draft.txt', 'hello', { note: 'Converted', dir: '/r' });
    const wanted = wantedBackups(documents.docs, documents.untitled);
    const paths = wanted.map((b) => b.path);
    expect(paths).toContain(edited);
    expect(paths).toContain(untitled);
    expect(paths).not.toContain(clean);
    expect(wanted.find((b) => b.path === edited)).toMatchObject({ text: 'changed', mtime: 1, untitled: null });
    expect(wanted.find((b) => b.path === untitled)?.untitled).toEqual({ name: 'draft.txt', note: 'Converted', dir: '/r' });
  });
});

describe('the keeper', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const rec = (path: string, text: string) => ({ path, text, mtime: 1, untitled: null });

  it('writes at most once per interval, the latest text, and steady typing still gets kept', async () => {
    const k = new BackupKeeper(1000);
    k.note([rec('/a', 'h')]);
    k.note([rec('/a', 'he')]);
    await vi.advanceTimersByTimeAsync(999);
    expect(tauri.backupWrite).not.toHaveBeenCalled();
    k.note([rec('/a', 'hel')]);
    await vi.advanceTimersByTimeAsync(1);
    expect(tauri.backupWrite).toHaveBeenCalledTimes(1);
    expect(vi.mocked(tauri.backupWrite).mock.calls[0][0]).toMatchObject({ text: 'hel' });
  });

  it('sends a large text every ten seconds, not every second, and its last letters too (OCU-137)', async () => {
    const k = new BackupKeeper(1000);
    const large = 'x'.repeat(1_000_001);
    for (let i = 0; i < 25; i++) {
      k.note([rec('/large', large + i), rec('/small', `s${i}`)]);
      await vi.advanceTimersByTimeAsync(1000);
    }
    const sent = (p: string) => vi.mocked(tauri.backupWrite).mock.calls.filter(([b]) => b.path === p);
    expect(sent('/small').length).toBeGreaterThan(20);
    expect(sent('/large').length).toBe(3);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(sent('/large').at(-1)![0].text.endsWith('24')).toBe(true);
    // Leaving the window does not wait.
    k.note([rec('/large', `${large}now`)]);
    await k.flush();
    expect(sent('/large').at(-1)![0].text.endsWith('now')).toBe(true);
    // Saved: its backup goes at once, not with the next large round.
    k.note([rec('/large', `${large}more`)]);
    await vi.advanceTimersByTimeAsync(1000);
    k.note([]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(tauri.backupDrop).toHaveBeenCalledWith('/large');
  });

  it('does not write an unchanged text again, and drops what it wrote once it is saved', async () => {
    const k = new BackupKeeper(10);
    k.note([rec('/a', 'x')]);
    await k.flush();
    k.note([rec('/a', 'x')]);
    await k.flush();
    expect(tauri.backupWrite).toHaveBeenCalledTimes(1);
    k.note([]);
    await k.flush();
    expect(tauri.backupDrop).toHaveBeenCalledWith('/a');
  });

  it('never drops a backup it did not write (one waiting to be restored)', async () => {
    const k = new BackupKeeper(10);
    k.note([]);
    await k.flush();
    expect(tauri.backupDrop).not.toHaveBeenCalled();
  });

  it('drops all of the window\'s on Don\'t Save, and forgets its own', async () => {
    const k = new BackupKeeper(10);
    k.note([rec('/a', 'x')]);
    await k.flush();
    await k.dropAll();
    expect(tauri.backupDropAll).toHaveBeenCalledTimes(1);
    k.note([]);
    await k.flush();
    expect(tauri.backupDrop).not.toHaveBeenCalled();
  });
});

describe('restoring after a crash', () => {
  it('the file as it was: the edits are simply unsaved again', async () => {
    const path = fresh('original', 5);
    await documents.restoreUnsaved(path, 'my edits', 5);
    const d = documents.docs[path];
    expect(d.text).toBe('my edits');
    expect(d.diskText).toBe('original');
    expect(d.disk).toBe('same');
    expect(documents.isDirty(path)).toBe(true);
  });

  it('the file changed on disk since: the edits come back flagged, and a save would ask', async () => {
    const path = fresh('changed elsewhere', 9);
    await documents.restoreUnsaved(path, 'my edits', 5);
    const d = documents.docs[path];
    expect(d.text).toBe('my edits');
    expect(d.disk).toBe('changed');
    expect(d.diskMtime).toBe(9);
    expect(d.mtime).toBe(5);
  });

  it('the file gone: the edits come back as a document a save creates again', async () => {
    const path = `/r/deleted-${++n}.md`;
    await documents.restoreUnsaved(path, 'my edits', 5);
    const d = documents.docs[path];
    expect(d.status).toBe('ready');
    expect(d.text).toBe('my edits');
    expect(d.disk).toBe('deleted');
    expect(d.mtime).toBeNull();
  });

  it('a read already under way cannot overwrite the restored edits', async () => {
    const path = fresh('original', 5);
    documents.ensure(path); // the tab's own load, started first
    await documents.restoreUnsaved(path, 'my edits', 5);
    await new Promise((r) => setTimeout(r, 0));
    expect(documents.docs[path].text).toBe('my edits');
  });
});

describe('a restored document says so until it is saved, reverted or closed (OCU-34)', () => {
  it('restored edits are marked; a document loaded the usual way is not', async () => {
    const plain = fresh('original', 5);
    await loaded(plain);
    expect(documents.isRestored(plain)).toBe(false);
    const path = fresh('original', 5);
    await documents.restoreUnsaved(path, 'my edits', 5);
    expect(documents.isRestored(path)).toBe(true);
  });

  it('saving ends it', async () => {
    const path = fresh('original', 5);
    await documents.restoreUnsaved(path, 'my edits', 5);
    expect((await documents.save(path)).ok).toBe(true);
    expect(documents.isRestored(path)).toBe(false);
    // More typing is ordinary unsaved work, not restored edits.
    documents.setText(path, 'more');
    expect(documents.isRestored(path)).toBe(false);
  });

  it('reverting ends it, and a document reverted then closed is dropped with it', async () => {
    const path = fresh('original', 5);
    await documents.restoreUnsaved(path, 'my edits', 5);
    documents.revert(path);
    expect(documents.isRestored(path)).toBe(false);
    documents.setText(path, 'typed again');
    expect(documents.isRestored(path)).toBe(false);
    documents.revert(path);
    documents.retain(new Set());
    expect(documents.docs[path]).toBeUndefined();
  });

  it('reloading from disk ends it', async () => {
    const path = fresh('changed elsewhere', 9);
    await documents.restoreUnsaved(path, 'my edits', 5);
    expect(documents.isRestored(path)).toBe(true);
    await documents.reload(path);
    expect(documents.docs[path].text).toBe('changed elsewhere');
    expect(documents.isRestored(path)).toBe(false);
  });

  it('it shows only while the edits are unsaved: typing back to the saved text hides it', async () => {
    const path = fresh('original', 5);
    await documents.restoreUnsaved(path, 'my edits', 5);
    documents.setText(path, 'original');
    expect(documents.isRestored(path)).toBe(false);
    documents.setText(path, 'my edits');
    expect(documents.isRestored(path)).toBe(true);
  });

  it('an untitled document brought back is marked too', () => {
    const path = documents.createUntitled('notes.md', 'kept text', { note: 'Converted from a.json', dir: null });
    expect(documents.isRestored(path)).toBe(false);
    documents.markRestored(path);
    expect(documents.isRestored(path)).toBe(true);
  });

  it('a restored file that cannot hold edits is not marked', async () => {
    const path = fresh('original', 5);
    vi.mocked(tauri.readFileContent).mockResolvedValueOnce({ text: 'original', truncated: false, lossy: true, size: 8, mtime: 5, read_only: false });
    await documents.restoreUnsaved(path, 'my edits', 5);
    expect(documents.docs[path].readOnly).toBe('lossy');
    expect(documents.isRestored(path)).toBe(false);
  });
});
