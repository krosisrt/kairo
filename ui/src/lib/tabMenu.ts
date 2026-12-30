/**
 * The context menu of a document tab: right-click a tab, or a row of the
 * column's open-documents dropdown (right-click, or its ⋯ button).
 */
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager';
import { showContextMenu, type MenuEntry } from './contextMenu';
import { REVEAL, keysOf } from './shortcuts';
import { isFileTab, layout, type Pane, type Tab } from './layout.svelte';
import { sessions } from '$sessions/bridge.svelte';
import { documents } from './documents.svelte';
import { dialog } from './dialog.svelte';
import { canLeave, closeTab, closeTabs, copyTabToNewWindow, moveTabToNewWindow, saveDocument, saveDocumentAs } from './docActions';
import { revealInFinder, openWithDefaultApp } from './tauri';
import type { CompareSource } from './compare';
import { labelsEntry } from './labelMenus';
import { canPreview, editsInPreview, isWorkbook } from './preview';

/** What the menu needs from the app around it. Set once by App. */
export interface TabMenuHooks {
  /** Indexed folders, for Copy Relative Path. */
  roots(): string[];
  /** Show the file in the sidebar tree. */
  revealInSidebar(path: string): void;
  /** Ask for a new name and rename the file, as the sidebar does. */
  rename(path: string): void;
  /** Open the compare view. */
  compare(a: CompareSource, b: CompareSource): void;
  /** The "auto-save on focus loss" setting: closes save instead of asking. */
  autoSave(): boolean;
  /** Report a failure in the status bar. */
  report(message: string): void;
}

let hooks: TabMenuHooks | null = null;

export function configureTabMenu(h: TabMenuHooks): void {
  hooks = h;
}

function baseName(path: string): string {
  return path.split('/').pop() ?? path;
}

function parentName(path: string): string {
  const parts = path.split('/');
  parts.pop();
  return parts.pop() ?? '';
}

function relativePath(path: string, roots: string[]): string | null {
  // The deepest indexed folder holding the file.
  const root = roots
    .filter((r) => path.startsWith(r + '/'))
    .sort((x, y) => y.length - x.length)[0];
  return root ? path.slice(root.length + 1) : null;
}

const ids = (tabs: Tab[]) => tabs.map((t) => t.id);

const unpinned = (list: Tab[]) => list.filter((t) => !t.pinned);

/** Move to Pane ▸, for any tab. */
function moveToPane(pane: Pane, tabId: string): MenuEntry {
  const paneId = pane.id;
  return {
    label: 'Move to Pane',
    submenu: [
      // The panes in reading order, as ⌃⌘1–4 counts them.
      ...layout.panes.map((p, i) => ({
        label: `Pane ${i + 1}`,
        enabled: p.id !== paneId,
        action: () => layout.moveTab(paneId, tabId, p.id),
      })),
      'separator',
      // Moving a pane's only tab into a new pane beside it changes nothing.
      {
        label: 'New Pane on the Right',
        enabled: pane.tabs.length > 1 && layout.canSplit(paneId, 'right', tabId),
        action: () => layout.moveTabToNewPane(paneId, tabId, 'right'),
      },
      {
        label: 'New Pane Below',
        enabled: pane.tabs.length > 1 && layout.canSplit(paneId, 'down', tabId),
        action: () => layout.moveTabToNewPane(paneId, tabId, 'down'),
      },
    ],
  };
}

/** The end of every tab's menu: Pin, the closes, Reopen. Bulk closes leave pinned tabs alone. */
function pinAndClose(h: TabMenuHooks, pane: Pane, tab: Tab): MenuEntry[] {
  const [paneId, tabId] = [pane.id, tab.id];
  const opts = () => ({ autoSave: h.autoSave() });
  const idx = pane.tabs.indexOf(tab);
  const others = unpinned(pane.tabs.filter((t) => t.id !== tabId));
  const toRight = unpinned(pane.tabs.slice(idx + 1));
  const toLeft = unpinned(pane.tabs.slice(0, idx));
  const saved = unpinned(pane.tabs.filter((t) => isFileTab(t) && !documents.isDirty(t.path)));
  const all = unpinned(pane.tabs);
  return [
    {
      label: tab.pinned ? 'Unpin Tab' : 'Pin Tab',
      action: () => layout.setPinned(paneId, tabId, !tab.pinned),
    },
    'separator',
    { label: 'Close', accelerator: keysOf('closeTab'), action: () => void closeTab(paneId, tabId, opts()) },
    { label: 'Close Others', enabled: others.length > 0, action: () => void closeTabs(paneId, ids(others), opts()) },
    { label: 'Close Tabs to the Right', enabled: toRight.length > 0, action: () => void closeTabs(paneId, ids(toRight), opts()) },
    { label: 'Close Tabs to the Left', enabled: toLeft.length > 0, action: () => void closeTabs(paneId, ids(toLeft), opts()) },
    { label: 'Close Saved', enabled: saved.length > 0, action: () => void closeTabs(paneId, ids(saved), opts()) },
    { label: 'Close All', enabled: all.length > 0, action: () => void closeTabs(paneId, ids(all), opts()) },
    'separator',
    {
      label: 'Reopen Closed Tab',
      accelerator: keysOf('reopenClosed'),
      enabled: layout.closedCount > 0,
      action: () => layout.reopenClosed(),
    },
  ];
}

/** A session's tab, or a right-click in its terminal: what is the session's first (Copy, Paste, its folder). */
async function showSessionMenu(h: TabMenuHooks, pane: Pane, tab: Tab, at?: { x: number; y: number }): Promise<void> {
  const entries = (await sessions.ui?.menuEntries(tab.id, at)) ?? [];
  // A SQLite file opened by itself.
  const file = tab.session?.file;
  const fail = (what: string) => (e: unknown) => h.report(`${what} failed: ${e}`);
  const ofFile: MenuEntry[] = file ? [
    { label: 'Copy Path', action: () => writeText(file).catch(fail('Copy')) },
    { label: REVEAL, action: () => revealInFinder(file).catch(fail(REVEAL)) },
    { label: 'Reveal in Sidebar', action: () => { layout.selectTab(pane.id, tab.id); h.revealInSidebar(file); } },
  ] : [];
  await showContextMenu([
    ...entries,
    ...ofFile,
    'separator',
    {
      label: 'Open Again in New Pane',
      enabled: layout.canSplit(pane.id, 'right'),
      action: () => layout.duplicateToNewPane(pane.id, tab.id),
    },
    { label: 'Split with…', action: () => { layout.selectTab(pane.id, tab.id); sessions.ui?.run('splitWith'); } },
    moveToPane(pane, tab.id),
    {
      label: 'Move to New Window',
      enabled: canLeave(tab),
      action: () => moveTabToNewWindow(pane.id, tab.id).catch((e) => h.report(`Move to New Window failed: ${e}`)),
    },
    {
      label: 'Copy to New Window',
      enabled: tab.session?.kind !== 'replay',
      action: () => copyTabToNewWindow(pane.id, tab.id).catch((e) => h.report(`Copy to New Window failed: ${e}`)),
    },
    'separator',
    ...pinAndClose(h, pane, tab),
  ], at);
}

/** Open the menu for one tab, at a point in the window or at the pointer. */
export async function openTabMenu(paneId: string, tabId: string, at?: { x: number; y: number }): Promise<void> {
  const h = hooks;
  const pane = layout.paneById(paneId);
  const tab = pane?.tabs.find((t) => t.id === tabId);
  if (!h || !pane || !tab) return;
  if (!isFileTab(tab)) return showSessionMenu(h, pane, tab, at);

  const path = tab.path;
  const name = baseName(path);
  const doc = documents.docs[path];
  const isSource = tab.mode === 'source';
  const dirty = documents.isDirty(path);
  const editable = doc?.status === 'ready' && !doc.readOnly;
  /** A table is edited in its preview too. */
  const saves = (isSource || editsInPreview(path)) && editable;
  const rel = relativePath(path, h.roots());
  // An untitled document has no file: nothing to copy the path of, reveal or revert to.
  const onDisk = !path.startsWith('untitled:') && !path.startsWith('kairo:');
  const opts = () => ({ autoSave: h.autoSave() });
  const fail = (what: string) => (e: unknown) => h.report(`${what} failed: ${e}`);
  const copy = (text: string) => writeText(text).catch(fail('Copy'));

  // Other open documents to compare with (each file once, wherever it is open).
  const otherPaths = [...new Set(layout.fileTabs.map((t) => t.path))].filter((p) => p !== path && !isWorkbook(p));
  const sameName = (p: string) => otherPaths.filter((q) => baseName(q) === baseName(p)).length > 1 || baseName(p) === name;

  const entries: MenuEntry[] = [
    {
      label: 'Save',
      accelerator: keysOf('save'),
      enabled: saves && (dirty || doc?.disk === 'deleted'),
      action: () => void saveDocument(path),
    },
    {
      label: 'Save As…',
      accelerator: keysOf('saveAs'),
      enabled: saves,
      action: async () => {
        const newPath = await saveDocumentAs(path);
        if (newPath) layout.setTabPath(paneId, tabId, newPath);
      },
    },
    {
      label: 'Revert to Saved',
      enabled: dirty && onDisk,
      action: async () => {
        if (await dialog.confirm(`Discard your changes to “${name}”?`, { okLabel: 'Revert', danger: true })) {
          documents.revert(path);
        }
      },
    },
    // Only files in an indexed folder can be renamed, as in the sidebar.
    { label: 'Rename…', enabled: onDisk && rel !== null, action: () => h.rename(path) },
    ...labelsEntry(path),
    'separator',
    { label: 'Copy Path', accelerator: 'Alt+CmdOrCtrl+C', enabled: onDisk, action: () => copy(path) },
    { label: 'Copy Relative Path', enabled: onDisk && rel !== null, action: () => rel && copy(rel) },
    { label: 'Copy File Name', action: () => copy(name) },
    'separator',
    { label: REVEAL, enabled: onDisk, action: () => revealInFinder(path).catch(fail(REVEAL)) },
    {
      label: 'Reveal in Sidebar',
      enabled: onDisk,
      action: () => {
        layout.selectTab(paneId, tabId);
        h.revealInSidebar(path);
      },
    },
    { label: 'Open with Default App', enabled: onDisk, action: () => openWithDefaultApp(path).catch(fail('Open')) },
    'separator',
    ...(isSource && canPreview(path, doc?.text)
      ? [{
          label: 'Open Preview',
          action: () => {
            layout.setActivePane(paneId);
            layout.openFile(path, 'preview');
          },
        }, {
          label: 'Open Preview to the Side',
          action: () => {
            layout.setActivePane(paneId);
            layout.openPreview(path);
          },
        }]
      : []),
    {
      label: 'Duplicate in New Pane',
      enabled: layout.canSplit(paneId, 'right'),
      action: () => layout.duplicateToNewPane(paneId, tabId),
    },
    moveToPane(pane, tabId),
    {
      label: 'Move to New Window',
      enabled: onDisk,
      action: () => moveTabToNewWindow(paneId, tabId, opts()).catch(fail('Move to New Window')),
    },
    {
      // The same document in a new window too; this tab stays (theme-kit STYLE.md "Windows").
      label: 'Copy to New Window',
      enabled: onDisk,
      action: () => copyTabToNewWindow(paneId, tabId, opts()).catch(fail('Copy to New Window')),
    },
    {
      label: 'Compare With',
      enabled: !isWorkbook(path),
      submenu: [
        ...otherPaths.map((p) => ({
          label: sameName(p) ? `${baseName(p)} — ${parentName(p)}` : baseName(p),
          action: () => h.compare({ kind: 'doc', path }, { kind: 'doc', path: p }),
        })),
        'separator',
        {
          label: 'Saved Version',
          enabled: dirty,
          action: () => h.compare({ kind: 'saved', path }, { kind: 'doc', path }),
        },
        {
          label: 'Clipboard',
          action: async () => {
            const text = await readText().catch(() => null);
            if (text === null) h.report('The clipboard holds no text.');
            else h.compare({ kind: 'doc', path }, { kind: 'text', label: 'Clipboard', text });
          },
        },
      ],
    },
    'separator',
    ...pinAndClose(h, pane, tab),
  ];

  await showContextMenu(entries, at);
}
