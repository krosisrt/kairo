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
const { answerQuit, closeTab, closeTabs, confirmClose, confirmDiscard, moveTabToNewWindow, copyTabToNewWindow, dropTabOutsideWindow, saveOnLeave, saveOnTimer } = await import('./docActions');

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

describe('auto-save when a document is left', () => {
  it('saves it', async () => {
    const { path } = await setup();
    await saveOnLeave(path);
    expect(disk.get(path)!.text).toBe('edited');
    expect(documents.isDirty(path)).toBe(false);
  });

  it('asks once about a file changed on disk, however often it is left', async () => {
    const { path } = await setup();
    vi.mocked(tauri.saveFile).mockRejectedValueOnce({ kind: 'conflict' });
    const both = [saveOnLeave(path), saveOnLeave(path)];
    await answer('cancel');
    await Promise.all(both);
    expect(dialog.current).toBeNull();
    expect(documents.isDirty(path)).toBe(true);
    documents.revert(path);
  });
});

describe('auto-save every so many minutes', () => {
  it('saves what has edits', async () => {
    const { path } = await setup();
    await saveOnTimer();
    expect(disk.get(path)!.text).toBe('edited');
    expect(documents.isDirty(path)).toBe(false);
  });

  it('leaves a file changed on disk alone, known or not, and asks nothing', async () => {
    const { path } = await setup();
    disk.set(path, { text: 'elsewhere', mtime: 9 });
    vi.mocked(tauri.saveFile).mockRejectedValueOnce({ kind: 'conflict' });
    await saveOnTimer();
    expect(disk.get(path)!.text).toBe('elsewhere');
    documents.docs[path].disk = 'changed';
    await saveOnTimer();
    documents.docs[path].disk = 'deleted';
    await saveOnTimer();
    expect(disk.get(path)!.text).toBe('elsewhere');
    expect(documents.isDirty(path)).toBe(true);
    expect(dialog.current).toBeNull();
    documents.revert(path);
  });

  it('leaves a document without a name, and edits brought back after a crash', async () => {
    const { path } = await setup();
    documents.docs[path].restored = true;
    const untitled = documents.createUntitled('Untitled', 'text', { note: 'n', dir: null });
    await saveOnTimer();
    expect(disk.get(path)!.text).toBe('original');
    expect(documents.isDirty(untitled)).toBe(true);
    expect(dialog.current).toBeNull();
    documents.revert(path);
    documents.revert(untitled);
  });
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

describe('the one question before quitting or closing the window', () => {
  const ask = (over = {}) => ({ files: [], terminals: [], changes: [], transfers: [], restart: false, answer: null, ...over });
  const asked = async () => {
    await vi.waitFor(() => expect(dialog.current).not.toBeNull());
    return [dialog.current!.message, dialog.current!.detail];
  };
  beforeEach(() => { for (const p of documents.dirtyPaths) documents.revert(p); });

  it('nothing to lose, or one terminal: goes without asking', async () => {
    expect(await answerQuit(ask({ terminals: ['zsh'] }))).toBe('save');
    expect(await confirmClose({ terminals: ['zsh'], changes: [], transfers: [] })).toBe(true);
    expect(dialog.current).toBeNull();
  });

  it('several terminals ask, in the words of what happens', async () => {
    for (const [going, message] of [
      [() => answerQuit(ask({ terminals: ['web1', 'zsh'] })), 'Quit Kairo and its 2 terminals?'],
      [() => answerQuit(ask({ terminals: ['web1', 'zsh'], restart: true })), 'Restart Kairo and its 2 terminals?'],
      [() => confirmClose({ terminals: ['web1', 'zsh'], changes: [], transfers: [] }), 'Close this window and its 2 terminals?'],
    ] as const) {
      const p = going();
      expect(await asked()).toEqual([message, 'web1, zsh']);
      dialog.dismiss();
      expect(await p).toBeFalsy();
    }
  });

  it('a change that waits for Commit asks, with what else ends', async () => {
    const p = answerQuit(ask({ terminals: ['zsh'], changes: ['shop'] }));
    expect(await asked()).toEqual(['Quit Kairo without Commit?', 'A change that waits for Commit is rolled back: shop.\n\nQuitting also ends a terminal: zsh.']);
    dialog.dismiss();
    expect(await p).toBeNull();
    const q = confirmClose({ terminals: [], changes: ['shop'], transfers: [] });
    expect(await asked()).toEqual(['Close this window without Commit?', 'A change that waits for Commit is rolled back: shop.']);
    dialog.answer('ok');
    expect(await q).toBe(true);
  });

  it('a transfer under way asks, with what else ends (fault 37)', async () => {
    const p = answerQuit(ask({ terminals: ['zsh'], transfers: ['big.bin to web1'] }));
    expect(await asked()).toEqual(['Quit Kairo and stop a transfer?', 'Quitting stops a transfer: big.bin to web1.\n\nQuitting also ends a terminal: zsh.']);
    dialog.dismiss();
    expect(await p).toBeNull();
    const q = confirmClose({ terminals: [], changes: [], transfers: ['a to web1', 'b from nas'] });
    expect(await asked()).toEqual(['Close this window and stop 2 transfers?', 'Closing the window stops 2 transfers: a to web1, b from nas.']);
    dialog.answer('ok');
    expect(await q).toBe(true);
  });

  it('files of every window and the terminals: one question', async () => {
    const { path } = await setup();
    const p = answerQuit(ask({ files: ['a.md', 'b.md'], terminals: ['web1'] }));
    const [message, detail] = await asked();
    expect(message).toBe('Save changes to 2 documents?');
    expect(detail).toBe('a.md\nb.md\n\nYour changes will be lost if you don’t save them.\n\nQuitting also ends a terminal: web1.');
    dialog.answer('discard');
    expect(await p).toBe('discard');
    expect(dialog.current).toBeNull();
    expect(documents.isDirty(path)).toBe(false);
    expect(disk.get(path)!.text).toBe('original');
  });

  it('answered in another window: does the same here, without asking', async () => {
    const { path } = await setup();
    expect(await answerQuit(ask({ files: ['x.md'], answer: 'save' }))).toBe('save');
    expect(disk.get(path)!.text).toBe('edited');
  });

  it('auto-save: a Don’t Save given for another window’s untitled document leaves the edits here saved', async () => {
    const { path } = await setup();
    expect(await answerQuit(ask({ files: ['Untitled'], answer: 'discard' }), { autoSave: true })).toBe('discard');
    expect(disk.get(path)!.text).toBe('edited');
  });

  it('edits the backend has not heard of yet are asked about', async () => {
    const { path } = await setup();
    const p = answerQuit(ask());
    expect((await asked())[0]).toBe(`Save changes to “${path.split('/').pop()}”?`);
    dialog.dismiss();
    expect(await p).toBeNull();
    expect(documents.isDirty(path)).toBe(true);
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
    expect(tauri.openMainWindow).toHaveBeenCalledWith({ kind: 'file', path, mode: 'source' });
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
    expect(tauri.openMainWindow).toHaveBeenCalledWith({ kind: 'file', path, mode: 'source' });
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
    expect(tauri.dropTabOutside).toHaveBeenCalledWith({ kind: 'file', path, mode: 'source' }, -40, 120);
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

  it('a terminal that is not connected opens there and leaves; a host’s files stay; a copy leaves the tab', async () => {
    layout.restore({ activePane: 0, panes: [{ active: 0, tabs: [{ path: '/r/a.md' }] }] });
    const [ssh, files] = [{ kind: 'ssh', target: 'me@lab:22', title: 'lab (2)' }, { kind: 'files', target: 'lab', title: 'lab · Files' }] as const;
    const at = layout.activePaneId;
    const [a, b] = [layout.openSession({ ...ssh }), layout.openSession({ ...files })];
    await copyTabToNewWindow(at, a);
    expect(tauri.openMainWindow).toHaveBeenLastCalledWith({ kind: 'session', session: { ...ssh, title: 'lab' } });
    await moveTabToNewWindow(at, a);
    expect(tauri.openMainWindow).toHaveBeenLastCalledWith({ kind: 'session', session: ssh });
    await dropTabOutsideWindow(at, b, -1, -1);
    expect(tauri.dropTabOutside).not.toHaveBeenCalled();
    expect(layout.sessionTabs.map((t) => t.id)).toEqual([b]);
  });
});

describe('closing a database tab with a change that waits for Commit (fault 3)', () => {
  const open = async () => {
    const { tabs } = await import('$sessions/tabs.svelte');
    const { createPanes } = await import('@krosis/theme-kit');
    layout.m = createPanes();
    tabs.sync();
    for (const name of ['shop', 'stock']) tabs.open('database', name, name).db = { state: 'open', result: null, about: null, waiting: name === 'shop' };
    return layout.panes[0];
  };
  const asked = async () => {
    await vi.waitFor(() => expect(dialog.current).not.toBeNull());
    return [dialog.current!.message, dialog.current!.detail];
  };

  it('asks, and Cancel keeps it', async () => {
    const p = await open();
    const closing = closeTab(p.id, p.tabs[0].id);
    expect(await asked()).toEqual(['Close “shop” without Commit?', 'A change that waits for Commit is rolled back.']);
    dialog.dismiss();
    await closing;
    expect(p.tabs).toHaveLength(2);
    const again = closeTab(p.id, p.tabs[0].id);
    await answer('ok');
    await again;
    expect(p.tabs.map((t) => t.session?.title)).toEqual(['stock']);
    await closeTab(p.id, p.tabs[0].id); // nothing waits in this one
    expect(dialog.current).toBeNull();
  });

  it('several tabs: the question names those that wait', async () => {
    const p = await open();
    const closing = closeTabs(p.id, p.tabs.map((t) => t.id));
    expect(await asked()).toEqual(['Close 2 tabs without Commit?', 'A change that waits for Commit is rolled back: shop.']);
    dialog.dismiss();
    await closing;
    expect(p.tabs).toHaveLength(2);
  });
});
