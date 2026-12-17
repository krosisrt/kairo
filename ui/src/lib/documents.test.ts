import { describe, it, expect, vi, beforeEach } from 'vitest';

// A fake disk behind the IPC wrappers. mtime bumps on every write.
const disk = new Map<string, { text: string; mtime: number; truncated?: boolean; readOnly?: boolean }>();

vi.mock('./tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./tauri')>()),
  readFileContent: vi.fn(async (path: string) => {
    const f = disk.get(path);
    if (!f) throw new Error(`No such file: ${path}`);
    return { text: f.text, truncated: !!f.truncated, lossy: false, size: f.text.length, mtime: f.mtime, read_only: !!f.readOnly };
  }),
  saveFile: vi.fn(async (path: string, content: string, expected: number | null) => {
    const f = disk.get(path);
    if (expected !== null && f && f.mtime !== expected) throw { kind: 'conflict', diskMtime: f.mtime };
    const mtime = (f?.mtime ?? 0) + 1;
    disk.set(path, { text: content, mtime });
    return { path, mtime };
  }),
  fileMtimes: vi.fn(async (paths: string[]) => paths.map((p) => disk.get(p)?.mtime ?? null)),
  saveFileAs: vi.fn(async (_default: string, content: string) => {
    disk.set('/r/copy.md', { text: content, mtime: 100 });
    return { path: '/r/copy.md', mtime: 100 };
  }),
}));

const { DocumentStore } = await import('./documents.svelte');
const tauri = await import('./tauri');

async function loaded(store: InstanceType<typeof DocumentStore>, path: string) {
  store.ensure(path);
  await vi.waitFor(() => expect(store.docs[path].status).not.toBe('loading'));
  return store.docs[path];
}

beforeEach(() => {
  disk.clear();
  disk.set('/r/a.md', { text: 'alpha', mtime: 1 });
  disk.set('/r/dir/b.md', { text: 'beta', mtime: 1 });
  vi.mocked(tauri.readFileContent).mockClear();
});

describe('DocumentStore', () => {
  it('a file another app handed over to view is read-only, and stays so after Follow (OCU-37)', async () => {
    disk.set('/logs/s.log', { text: 'one\n', mtime: 1, readOnly: true });
    const s = new DocumentStore();
    const d = await loaded(s, '/logs/s.log');
    expect(d.readOnly).toBe('handed');
    s.setText('/logs/s.log', 'edited');
    expect(s.isDirty('/logs/s.log')).toBe(false);
    expect(await s.save('/logs/s.log')).toEqual({ ok: false, error: 'The document is read-only.' });
    expect(s.canFollow('/logs/s.log')).toBe(true);
  });

  it('loads a file once and shares the buffer', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.ensure('/r/a.md');
    expect(tauri.readFileContent).toHaveBeenCalledTimes(1);
    expect(s.isDirty('/r/a.md')).toBe(false);
    s.setText('/r/a.md', 'alpha!');
    expect(s.isDirty('/r/a.md')).toBe(true);
    expect(s.dirtyPaths).toEqual(['/r/a.md']);
    // Typing back to the original text is clean again.
    s.setText('/r/a.md', 'alpha');
    expect(s.isDirty('/r/a.md')).toBe(false);
  });

  it('save writes the buffer and clears dirty; edits during the write stay dirty', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.setText('/r/a.md', 'v2');
    const pending = s.save('/r/a.md');
    s.setText('/r/a.md', 'v3'); // typed while the save is in flight
    expect(await pending).toEqual({ ok: true });
    expect(disk.get('/r/a.md')!.text).toBe('v2');
    expect(s.docs['/r/a.md'].diskText).toBe('v2');
    expect(s.docs['/r/a.md'].mtime).toBe(2);
    expect(s.isDirty('/r/a.md')).toBe(true);
  });

  it('reports a conflict when the file changed on disk, and force overwrites', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    disk.set('/r/a.md', { text: 'changed elsewhere', mtime: 7 });
    s.setText('/r/a.md', 'mine');
    expect(await s.save('/r/a.md')).toEqual({ ok: false, conflict: true });
    expect(disk.get('/r/a.md')!.text).toBe('changed elsewhere');
    expect(await s.save('/r/a.md', { force: true })).toEqual({ ok: true });
    expect(disk.get('/r/a.md')!.text).toBe('mine');
  });

  it('queues overlapping saves of one file instead of reporting a false conflict', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.setText('/r/a.md', 'v2');
    // Auto-save on blur and a close both saving at once.
    const [first, second] = await Promise.all([s.save('/r/a.md'), s.save('/r/a.md')]);
    expect(first).toEqual({ ok: true });
    expect(second).toEqual({ ok: true });
    expect(disk.get('/r/a.md')).toEqual({ text: 'v2', mtime: 2 });
  });

  it('keeps a truncated file read-only', async () => {
    disk.set('/r/big.log', { text: 'head of a big file', mtime: 1, truncated: true });
    const s = new DocumentStore();
    const d = await loaded(s, '/r/big.log');
    expect(d.readOnly).toBe('truncated');
    s.setText('/r/big.log', 'overwritten');
    expect(s.docs['/r/big.log'].text).toBe('head of a big file');
    expect((await s.save('/r/big.log')).ok).toBe(false);
  });

  it('marks an unreadable file as an error, read-only', async () => {
    const s = new DocumentStore();
    const d = await loaded(s, '/r/missing.md');
    expect(d.status).toBe('error');
    expect(d.readOnly).toBe('error');
    expect(s.isDirty('/r/missing.md')).toBe(false);
  });

  it('retain drops closed clean documents but keeps unsaved ones', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    await loaded(s, '/r/dir/b.md');
    s.setText('/r/dir/b.md', 'edited');
    s.retain(new Set());
    expect(s.docs['/r/a.md']).toBeUndefined();
    expect(s.docs['/r/dir/b.md'].text).toBe('edited');
  });

  it('rename follows files and folders, keeping edits', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/dir/b.md');
    s.setText('/r/dir/b.md', 'edited');
    s.rename('/r/dir', '/r/renamed');
    expect(s.docs['/r/dir/b.md']).toBeUndefined();
    expect(s.docs['/r/renamed/b.md'].text).toBe('edited');
    expect(s.docs['/r/renamed/b.md'].path).toBe('/r/renamed/b.md');
  });

  it('saveAs moves the edits to the new file and reverts the original', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.setText('/r/a.md', 'new version');
    expect(await s.saveAs('/r/a.md')).toBe('/r/copy.md');
    expect(s.docs['/r/copy.md'].text).toBe('new version');
    expect(s.isDirty('/r/copy.md')).toBe(false);
    expect(s.isDirty('/r/a.md')).toBe(false);
    expect(s.docs['/r/a.md'].text).toBe('alpha');
  });

  it('picks up a save from elsewhere only when there are no local edits', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    await loaded(s, '/r/dir/b.md');
    s.setText('/r/dir/b.md', 'local edit');
    disk.set('/r/a.md', { text: 'from window 2', mtime: 5 });
    disk.set('/r/dir/b.md', { text: 'from window 2', mtime: 5 });
    s.savedElsewhere('/r/a.md', 5);
    s.savedElsewhere('/r/dir/b.md', 5);
    await vi.waitFor(() => expect(s.docs['/r/a.md'].text).toBe('from window 2'));
    expect(s.docs['/r/dir/b.md'].text).toBe('local edit');
  });

  it('reloads a clean document changed on disk, keeping track of the new mtime', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    disk.set('/r/a.md', { text: 'edited in another app', mtime: 9 });
    await s.checkDisk();
    await vi.waitFor(() => expect(s.docs['/r/a.md'].text).toBe('edited in another app'));
    expect(s.docs['/r/a.md'].mtime).toBe(9);
    expect(s.docs['/r/a.md'].disk).toBe('same');
  });

  it('flags a document with unsaved edits instead of reloading it', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.setText('/r/a.md', 'mine');
    disk.set('/r/a.md', { text: 'theirs', mtime: 9 });
    await s.checkDisk();
    expect(s.docs['/r/a.md'].disk).toBe('changed');
    expect(s.docs['/r/a.md'].text).toBe('mine');
    // Saving still asks…
    expect(await s.save('/r/a.md')).toEqual({ ok: false, conflict: true });
    // …until the user chooses to keep their version.
    s.keepMine('/r/a.md');
    expect(await s.save('/r/a.md')).toEqual({ ok: true });
    expect(disk.get('/r/a.md')!.text).toBe('mine');
    expect(s.docs['/r/a.md'].disk).toBe('same');
  });

  it('flags a deleted file, and saving recreates it even without edits', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    disk.delete('/r/a.md');
    await s.checkDisk();
    expect(s.docs['/r/a.md'].disk).toBe('deleted');
    expect(s.isDirty('/r/a.md')).toBe(false);
    expect(await s.save('/r/a.md')).toEqual({ ok: true });
    expect(disk.get('/r/a.md')!.text).toBe('alpha');
    expect(s.docs['/r/a.md'].disk).toBe('same');
  });

  it('a dismissed deletion stays dismissed, and a later edit still saves', async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    disk.delete('/r/a.md');
    await s.checkDisk();
    s.keepMine('/r/a.md');
    await s.checkDisk();
    expect(s.docs['/r/a.md'].disk).toBe('same');
    s.setText('/r/a.md', 'back again');
    expect(await s.save('/r/a.md')).toEqual({ ok: true });
    expect(disk.get('/r/a.md')!.text).toBe('back again');
  });

  it("doesn't mistake its own save for an outside change", async () => {
    const s = new DocumentStore();
    await loaded(s, '/r/a.md');
    s.setText('/r/a.md', 'v2');
    const saving = s.save('/r/a.md');
    const checking = s.checkDisk();
    await Promise.all([saving, checking]);
    await s.checkDisk();
    expect(s.docs['/r/a.md'].disk).toBe('same');
    expect(s.docs['/r/a.md'].text).toBe('v2');
  });

  it('holds loads until waitFor settles', async () => {
    const s = new DocumentStore();
    let release!: () => void;
    s.waitFor(new Promise<void>((r) => { release = r; }));
    s.ensure('/r/a.md');
    await new Promise((r) => setTimeout(r, 10));
    expect(tauri.readFileContent).not.toHaveBeenCalled();
    release();
    await vi.waitFor(() => expect(s.docs['/r/a.md'].status).toBe('ready'));
  });
});
