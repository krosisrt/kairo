/**
 * The context menu of a document tab: right-click a tab, or a row of the
 * column's open-documents dropdown (right-click, or its ⋯ button).
 */
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager';
import { showContextMenu, type MenuEntry } from './contextMenu';
import { layout, type Tab } from './layout.svelte';
import { documents } from './documents.svelte';
import { dialog } from './dialog.svelte';
import { closeTab, closeTabs, copyTabToNewWindow, moveTabToNewWindow, saveDocument, saveDocumentAs } from './docActions';
import { revealInFinder, openWithDefaultApp } from './tauri';
import type { CompareSource } from './compare';
import { isTableFile } from './table/csv';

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

/** Files that have a rendered preview (a CSV's is its table). */
const PREVIEWABLE = /\.(md|puml|plantuml|iuml|pu|wsd|mmd|mermaid|csv|tsv)$/i;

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

/** Open the menu for one tab, at a point in the window or at the pointer. */
export async function openTabMenu(paneId: string, tabId: string, at?: { x: number; y: number }): Promise<void> {
  const h = hooks;
  const pane = layout.paneById(paneId);
  const tab = pane?.tabs.find((t) => t.id === tabId);
  if (!h || !pane || !tab) return;

  const path = tab.path;
  const name = baseName(path);
  const doc = documents.docs[path];
  const isSource = tab.mode === 'source';
  const dirty = documents.isDirty(path);
  const editable = doc?.status === 'ready' && !doc.readOnly;
  const rel = relativePath(path, h.roots());
  // An untitled document has no file: nothing to copy the path of, reveal or revert to.
  const onDisk = !path.startsWith('untitled:') && !path.startsWith('kairo:');
  const opts = () => ({ autoSave: h.autoSave() });
  const fail = (what: string) => (e: unknown) => h.report(`${what} failed: ${e}`);
  const copy = (text: string) => writeText(text).catch(fail('Copy'));

  // Bulk closes leave pinned tabs alone.
  const idx = pane.tabs.indexOf(tab);
  const unpinned = (list: Tab[]) => list.filter((t) => !t.pinned);
  const others = unpinned(pane.tabs.filter((t) => t.id !== tabId));
  const toRight = unpinned(pane.tabs.slice(idx + 1));
  const toLeft = unpinned(pane.tabs.slice(0, idx));
  const saved = unpinned(pane.tabs.filter((t) => !documents.isDirty(t.path)));
  const all = unpinned(pane.tabs);

  // Other open documents to compare with (each file once, wherever it is open).
  const otherPaths = [...new Set(layout.panes.flatMap((p) => p.tabs.map((t) => t.path)))].filter((p) => p !== path);
  const sameName = (p: string) => otherPaths.filter((q) => baseName(q) === baseName(p)).length > 1 || baseName(p) === name;

  const entries: MenuEntry[] = [
    {
      label: 'Save',
      accelerator: 'CmdOrCtrl+S',
      enabled: isSource && editable && (dirty || doc?.disk === 'deleted'),
      action: () => void saveDocument(path),
    },
    {
      label: 'Save As…',
      accelerator: 'CmdOrCtrl+Shift+S',
      enabled: isSource && editable,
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
    'separator',
    { label: 'Copy Path', accelerator: 'Alt+CmdOrCtrl+C', enabled: onDisk, action: () => copy(path) },
    { label: 'Copy Relative Path', enabled: onDisk && rel !== null, action: () => rel && copy(rel) },
    { label: 'Copy File Name', action: () => copy(name) },
    'separator',
    { label: 'Reveal in Finder', enabled: onDisk, action: () => revealInFinder(path).catch(fail('Reveal in Finder')) },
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
    ...(isSource && PREVIEWABLE.test(path)
      ? [{
          label: 'Open Preview to the Side',
          action: () => {
            layout.setActivePane(paneId);
            layout.openPreview(path);
          },
        }]
      : []),
    ...(isSource && isTableFile(path)
      ? [{
          label: 'Open as Table',
          action: () => {
            layout.setActivePane(paneId);
            layout.openFile(path, 'preview');
          },
        }]
      : []),
    {
      label: 'Duplicate in New Pane',
      enabled: layout.canSplit(paneId, 'right'),
      action: () => layout.duplicateToNewPane(paneId, tabId),
    },
    {
      label: 'Move to Pane',
      submenu: [
        // The panes in reading order, as ⌘1–4 counts them.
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
    },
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
    {
      label: tab.pinned ? 'Unpin Tab' : 'Pin Tab',
      action: () => layout.setPinned(paneId, tabId, !tab.pinned),
    },
    'separator',
    { label: 'Close', accelerator: 'CmdOrCtrl+W', action: () => void closeTab(paneId, tabId, opts()) },
    { label: 'Close Others', enabled: others.length > 0, action: () => void closeTabs(paneId, ids(others), opts()) },
    { label: 'Close Tabs to the Right', enabled: toRight.length > 0, action: () => void closeTabs(paneId, ids(toRight), opts()) },
    { label: 'Close Tabs to the Left', enabled: toLeft.length > 0, action: () => void closeTabs(paneId, ids(toLeft), opts()) },
    { label: 'Close Saved', enabled: saved.length > 0, action: () => void closeTabs(paneId, ids(saved), opts()) },
    { label: 'Close All', enabled: all.length > 0, action: () => void closeTabs(paneId, ids(all), opts()) },
    'separator',
    {
      label: 'Reopen Closed Tab',
      accelerator: 'CmdOrCtrl+Shift+T',
      enabled: layout.closedCount > 0,
      action: () => layout.reopenClosed(),
    },
  ];

  await showContextMenu(entries, at);
}
