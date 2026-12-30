/**
 * Document actions that may need to ask the user something: saving (the file
 * may have changed on disk) and closing (there may be unsaved edits).
 */
import { documents, isUntitled } from './documents.svelte';
import { dialog } from './dialog.svelte';
import { isFileTab, layout, type Tab } from './layout.svelte';
import { dropTabOutside, type HandedTab, openMainWindow, type QuitAnswer, type QuitAsk, type WindowWork } from './tauri';
import { againTitle } from '$sessions/tabInfo';
import { sessions as sessionLayer } from '$sessions/bridge.svelte';
import { hasSession, tabs as sessions } from '$sessions/tabs.svelte';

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

const leaving = new Set<string>();

/**
 * "Auto-save on focus loss": the document is left, for another place in the window or another tab.
 * Both can be said of one step, so that a file is asked about once at a time.
 */
export async function saveOnLeave(path: string): Promise<void> {
  // An untitled document has no file to save to without asking.
  if (isUntitled(path) || leaving.has(path) || !documents.isDirty(path) || documents.docs[path].readOnly) return;
  leaving.add(path);
  try {
    await saveDocument(path);
  } finally {
    leaving.delete(path);
  }
}

/**
 * "Auto-save every …": saves what has edits, and never asks or interrupts. Left alone, still marked
 * unsaved: a document without a name, a file changed or deleted on disk, edits a backup brought back
 * (the notice above them asks), and a file that cannot be written: ⌘S says why.
 */
export async function saveOnTimer(): Promise<void> {
  for (const path of documents.dirtyPaths) {
    const d = documents.docs[path];
    if (isUntitled(path) || !d || d.disk !== 'same' || d.restored) continue;
    await documents.save(path);
  }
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

/** Unsaved, and to be asked about: auto-save takes the others along, but can't name a file for an untitled one. */
const mustAsk = (dirty: string[], autoSave: boolean) => dirty.length > 0 && (!autoSave || dirty.some(isUntitled));

/** Names of this window's documents that closing it asks about. */
export function unsavedNames({ autoSave = false }: CloseOptions = {}): string[] {
  const dirty = documents.dirtyPaths;
  return mustAsk(dirty, autoSave) ? dirty.map(baseName) : [];
}

/** What to do with these unsaved documents; null: nothing, stay. `more` is said under it. */
async function askSave(names: string[], more = ''): Promise<QuitAnswer | null> {
  const one = names.length === 1;
  const choice = await dialog.choose(
    one ? `Save changes to “${names[0]}”?` : `Save changes to ${names.length} documents?`,
    [
      { label: 'Cancel', value: 'cancel', cancel: true },
      { label: 'Don’t Save', value: 'discard', danger: true },
      { label: one ? 'Save' : 'Save All', value: 'save', primary: true },
    ],
    (one ? '' : names.join('\n') + '\n\n') + 'Your changes will be lost if you don’t save them.' + more,
  );
  return choice === 'save' || choice === 'discard' ? choice : null;
}

/** Save or give up the edits. False: one could not be saved, or its question was cancelled. */
async function settle(dirty: string[], answer: QuitAnswer, autoSave: boolean): Promise<boolean> {
  if (answer === 'discard' && mustAsk(dirty, autoSave)) {
    dirty.forEach((p) => documents.revert(p));
    return true;
  }
  for (const p of dirty) {
    if (!(await saveDocument(p))) return false;
  }
  return true;
}

/**
 * Before documents lose their last editable view: save or ask about the ones
 * with unsaved edits. Resolves false if the close should not go ahead.
 */
export async function confirmDiscard(paths: Iterable<string>, { autoSave = false }: CloseOptions = {}): Promise<boolean> {
  documents.settleTyped();
  const dirty = [...new Set(paths)].filter((p) => documents.isDirty(p));
  const answer = mustAsk(dirty, autoSave) ? await askSave(dirty.map(baseName)) : 'save';
  return !!answer && settle(dirty, answer, autoSave);
}

const LEAVING = {
  quit: { ask: 'Quit Kairo', also: 'Quitting', ok: 'Quit' },
  restart: { ask: 'Restart Kairo', also: 'Restarting', ok: 'Restart' },
  window: { ask: 'Close this window', also: 'Closing the window', ok: 'Close' },
};

const ROLLED_BACK = 'A change that waits for Commit is rolled back';

/**
 * The one question before a window or the app goes: about unsaved documents, with the terminals that
 * end named under it, or about the terminals alone. One terminal closes as asked; several ask (owner,
 * 2026-11-30, SKEIN-9), and so do a change in a database that waits for Commit and a transfer under way.
 */
async function askLeaving(how: keyof typeof LEAVING, { files, terminals, changes, transfers }: WindowWork & Pick<QuitAsk, 'transfers'>): Promise<QuitAnswer | null> {
  const w = LEAVING[how];
  const n = terminals.length;
  const list = terminals.join(', ');
  const ends = n ? `${w.also} also ends ${n === 1 ? 'a terminal' : `${n} terminals`}: ${list}.` : '';
  const waits = changes.length ? `${ROLLED_BACK}: ${changes.join(', ')}.` : '';
  const moving = transfers.length === 1 ? 'a transfer' : `${transfers.length} transfers`;
  const stops = transfers.length ? `${w.also} stops ${moving}: ${transfers.join(', ')}.` : '';
  const more = [waits, stops, ends].filter(Boolean);
  if (files.length) return askSave(files, more.map((t) => `\n\n${t}`).join(''));
  if (waits || stops) return (await dialog.confirm(waits ? `${w.ask} without Commit?` : `${w.ask} and stop ${moving}?`, { okLabel: w.ok, danger: true, detail: more.join('\n\n') })) ? 'save' : null;
  if (n < 2) return 'save';
  return (await dialog.confirm(`${w.ask} and its ${n} terminals?`, { okLabel: w.ok, danger: true, detail: list })) ? 'save' : null;
}

/** Before this window closes. False: it stays. */
export async function confirmClose(work: Omit<WindowWork, 'files'> & Pick<QuitAsk, 'transfers'>, opts: CloseOptions = {}): Promise<boolean> {
  const answer = await askLeaving('window', { files: unsavedNames(opts), ...work });
  return !!answer && settle(documents.dirtyPaths, answer, !!opts.autoSave);
}

/** Quit, or the restart into an update, has come to this window: the answer it goes by, or null to stay. */
export async function answerQuit(ask: QuitAsk, opts: CloseOptions = {}): Promise<QuitAnswer | null> {
  // The backend knows of this window's edits a moment later than the window does.
  const files = ask.files.length ? ask.files : unsavedNames(opts);
  const answer = ask.answer ?? (await askLeaving(ask.restart ? 'restart' : 'quit', { ...ask, files }));
  return answer && (await settle(documents.dirtyPaths, answer, !!opts.autoSave)) ? answer : null;
}

/**
 * Files left with no source tab once `closing` are gone. A preview tab doesn't
 * count: it can't save, so closing the last source tab is the last chance.
 */
function orphanedBy(closing: Tab[]): string[] {
  const ids = new Set(closing.map((t) => t.id));
  const stillOpen = new Set<string>();
  for (const t of layout.fileTabs) {
    if (!ids.has(t.id) && t.mode === 'source') stillOpen.add(t.path);
  }
  return closing.filter((t) => isFileTab(t) && t.mode === 'source' && !stillOpen.has(t.path)).map((t) => t.path);
}

/**
 * Before session tabs close: a change that waits for Commit asks. One terminal closes as asked;
 * several connected ones at once ask (owner, 2026-11-30, SKEIN-9).
 */
async function confirmSessions(closing: Tab[]): Promise<boolean> {
  const ids = closing.map((t) => t.id);
  const waiting = sessions.tabs.filter((t) => ids.includes(t.id) && t.db?.waiting).map((t) => t.title);
  const live = sessions.live(ids).map((t) => t.title);
  const ask = (message: string, detail: string) => dialog.confirm(message, { okLabel: 'Close', danger: true, detail });
  if (waiting.length) {
    if (closing.length === 1) return ask(`Close “${waiting[0]}” without Commit?`, `${ROLLED_BACK}.`);
    const ends = live.length ? `\n\nIt also ends ${live.length === 1 ? 'a terminal' : `${live.length} terminals`}: ${live.join(', ')}.` : '';
    return ask(`Close ${closing.length} tabs without Commit?`, `${ROLLED_BACK}: ${waiting.join(', ')}.${ends}`);
  }
  return live.length < 2 || ask(`Close ${live.length} terminals?`, live.join(', '));
}

/** Close a tab, first offering to save its unsaved edits if it's the last view of them. */
export async function closeTab(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (!tab) return;
  if (!(await confirmSessions([tab]))) return;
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
  if (!(await confirmSessions(closing))) return;
  if (!(await confirmDiscard(orphanedBy(closing), opts))) return;
  layout.closeTabs(paneId, closing.map((t) => t.id));
}

/** A tab with a file behind it: an untitled document, a tool or a session has none to open elsewhere. */
function onDisk({ path, session }: Tab): boolean {
  return !session && !path.startsWith('untitled:') && !path.startsWith('kairo:');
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

/** A terminal can go to another window; a host's files, a query and a replay stay in theirs. */
export const canLeave = (tab: Tab): boolean => (tab.session ? hasSession(tab.session.kind) : onDisk(tab));

/**
 * A terminal goes to another window, through `send`. Connected, it goes on there with its screen
 * (`handOver` in sessions/Sessions.svelte); not connected, its tab opens there.
 */
async function moveSession(tab: Tab, send: (t: HandedTab) => Promise<unknown>): Promise<void> {
  if (!tab.session || !canLeave(tab)) return;
  const state = sessions.byId(tab.id)?.state;
  if (state === 'starting') throw 'It is still connecting.';
  if (state === 'running') return sessionLayer.ui?.handOver(tab.id, send);
  await send({ kind: 'session', session: tab.session });
  layout.detachTab('', tab.id);
}

/** Move a tab into a new window: it leaves this one (not as a closed tab). */
export async function moveTabToNewWindow(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (tab?.session) return moveSession(tab, openMainWindow);
  if (!tab || !onDisk(tab)) return;
  if (!(await savedForAnotherWindow(tab.path, opts))) return;
  await openMainWindow({ kind: 'file', path: tab.path, mode: tab.mode });
  layout.detachTab(paneId, tabId);
}

/**
 * Open the same document in a new window; the tab stays here. With unsaved
 * edits, the new window would show the file without them: save first, or copy
 * the saved version and keep the edits here.
 */
export async function copyTabToNewWindow(paneId: string, tabId: string, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (tab?.session) return openMainWindow({ kind: 'session', session: { ...tab.session, title: againTitle(tab.session) } });
  if (!tab || !onDisk(tab)) return;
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
  await openMainWindow({ kind: 'file', path: tab.path, mode: tab.mode });
}

/**
 * A tab dragged out of this window and let go at the client point (x, y): the
 * backend moves it into the window under that point, or opens a new window
 * there. The tab leaves this window only once that has happened.
 */
export async function dropTabOutsideWindow(paneId: string, tabId: string, x: number, y: number, opts: CloseOptions = {}): Promise<void> {
  const tab = layout.paneById(paneId)?.tabs.find((t) => t.id === tabId);
  if (tab?.session) return moveSession(tab, (t) => dropTabOutside(t, x, y));
  if (!tab || !onDisk(tab)) return;
  if (!(await savedForAnotherWindow(tab.path, opts))) return;
  await dropTabOutside({ kind: 'file', path: tab.path, mode: tab.mode }, x, y);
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
