<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import {
    type FileEntry,
    type FolderEntry,
    type SearchResult,
    getFolders,
    getFiles,
    searchFiles,
    indexFolder,
    removeFolder,
    onIndexUpdated,
    onIndexChanged,
    type IndexChanged,
    onIndexProgress,
    onDragFolders,
    onFoldersDropped,
    type DroppedFolder,
    onSettingsChanged,
    SETTINGS_CHANGED,
    onSchemesChanged,
    createNewFile,
    renameFsItem,
    copyFile,
    deleteFsItem,
    pickDirectory,
    importLegacyGrants,
    openSettingsWindow,
    type SettingsPlace,
    openMainWindow,
    quitApp,
    SHOW_HIDDEN_CHANGED,
    onFileSaved,
    onQuitRequested,
    confirmQuit,
    cancelQuit,
    onMenuNewDocument,
    onMenuGo,
    onTabReceived,
    takeHandedFiles,
    onFilesHanded,
    replaceHistory,
    replaceUndo,
    type ReplaceBatch,
    workspaceSymbols,
    type Definition,
    getConfig,
    reindexAll,
    setShowHidden,
    setWindowMaterial, setAppTheme,
    backupDrop,
    backupList,
  } from '$lib/tauri';
  import Sidebar from './components/Sidebar.svelte';
  import EditorArea from './components/EditorArea.svelte';
  import DiffView from './components/DiffView.svelte';
  import SearchInput from './components/SearchInput.svelte';
  import Dialog from './components/Dialog.svelte';
  import UpdateDialog from './components/UpdateDialog.svelte';
  import { forgetEditorStates } from './components/CodeEditor.svelte';
  import { forgetDiagramChoices } from '$lib/diagramTheme.svelte';
  import { layout } from '$lib/layout.svelte';
  import { renamePins } from '$lib/pins';
  import { backups, wantedBackups } from '$lib/backups.svelte';
  import { hitTest, type Hit } from '@krosis/theme-kit';
  import { AppMenu, BarChips, SplitButton, WindowButtons } from '@krosis/theme-kit/svelte';
  import { appMenu, linuxShortcut, paneShortcut } from '$lib/appMenu';
  import { EDIT_COMMANDS, editCommand, type EditCommand } from '$lib/editCommands';
  import { checkFileDrop, focusFileDrop, isSide } from '$lib/paneDrop';
  import { documents } from '$lib/documents.svelte';
  import { dialog } from '$lib/dialog.svelte';
  import { updates } from '$lib/updates.svelte';
  import { closeTab, closeTabs, closePathGuarded, confirmDiscard, saveDocument } from '$lib/docActions';
  import { statusChips, statusMenu, type StatusState } from '$lib/statusChips';
  import { showContextMenu } from '$lib/contextMenu';
  import { configureTabMenu } from '$lib/tabMenu';
  import { renameTarget } from '$lib/renameTarget';
  import { fileKinds } from '$lib/fileKind.svelte';
  import { searchState } from '$lib/searchState.svelte';
  import { findView } from '$lib/findView.svelte';
  import { revealLine } from '$lib/reveal.svelte';
  import { codeNav, type EditorAction, type Place } from '$lib/codeNav.svelte';
  import { toolHost } from '$lib/toolbox.svelte';
  import { checkers, isRegexChecker, noteActive, sourceOf, testOn } from '$lib/regexcheck/store.svelte';
  import QuickPick, { type PickItem } from './components/QuickPick.svelte';
  import Omnibox, { type OmniItem } from './components/Omnibox.svelte';
  import { omnibox } from '$lib/omnibox.svelte';
  import { COMMANDS } from '$lib/commands';
  import {
    PREFIX_HELP, TIER_COMMAND, baseName, commandScore, exactNameMatches, lineTarget,
    folderPaths, nameMarker as makeNameMarker, namedFiles, parseQuery, rankFiles, rankFolders, searchNames,
  } from '$lib/omnibox';
  import { fuzzy, toRanges } from '$lib/fuzzy';
  import type { FileSymbolEntry } from '$lib/codeNav.svelte';
  import type { CompareSource } from '$lib/compare';
  import { applyTheme } from '$lib/theme';
  import { customSchemes, loadCustomSchemes } from '$lib/customSchemes.svelte';
  import { loadSettings, saveSettings, type AppSettings } from '$lib/settings';
  import { FolderPlus, Settings, PanelLeft, GitCompare, Plus, Logs, FilePen, TriangleAlert, CircleArrowDown } from 'lucide-svelte';
  import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

  // Each document window is its own workspace, so each keeps its layout under
  // its own key (`main` keeps the original one).
  const thisWindow = getCurrentWebviewWindow();
  const LAYOUT_KEY = thisWindow.label === 'main' ? 'kairo-layout' : `kairo-layout:${thisWindow.label}`;

  /** Set by the backend when it creates the window (see windows.rs). */
  const windowInit = (window as unknown as {
    __KAIRO_INIT__?: {
      fresh?: boolean;
      open?: { path: string; mode: 'source' | 'preview' } | null;
      /** Check for Updates… chosen with no window open: run it once loaded (OCU-56). */
      check_updates?: boolean;
    };
  }).__KAIRO_INIT__ ?? {};

  // Restore the persisted pane/tab layout once, synchronously, before the
  // persistence effect below registers (so it doesn't overwrite the saved state).
  // A new window starts empty: its label may have belonged to a closed one.
  if (windowInit.fresh) {
    try { localStorage.removeItem(LAYOUT_KEY); } catch { /* storage unavailable */ }
  } else {
    try {
      const raw = localStorage.getItem(LAYOUT_KEY);
      if (raw) layout.restore(JSON.parse(raw));
    } catch { /* malformed — start fresh */ }
  }
  // A tab moved here from another window.
  if (windowInit.open) layout.openFile(windowInit.open.path, windowInit.open.mode);

  // Resolve a name-template string to an actual filename.
  // Granular tokens: {YYYY} {MM} {DD} {HH} {mm} {ss} {ms}
  // Shorthand tokens: {ts} = ms epoch, {date} = YYYY-MM-DD, {time} = HHmmss
  function resolveNameTemplate(tpl: string): string {
    const now  = new Date();
    const YYYY = String(now.getFullYear());
    const MM   = String(now.getMonth() + 1).padStart(2, '0');
    const DD   = String(now.getDate()).padStart(2, '0');
    const HH   = String(now.getHours()).padStart(2, '0');
    const mm   = String(now.getMinutes()).padStart(2, '0');
    const ss   = String(now.getSeconds()).padStart(2, '0');
    const ms   = String(now.getMilliseconds()).padStart(3, '0').padEnd(6, '0');
    let name = (tpl || 'note_{YYYY}{MM}{DD}')
      // granular
      .replace(/\{YYYY\}/g, YYYY)
      .replace(/\{MM\}/g,   MM)
      .replace(/\{DD\}/g,   DD)
      .replace(/\{HH\}/g,   HH)
      .replace(/\{mm\}/g,   mm)
      .replace(/\{ss\}/g,   ss)
      .replace(/\{ms\}/g,   ms)
      // shorthand (kept for back-compat)
      .replace(/\{ts\}/g,   now.getTime().toString())
      .replace(/\{date\}/g, `${YYYY}-${MM}-${DD}`)
      .replace(/\{time\}/g, `${HH}${mm}${ss}`);
    if (!name.includes('.')) name += '.txt';
    return name;
  }

  /**
   * Title-bar mousedown: drag the window, but treat a double-click as "zoom to
   * fill the screen" (maximize — not macOS native fullscreen).
   *
   * Neither `ondblclick` nor `e.detail` is usable here: `startDragging()` hands
   * the gesture to the OS on the first mousedown, which swallows the dblclick
   * event and restarts the click sequence (so `e.detail` comes back as 1). We
   * therefore time the clicks ourselves.
   */
  let lastDownAt = 0;
  let lastDownPos = { x: 0, y: 0 };

  async function onTitleBarMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    // Buttons and the search field keep their own behaviour.
    if ((e.target as HTMLElement).closest('.title-actions, .title-search, .tk-bar-chip, .tk-winbtns, .tk-appmenu-btn, .tk-menu')) return;

    const now = performance.now();
    const isDouble =
      now - lastDownAt < 450 &&
      Math.hypot(e.clientX - lastDownPos.x, e.clientY - lastDownPos.y) < 6;
    lastDownAt = isDouble ? 0 : now; // reset so a triple-click doesn't re-toggle
    lastDownPos = { x: e.clientX, y: e.clientY };

    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    // NB: these are gated by capabilities/default.json — an un-permitted call
    // rejects, so log instead of letting the rejection vanish silently.
    try {
      if (isDouble) await getCurrentWindow().toggleMaximize();
      else          await getCurrentWindow().startDragging();
    } catch (err) {
      console.error('Title-bar window action failed:', err);
    }
  }

  // ---------------------------------------------------------------------------
  // Global state
  // ---------------------------------------------------------------------------
  let query        = $state('');
  let folders      = $state<FolderEntry[]>([]);
  // Replaced whole, never changed in place: no need to proxy thousands of entries.
  let allFiles     = $state.raw<FileEntry[]>([]);
  let results      = $state.raw<SearchResult[]>([]);
  /** More files matched than the search lists. */
  let searchTruncated = $state(false);
  /** Why the query can't run (an invalid regex), if it can't. */
  let searchError  = $state<string | null>(null);
  /** A content search is under way (for the field's "Contents" row). */
  let searching    = $state(false);
  let isIndexing   = $state(false);
  let statusText   = $state('');
  let appSettings = $state<AppSettings>(loadSettings());
  let sidebarVisible = $state(true);

  // ── Narrow windows ──────────────────────────────────────────────────────
  // Below this width the sidebar collapses (as ⌘B does) to leave the room to
  // the documents; widening the window brings it back. Opened while narrow,
  // it lies over the editor and closes again once a file is picked.
  const NARROW_WINDOW = 1000;
  let windowWidth = $state(window.innerWidth);
  const narrow = $derived(windowWidth < NARROW_WINDOW);
  /** Collapsed by the window getting narrow, not by the user. */
  let autoHidden = false;
  $effect(() => {
    const isNarrow = narrow;
    untrack(() => {
      if (isNarrow && sidebarVisible) { sidebarVisible = false; autoHidden = true; }
      else if (!isNarrow && autoHidden) { sidebarVisible = true; autoHidden = false; }
    });
  });

  // The backend only lets the page open files in the indexed folders, or ones
  // the user picked or dropped. A session saved by an older version may hold
  // tabs (and a new-document folder) from elsewhere: hand those over — the
  // backend honours this once — before any document is read.
  {
    const legacy = new Set<string>();
    for (const pane of layout.panes) for (const t of pane.tabs) legacy.add(t.path);
    const newDocDir = untrack(() => appSettings.newDocPath).trim();
    if (newDocDir) legacy.add(newDocDir);
    documents.waitFor(importLegacyGrants([...legacy]));
  }

  // ── Unsaved edits survive a crash or kill (lib/backups.svelte.ts) ─────────
  // While a document has unsaved edits (or is untitled), its text is kept by the backend, at
  // most a second behind the typing; it is put back when this window opens after a crash.
  $effect(() => {
    const wanted = wantedBackups(documents.docs, documents.untitled);
    untrack(() => backups.note(wanted));
  });

  // Each restored document says so itself, in a notice above its text (MainPanel), until it is
  // saved, reverted or closed: the footer was too easy to miss (OCU-34).
  async function restoreBackups() {
    const kept = await backupList().catch(() => []);
    for (const b of kept) {
      try {
        if (b.untitled) {
          const path = documents.createUntitled(b.untitled.name, b.text, { note: b.untitled.note, dir: b.untitled.dir });
          documents.markRestored(path);
          layout.openFile(path);
          // It has a new name now; the keeper keeps it under that one.
          await backupDrop(b.path).catch(() => {});
          continue;
        }
        await documents.restoreUnsaved(b.path, b.text, b.mtime);
        if (!documents.isDirty(b.path)) {
          // Nothing left to keep (saved meanwhile, or it can't hold edits).
          await backupDrop(b.path).catch(() => {});
          continue;
        }
        if (!layout.panes.some((p) => p.tabs.some((t) => t.path === b.path))) layout.openFile(b.path);
      } catch { /* that one stays kept, for the next start */ }
    }
  }
  void restoreBackups();

  // Free the documents no tab shows any more (ones with unsaved edits stay).
  $effect(() => {
    const open = new Set(layout.panes.flatMap((p) => p.tabs.map((t) => t.path)));
    const tabIds = new Set(layout.panes.flatMap((p) => p.tabs.map((t) => t.id)));
    // Documents a Regex Checker tests on stay loaded (a file dropped on it has no tab).
    const tested = Object.values(checkers.sessions).map((c) => sourceOf(c)).filter((p): p is string => !!p);
    untrack(() => {
      checkers.forget(open);
      documents.retain(new Set([...open, ...tested]));
      forgetEditorStates(tabIds);
      forgetDiagramChoices(tabIds);
    });
  });

  // Active-tab path of the active pane — drives the file-tree highlight.
  const selectedPath = $derived(layout.selectedPath);
  // The Regex Checker's "Follow Active Tab" tests on the document tab used last.
  $effect(() => {
    const p = selectedPath;
    untrack(() => noteActive(p));
  });

  // ── Compare (diff) view ────────────────────────────────────────────────────
  // Opened from a tab's Compare With menu, or by the title-bar button, which
  // compares the active documents of the first two columns.
  let compare = $state<{ a: CompareSource; b: CompareSource } | null>(null);
  const comparePaths = $derived.by(() => {
    const p0 = layout.panes[0];
    const p1 = layout.panes[1];
    if (!p0 || !p1) return null;
    const a = layout.activePath(p0);
    const b = layout.activePath(p1);
    return a && b ? { a, b } : null;
  });

  function toggleCompare() {
    if (compare) compare = null;
    else if (comparePaths) compare = { a: { kind: 'doc', path: comparePaths.a }, b: { kind: 'doc', path: comparePaths.b } };
  }

  // ── Reveal in Sidebar ──────────────────────────────────────────────────────
  // A peek, like search: it shows the sidebar and opens the file's folders, and
  // switching to another document undoes both — unless the sidebar or tree was
  // used meanwhile (then it stays as the user left it).
  let revealRequest = $state<{ path: string; seq: number; folder?: boolean } | null>(null);
  /** The sidebar was hidden before the peek, so it hides again when it ends. */
  let peekHidesSidebar = false;

  /**
   * View › Close Column: the active column, when another is open. Its
   * documents close first (unsaved changes are asked about); a column left
   * empty goes with them.
   */
  function closeActiveColumn() {
    const p = layout.activePane;
    if (layout.panes.length <= 1) return;
    if (p.tabs.length === 0) layout.closePane(p.id);
    else void closeTabs(p.id, p.tabs.map((t) => t.id), { autoSave: appSettings.autoSaveOnBlur });
  }

  function revealInSidebar(path: string, folder = false) {
    if (!revealRequest) peekHidesSidebar = !sidebarVisible;
    // Out of search results (the tree only shows hits while searching), and
    // without the clear-search effect below hiding the sidebar again.
    _queryWasActive = false;
    query = '';
    findView.view = 'index';
    sidebarVisible = true;
    revealRequest = { path, seq: (revealRequest?.seq ?? 0) + 1, folder };
  }

  $effect(() => {
    const active = selectedPath;
    untrack(() => {
      if (!revealRequest || active === revealRequest.path) return;
      revealRequest = null;
      if (peekHidesSidebar) sidebarVisible = false;
      peekHidesSidebar = false;
    });
  });

  // References show in the sidebar: it opens for them, and closes again after
  // if it was closed before (unless toggled meanwhile).
  let refsHideSidebar = false;
  let refsShown = false;
  $effect(() => {
    const shown = !!codeNav.references;
    untrack(() => {
      if (shown && !refsShown) {
        refsHideSidebar = !sidebarVisible;
        sidebarVisible = true;
      } else if (!shown && refsShown && refsHideSidebar) {
        sidebarVisible = false;
      }
      if (!shown) refsHideSidebar = false;
      refsShown = shown;
    });
  });
  // Typing a search takes the sidebar back from the references.
  $effect(() => {
    if (sidebarQuery.trim()) untrack(() => codeNav.closeReferences());
  });
  function relativePath(path: string): string {
    const root = folders.map((f) => f.path).filter((r) => path.startsWith(r + '/')).sort((a, b) => b.length - a.length)[0];
    return root ? path.slice(root.length + 1) : path;
  }

  codeNav.searchWorkspace = (q) => {
    codeNav.closeReferences();
    // A search of contents, whatever the field was doing.
    if (searchState.namesOnly) searchState.toggleNamesOnly();
    literal = false;
    query = q;
  };

  // The toolbox: Compare Selection opens the compare view; Value Hints changes a setting here.
  toolHost.compare = (a, b) => { compare = { a, b }; };
  toolHost.updateSettings = (patch) => {
    appSettings = { ...appSettings, ...patch };
    saveSettings(appSettings);
  };

  /**
   * The sidebar's Pinned section (TK11): saved with the settings and told to the other windows,
   * which re-read them (as the Settings window does), so every window shows the same pins.
   */
  function setPins(list: string[]) {
    appSettings = { ...appSettings, pinnedPaths: list };
    saveSettings(appSettings);
    void import('@tauri-apps/api/event').then(({ emit }) => emit(SETTINGS_CHANGED)).catch(() => {});
  }

  function toggleSidebar() {
    peekHidesSidebar = false; // the user is managing it now
    refsHideSidebar = false;
    autoHidden = false;
    sidebarVisible = !sidebarVisible;
  }

  function openFromSidebar(path: string, line?: number | null) {
    peekHidesSidebar = false; // using the tree: keep it open
    // …unless it lies over the editor (narrow window): get it out of the way.
    if (narrow) { sidebarVisible = false; autoHidden = true; }
    openFile(path);
    // A search hit: show its line once the editor has the file.
    if (line) revealLine.request(path, line);
  }

  configureTabMenu({
    roots: () => folders.map((f) => f.path),
    revealInSidebar,
    rename: (path) => void handleCtxRename(path, false),
    compare: (a, b) => { compare = { a, b }; },
    autoSave: () => appSettings.autoSaveOnBlur,
    report: (message) => { statusText = message; },
  });

  // Kinds for the pinned tabs' icons, from the same list as the sidebar.
  $effect(() => fileKinds.update(allFiles));

  // Persist the pane/tab layout whenever it changes.
  $effect(() => {
    const snap = layout.serialize();
    localStorage.setItem(LAYOUT_KEY, JSON.stringify(snap));
  });

  // The window title is hidden in the title bar, but names the window in the
  // Window menu, the Dock and Mission Control — so name its active document.
  $effect(() => {
    const p = selectedPath;
    thisWindow.setTitle(p ? `${p.split('/').pop()} — Kairo` : 'Kairo').catch(() => {});
  });

  // Apply the chosen theme (sets <html data-theme> plus the translucent
  // surfaces that let the native vibrancy show through). Re-running on a
  // settings change tears down the previous OS listener.
  // The accent rides along (--accent drives active pane, active buttons, drop
  // targets, selection rings): its line form depends on the theme shown.
  $effect(() => applyTheme({
    theme: appSettings.theme,
    accentColor: appSettings.accentColor,
    textStrength: appSettings.textStrength,
    windowOpacity: appSettings.windowOpacity,
    notesColors: appSettings.notesColors,
    notesFont: appSettings.notesFont,
    codeFont: appSettings.codeFont,
    customSchemes: customSchemes.byId,
  }));

  // The native side follows the theme shown (window frame, menus, material).
  $effect(() => {
    setAppTheme(appSettings.theme).catch(() => {});
  });

  // Opaque at 100 %: the CSS above paints the window, the backend turns the
  // native vibrancy behind it off or on (for every window).
  $effect(() => {
    setWindowMaterial(appSettings.windowOpacity >= 100).catch(() => {});
  });

  // Sync settings when the settings window saves (storage event fires in other windows)
  function handleStorage(e: StorageEvent) {
    if (e.key === 'oculus-settings') appSettings = loadSettings();
  }

  // Auto-show sidebar when searching; hide when search cleared (but not on initial render).
  // The title-bar search shows its hits in the Index view; clearing it leaves
  // the sidebar open when the Find & Replace view has taken over.
  let _queryWasActive = false;
  $effect(() => {
    const active = !!sidebarQuery.trim();
    if (active) {
      _queryWasActive = true;
      sidebarVisible = true;
      untrack(() => { if (findView.view === 'find') findView.view = 'index'; });
    } else if (_queryWasActive) {
      if (untrack(() => findView.view) !== 'find') sidebarVisible = false;
    }
  });

  /** Find in Files (⇧⌘F): the sidebar's Find & Replace view, its field focused. */
  function openFindView(q?: string) {
    sidebarVisible = true;
    findView.open(q);
  }

  /** ⇧⏎ in the title-bar search: the same query, with every hit, in Find & Replace. */
  function sendQueryToFind(q: string) {
    findView.view = 'find';
    query = '';
    openFindView(q);
  }

  // ── Replace History (Edit menu): earlier Replace All batches, to undo ──────
  let historyPick = $state<{ items: PickItem[]; batches: ReplaceBatch[] } | null>(null);

  async function openReplaceHistory() {
    let batches: ReplaceBatch[];
    try { batches = await replaceHistory(); }
    catch (e) { await dialog.alert('Replace History is unavailable', String(e)); return; }
    const when = (ms: number) => new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
    historyPick = {
      batches,
      items: batches.map((b) => ({
        label: `“${b.query}” → “${b.replacement}”`,
        description: `${b.replaced.toLocaleString()} in ${b.files} file${b.files === 1 ? '' : 's'}${b.undone ? ' · undone' : ''}`,
        detail: when(b.whenMs),
      })),
    };
  }

  async function undoBatch(b: ReplaceBatch) {
    if (b.undone) {
      await dialog.alert('Already undone', `“${b.query}” → “${b.replacement}” was undone before.`);
      return;
    }
    const ok = await dialog.confirm(`Undo “${b.query}” → “${b.replacement}”?`, {
      okLabel: 'Undo',
      detail: `${b.replaced.toLocaleString()} matches in ${b.files} file${b.files === 1 ? '' : 's'}. A file edited since is left as it is.`,
    });
    if (!ok) return;
    try {
      const r = await replaceUndo(b.id);
      const kept = r.files.filter((f) => !f.restored);
      await dialog.alert(
        `${r.restored} of ${r.files.length} file${r.files.length === 1 ? '' : 's'} restored`,
        kept.length ? kept.map((f) => `${f.path.split('/').pop()}: ${f.reason ?? 'not restored'}`).join('\n') : undefined,
      );
    } catch (e) {
      await dialog.alert('Undo failed', String(e));
    }
  }

  function focusTitleSearch() {
    const el = document.querySelector<HTMLInputElement>('.title-search input');
    el?.focus();
    el?.select();
  }

  /** Close the active tab; in an empty pane beside others, the pane. False: nothing to close. */
  function closeActiveTab(): boolean {
    const p = layout.activePane;
    if (p.activeTabId) closeTab(p.id, p.activeTabId, { autoSave: appSettings.autoSaveOnBlur });
    else if (p.tabs.length === 0 && layout.panes.length > 1) layout.closePane(p.id);
    else return false;
    return true;
  }

  // ── Linux: no system frame or menu bar (OCU-65; lib/appMenu.ts) ─────────
  const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);
  let hiddenShown = $state(false);
  const menuGroups = $derived(isMac ? [] : appMenu({ editor: !!codeNav.active, showHidden: hiddenShown }, runMenuItem));

  async function windowAction(action: 'close' | 'minimize' | 'toggleMaximize' | 'fullscreen') {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      const w = getCurrentWindow();
      if (action === 'fullscreen') await w.setFullscreen(!(await w.isFullscreen()));
      else await w[action]();
    } catch (err) {
      console.error(`Window ${action} failed:`, err);
    }
  }

  /** An item of the header's menu, by a click or its key. */
  function runMenuItem(id: string) {
    if (EDIT_COMMANDS.includes(id)) void editCommand(id as EditCommand);
    else if (id === 'newWindow') void openMainWindow().catch((e) => { statusText = `New Window: ${e}`; });
    else if (id === 'closeTab') closeActiveTab();
    else if (id === 'closeWindow') void windowAction('close');
    else if (id === 'quit') void quitApp();
    else if (id === 'fullscreen') void windowAction('fullscreen');
    else if (id === 'minimise') void windowAction('minimize');
    else if (id === 'maximise') void windowAction('toggleMaximize');
    else if (id === 'about') void openSettings({ section: 'about' });
    else runCommand(id);
  }

  /** The menu's keys, before the editor's own, as a menu bar's are. Not over a dialog. */
  function handleLinuxKeydown(e: KeyboardEvent) {
    if (isMac || document.querySelector('.tk-backdrop, [aria-modal="true"]')) return;
    const pane = paneShortcut(e);
    if (pane !== null) {
      if (layout.focusPaneAt(pane)) e.preventDefault();
      return;
    }
    const id = linuxShortcut(e, !!(e.target as Element | null)?.closest?.('.cm-editor'));
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    // Holding Ctrl+W must not close a run of tabs.
    if (!e.repeat || id === 'back' || id === 'forward') runMenuItem(id);
  }

  function handleAppKeydown(e: KeyboardEvent) {
    // Taken by the editor already (a key it handled isn't also a window shortcut).
    if (e.defaultPrevented) return;
    // Find in Files
    if ((e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && e.code === 'KeyF') {
      e.preventDefault();
      openFindView();
      return;
    }
    // Reopen the most recently closed tab
    if (e.metaKey && e.shiftKey && e.key.toLowerCase() === 't') {
      e.preventDefault();
      layout.reopenClosed();
      return;
    }
    if (e.metaKey && e.key === 'b') {
      e.preventDefault();
      toggleSidebar();
      return;
    }
    // ⌘\ a second view of the document in a new pane on the right; ⌘⇧\ below (by the key's
    // place: with Shift it types "|").
    if (e.metaKey && !e.altKey && e.code === 'Backslash') {
      e.preventDefault();
      layout.split(e.shiftKey ? 'down' : 'right');
      return;
    }
    // Close the active tab; in an empty pane beside others, the pane.
    if (e.metaKey && e.key === 'w') {
      if (closeActiveTab()) e.preventDefault();
      return;
    }
    // ⌘1–4: the pane at that place in reading order (Kairo's ⌘1–3 for columns, now that the
    // layouts reach four panes). Panes past the fourth have no number (OCU-39).
    if (e.metaKey && !e.shiftKey && !e.altKey && /^[1-4]$/.test(e.key)) {
      if (layout.focusPaneAt(Number(e.key) - 1)) e.preventDefault();
      return;
    }
  }


  // ---------------------------------------------------------------------------
  // Data loading
  // ---------------------------------------------------------------------------
  // The file list is fetched whole by `reload` and patched in place by
  // `index_changed` events. The two race: a fetch can run while the indexer is
  // midway through a change (a rename drops the old row, then adds the new one)
  // and answer after that change's event was applied, overwriting it. So the
  // patches are kept, numbered, and those newer than a fetch are re-applied to
  // its result (they are idempotent: the latest change for a path wins).
  let patchSeq = 0;
  let recentPatches: { seq: number; change: IndexChanged }[] = [];

  function applyPatch(files: FileEntry[], c: IndexChanged): FileEntry[] {
    const replaced = new Set([...c.removed, ...c.upserted.map((f) => f.path)]);
    return [...files.filter((f) => !replaced.has(f.path)), ...c.upserted];
  }

  async function reload() {
    const since = patchSeq;
    const [fetchedFolders, fetched] = await Promise.all([getFolders(), getFiles()]);
    if (fetched.truncated) console.warn(`File tree capped at ${fetched.files.length} files`);
    let files = fetched.files;
    for (const p of recentPatches) if (p.seq > since) files = applyPatch(files, p.change);
    folders = fetchedFolders;
    allFiles = files;
  }

  function openFile(path: string) {
    layout.openFile(path);   // opens in the active pane (Pane loads content)
  }

  // ---------------------------------------------------------------------------
  // The title bar's status chips (OCU-50; theme-kit BarChips): what needs you, shown only while
  // it does: a followed file or an indexed folder that is gone, logs with lines no view has
  // shown, a new version of Kairo (OCU-56), documents with unsaved edits. Each opens its own
  // menu; the update's opens the update dialog.
  // ---------------------------------------------------------------------------
  const status = $derived<StatusState>({
    newLines: documents.followUnseen,
    unsaved: documents.dirtyPaths,
    gone: [
      ...documents.followGone.map((path) => ({ path, kind: 'file' as const })),
      ...folders.filter((f) => f.exists === false).map((f) => ({ path: f.path, kind: 'folder' as const })),
    ],
    update: updates.offered?.version ?? null,
  });
  const chips = $derived(statusChips(status));

  function openStatus(kinds: string[], at: { x: number; y: number }) {
    if (kinds.length === 1 && kinds[0] === 'update') {
      updates.showOffered();
      return;
    }
    void showContextMenu(
      statusMenu(kinds, status, {
        // Once the tab is in front, ask its view for the end (it then counts the lines seen).
        openLog: (path) => { openFile(path); setTimeout(() => documents.followJump(path), 0); },
        open: (path) => openFile(path),
        saveAll: () => void (async () => { for (const p of documents.dirtyPaths) if (!(await saveDocument(p))) return; })(),
        stopFollowing: (path) => documents.unfollow(path),
        removeFolder: (path) => void handleRemoveFolder(path),
        showUpdate: () => updates.showOffered(),
      }),
      at,
    );
  }

  /** The room for the chips: from the centred search's right edge to the actions, never under
   *  the search (it is placed by the window's centre, not by the bar's flow). */
  let barWidth = $state(0);
  let searchWidth = $state(0);
  let actionsWidth = $state(0);
  /** theme-kit's .tk-topbar right padding (8), the chips' margin before the actions (6), and the
   *  gap they keep from the search (12): the look of rc.1 had them 2 px from it. */
  const CHIPS_GAP = 8 + 6 + 12;
  const chipsRoom = $derived(Math.max(0, barWidth / 2 - searchWidth / 2 - actionsWidth - CHIPS_GAP));

  // ---------------------------------------------------------------------------
  // Debounced search — effect with timer + async cancellation
  // ---------------------------------------------------------------------------
  $effect(() => {
    const q = contentQuery.trim();

    if (!q) {
      results = [];
      searchTruncated = false;
      searchError = null;
      searching = false;
      return;
    }

    const options = searchState.options;
    let cancelled = false;
    searching = true;
    const timer = window.setTimeout(async () => {
      try {
        const r = await searchFiles(q, options);
        if (cancelled) return;
        results = r.results;
        searchTruncated = r.truncated;
        searchError = null;
      } catch (e) {
        if (cancelled) return;
        results = [];
        searchTruncated = false;
        // A regex that doesn't compile, mostly: say so instead of "no matches".
        searchError = String(e).replace(/^Error:\s*/, '');
      } finally {
        if (!cancelled) searching = false;
      }
    }, 280);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  // ---------------------------------------------------------------------------
  // The search field (⌘K): one field for a content search, files by name,
  // symbols, commands and lines — the list under it shows what each finds.
  // A first ">", "@", "#" or ":" makes it a command, symbol or line search
  // (⇧⌘P, ⇧⌘O, ⌘T and ⌃G open it so); the Name toggle (⌥⌘N) makes it a
  // search of file names only.
  // ---------------------------------------------------------------------------
  /** The user chose "Search contents for …" for a query starting with a prefix. */
  let literal = $state(false);
  let fieldFocused = $state(false);
  let omniOpen = $state(false);
  let omniSelected = $state(-1);
  /** The query under which the user last moved the selection (else it follows the default). */
  let movedFor: string | null = null;

  const parsed = $derived(parseQuery(query, literal));
  const namesOnly = $derived(searchState.namesOnly);
  /** What the content search, and the highlighting in documents, look for. */
  const contentQuery = $derived(parsed.mode === 'search' && !namesOnly ? parsed.text : '');
  /** What the names-only search looks for. */
  const nameQuery = $derived(parsed.mode === 'search' && namesOnly ? parsed.text : '');
  /** The sidebar's search, of either kind. */
  const sidebarQuery = $derived(contentQuery || nameQuery);
  const allPaths = $derived(allFiles.map((f) => f.path));

  $effect(() => { if (!query) literal = false; });

  const nameSearch = $derived(
    nameQuery.trim() ? searchNames(nameQuery, allPaths, searchState.options, relativePath) : { matches: [], error: null },
  );
  /** What the sidebar lists: the content search's results, or the names-only matches. */
  const shownResults = $derived<SearchResult[]>(
    namesOnly
      ? nameSearch.matches.map((m) => ({ path: m.path, snippet: '', score: m.score, source: 'Path' as const, line: null, highlights: [] }))
      : results,
  );
  // Map matched path → its results list for quick lookup in the tree
  let resultMap = $derived<Map<string, SearchResult[]>>(
    shownResults.reduce((m, r) => {
      if (!m.has(r.path)) m.set(r.path, []);
      m.get(r.path)!.push(r);
      return m;
    }, new Map<string, SearchResult[]>())
  );

  /** Files whose own name matches a content search: pinned above its results. */
  const named = $derived(contentQuery.trim() ? namedFiles(contentQuery, allPaths, searchState.options) : []);
  /** The folders of the tree, and those whose name matches the search. */
  const allFolders = $derived(folderPaths(allPaths, folders.map((f) => f.path)));
  const namedFolders = $derived(
    sidebarQuery.trim() ? rankFolders(sidebarQuery, allFolders, searchState.options, relativePath, 50) : [],
  );
  const sidebarNameMarker = $derived(sidebarQuery.trim() ? makeNameMarker(sidebarQuery, searchState.options, namesOnly) : null);
  /** Files the content search found by their text (not only by path). */
  const contentFiles = $derived(new Set(results.filter((r) => r.source !== 'Path').map((r) => r.path)).size);

  // Symbols in the workspace: for "#", and among a search's results.
  const symbolQuery = $derived(
    parsed.mode === 'workspaceSymbols' ? parsed.text.trim()
      : parsed.mode === 'search' && !namesOnly && omniOpen && parsed.text.trim().length >= 2 ? parsed.text.trim()
      : '',
  );
  let wsSymbols = $state.raw<{ q: string; defs: Definition[] }>({ q: '', defs: [] });
  $effect(() => {
    const q = symbolQuery;
    if (!q) return;
    let cancelled = false;
    const t = setTimeout(async () => {
      const defs = await workspaceSymbols(q).catch(() => [] as Definition[]);
      if (!cancelled) wsSymbols = { q, defs };
    }, 120);
    return () => { cancelled = true; clearTimeout(t); };
  });

  // Symbols of the open file: for "@".
  const inFileSymbols = $derived(parsed.mode === 'fileSymbols');
  let fileSyms = $state.raw<FileSymbolEntry[] | null>(null);
  $effect(() => {
    if (!inFileSymbols) return;
    const ed = codeNav.active;
    fileSyms = null;
    if (!ed) return;
    let cancelled = false;
    void ed.symbols().then((list) => { if (!cancelled) fileSyms = list; });
    return () => { cancelled = true; };
  });

  const note = (section: string, label: string): OmniItem => ({ key: `note:${section}`, section, label, disabled: true });

  function relativeDir(path: string): string {
    const rel = relativePath(path);
    return rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
  }

  function fileItem(path: string, section: string, marks?: [number, number][], detail?: string): OmniItem {
    return {
      key: `${section}:${path}`, section, label: baseName(path), marks, description: relativeDir(path),
      fileKind: fileKinds.of(path), detail, run: () => openFromSidebar(path),
    };
  }

  /** A folder: chosen, the search ends and the sidebar shows it, open. */
  function folderItem(path: string, marks: [number, number][], dir: string): OmniItem {
    return {
      key: `Folders:${path}`, section: 'Folders', label: baseName(path), marks, description: dir,
      folder: true, detail: 'in the sidebar', run: () => revealInSidebar(path, true),
    };
  }

  function symbolItem(d: Definition, i: number, section: string): OmniItem {
    return {
      key: `sym:${i}:${d.path}:${d.line}`, section, label: d.name, symbolKind: d.kind,
      description: `${d.container ? `${d.container} · ` : ''}${relativePath(d.path)}`, detail: `:${d.line}`,
      run: () => codeNav.jump({ path: d.path, line: d.line, col: d.col, len: d.name.length }),
    };
  }

  /** Commands (and, with `withTools`, the toolbox's tools) for `text`, best first. */
  function commandItems(text: string, limit: number, minScore: number, withTools: boolean): OmniItem[] {
    const ed = codeNav.active;
    const t = text.trim();
    const scored: { item: OmniItem; score: number }[] = [];
    const add = (key: string, label: string, description: string, detail: string | undefined, run: () => void) => {
      const score = commandScore(t, label);
      if (score === null || score < minScore) return;
      const m = t ? fuzzy(t, label) : null;
      scored.push({ score, item: { key, section: 'Commands', label, marks: m ? toRanges(m.positions) : undefined, description, detail, run } });
    };
    for (const c of COMMANDS) {
      if (c.editor && !ed) continue;
      add(`cmd:${c.id}`, c.label, c.menu, c.keys, () => runCommand(c.id));
    }
    if (withTools && ed) {
      ed.tools().forEach((tool, i) => add(`tool:${i}`, tool.label, `Tools · ${tool.description}`, tool.detail, tool.run));
    }
    if (t) scored.sort((a, b) => b.score - a.score);
    return scored.slice(0, limit).map((s) => s.item);
  }

  const omniItems = $derived.by((): OmniItem[] => {
    if (!omniOpen) return [];
    const { mode, text } = parsed;
    const t = text.trim();
    const ed = codeNav.active;
    const out: OmniItem[] = [];
    if (mode === 'search') {
      if (!t) {
        if (namesOnly) return [];
        // The open documents, and what each prefix does.
        const open = [...new Set(layout.panes.flatMap((p) => p.tabs.map((tab) => tab.path)))].slice(0, 6);
        for (const path of open) out.push(fileItem(path, 'Open'));
        for (const h of PREFIX_HELP) {
          out.push({ key: `help:${h.prefix}`, section: 'Type first', label: `${h.prefix}  ${h.label}`, detail: h.keys, run: () => { query = h.prefix; } });
        }
        return out;
      }
      const exact = exactNameMatches(t, allPaths);
      const files = rankFiles(t, allPaths, relativePath, namesOnly ? 8 : 6);
      const dirs = namedFolders.slice(0, 4);
      const dirItems = dirs.map((d) => folderItem(d.path, d.marks, d.dir));
      // Folders come after the files, unless one fits the query better than any file.
      const foldersFirst = dirs.length > 0 && dirs[0].score > (files[0]?.score ?? -Infinity);
      if (foldersFirst) out.push(...dirItems);
      for (const f of files) {
        out.push(fileItem(f.path, 'Files', f.marks, exact.length === 1 && exact[0] === f.path ? '⏎ open' : undefined));
      }
      if (!foldersFirst) out.push(...dirItems);
      if (namesOnly) return out;
      if (wsSymbols.q === t) wsSymbols.defs.slice(0, 4).forEach((d, i) => out.push(symbolItem(d, i, 'Symbols')));
      out.push(...commandItems(t, 4, TIER_COMMAND, false));
      if (searching || contentFiles > 0) {
        out.push({
          key: 'contents', section: 'Contents', label: `Files that mention “${t}”`, description: 'in the sidebar',
          detail: searching && !contentFiles ? 'searching…' : `${contentFiles} file${contentFiles === 1 ? '' : 's'} · ⌘⏎`,
          run: showContentResults,
        });
      }
      return out;
    }
    if (mode === 'commands') {
      out.push(...commandItems(t, 80, -Infinity, true));
      if (!out.length) out.push(note('Commands', 'No command matches'));
    } else if (mode === 'workspaceSymbols') {
      if (!t) out.push(note('Symbols in the workspace', 'Type a name'));
      else if (wsSymbols.q !== t) out.push(note('Symbols in the workspace', 'Searching…'));
      else if (!wsSymbols.defs.length) out.push(note('Symbols in the workspace', 'No symbols match (only indexed code files are searched)'));
      else wsSymbols.defs.slice(0, 50).forEach((d, i) => out.push(symbolItem(d, i, 'Symbols in the workspace')));
    } else if (mode === 'fileSymbols') {
      const section = 'Symbols in this file';
      if (!ed) out.push(note(section, 'Open a code file to list its symbols'));
      else if (!fileSyms) out.push(note(section, 'Reading symbols…'));
      else {
        const list = fileSyms
          .map((sym, i) => ({ sym, i, m: t ? fuzzy(t, sym.name) : null }))
          .filter((x) => !t || x.m);
        if (t) list.sort((a, b) => b.m!.score - a.m!.score);
        for (const { sym, i, m } of list.slice(0, 80)) {
          out.push({
            key: `fsym:${i}`, section, label: sym.name, marks: m ? toRanges(m.positions) : undefined,
            symbolKind: sym.kind, description: sym.container, detail: `:${sym.line}`, run: () => codeNav.jump(sym.place),
          });
        }
        if (!list.length) out.push(note(section, fileSyms.length ? 'No symbol matches' : 'No symbols in this file'));
      }
    } else if (mode === 'line') {
      const place = ed?.place();
      if (!ed || !place) out.push(note('Line', 'Open a document to go to a line'));
      else {
        const total = ed.lineCount();
        const target = lineTarget(t);
        if (target) {
          const line = Math.min(target.line, Math.max(1, total));
          out.push({
            key: 'line', section: 'Line', label: `Go to line ${line}${target.col ? `, column ${target.col}` : ''}`,
            description: `${baseName(place.path)} · ${total} lines`, detail: '⏎',
            run: () => codeNav.jump({ path: place.path, line, col: target.col ? target.col - 1 : 0 }),
          });
        } else {
          out.push(note('Line', `Type a line number, or line:column (1–${total})`));
        }
      }
    }
    // A query that only looks like a prefix: search contents for it as typed.
    out.push({ key: 'literal', section: 'Search', label: `Search contents for “${query}”`, run: () => { literal = true; } });
    return out;
  });

  /** The row ⏎ runs before any is chosen: an exact file name in a search; the first row after a prefix. */
  const defaultSelected = $derived.by(() => {
    if (parsed.mode === 'search') {
      const t = parsed.text.trim();
      if (!t) return -1;
      if (namesOnly) return omniItems.length ? 0 : -1;
      const exact = exactNameMatches(t, allPaths);
      return exact.length === 1 ? omniItems.findIndex((i) => i.key === `Files:${exact[0]}`) : -1;
    }
    return omniItems.findIndex((i) => !i.disabled && i.key !== 'literal');
  });

  $effect(() => {
    const d = defaultSelected;
    const q = query;
    if (untrack(() => movedFor) !== q) omniSelected = d;
  });

  // Typing (again) after Esc brings the list back.
  $effect(() => {
    void query;
    if (untrack(() => fieldFocused)) omniOpen = true;
  });

  // ⇧⌘P, ⇧⌘O, ⌘T, ⌃G (and the commands that open it): the field, with a prefix typed.
  $effect(() => {
    const r = omnibox.request;
    if (!r) return;
    untrack(() => {
      literal = false;
      query = r.prefix;
      void tick().then(() => {
        const el = titleSearchInput();
        if (!el) return;
        el.focus();
        el.setSelectionRange(el.value.length, el.value.length);
        omniOpen = true;
      });
    });
  });

  const omniHints = $derived.by(() => {
    if (parsed.mode !== 'search') return ['↑↓ choose', '⏎ go', 'esc close'];
    if (namesOnly) return ['↑↓ choose', '⏎ open', '⌥⌘N search contents again'];
    return ['↑↓ choose', '⏎ open', '⇧⏎ Find & Replace', '> commands · @ symbols · # workspace · : line'];
  });

  function titleSearchInput(): HTMLInputElement | null {
    return document.querySelector<HTMLInputElement>('.title-search input');
  }

  function blurField() {
    titleSearchInput()?.blur();
  }

  function moveSelection(step: number) {
    const n = omniItems.length;
    if (!n) return;
    movedFor = query;
    let i = omniSelected;
    for (let k = 0; k < n; k++) {
      i = i < 0 ? (step > 0 ? 0 : n - 1) : i + step;
      if (i < 0 || i >= n) {
        // Above the first row: back to "no row" (⏎ = the search's own rule).
        if (i < 0 && parsed.mode === 'search') omniSelected = -1;
        return;
      }
      if (!omniItems[i].disabled) { omniSelected = i; return; }
    }
  }

  function runItem(item: OmniItem) {
    // Rows that change the query keep the field and its list.
    if (item.key.startsWith('help:') || item.key === 'literal') {
      item.run?.();
      movedFor = null;
      return;
    }
    omniOpen = false;
    if (parsed.mode !== 'search') query = '';
    blurField();
    item.run?.();
  }

  /** ⏎ with no row chosen: a file named exactly so, else the first hit of the content search. */
  function enterSearch() {
    const t = parsed.text.trim();
    if (!t) return;
    let target: { path: string; line?: number | null } | undefined;
    if (namesOnly) {
      const first = nameSearch.matches[0];
      if (first) target = { path: first.path };
    } else {
      const exact = exactNameMatches(t, allPaths);
      const hit = results.find((r) => r.source !== 'Path' && r.line) ?? results.find((r) => r.source !== 'Path');
      if (exact.length === 1) target = { path: exact[0] };
      else if (hit) target = { path: hit.path, line: hit.line };
      else if (named[0]) target = { path: named[0].path };
      else if (results[0]) target = { path: results[0].path };
    }
    if (!target) return;
    omniOpen = false;
    blurField();
    openFromSidebar(target.path, target.line);
  }

  /** ⌘⏎: leave the list for the results in the sidebar. */
  function showContentResults() {
    omniOpen = false;
    sidebarVisible = true;
    blurField();
  }

  function onFieldKey(e: KeyboardEvent): boolean {
    if (e.isComposing) return false;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!omniOpen) omniOpen = true;
      else moveSelection(e.key === 'ArrowDown' ? 1 : -1);
      return true;
    }
    if (e.key === 'Enter' && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      if (e.metaKey || e.ctrlKey) {
        showContentResults();
        return true;
      }
      const item = omniOpen ? omniItems[omniSelected] : undefined;
      if (item && !item.disabled) runItem(item);
      else if (parsed.mode === 'search') enterSearch();
      return true;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      if (omniOpen && omniItems.length) omniOpen = false;
      else if (query) query = '';
      else blurField();
      return true;
    }
    return false;
  }

  /** A Go / Edit / Tools menu item (`menu-go`), or the same from the field's command list. */
  function runMenuAction(action: string) {
    if (action === 'back') codeNav.goBack();
    else if (action === 'forward') codeNav.goForward();
    else if (action === 'symbolsInWorkspace') omnibox.open('#');
    else if (action === 'symbolsInFile') omnibox.open('@');
    else if (action === 'goToLine') omnibox.open(':');
    else if (action === 'tools') omnibox.open('>');
    else if (action === 'findInFiles') openFindView();
    else if (action === 'replaceHistory') void openReplaceHistory();
    else if (action === 'closeColumn') closeActiveColumn();
    else if (action === 'refresh') void handleRefresh();
    else if ((action === 'find' || action === 'findReplace') && !codeNav.active) focusTitleSearch();
    else codeNav.active?.run(action as EditorAction);
  }

  /** A command from the field's list (see $lib/commands). */
  function runCommand(id: string) {
    if (id === 'toggleNames') searchState.toggleNamesOnly();
    else if (id === 'toggleSidebar') toggleSidebar();
    else if (id === 'split') layout.split('right');
    else if (id === 'splitDown') layout.split('down');
    else if (id === 'reopenClosed') layout.reopenClosed();
    else if (id === 'newDocument') void handleNewDoc();
    else if (id === 'addFolder') void handleAddFolder();
    else if (id === 'settings') void openSettings();
    else if (id === 'showHidden') void getConfig().then((c) => setShowHidden(!c.show_hidden)).catch((e) => { statusText = `Show Hidden Files: ${e}`; });
    else runMenuAction(id);
  }

  // ---------------------------------------------------------------------------
  // Toolbar actions
  // ---------------------------------------------------------------------------
  async function handleNewDoc() {
    const dir = appSettings.newDocPath.trim() || (folders[0]?.path ?? '');
    if (!dir) {
      statusText = 'Set a default path in Settings → General → New document.';
      return;
    }
    const name     = resolveNameTemplate(appSettings.newDocNameTemplate);
    const fullPath = dir.replace(/\/+$/, '') + '/' + name;
    try {
      await createNewFile(fullPath);
      await reload();
      openFile(fullPath);
    } catch (e) {
      statusText = `Error creating file: ${e}`;
    }
  }

  async function handleAddFolder() {
    let selected: string | null;
    try { selected = await pickDirectory('Add folder to index'); }
    catch (e) { statusText = `Error: ${e}`; return; }
    if (!selected) return;
    statusText = `Indexing ${selected}… (in background)`;
    isIndexing = true;
    try {
      // Returns immediately; indexing runs on a background thread and fires
      // `index_updated` when done (handled below → reload + clear indicator).
      await indexFolder(selected);
    } catch (e) {
      statusText = `Error: ${e}`;
      isIndexing = false;
    }
  }

  /** View › Refresh Index: `index_updated` answers when the scan is done, changes or not. */
  async function handleRefresh() {
    if (!folders.length) return;
    isIndexing = true;
    statusText = 'Refreshing the index…';
    try { await reindexAll(); }
    catch (e) { statusText = `Refresh failed: ${e}`; isIndexing = false; }
  }

  async function handleRemoveFolder(path: string) {
    // Its files stay on disk, but their tabs close: offer to save first.
    if (!(await closePathGuarded(path, true, { autoSave: appSettings.autoSaveOnBlur }))) return;
    await removeFolder(path);
    await reload();
  }

  // ---------------------------------------------------------------------------
  // Context menu actions (file tree right-click)
  // ---------------------------------------------------------------------------
  async function handleCtxRename(path: string, _isDir: boolean) {
    const oldName = path.split('/').pop() ?? '';
    const newName = await dialog.prompt('Rename to:', oldName);
    try {
      const newPath = renameTarget(path, newName);
      if (!newPath) return;
      await renameFsItem(path, newPath);
      documents.rename(path, newPath);
      layout.renamePath(path, newPath);
      const pins = renamePins(appSettings.pinnedPaths, path, newPath);
      if (pins.some((p, i) => p !== appSettings.pinnedPaths[i])) setPins(pins);
      await reload();
    } catch (e) { statusText = `Rename failed: ${e instanceof Error ? e.message : e}`; }
  }

  async function handleCtxCopy(path: string) {
    try { await navigator.clipboard.writeText(path); }
    catch { statusText = 'Could not copy path to clipboard.'; }
  }

  async function handleCtxDuplicate(path: string) {
    const dir  = path.split('/').slice(0, -1).join('/');
    const base = path.split('/').pop() ?? 'file';
    const dot  = base.lastIndexOf('.');
    const stem = dot > 0 ? base.slice(0, dot) : base;
    const ext  = dot > 0 ? base.slice(dot)    : '';
    const dest = `${dir}/${stem} copy${ext}`;
    try {
      await copyFile(path, dest);
      await reload();
    } catch (e) { statusText = `Duplicate failed: ${e}`; }
  }

  async function handleCtxDelete(path: string, isDir: boolean) {
    const label = isDir ? 'folder and all its contents' : 'file';
    if (!await dialog.confirm(`Delete ${label} "${path.split('/').pop()}"?`, { okLabel: 'Delete', danger: true })) return;
    try {
      await deleteFsItem(path);
      layout.closePath(path, isDir);
      documents.discard(path, isDir);
      await reload();
    } catch (e) { statusText = `Delete failed: ${e}`; }
  }

  // ---------------------------------------------------------------------------
  // Settings window
  // ---------------------------------------------------------------------------
  async function openSettings(show?: SettingsPlace) {
    // Created (or raised, if already open) by the backend.
    try { await openSettingsWindow(show); }
    catch (e) { statusText = `Could not open Settings: ${e}`; }
  }

  // ---------------------------------------------------------------------------
  // Lifecycle
  // ---------------------------------------------------------------------------
  onMount(() => {
    // The listeners below are registered asynchronously, so collect their
    // cleanups as they arrive (an async onMount's return value is ignored).
    const cleanups: (() => void)[] = [];
    let disposed = false;
    const keep = (fn: () => void) => { if (disposed) fn(); else cleanups.push(fn); };

    // The backend re-indexes on launch and every five minutes, for the whole
    // app; each finished job announces itself with index_updated (below).
    reload();
    window.addEventListener('storage', handleStorage);
    keep(() => window.removeEventListener('storage', handleStorage));

    // Notice edits made to open files outside the app: as soon as the window
    // comes back to the front, and every few seconds while it is visible.
    const checkDisk = () => void documents.checkDisk();
    window.addEventListener('focus', checkDisk);
    keep(() => window.removeEventListener('focus', checkDisk));
    // Leaving the window: keep the unsaved edits now, not up to a second later.
    const flushBackups = () => void backups.flush();
    window.addEventListener('blur', flushBackups);
    keep(() => window.removeEventListener('blur', flushBackups));
    const diskPoll = window.setInterval(() => {
      if (document.visibilityState === 'visible') checkDisk();
    }, 3000);
    keep(() => window.clearInterval(diskPoll));

    (async () => {
      keep(await onIndexUpdated(() => {
        reload();
        // A background index job just finished — clear the "indexing" indicator.
        isIndexing = false;
        statusText = 'Index updated.';
      }));
      // Files changed on disk (the watcher, or a file operation): patch the
      // file list rather than fetching all of it again, and let open
      // documents look at their files now instead of at the next poll.
      keep(await onIndexChanged((c) => {
        allFiles = applyPatch(allFiles, c);
        recentPatches = [...recentPatches.slice(-49), { seq: ++patchSeq, change: c }];
        void documents.checkDisk();
        // Files gone (or a missing folder's back): is an indexed folder itself gone? The title
        // bar's amber chip says so (OCU-50). Only then: a growing log changes files all the time.
        if (c.removed.length || (c.upserted.length && folders.some((f) => f.exists === false))) {
          void getFolders().then((f) => { folders = f; }).catch(() => {});
        }
      }));
      // Reflect any background scan (folder add, extension change, rebuild) in the
      // indicator, not only main-window folder adds. index_progress fires per
      // batch; index_updated (above) clears it when the job finishes.
      keep(await onIndexProgress((p) => {
        if (p.done < p.total) {
          isIndexing = true;
          statusText = `${p.folder} — ${p.done.toLocaleString()} / ${p.total.toLocaleString()}`;
        }
      }));
      // Cross-window settings sync: `storage` events don't cross separate
      // WKWebViews, so the settings window also broadcasts a Tauri event.
      keep(await onSettingsChanged(() => {
        appSettings = loadSettings();
      }));
      // The user's own colour schemes: read now, and again when the settings change them.
      void loadCustomSchemes();
      keep(await onSchemesChanged(() => void loadCustomSchemes()));
      // Another window saved a file: pick up the new text where it's open here.
      keep(await onFileSaved((e) => documents.savedElsewhere(e.path, e.mtime)));
      keep(await findView.listen());

      // Quit (⌘Q) and closing the window both check for unsaved edits first.
      // On Quit the backend asks each window in turn; this one answers.
      let quitting = false;
      keep(await onQuitRequested(async () => {
        if (quitting) return;
        quitting = true;
        try {
          const ok = await confirmDiscard(documents.dirtyPaths, { autoSave: appSettings.autoSaveOnBlur });
          // Saved, or given up on purpose: nothing to keep for the next start.
          if (ok) await backups.dropAll();
          await (ok ? confirmQuit() : cancelQuit());
        } finally {
          quitting = false;
        }
      }));
      keep(await onMenuNewDocument(() => { void handleNewDoc(); }));
      keep(await onMenuGo(runMenuAction));
      if (!isMac) {
        const { listen } = await import('@tauri-apps/api/event');
        const read = () => getConfig().then((c) => { hiddenShown = c.show_hidden; }).catch(() => {});
        keep(await listen(SHOW_HIDDEN_CHANGED, () => void read()));
        void read();
      }
      // Updates (OCU-56): Check for Updates…, the daily check's chip, the download's progress.
      keep(await updates.listen());
      if (windowInit.check_updates) void updates.check();
      // A tab dragged out of another Kairo window and let go over this one: it goes
      // into the pane under the pointer, at that slot (see `drop_tab` in windows.rs).
      keep(await onTabReceived(({ tab, x, y }) => {
        const hit = hitTest(document, x, y);
        layout.receiveTab(tab.path, tab.mode, hit ? { paneId: hit.paneId, index: hit.zone === 'row' ? hit.index : undefined } : null);
      }));
      // Files another app handed Kairo (Finder's Open With, Skein's Open Logs in Kairo; OCU-37):
      // each in a tab of the active pane, read-only (the backend granted them for reading only).
      // Listening first, then taking what already waits (a cold start), so none is missed.
      const takeHanded = async () => {
        try {
          for (const path of await takeHandedFiles()) openFile(path);
        } catch { /* nothing to open */ }
      };
      keep(await onFilesHanded(() => void takeHanded()));
      void takeHanded();
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      keep(await getCurrentWindow().onCloseRequested(async (e) => {
        if (!(await confirmDiscard(documents.dirtyPaths, { autoSave: appSettings.autoSaveOnBlur }))) e.preventDefault();
        else await backups.dropAll();
      }));

      // Native drag-drop. Files open in the pane under the cursor. Folders,
      // wherever they land, are the backend's: it adds each as an indexed
      // folder, or finds the one already holding it, and reports back in
      // `folders-dropped` (see `handle_drops` in windows.rs).
      keep(await onDragFolders((f) => { dragFolders = f; }));
      keep(await onFoldersDropped(foldersDropped));
      const { getCurrentWebview } = await import('@tauri-apps/api/webview');
      keep(await getCurrentWebview().onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === 'enter' || p.type === 'over') {
          dragging = true;
          if (p.type === 'enter') dragPaths = p.paths;
          // (Re-checked on every move: the backend's `drag-folders` may land
          // after the webview's `enter`.)
          const folderPaths = new Set(dragFolders.map((f) => f.path));
          const filesToo = dragPaths.some((x) => !folderPaths.has(x));
          // Only folders, over a visible sidebar: the sidebar says what happens.
          const hit = filesToo || !sidebarVisible ? hitAt(p.position.x, p.position.y) : null;
          layout.fileDrop = hit ? { hit, ...checkFileDrop(hit) } : null;
        } else if (p.type === 'leave') {
          dragging = false;
          dragFolders = [];
          layout.fileDrop = null;
        } else if (p.type === 'drop') {
          dragging = false;
          const hit = hitAt(p.position.x, p.position.y);
          layout.fileDrop = null;
          const folderPaths = new Set(dragFolders.map((f) => f.path));
          dragFolders = [];
          const paths = (p.paths ?? []).filter((x) => !folderPaths.has(x));
          if (!paths.length) return;
          // Dropped on a Regex Checker (not on its edge): the first file becomes what it tests on.
          const under = hit && !isSide(hit.zone) ? layout.paneById(hit.paneId) : undefined;
          const onTab = under ? layout.activePath(under) : null;
          if (onTab && isRegexChecker(onTab)) { layout.setActivePane(hit!.paneId); testOn(onTab, paths.shift()!); }
          // The rest open in the pane under the pointer, or a new one on the edge it is over.
          focusFileDrop(hit);
          for (const path of paths) openFile(path);
        }
      }));
    })();

    return () => {
      disposed = true;
      cleanups.forEach((fn) => fn());
    };
  });

  // ── Folders dragged onto the window ────────────────────────────────────────
  /** The folders in the drag now over this window, as the backend described them. */
  let dragFolders = $state<DroppedFolder[]>([]);
  let dragging = $state(false);
  /** Every path in that drag, files and folders. */
  let dragPaths: string[] = [];

  /** What the sidebar says while folders are dragged over the window. */
  const sidebarDropLabel = $derived.by(() => {
    if (!dragging || !dragFolders.length) return null;
    if (dragFolders.length > 1) {
      const fresh = dragFolders.filter((f) => !f.inside).length;
      return fresh ? `Add ${fresh} folder${fresh > 1 ? 's' : ''}` : `Show ${dragFolders.length} folders`;
    }
    const f = dragFolders[0];
    return f.inside ? `Show ‘${f.name}’` : `Add ‘${f.name}’`;
  });

  function foldersDropped(dropped: DroppedFolder[]) {
    const failed = dropped.filter((f) => f.error);
    const added = dropped.filter((f) => !f.inside && !f.error);
    const known = dropped.filter((f) => f.inside);
    if (added.length) {
      isIndexing = true;
      sidebarVisible = true;
      statusText = added.length === 1
        ? `Indexing ${added[0].canonical}… (in background)`
        : `Indexing ${added.length} folders… (in background)`;
      void reload();
    } else if (known.length) {
      const f = known[0];
      const root = f.inside!.split('/').pop();
      revealInSidebar(f.canonical, true);
      statusText = f.inside === f.canonical
        ? `‘${f.name}’ is already indexed`
        : `‘${f.name}’ is already indexed, in ‘${root}’`;
    }
    if (failed.length) statusText = `Could not add ‘${failed[0].name}’: ${failed[0].error}`;
  }

  // A physical drop position as the split view's hit test sees it (CSS px): the pane under it,
  // and its tab row, centre or edge.
  function hitAt(px: number, py: number): Hit | null {
    const dpr = window.devicePixelRatio || 1;
    return hitTest(document, px / dpr, py / dpr);
  }
</script>

<svelte:window onkeydowncapture={handleLinuxKeydown} onkeydown={handleAppKeydown} bind:innerWidth={windowWidth} />

<div class="app-layout">
  <!-- Custom title bar (macOS overlay traffic lights).
       One mousedown handler on the bar itself: it bubbles from the drag zones,
       and skips the buttons/search via a target check. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="title-bar tk-topbar" class:tk-mac={isMac} onmousedown={onTitleBarMouseDown} bind:clientWidth={barWidth}>
    {#if !isMac}
      <WindowButtons
        onclose={() => void windowAction('close')}
        onminimise={() => void windowAction('minimize')}
        onmaximise={() => void windowAction('toggleMaximize')}
      />
      <AppMenu groups={menuGroups} />
    {/if}
    <!-- Left drag zone -->
    <div class="title-drag"></div>

    <!-- Centered search -->
    <div class="title-search" class:expanded={query.length > 0 || omniOpen} bind:clientWidth={searchWidth}>
      <SearchInput
        bind:value={query}
        onchange={() => {}}
        placeholder={namesOnly ? 'Search file and folder names' : 'Search, or > @ # :'}
        shortcut={isMac ? '⌘K' : 'Ctrl+K'}
        toggles
        names
        onShiftEnter={() => { if (parsed.mode === 'search' && !namesOnly) sendQueryToFind(parsed.text); }}
        onKey={onFieldKey}
        onFocusChange={(f) => { fieldFocused = f; omniOpen = f; }}
      />
    </div>

    <!-- Middle drag zone (between search and actions) -->
    <div class="title-drag"></div>

    <!-- What needs you (OCU-50): theme-kit's chips, shown only while something does. -->
    {#if chips.length}
      <div class="title-chips" style:width="{chipsRoom}px">
        <BarChips {chips} onopen={openStatus}>
          {#snippet icon(chip)}
            {#if chip.icon === 'gone'}<TriangleAlert size={11} />{:else if chip.icon === 'follow'}<Logs size={11} />{:else if chip.icon === 'update'}<CircleArrowDown size={11} />{:else}<FilePen size={11} />{/if}
          {/snippet}
        </BarChips>
      </div>
    {/if}

    <!-- Action buttons -->
    <div class="title-actions tk-bar-actions" bind:clientWidth={actionsWidth}>
      <button class="tk-icon-btn new-doc-btn" onclick={handleNewDoc} title="New document" aria-label="New document"><Plus size={14} /></button>
      <button class="tk-icon-btn" class:tk-on={sidebarVisible} onclick={toggleSidebar} title={isMac ? 'Toggle sidebar (⌘B)' : 'Toggle sidebar (Ctrl+B)'}>
        <PanelLeft size={14} />
      </button>
      <!-- The family's split button: ⌘\ (a second view on the right); its arrow holds ⌘⇧\ and
           the layouts. -->
      <SplitButton
        onsplit={() => layout.split('right')}
        splitLabel="New Pane on the Right"
        ondown={() => layout.split('down')}
        rightKey={isMac ? '⌘\\' : 'Ctrl+\\'}
        downKey={isMac ? '⌘⇧\\' : 'Ctrl+Shift+\\'}
        current={layout.currentLayout}
        onlayout={(name) => layout.applyLayout(name)}
        oneven={() => layout.evenOut()}
      />
      <button class="tk-icon-btn" class:tk-on={!!compare} onclick={toggleCompare} disabled={!compare && !comparePaths} title={compare ? 'Close compare' : 'Compare the two columns'}>
        <GitCompare size={14} />
      </button>
      <button class="tk-icon-btn" onclick={handleAddFolder} disabled={isIndexing} title="Add folder to index">
        <FolderPlus size={14} />
      </button>
      <button class="tk-icon-btn" onclick={() => void openSettings()} title="Settings">
        <Settings size={14} />
      </button>
    </div>
  </div>

  {#if omniOpen && omniItems.length}
    <Omnibox
      items={omniItems}
      selected={omniSelected}
      hints={omniHints}
      onPick={(i) => { const item = omniItems[i]; if (item) runItem(item); }}
      onHover={(i) => { omniSelected = i; movedFor = query; }}
    />
  {/if}

  <div class="content-row">
    <Sidebar
      query={sidebarQuery}
      {folders}
      {allFiles}
      {resultMap}
      {selectedPath}
      {isIndexing}
      {statusText}
      settings={appSettings}
      visible={sidebarVisible}
      overlay={narrow}
      reveal={revealRequest}
      dropLabel={sidebarDropLabel}
      searchTruncated={namesOnly ? false : searchTruncated}
      searchError={namesOnly ? nameSearch.error : searchError}
      {named}
      {namedFolders}
      onShowFolder={(p) => { omniOpen = false; blurField(); revealInSidebar(p, true); }}
      onRefresh={() => void handleRefresh()}
      onUsage={(folder) => void openSettings({ section: 'files', usage: true, folder })}
      pinned={appSettings.pinnedPaths}
      onPins={setPins}
      nameMarker={sidebarNameMarker}
      {namesOnly}
      onSelect={openFromSidebar}
      onRemoveFolder={handleRemoveFolder}
      onCtxRename={handleCtxRename}
      onCtxCopy={handleCtxCopy}
      onCtxDuplicate={handleCtxDuplicate}
      onCtxDelete={handleCtxDelete}
      references={codeNav.references}
      onOpenPlace={(p) => codeNav.jump(p)}
      onCloseReferences={() => codeNav.closeReferences()}
      onOpenFile={openFile}
      onCompare={(a, b) => (compare = { a, b })}
    />

    {#if historyPick}
      <QuickPick
        filter
        title="Replace History"
        placeholder="Earlier Replace All — pick one to undo it"
        items={historyPick.items}
        emptyText="No Replace All in the last 7 days"
        onPick={(i) => { const b = historyPick?.batches[i]; historyPick = null; if (b) void undoBatch(b); }}
        onClose={() => (historyPick = null)}
      />
    {/if}

    {#if compare}
      <DiffView a={compare.a} b={compare.b} settings={appSettings} onClose={() => (compare = null)} />
    {:else}
      <EditorArea query={contentQuery} settings={appSettings} />
    {/if}
  </div>
</div>

<!-- Floating ghost that follows the cursor while a tab is being dragged -->
<Dialog />
<UpdateDialog />

<style>
  .app-layout {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
  }

  /* Custom title bar */
  /* The family's top bar (theme-kit .tk-topbar: 30 px, the toolbar surface; on macOS .tk-mac,
     80 px clear of the traffic lights); only what is Kairo's own is here. */
  .title-bar {
    position: relative;
    max-height: 30px;
    flex-shrink: 0;
    overflow: hidden;
  }

  /* The status chips' room (OCU-50): all of it from the search to the actions (chipsRoom), so
     theme-kit's auto form measures what there is; the chips sit at its right end, and the empty
     part still drags the window. */
  .title-chips {
    display: flex;
    flex: 0 1 auto;
    justify-content: flex-end;
    min-width: 0;
    margin-right: 6px;
    overflow: hidden;
  }

  /* fills space left of search, acts as drag region */
  .title-drag {
    flex: 1;
    height: 100%;
    min-width: 12px;
    cursor: default;
  }

  /* search pill — absolutely centered in the window, independent of the
     traffic-lights padding and the action buttons on the right */
  .title-search {
    position: absolute;
    left: 50%;
    top: 0;
    height: 100%;
    transform: translateX(-50%);
    /* collapsed by default; expands while focused or holding a query */
    width: 220px;
    transition: width var(--motion-base) var(--ease-standard);
    display: flex;
    align-items: center;
    z-index: 2;
  }
  .title-search:focus-within,
  .title-search.expanded {
    width: 380px;
  }
  /* override SearchInput margin/padding so it fits flush in the title bar */
  .title-search :global(.search-wrap) {
    margin: 0;
    padding: 0;
    width: 100%;
  }
  /* trim the field so the focus ring clears the 30px title bar */
  .title-search :global(.search-input) {
    padding-top: 3px;
    padding-bottom: 3px;
  }


  /* Icon buttons are theme-kit's .tk-icon-btn (controls.css). */

  .content-row {
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    position: relative; /* for the ⌘T picker */
  }

  /* --- Tab drag ghost + selection lock --- */
  /* While a tab drag is in flight, nothing on the page may start a selection
     (the pointer travels over the editor text on its way to another column). */
  :global(body.tab-dragging),
  :global(body.tab-dragging *) {
    user-select: none !important;
    -webkit-user-select: none !important;
    cursor: grabbing !important;
  }

</style>
