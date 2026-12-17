import { describe, it, expect, vi, beforeEach } from 'vitest';

const disk = new Map<string, { text: string; mtime: number }>();

vi.mock('./tauri', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./tauri')>()),
  readFileContent: vi.fn(async (path: string) => {
    const f = disk.get(path)!;
    return { text: f.text, truncated: false, lossy: false, size: f.text.length, mtime: f.mtime };
  }),
  saveFile: vi.fn(async (path: string, content: string) => {
    const mtime = (disk.get(path)?.mtime ?? 0) + 1;
    disk.set(path, { text: content, mtime });
    return { path, mtime };
  }),
  openMainWindow: vi.fn(async () => {}),
  dropTabOutside: vi.fn(async () => 'opened'),
}));

const tauri = await import('./tauri');
const { documents } = await import('./documents.svelte');
const { dialog } = await import('./dialog.svelte');
const { layout } = await import('./layout.svelte');
const { closeTab, confirmDiscard, moveTabToNewWindow, copyTabToNewWindow, dropTabOutsideWindow } = await import('./docActions');

let n = 0;
/** A fresh file and a layout of two panes: [source, preview] and [source]. */
async function setup() {
  const path = `/r/note-${++n}.md`;
  disk.set(path, { text: 'original', mtime: 1 });
  layout.restore({
    activePane: 0,
    panes: [
      { active: 0, tabs: [{ path, mode: 'source' }, { path, mode: 'preview' }] },
      { active: 0, tabs: [{ path, mode: 'source' }] },
    ],
  });
  documents.ensure(path);
  await vi.waitFor(() => expect(documents.docs[path].status).toBe('ready'));
  documents.setText(path, 'edited');
  const [p0, p1] = layout.panes;
  return { path, p0, p1 };
}

/** Wait for the dialog the action under test opens, then answer it. */
async function answer(value: string) {
  await vi.waitFor(() => expect(dialog.current).not.toBeNull());
  dialog.answer(value);
}

beforeEach(() => {
  while (dialog.current) dialog.dismiss();
});

describe('closing tabs with unsaved edits', () => {
  it("doesn't ask while another source tab still shows the file", async () => {
    const { path, p1 } = await setup();
    await closeTab(p1.id, p1.tabs[0].id);
    expect(dialog.current).toBeNull();
    expect(layout.panes).toHaveLength(1);
    expect(documents.docs[path].text).toBe('edited');
  });

  it('asks when the last source tab closes, even with a preview still open', async () => {
    const { path, p0, p1 } = await setup();
    await closeTab(p1.id, p1.tabs[0].id);
    const closing = closeTab(p0.id, p0.tabs[0].id);
    await answer('cancel');
    await closing;
    expect(p0.tabs.map((t) => t.mode)).toEqual(['source', 'preview']);
    expect(documents.isDirty(path)).toBe(true);
  });

  it("Don't Save closes the tab and drops the edits", async () => {
    const { path, p0, p1 } = await setup();
    await closeTab(p1.id, p1.tabs[0].id);
    const closing = closeTab(p0.id, p0.tabs[0].id);
    await answer('discard');
    await closing;
    expect(p0.tabs.map((t) => t.mode)).toEqual(['preview']);
    expect(documents.docs[path].text).toBe('original');
    expect(disk.get(path)!.text).toBe('original');
  });

  it('Save writes the file, then closes', async () => {
    const { path, p0, p1 } = await setup();
    await closeTab(p1.id, p1.tabs[0].id);
    const closing = closeTab(p0.id, p0.tabs[0].id);
    await answer('save');
    await closing;
    expect(disk.get(path)!.text).toBe('edited');
    expect(p0.tabs.map((t) => t.mode)).toEqual(['preview']);
  });

  it('with auto-save on, closing saves without asking', async () => {
    const { path, p0, p1 } = await setup();
    await closeTab(p1.id, p1.tabs[0].id, { autoSave: true });
    await closeTab(p0.id, p0.tabs[0].id, { autoSave: true });
    expect(dialog.current).toBeNull();
    expect(disk.get(path)!.text).toBe('edited');
    expect(p0.tabs.map((t) => t.mode)).toEqual(['preview']);
  });

  it('confirmDiscard covers several documents at once (window close / quit)', async () => {
    const a = await setup();
    const b = await setup();
    const asking = confirmDiscard(documents.dirtyPaths);
    await vi.waitFor(() => expect(dialog.current?.message).toMatch(/Save changes to \d+ documents/));
    dialog.answer('save');
    expect(await asking).toBe(true);
    expect(disk.get(a.path)!.text).toBe('edited');
    expect(disk.get(b.path)!.text).toBe('edited');
  });
});

describe('tabs to another window', () => {
  beforeEach(() => {
    vi.mocked(tauri.openMainWindow).mockClear();
    vi.mocked(tauri.dropTabOutside).mockClear();
  });

  it('Move to New Window asks about unsaved edits; Save and Move saves, opens it there and leaves no closed tab', async () => {
    const { path, p1 } = await setup();
    const closed = layout.closedCount;
    const moving = moveTabToNewWindow(p1.id, p1.tabs[0].id);
    await vi.waitFor(() => expect(dialog.current?.message).toMatch(/before moving it to another window/));
    dialog.answer('save');
    await moving;
    expect(disk.get(path)!.text).toBe('edited');
    expect(tauri.openMainWindow).toHaveBeenCalledWith({ path, mode: 'source' });
    expect(layout.panes).toHaveLength(1);
    expect(layout.closedCount).toBe(closed);
  });

  it('Move to New Window, cancelled: nothing opens and the tab stays', async () => {
    const { p1 } = await setup();
    const moving = moveTabToNewWindow(p1.id, p1.tabs[0].id);
    await answer('cancel');
    await moving;
    expect(tauri.openMainWindow).not.toHaveBeenCalled();
    expect(layout.panes).toHaveLength(2);
  });

  it('Copy to New Window can copy the saved version: the edits stay here, unsaved, and the tab stays', async () => {
    const { path, p1 } = await setup();
    const copying = copyTabToNewWindow(p1.id, p1.tabs[0].id);
    await vi.waitFor(() => expect(dialog.current?.message).toMatch(/before copying it to a new window/));
    dialog.answer('saved');
    await copying;
    expect(tauri.openMainWindow).toHaveBeenCalledWith({ path, mode: 'source' });
    expect(disk.get(path)!.text).toBe('original');
    expect(documents.docs[path].text).toBe('edited');
    expect(layout.panes).toHaveLength(2);
  });

  it('Copy to New Window with auto-save saves without asking', async () => {
    const { path, p1 } = await setup();
    await copyTabToNewWindow(p1.id, p1.tabs[0].id, { autoSave: true });
    expect(dialog.current).toBeNull();
    expect(disk.get(path)!.text).toBe('edited');
    expect(tauri.openMainWindow).toHaveBeenCalledTimes(1);
  });

  it('a tab dropped outside goes to the backend with the drop point, then leaves this window', async () => {
    const { path, p1 } = await setup();
    await dropTabOutsideWindow(p1.id, p1.tabs[0].id, -40, 120, { autoSave: true });
    expect(tauri.dropTabOutside).toHaveBeenCalledWith({ path, mode: 'source' }, -40, 120);
    expect(layout.panes).toHaveLength(1);
  });

  it('a tab dropped outside stays when the backend fails', async () => {
    const { p1 } = await setup();
    vi.mocked(tauri.dropTabOutside).mockRejectedValueOnce('no window');
    await expect(dropTabOutsideWindow(p1.id, p1.tabs[0].id, -40, 120, { autoSave: true })).rejects.toBe('no window');
    expect(layout.panes).toHaveLength(2);
  });

  it('an untitled document has no file to open elsewhere: nothing happens', async () => {
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [{ path: '/r/a.md' }] }] });
    layout.openFile('untitled:1');
    const pane = layout.panes[0];
    const tab = pane.tabs.find((t) => t.path === 'untitled:1')!;
    await moveTabToNewWindow(pane.id, tab.id);
    await copyTabToNewWindow(pane.id, tab.id);
    await dropTabOutsideWindow(pane.id, tab.id, -1, -1);
    expect(tauri.openMainWindow).not.toHaveBeenCalled();
    expect(tauri.dropTabOutside).not.toHaveBeenCalled();
    expect(pane.tabs.some((t) => t.path === 'untitled:1')).toBe(true);
  });
});
