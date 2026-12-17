/**
 * Document actions that may need to ask the user something: saving (the file
 * may have changed on disk) and closing (there may be unsaved edits).
 */
import { documents, isUntitled } from './documents.svelte';
import { dialog } from './dialog.svelte';
import { layout, type Tab } from './layout.svelte';
import { dropTabOutside, openMainWindow } from './tauri';

function baseName(path: string): string {
  return path.split('/').pop() ?? path;
}

/** Save, asking what to do if the file changed on disk. True once saved. */
export async function saveDocument(path: string): Promise<boolean> {
  // An untitled document has no file yet: saving it is choosing one.
  if (isUntitled(path)) return (await saveDocumentAs(path)) !== null;
  const res = await documents.save(path);
  if (res.ok) return true;
  if (res.conflict) {
    const choice = await dialog.choose(
      `“${baseName(path)}” changed on disk since you opened it.`,
      [
        { label: 'Cancel', value: 'cancel', cancel: true },
        { label: 'Reload from Disk', value: 'reload' },
        { label: 'Overwrite', value: 'overwrite', primary: true, danger: true },
      ],
      'Overwrite it with your version, or reload it and lose your edits?',
    );
    if (choice === 'reload') {
      await documents.reload(path);
      return false;
    }
    if (choice !== 'overwrite') return false;
    const forced = await documents.save(path, { force: true });
    if (forced.ok) return true;
    if (!forced.conflict) await dialog.alert(`Could not save “${baseName(path)}”.`, forced.error);
    return false;
  }
  await dialog.alert(`Could not save “${baseName(path)}”.`, res.error);
  return false;
}

/** Save As through the native dialog. Returns the new path, or null. */
export async function saveDocumentAs(path: string): Promise<string | null> {
  try {
    const saved = await documents.saveAs(path);
    // Every tab on the untitled document now shows the file.
    if (saved && isUntitled(path)) layout.renamePath(path, saved);
    return saved;
  } catch (e) {
    await dialog.alert(`Could not save “${baseName(path)}”.`, String(e));
    return null;
  }
}

export interface CloseOptions {
  /**
   * The "auto-save on focus loss" setting. When on, closing saves silently,
   * just as leaving the editor does (clicking a tab's × already blurs the
   * editor and so saves before the click lands); a dialog appears only if a
   * save fails. When off, closing asks.
   */
  autoSave?: boolean;
}

/**
 * Before documents lose their last editable view: save or ask about the ones
 * with unsaved edits. Resolves false if the close should not go ahead.
 */
export async function confirmDiscard(paths: Iterable<string>, { autoSave = false }: CloseOptions = {}): Promise<boolean> {
  const dirty = [...new Set(paths)].filter((p) => documents.isDirty(p));
  if (!dirty.length) return true;
  // Auto-save can't name a file for an untitled document: ask about those.
  if (autoSave && dirty.every((p) => !isUntitled(p))) {
    for (const p of dirty) {
      if (!(await saveDocument(p))) return false;
    }
    return true;
  }
  const one = dirty.length === 1;
  const choice = await dialog.choose(
    one ? `Save changes to “${baseName(dirty[0])}”?` : `Save changes to ${dirty.length} documents?`,
    [
      { label: 'Cancel', value: 'cancel', cancel: true },
      { label: 'Don’t Save', value: 'discard', danger: true },
      { label: one ? 'Save' : 'Save All', value: 'save', primary: true },
    ],
    (one ? '' : dirty.map(baseName).join('\n') + '\n\n') + 'Your changes will be lost if you don’t save them.',
  );
  if (choice === 'discard') {
    dirty.forEach((p) => documents.revert(p));
    return true;
  }
  if (choice !== 'save') return false;
  for (const p of dirty) {
    if (!(await saveDocument(p))) return false;
  }
  return true;
}

/**
 * Files left with no source tab once `closing` are gone. A preview tab doesn't
 * count: it can't save, so closing the last source tab is the last chance.
 */
function orphanedBy(closing: Tab[]): string[] {
  const ids = new Set(closing.map((t) => t.id));
  const stillOpen = new Set<string>();
  for (const pane of layout.panes) {
    for (const t of pane.tabs) {
      if (!ids.has(t.id) && t.mode === 'source') stillOpen.add(t.path);
    }
  }
  return closing.filter((t) => t.mode === 'source' && !stillOpen.has(t.path)).map((t) => t.path);
}

/** Close a tab, first offering to save its unsaved edits if it's the last view of them. */
export async function closeTab(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (!tab) return;
  if (!(await confirmDiscard(orphanedBy([tab]), opts))) return;
  layout.closeTab(paneId, tabId);
}

/** Close several tabs of one pane, first saving or asking about what would be lost. */
export async function closeTabs(paneId: string, tabIds: string[], opts: CloseOptions = {}): Promise<void> {
  const pane = layout.paneById(paneId);
  if (!pane) return;
  const ids = new Set(tabIds);
  const closing = pane.tabs.filter((t) => ids.has(t.id));
  if (!closing.length) return;
  if (!(await confirmDiscard(orphanedBy(closing), opts))) return;
  layout.closeTabs(paneId, closing.map((t) => t.id));
}

/** A tab with a file behind it: an untitled document or a tool has none to open elsewhere. */
function onDisk(path: string): boolean {
  return !path.startsWith('untitled:') && !path.startsWith('kairo:');
}

/**
 * Windows don't share buffers: another window opens the file as it is on disk.
 * Before a tab with unsaved edits goes there, save them (asking first, unless
 * auto-save is on). True when the tab may go.
 */
async function savedForAnotherWindow(path: string, opts: CloseOptions): Promise<boolean> {
  if (!documents.isDirty(path)) return true;
  if (!opts.autoSave) {
    const choice = await dialog.choose(
      `Save “${baseName(path)}” before moving it to another window?`,
      [
        { label: 'Cancel', value: 'cancel', cancel: true },
        { label: 'Save and Move', value: 'save', primary: true },
      ],
      'The other window opens the file as it is on disk.',
    );
    if (choice !== 'save') return false;
  }
  return saveDocument(path);
}

/** Move a tab into a new window: it leaves this one (not as a closed tab). */
export async function moveTabToNewWindow(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (!tab || !onDisk(tab.path)) return;
  if (!(await savedForAnotherWindow(tab.path, opts))) return;
  await openMainWindow({ path: tab.path, mode: tab.mode });
  layout.detachTab(paneId, tabId);
}

/**
 * Open the same document in a new window; the tab stays here. With unsaved
 * edits, the new window would show the file without them: save first, or copy
 * the saved version and keep the edits here.
 */
export async function copyTabToNewWindow(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (!tab || !onDisk(tab.path)) return;
  if (documents.isDirty(tab.path)) {
    const choice = opts.autoSave ? 'save' : await dialog.choose(
      `Save “${baseName(tab.path)}” before copying it to a new window?`,
      [
        { label: 'Cancel', value: 'cancel', cancel: true },
        { label: 'Copy Saved Version', value: 'saved' },
        { label: 'Save and Copy', value: 'save', primary: true },
      ],
      'The new window opens the file as it is on disk; your edits stay here.',
    );
    if (choice !== 'save' && choice !== 'saved') return;
    if (choice === 'save' && !(await saveDocument(tab.path))) return;
  }
  await openMainWindow({ path: tab.path, mode: tab.mode });
}

/**
 * A tab dragged out of this window and let go at the client point (x, y): the
 * backend moves it into the window under that point, or opens a new window
 * there. The tab leaves this window only once that has happened.
 */
export async function dropTabOutsideWindow(paneId: string, tabId: string, x: number, y: number, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (!tab || !onDisk(tab.path)) return;
  if (!(await savedForAnotherWindow(tab.path, opts))) return;
  await dropTabOutside({ path: tab.path, mode: tab.mode }, x, y);
  layout.detachTab(paneId, tabId);
}

/** Close every tab under `path` (a removed folder), offering to save first. */
export async function closePathGuarded(path: string, isDir: boolean, opts: CloseOptions = {}): Promise<boolean> {
  const prefix = path + '/';
  const closing = layout.panes.flatMap((p) =>
    p.tabs.filter((t) => t.path === path || (isDir && t.path.startsWith(prefix))),
  );
  if (!(await confirmDiscard(orphanedBy(closing), opts))) return false;
  layout.closePath(path, isDir);
  return true;
}
