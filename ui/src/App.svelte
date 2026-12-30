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
    takeDrop,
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
    windowWork,
    transfersEnding,
    onMenuNewDocument,
    onMenuGo, onOpenGuide,
    onTabReceived,
    type HandedTab,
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
    backupList, tunnelsWaiting,
  } from '$lib/tauri';
  import Sidebar from './components/Sidebar.svelte';
  import EditorArea from './components/EditorArea.svelte';
  import { sessions } from '$sessions/bridge.svelte';
  import { hasSession, tabs as sessionTabs } from '$sessions/tabs.svelte';
  import DiffView from './components/DiffView.svelte';
  import SearchInput from './components/SearchInput.svelte';
  import Dialog from './components/Dialog.svelte';
  import UpdateDialog from './components/UpdateDialog.svelte';
  import { forgetEditorStates } from './components/CodeEditor.svelte';
  import { forgetDiagramChoices } from '$lib/diagramTheme.svelte';
  import { forgetTabWidths } from '$lib/tabWidth.svelte';
  import { layout } from '$lib/layout.svelte';
  import { renamePins } from '$lib/pins';
  import { backups, wantedBackups } from '$lib/backups.svelte';
  import { hitTest, type Hit, type Rect } from '@krosis/theme-kit';
  import { AppMenu, BarChips, SplitButton, WindowButtons } from '@krosis/theme-kit/svelte';
  import { appMenu, linuxShortcut, paneOf } from '$lib/appMenu';
  import { dialogUp, helpAsked, placeOf } from '$lib/keyPlace';
  import { followKeys } from '$lib/customKeys.svelte';
  import { OS, isMac, label as keyLabel, shortcut, withKey } from '$lib/shortcuts';
  import { EDIT_COMMANDS, editCommand, type EditCommand } from '$lib/editCommands';
  import { checkFileDrop, focusFileDrop, isSide, uploadsAt } from '$lib/paneDrop';
  import { documents } from '$lib/documents.svelte';
  import { isWorkbook } from '$lib/preview';
  import { dialog } from '$lib/dialog.svelte';
  import { updates } from '$lib/updates.svelte';
  import { answerQuit, closeTab, closeTabs, closePathGuarded, confirmClose, saveDocument, saveOnLeave, saveOnTimer, unsavedNames } from '$lib/docActions';
  import { statusChips, statusMenu, type StatusState } from '$lib/statusChips';
  import { showContextMenu } from '$lib/contextMenu';
  import { configureTabMenu } from '$lib/tabMenu';
  import { configureNewMenu } from '$lib/newMenu';
  import { docName } from '$lib/docName';
  import { labels } from '$lib/labels.svelte';
  import { filesWith, labelNamed, labelTerm, labelTyped, splitLabels } from '$lib/labels';
  import { renameTarget } from '$lib/renameTarget';
  import { fileKinds } from '$lib/fileKind.svelte';
  import { searchState } from '$lib/searchState.svelte';
  import { findView } from '$lib/findView.svelte';
  import { revealLine } from '$lib/reveal.svelte';
  import { codeNav, type EditorAction, type Place } from '$lib/codeNav.svelte';
  import { toolHost } from '$lib/toolbox.svelte';
  import { openGuide, topicFor } from '$lib/guide/store.svelte';
  import { checkers, isRegexChecker, noteActive, sourceOf, testOn } from '$lib/regexcheck/store.svelte';
  import QuickPick, { type PickItem } from './components/QuickPick.svelte';
  import Omnibox, { type OmniItem, sideOf } from './components/Omnibox.svelte';
  import { sessionIcon } from '$sessions/sessionIcon';
  import type { FoundHost } from '$sessions/hostSearch';
  import type { ControlRun } from '$sessions/control';
  import { omnibox } from '$lib/omnibox.svelte';
  import { COMMANDS, isSessionCommand } from '$lib/commands';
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
  import { Settings, PanelLeft, GitCompare, Logs, FilePen, TriangleAlert, CircleArrowDown, Unplug, Bell, ArrowLeftRight, CircleQuestionMark, Tag } from '$lib/icons';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';

  // Each document window is its own workspace, so each keeps its layout under
  // its own key (`main` keeps the original one).
  const thisWindow = getCurrentWebviewWindow();
  const LAYOUT_KEY = thisWindow.label === 'main' ? 'kairo-layout' : `kairo-layout:${thisWindow.label}`;

  /** Set by the backend when it creates the window (see windows.rs). */
  const windowInit = (window as unknown as {
    __KAIRO_INIT__?: {
      fresh?: boolean;
      open?: HandedTab | null;
      /** Check for Updates… chosen with no window open: run it once loaded (OCU-56). */
      check_updates?: boolean;
      /** Settings › About asked for this topic of the guide with no window open. */
      guide?: string | null;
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
  if (windowInit.open?.kind === 'file') layout.openFile(windowInit.open.path, windowInit.open.mode);
  else if (windowInit.open) sessionTabs.receive(windowInit.open.session, windowInit.open.live);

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
  let searchUnread = $state(0);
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
    for (const t of layout.fileTabs) legacy.add(t.path);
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

  // Another tab or pane in front: the document before it is left, though the editor may keep the
  // keyboard (a click on a tab does not take it). Edits a backup brought back wait for an answer.
  let inFront: string | null = null;
  function leave(path: string | null) {
    if (path && appSettings.autoSaveOnBlur && !documents.isRestored(path)) void saveOnLeave(path);
  }
  $effect(() => {
    const now = layout.selectedPath;
    untrack(() => {
      const left = inFront;
      inFront = now;
      if (left !== now) leave(left);
    });
  });

  const autoSaveMinutes = $derived(appSettings.autoSaveMinutes);
  $effect(() => {
    if (!autoSaveMinutes) return;
    const timer = setInterval(() => void saveOnTimer(), autoSaveMinutes * 60_000);
    return () => clearInterval(timer);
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
        if (!layout.fileTabs.some((t) => t.path === b.path)) layout.openFile(b.path);
      } catch { /* that one stays kept, for the next start */ }
    }
  }
  void restoreBackups();

  // Free the documents no tab shows any more (ones with unsaved edits stay).
  $effect(() => {
    const open = new Set(layout.fileTabs.map((t) => t.path));
    const tabIds = new Set(layout.panes.flatMap((p) => p.tabs.map((t) => t.id)));
    // Documents a Regex Checker tests on stay loaded (a file dropped on it has no tab).
    const tested = Object.values(checkers.sessions).map((c) => sourceOf(c)).filter((p): p is string => !!p);
    untrack(() => {
      checkers.forget(open);
      documents.retain(new Set([...open, ...tested]));
      forgetEditorStates(tabIds);
      forgetDiagramChoices(tabIds);
      forgetTabWidths(tabIds);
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
  // compares the documents in front in the first two panes that show one (a terminal is passed over).
  // With a session in front there is nothing to compare: it is about documents.
  let compare = $state<{ a: CompareSource; b: CompareSource } | null>(null);
  const comparePaths = $derived.by(() => {
    if (layout.activeTab?.session) return null;
    const [a, b] = layout.panes.map((p) => layout.activePath(p)).filter((p) => !!p);
    // An Excel file has no text to compare.
    return a && b && !isWorkbook(a) && !isWorkbook(b) ? { a, b } : null;
  });

  // ── Sessions (docs/one-app/PLAN.md §2.1) ──────────────────────────────────
  // Terminals live in a flat layer under the split view, a chunk loaded with the first session tab
  // or when the sidebar first shows the hosts, or a host is chosen in the search field. A tunnel that starts with the app needs it too: the
  // layer asks for the login.
  // It stays outside the editor area, which Compare replaces: unmounting a terminal ends it.
  let placed = $state<Map<string, Rect>>(new Map());
  const NOWHERE = new Map<string, Rect>();
  let SessionLayer = $state.raw<typeof import('./sessions/Sessions.svelte').default | null>(null);
  let tunnelsAtStart = $state(false);
  onMount(() => {
    tunnelsWaiting().then((yes) => { tunnelsAtStart = yes; }, (e) => console.warn('tunnels:', e));
  });
  // Text to run in a terminal, from a note or `kairo run` (skein/src-tauri/src/control.rs). Heard here:
  // the terminals may not be loaded yet. Sent to this window only, so not a global listen().
  onMount(() => {
    const here = getCurrentWebviewWindow();
    const heard = [
      here.listen<{ id: number }>('control-list', ({ payload }) => void invoke('control_reply', { id: payload.id, code: 0, error: null, data: sessions.ui?.openTabs() ?? [] })),
      here.listen<ControlRun>('control-run', ({ payload }) => withSessions((ui) => ui.runText(payload))),
      here.listen<{ id: number }>('control-gone', ({ payload }) => sessions.ui?.dropRun(payload.id)),
    ];
    return () => { for (const h of heard) void h.then((stop) => stop()); };
  });
  // Where the separate Skein app was used, its import is offered once: the first window to ask gets a yes.
  onMount(() => {
    invoke<boolean>('skein_offer').then(async (yes) => {
      if (!yes) return;
      const go = await dialog.confirm('Bring your hosts over from Skein?', {
        okLabel: 'Choose What to Take…',
        detail: 'Skein was used on this computer. Kairo can take its hosts, macros, tunnels, logs and passwords, now or later from Settings › Connections. Skein’s own files stay as they are.',
      });
      if (go) void openSettings({ section: 'connections' });
    }, (e) => console.warn('the import from Skein:', e));
  });
  $effect(() => {
    if (SessionLayer || !(layout.sessionTabs.length || findView.view === 'hosts' || tunnelsAtStart || sessions.wanted)) return;
    import('./sessions/Sessions.svelte').then((m) => { SessionLayer = m.default; }, (e) => { statusText = `The terminals did not load: ${e}`; });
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

  $effect(() => { labels.show = appSettings.labelColour; });
  configureTabMenu({
    roots: () => folders.map((f) => f.path),
    revealInSidebar,
    rename: (path) => void handleCtxRename(path, false),
    compare: (a, b) => { compare = { a, b }; },
    autoSave: () => appSettings.autoSaveOnBlur,
    report: (message) => { statusText = message; },
  });

  configureNewMenu(runCommand);

  // Kinds for the pinned tabs' icons, from the same list as the sidebar.
  $effect(() => fileKinds.update(allFiles));

  // What this window would lose, kept known to the backend: Quit asks once, for every window.
  const sessionWork = () => ({
    terminals: sessionTabs.live().map((t) => t.title),
    changes: sessionTabs.tabs.filter((t) => t.db?.waiting).map((t) => t.title),
  });
  const work = $derived(JSON.stringify({ files: unsavedNames({ autoSave: appSettings.autoSaveOnBlur }), ...sessionWork() }));
  $effect(() => { windowWork(JSON.parse(work)).catch(() => {}); });

  // Persist the pane/tab layout whenever it changes.
  $effect(() => {
    const snap = layout.serialize();
    try {
      localStorage.setItem(LAYOUT_KEY, JSON.stringify(snap));
    } catch {
      // The storage is full: the tabs without the SQL typed in them.
      const bare = JSON.stringify(snap, (k, v) => (k === 'session' && v ? { ...v, sql: undefined, query: undefined, was: undefined } : v));
      try { localStorage.setItem(LAYOUT_KEY, bare); } catch (e) { console.error('the tabs could not be saved', e); }
    }
  });

  // The window title is hidden in the title bar, but names the window in the
  // Window menu, the Dock and Mission Control — so name its active document.
  $effect(() => {
    const name = layout.activeTab?.session?.title ?? selectedPath?.split('/').pop();
    thisWindow.setTitle(name ? `${name} — Kairo` : 'Kairo').catch(() => {});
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
  // The title-bar search shows its hits in the Files view; clearing it leaves
  // the sidebar open when another view has taken over, and brings the hosts back.
  let _queryWasActive = false;
  let hostsBeforeQuery = false;
  $effect(() => {
    const active = !!sidebarQuery.trim();
    if (active) {
      untrack(() => {
        if (!_queryWasActive) hostsBeforeQuery = sidebarVisible && findView.view === 'hosts';
        findView.view = 'index';
      });
      _queryWasActive = true;
      sidebarVisible = true;
    } else if (_queryWasActive) {
      _queryWasActive = false;
      if (untrack(() => findView.view) !== 'index') return;
      if (hostsBeforeQuery) findView.view = 'hosts';
      else sidebarVisible = false;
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
  let hiddenShown = $state(false);
  const databaseInFront = $derived(layout.activeTab?.session?.kind === 'database');
  const menuGroups = $derived(isMac ? [] : appMenu({ editor: !!codeNav.active, showHidden: hiddenShown, terminal: hasSession(layout.activeTab?.session?.kind), database: databaseInFront }, runMenuItem));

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

  /** Before anything in the page: Help Here, and on Linux the menu's keys, as a menu bar's are. Not over a dialog. */
  function handleKeydownFirst(e: KeyboardEvent) {
    if (dialogUp()) return;
    const id = helpAsked(e) ? 'helpHere' : isMac ? null : linuxShortcut(e, placeOf(e.target));
    if (!id) return;
    e.preventDefault();
    e.stopPropagation();
    // Holding Ctrl+W must not close a run of tabs.
    if (e.repeat && id !== 'back' && id !== 'forward') return;
    if (!goTo(id)) runMenuItem(id);
  }

  function handleAppKeydown(e: KeyboardEvent) {
    // Taken by the editor already (a key it handled isn't also a window shortcut).
    if (e.defaultPrevented || dialogUp()) return;
    const id = shortcut(e, OS, 'app', placeOf(e.target));
    if (!id) return;
    if (id === 'closeTab') {
      // The active tab; in an empty pane beside others, the pane. With nothing left the menu closes the window.
      if (closeActiveTab()) e.preventDefault();
    } else {
      e.preventDefault();
      if (!goTo(id) && !sessions.ui?.run(id)) runCommand(id);
    }
  }

  /** The keys that go to a pane or a tab, and the keyboard with them. False: not one of them. */
  function goTo(id: string): boolean {
    const p = layout.activePane;
    const tab = (n: number) => { const t = p.tabs[n]; if (t) layout.selectTab(p.id, t.id); };
    const at = p.tabs.findIndex((t) => t.id === p.activeTabId);
    const pane = paneOf(id), nth = /^tab([1-9])$/.exec(id), side = /^focus(Left|Right|Up|Down)$/.exec(id);
    // The pane at that place in reading order. Panes past the fourth have no number (OCU-39).
    if (pane !== null) layout.focusPaneAt(pane);
    else if (nth) tab(Number(nth[1]) - 1);
    else if (side) layout.focusNeighbour(side[1].toLowerCase() as 'left' | 'right' | 'up' | 'down');
    else if (id === 'nextTab') tab((at + 1) % p.tabs.length);
    else if (id === 'previousTab') tab((at - 1 + p.tabs.length) % p.tabs.length);
    else return false;
    void tick().then(() => {
      if (layout.activeTab?.session) return sessions.focus();
      // Never left in a terminal that is no longer in front: what is typed next would go to it.
      (document.activeElement as HTMLElement | null)?.blur();
      codeNav.active?.focus();
    });
    return true;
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
  const chips = $derived([...(sessions.ui?.chips() ?? []), ...statusChips(status)]);
  /** The host in front is in a folder that warns (SKEIN-44): the bar takes its colour. */
  const warning = $derived(layout.activeTab?.session ? (sessions.ui?.warning() ?? null) : null);

  function openStatus(kinds: string[], at: { x: number; y: number }) {
    if (kinds.length === 1 && kinds[0] === 'update') {
      updates.showOffered();
      return;
    }
    const ofSessions = sessions.ui?.chipMenu(kinds) ?? [];
    const rest = statusMenu(kinds, status, {
        // Once the tab is in front, ask its view for the end (it then counts the lines seen).
        openLog: (path) => { openFile(path); setTimeout(() => documents.followJump(path), 0); },
        open: (path) => openFile(path),
        saveAll: () => void (async () => { for (const p of documents.dirtyPaths) if (!(await saveDocument(p))) return; })(),
        stopFollowing: (path) => documents.unfollow(path),
        removeFolder: (path) => void handleRemoveFolder(path),
        showUpdate: () => updates.showOffered(),
    });
    void showContextMenu([...ofSessions, ...(ofSessions.length && rest.length ? ['separator' as const] : []), ...rest], at);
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
    // The search takes the labels out of it itself; without a word beside them it lists their files.
    const q = contentQuery.trim() || (askedLabels.length && !nameQuery.trim()) ? rawQuery : '';
    // A label given or taken while its files are listed.
    void askedFiles;

    if (!q) {
      results = [];
      searchTruncated = false;
      searchUnread = 0;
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
        searchUnread = r.unread;
        searchError = null;
      } catch (e) {
        if (cancelled) return;
        results = [];
        searchTruncated = false;
        searchUnread = 0;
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
  // (⇧⌘P, ⇧⌘O, ⌥⌘T and ⌃G open it so); the Name toggle (⌥⌘N) makes it a
  // search of file names only.
  // ---------------------------------------------------------------------------
  /** The user chose "Search contents for …" for a query starting with a prefix. */
  let literal = $state(false);
  let fieldFocused = $state(false);
  let omniOpen = $state(false);
  let omniSelected = $state(-1);
  /** The query under which the user last moved the selection (else it follows the default). */
  let movedFor: string | null = null;

  /** The query without its prefix, and without the labels it asks for (`label:runbook`), which narrow the search. */
  const typed = $derived(parseQuery(query, literal));
  const split = $derived(typed.mode === 'search' ? splitLabels(typed.text, searchState.options.regex) : { names: [], text: typed.text });
  const parsed = $derived({ mode: typed.mode, text: split.text });
  /** The labels asked for; one still being typed only counts once it names a label, or can't become one. */
  const askedLabels = $derived.by(() => {
    const part = split.names.length ? labelTyped(typed.text)?.part.trim().toLowerCase() : undefined;
    const begun = !!part && !labelNamed(labels.list, part) && labels.list.some((l) => l.name.toLowerCase().includes(part));
    return begun ? split.names.slice(0, -1) : split.names;
  });
  /** What the search is given: it takes the labels out itself (src/search.rs). */
  const rawQuery = $derived([...askedLabels.map(labelTerm), split.text].join(' ').trim());
  /** The files with those labels; null when none is asked for. One there is not: no file. */
  const askedFiles = $derived.by(() => {
    if (!askedLabels.length) return null;
    const ids = askedLabels.map((n) => labelNamed(labels.list, n)?.id ?? -1);
    return filesWith(labels.files, ids);
  });
  const namesOnly = $derived(searchState.namesOnly);
  /** The sidebar shows a search of names. A label alone lists files, whichever way is on. */
  const byName = $derived(namesOnly && !(askedLabels.length && !parsed.text.trim()));
  /** What the content search, and the highlighting in documents, look for. */
  const contentQuery = $derived(parsed.mode === 'search' && !namesOnly ? parsed.text : '');
  /** What the names-only search looks for. */
  const nameQuery = $derived(parsed.mode === 'search' && namesOnly ? parsed.text : '');
  /** The sidebar's search, of either kind. */
  const textQuery = $derived(contentQuery || nameQuery);
  const sidebarQuery = $derived(askedLabels.length ? rawQuery : textQuery);
  const indexedPaths = $derived(allFiles.map((f) => f.path));
  /** What names are looked for in. */
  const allPaths = $derived(askedFiles ? indexedPaths.filter((p) => askedFiles.has(p)) : indexedPaths);

  $effect(() => { if (!query) literal = false; });

  const nameSearch = $derived(
    nameQuery.trim() ? searchNames(nameQuery, allPaths, searchState.options, relativePath) : { matches: [], error: null },
  );
  /** What the sidebar lists: the content search's results, or the names-only matches. */
  const shownResults = $derived<SearchResult[]>(
    byName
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
  const allFolders = $derived(folderPaths(indexedPaths, folders.map((f) => f.path)));
  const namedFolders = $derived(
    textQuery.trim() && !askedFiles ? rankFolders(textQuery, allFolders, searchState.options, relativePath, 50) : [],
  );
  const sidebarNameMarker = $derived(textQuery.trim() ? makeNameMarker(textQuery, searchState.options, namesOnly) : null);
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

  // Hosts and open sessions among the results (docs/one-app/PLAN.md, 6.6). The hosts come with the
  // field's first use, in a small chunk; choosing one loads the terminals.
  let hostSearch = $state.raw<typeof import('$sessions/hostSearch') | null>(null);
  $effect(() => {
    if (!omniOpen) return;
    void (untrack(() => hostSearch) ? Promise.resolve(untrack(() => hostSearch)!) : import('$sessions/hostSearch')).then(
      (m) => { hostSearch = m; m.hostSearch.read(); },
      (e) => console.warn('hosts in search:', e),
    );
  });
  const withSessions = (act: (ui: NonNullable<typeof sessions.ui>) => void) => void sessions.want().then(act);

  function hostItem({ host: h, marks }: Pick<FoundHost, 'host' | 'marks'>, section: string, detail = h.group ?? undefined): OmniItem {
    const terminal = h.kind !== 'ftp' && h.kind !== 'postgres' && h.kind !== 'sqlite';
    return {
      key: `${section}:${h.alias}`, section, label: h.title ?? h.alias, marks: h.title ? undefined : marks,
      description: hostSearch?.hostText(h), detail, icon: sessionIcon(h.kind === 'ftp' ? 'files' : terminal ? 'ssh' : 'database'), color: h.iconColor ?? h.tabColor,
      run: () => withSessions((ui) => ui.connect(h.alias, null)),
      beside: (side) => withSessions((ui) => ui.connect(h.alias, side)),
      debug: !h.kind || h.kind === 'ssh' ? () => withSessions((ui) => ui.debug(h.alias)) : undefined,
    };
  }

  function addressItem(address: string, section: string, detail?: string): OmniItem {
    return {
      key: `${section}:${address}`, section, label: `Connect to ${address}`, detail, icon: sessionIcon(/^ftps?:/i.test(address) ? 'files' : 'ssh'),
      run: () => withSessions((ui) => ui.connectTarget(address, null)),
      beside: (side) => withSessions((ui) => ui.connectTarget(address, side)),
    };
  }

  /** The open sessions of this window; for `text`, those whose name or host holds it. */
  function sessionItems(text: string, section: string, limit: number): OmniItem[] {
    const t = text.toLowerCase();
    return layout.sessionTabs
      .filter((tab) => tab.id !== layout.activeTab?.id && (tab.session.title.toLowerCase().includes(t) || (tab.session.target ?? '').toLowerCase().includes(t)))
      .slice(0, limit)
      .map((tab) => ({
        key: `session:${tab.id}`, section, label: tab.session.title, icon: sessionIcon(tab.session.kind), detail: 'open',
        run: () => { layout.selectTab('', tab.id); sessions.focus(); },
      }));
  }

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
    const add = (key: string, label: string, description: string, detail: string | undefined, run: () => void, more?: Partial<OmniItem>) => {
      const score = commandScore(t, label);
      if (score === null || score < minScore) return;
      const m = t ? fuzzy(t, label) : null;
      scored.push({ score, item: { key, section: 'Commands', label, marks: m ? toRanges(m.positions) : undefined, description, detail, run, ...more } });
    };
    for (const c of COMMANDS) {
      if (c.editor && !ed) continue;
      if (c.terminal && !hasSession(layout.activeTab?.session?.kind) && !(c.database && databaseInFront)) continue;
      add(`cmd:${c.id}`, c.label, c.menu, keyLabel(c.id) || undefined, () => runCommand(c.id));
    }
    for (const c of sessions.ui?.commands() ?? []) {
      const { second } = c;
      add(`session:${c.id}`, c.label, 'Session', c.hint || undefined, c.run, second && { beside: () => second(), besideClick: c.secondClick });
    }
    if (withTools && ed) {
      ed.tools().forEach((tool, i) => add(`tool:${i}`, tool.label, `Tools · ${tool.description}`, tool.detail, tool.run));
    }
    if (t) scored.sort((a, b) => b.score - a.score);
    return scored.slice(0, limit).map((s) => s.item);
  }

  /** The guide's pages, for their topics: fetched with the first search, not at the start. */
  let guidePages = $state.raw<{ all: typeof import('$lib/guide/pages'); view: typeof import('$lib/guide/view') } | null>(null);
  let guideAsked = false;
  $effect(() => {
    if (guideAsked || !omniOpen || parsed.mode !== 'search' || parsed.text.trim().length < 2) return;
    guideAsked = true;
    Promise.all([import('$lib/guide/pages'), import('$lib/guide/view')]).then(([all, view]) => { guidePages = { all, view }; }, (e) => console.error('guide:', e));
  });

  /** Parts of the guide whose title fits `text`. */
  function guideItems(text: string, limit: number): OmniItem[] {
    if (!guidePages || text.length < 2) return [];
    const { all: { guide }, view } = guidePages;
    return [...guide.topics.values()]
      .filter((s) => view.here(s, OS))
      .map((s) => ({ s, score: commandScore(text, s.title) ?? -Infinity }))
      .filter((x) => x.score >= TIER_COMMAND)
      .sort((a, b) => b.score - a.score || a.s.level - b.s.level)
      .slice(0, limit)
      .map(({ s }) => {
        const m = fuzzy(text, s.title);
        const page = guide.pages.find((p) => p.path === s.page)!;
        return {
          key: `guide:${s.topic}`, section: 'Guide', label: s.title, marks: m ? toRanges(m.positions) : undefined,
          description: s.level > 1 ? page.title : 'Kairo Guide', icon: CircleQuestionMark, run: () => openGuide(s.topic),
        };
      });
  }

  const omniItems = $derived.by((): OmniItem[] => {
    if (!omniOpen) return [];
    const { mode, text } = parsed;
    const t = text.trim();
    const ed = codeNav.active;
    const out: OmniItem[] = [];
    if (mode === 'search') {
      // A label being typed: those that fit. Chosen, it is written out and the search goes on.
      const at = searchState.options.regex ? null : labelTyped(typed.text);
      if (at) {
        const part = at.part.trim().toLowerCase();
        for (const l of labels.list) {
          if (!l.name.toLowerCase().includes(part) || (part && l.name.toLowerCase() === part)) continue;
          const n = labels.counts.get(l.id) ?? 0;
          const i = l.name.toLowerCase().indexOf(part);
          out.push({
            key: `help:label:${l.id}`, section: 'Labels', label: l.name, marks: part ? [[i, i + part.length]] : undefined, icon: Tag, color: l.colour,
            detail: n === 1 ? '1 file' : `${n.toLocaleString()} files`, run: () => { query = `${typed.text.slice(0, at.at)}${labelTerm(l.name)} `; },
          });
        }
      }
      if (askedLabels.length && !t) return out;
      if (!t) {
        if (namesOnly || at) return out;
        // The open documents, and what each prefix does.
        const open = [...new Set(layout.fileTabs.map((tab) => tab.path))].slice(0, 6);
        for (const path of open) out.push(fileItem(path, 'Open'));
        out.push(...sessionItems('', 'Open', 6));
        for (const r of hostSearch?.hostSearch.recents('', 4) ?? []) {
          out.push(r.host ? hostItem({ host: r.host, marks: [] }, 'Last connected') : addressItem(r.target, 'Last connected'));
        }
        for (const h of PREFIX_HELP) {
          out.push({ key: `help:${h.prefix}`, section: 'Type first', label: `${h.prefix}  ${h.label}`, detail: keyLabel(h.id), run: () => { query = h.prefix; } });
        }
        if (labels.list.length) out.push({ key: 'help:label:', section: 'Type first', label: 'label:  files with a label', run: () => { query = 'label:'; } });
        return out;
      }
      const exact = exactNameMatches(t, allPaths);
      const files = rankFiles(t, allPaths, relativePath, namesOnly ? 8 : 6);
      const dirs = namedFolders.slice(0, 4);
      const dirItems = dirs.map((d) => folderItem(d.path, d.marks, d.dir));
      // Folders come after the files, unless one fits the query better than any file.
      const foldersFirst = dirs.length > 0 && dirs[0].score > (files[0]?.score ?? -Infinity);
      const found = namesOnly || !hostSearch ? [] : hostSearch.rankHosts(t, hostSearch.hostSearch.list, 5);
      const hostItems = [
        ...found.map((f) => hostItem(f, 'Hosts', f.host === hostNamed && !exact.length ? '⏎ connect' : undefined)),
        ...(namesOnly ? [] : (hostSearch?.hostSearch.recents(t, 2) ?? []).filter((r) => !r.host).map((r) => addressItem(r.target, 'Hosts', 'recent'))),
        ...(!namesOnly && hostSearch?.isAddress(t) ? [addressItem(t, 'Hosts')] : []),
        ...(namesOnly ? [] : sessionItems(t, 'Open sessions', 3)),
      ];
      // As the folders: after the files, unless one fits better.
      const hostsFirst = !!found.length && found[0].score > (files[0]?.score ?? -Infinity);
      if (hostsFirst) out.push(...hostItems);
      if (foldersFirst) out.push(...dirItems);
      for (const f of files) {
        out.push(fileItem(f.path, 'Files', f.marks, exact.length === 1 && exact[0] === f.path ? '⏎ open' : undefined));
      }
      if (!foldersFirst) out.push(...dirItems);
      if (!hostsFirst) out.push(...hostItems);
      if (namesOnly) return out;
      if (wsSymbols.q === t) wsSymbols.defs.slice(0, 4).forEach((d, i) => out.push(symbolItem(d, i, 'Symbols')));
      out.push(...commandItems(t, 4, TIER_COMMAND, false));
      out.push(...guideItems(t, 3));
      if (searching || contentFiles > 0) {
        out.push({
          key: 'contents', section: 'Contents', label: `Files that mention “${t}”`, description: 'in the sidebar',
          detail: searching && !contentFiles ? 'searching…' : `${contentFiles} file${contentFiles === 1 ? '' : 's'} · ${isMac ? '⌘' : 'Ctrl+'}⏎`,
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

  /** The host a search names whole. */
  const hostNamed = $derived(parsed.mode === 'search' && !namesOnly && omniOpen ? hostSearch?.exactHost(parsed.text, hostSearch.hostSearch.list) : undefined);

  /** The row ⏎ runs before any is chosen: an exact file name in a search, or a host's, or an address; the first row after a prefix. */
  const defaultSelected = $derived.by(() => {
    if (parsed.mode === 'search') {
      const t = parsed.text.trim();
      // A label begun: ⏎ takes the first that fits.
      if (omniItems[0]?.key.startsWith('help:label:') && labelTyped(typed.text)?.part) return 0;
      if (!t) return -1;
      if (namesOnly) return omniItems.length ? 0 : -1;
      const exact = exactNameMatches(t, allPaths);
      if (exact.length === 1) return omniItems.findIndex((i) => i.key === `Files:${exact[0]}`);
      if (exact.length) return -1;
      const host = hostNamed?.alias ?? (hostSearch?.isAddress(t) ? t : null);
      return host === null ? -1 : omniItems.findIndex((i) => i.key === `Hosts:${host}`);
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

  // ⇧⌘P, ⇧⌘O, ⌥⌘T, ⌃G (and the commands that open it): the field, with a prefix typed.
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
    const at = omniItems[omniSelected];
    const mod = isMac ? '⌘' : 'Ctrl+';
    if (at?.beside && /^(Hosts|Last connected)/.test(at.key)) return ['⏎ new tab', `${mod}⏎ right`, isMac ? '⇧⌘⏎ below' : 'Ctrl+Shift+⏎ below', ...(at.debug ? [`${isMac ? '⌥' : 'Alt+'}⏎ debug`] : [])];
    if (at?.beside) return ['⏎ loads it', `${mod}⏎ runs it, read-only`];
    if (namesOnly) return ['↑↓ choose', '⏎ open', `${keyLabel('toggleNames')} search contents again`];
    return ['↑↓ choose', '⏎ open', '⇧⏎ in Find', '> commands · @ symbols · # workspace · : line'];
  });

  function titleSearchInput(): HTMLInputElement | null {
    return document.querySelector<HTMLInputElement>('.title-search input');
  }

  function blurField() {
    titleSearchInput()?.blur();
    sessions.focus();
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

  function runItem(item: OmniItem, side: 'right' | 'down' | null = null, click = false) {
    // Rows that change the query keep the field and its list.
    if (item.key.startsWith('help:') || item.key === 'literal') {
      item.run?.();
      movedFor = null;
      return;
    }
    omniOpen = false;
    // A host or a session is no search: its words go. A file's stay, marked in its text.
    if (parsed.mode !== 'search' || item.icon) query = '';
    blurField();
    if (side && click && item.besideClick) item.besideClick();
    else if (side && item.beside) item.beside(side);
    else item.run?.();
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
    const chosen = omniOpen ? omniItems[omniSelected] : undefined;
    if (e.key === 'Enter' && sideOf(e) && !e.altKey && chosen?.beside) {
      e.preventDefault();
      runItem(chosen, sideOf(e));
      return true;
    }
    if (e.key === 'Enter' && e.altKey && !e.metaKey && !e.ctrlKey && !e.shiftKey && chosen?.debug) {
      e.preventDefault();
      runItem({ ...chosen, run: chosen.debug });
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
    documents.settleTyped();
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
    else if (action === 'newTerminal') sessions.newTerminal();
    else if ((action === 'find' || action === 'findReplace') && !codeNav.active) focusTitleSearch();
    // In a table F2 is Edit Cell: on Linux the menu has the key first.
    else if (action === 'rename' && document.activeElement?.closest('.table-view')) document.activeElement.dispatchEvent(new CustomEvent('edit-cell', { bubbles: true }));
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
    else if (id === 'indexUsage') void openSettings({ section: 'files', usage: true });
    else if (id === 'settings') void openSettings();
    else if (id === 'showHidden') void getConfig().then((c) => setShowHidden(!c.show_hidden)).catch((e) => { statusText = `Show Hidden Files: ${e}`; });
    else if (id === 'guide') openGuide();
    else if (id === 'helpHere') { const topic = topicFor(layout.activeTab, document.activeElement); if (topic) openGuide(topic); }
    else if (id === 'keyList') openGuide('reference.shortcuts');
    else if (id === 'whatsNew') openGuide('whats-new.latest');
    else if (isSessionCommand(id)) withSessions((ui) => void ui.run(id));
    else runMenuAction(id);
  }

  // ---------------------------------------------------------------------------
  // Toolbar actions
  // ---------------------------------------------------------------------------
  /** In the sidebar's status line; where that is not in sight, in a dialog. */
  function sayNewDoc(message: string) {
    if (sidebarVisible && findView.view === 'index') statusText = message;
    else void dialog.alert('No new document', message);
  }
  async function handleNewDoc() {
    const dir = appSettings.newDocPath.trim() || (folders[0]?.path ?? '');
    if (!dir) {
      sayNewDoc('Set a default path in Settings → General → New document.');
      return;
    }
    const name     = docName(appSettings.newDocNameTemplate);
    const dot = name.lastIndexOf('.');
    const [stem, ending] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    let fullPath = '';
    try {
      // A name of the day is taken by the day's second document: _2, _3, …
      for (let n = 1; ; n++) {
        fullPath = `${dir.replace(/\/+$/, '')}/${n > 1 ? `${stem}_${n}${ending}` : name}`;
        try { await createNewFile(fullPath); break; }
        catch (e) { if (n >= 99 || !/exists/i.test(String(e))) throw e; }
      }
      await reload();
      openFile(fullPath);
      // The cursor is in it once it has loaded: what is typed next is the document's.
      revealLine.request(fullPath, 1, 0);
    } catch (e) {
      sayNewDoc(`Error creating file: ${e}`);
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
    const leaveWindow = () => {
      documents.settleTyped();
      backups.note(wantedBackups(documents.docs, documents.untitled));
      void backups.flush();
      leave(layout.selectedPath);
    };
    window.addEventListener('blur', leaveWindow);
    // Anything but typing may need the text as it is now (documents.typed).
    const settle = (e: Event) => {
      if (!(e instanceof KeyboardEvent) || e.metaKey || e.ctrlKey || e.altKey || /^(F\d|Esc)/.test(e.key)) documents.settleTyped();
    };
    for (const what of ['keydown', 'pointerdown', 'contextmenu']) window.addEventListener(what, settle, true);
    keep(() => { for (const what of ['keydown', 'pointerdown', 'contextmenu']) window.removeEventListener(what, settle, true); });
    keep(() => window.removeEventListener('blur', leaveWindow));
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

      // Quit (⌘Q), the restart into an update and closing the window ask once, about unsaved
      // edits and terminals. On Quit the window in front asks for all; the others go by its answer.
      let quitting = false;
      keep(await onQuitRequested(async (ask) => {
        if (quitting) return;
        quitting = true;
        try {
          const answer = await answerQuit(ask, { autoSave: appSettings.autoSaveOnBlur });
          // Saved, or given up on purpose: nothing to keep for the next start.
          if (answer) await backups.dropAll();
          await (answer ? confirmQuit(answer) : cancelQuit());
        } finally {
          quitting = false;
        }
      }));
      keep(await onMenuNewDocument(() => { void handleNewDoc(); }));
      keep(await labels.follow());
      keep(await followKeys());
      keep(await onMenuGo(runCommand));
      keep(await onOpenGuide(openGuide));
      if (!isMac) {
        const { listen } = await import('@tauri-apps/api/event');
        const read = () => getConfig().then((c) => { hiddenShown = c.show_hidden; }).catch(() => {});
        keep(await listen(SHOW_HIDDEN_CHANGED, () => void read()));
        void read();
      }
      // Updates (OCU-56): Check for Updates…, the daily check's chip, the download's progress.
      keep(await updates.listen());
      if (windowInit.check_updates) void updates.check();
      if (windowInit.guide) openGuide(windowInit.guide);
      // A tab dragged out of another Kairo window and let go over this one: it goes
      // into the pane under the pointer, at that slot (see `drop_tab` in windows.rs).
      keep(await onTabReceived(({ tab, x, y }) => {
        const hit = hitTest(document, x, y);
        if (tab.kind === 'session') {
          const side = hit && hit.zone !== 'row' && hit.zone !== 'centre' && layout.canSplit(hit.paneId, hit.zone) ? hit.zone : undefined;
          sessionTabs.receive(tab.session, tab.live, hit ? { pane: hit.paneId, side, index: hit.zone === 'row' ? hit.index : undefined } : {});
          sessions.focus();
        } else layout.receiveTab(tab.path, tab.mode, hit ? { paneId: hit.paneId, index: hit.zone === 'row' ? hit.index : undefined } : null);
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
      // Settings › Library's Run on the current tab, where no session was ever opened (Sessions.svelte has the rest).
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      keep(await getCurrentWebviewWindow().listen('macro-test', () => {
        if (!sessions.ui) void dialog.alert('There is no terminal here to run the macro on.');
      }));
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      keep(await getCurrentWindow().onCloseRequested(async (e) => {
        if (!(await confirmClose({ ...sessionWork(), transfers: await transfersEnding().catch(() => []) }, { autoSave: appSettings.autoSaveOnBlur }))) e.preventDefault();
        else await backups.dropAll();
      }));

      // Native drag-drop. Files open in the pane under the cursor. Folders,
      // wherever they land, are the backend's: it adds each as an indexed
      // folder, or finds the one already holding it, and reports back in
      // `folders-dropped` (see `handle_drops` in windows.rs). Over a host's files
      // the drop is that panel's, and nothing happens here.
      keep(await onDragFolders((f) => { dragFolders = f; }));
      keep(await onFoldersDropped(foldersDropped));
      const { getCurrentWebview } = await import('@tauri-apps/api/webview');
      keep(await getCurrentWebview().onDragDropEvent(async (event) => {
        const p = event.payload;
        if (p.type === 'enter' || p.type === 'over') {
          if (p.type === 'enter') dragPaths = p.paths;
          // Without a path it is no file of this machine: a host's, on its way out of its panel.
          dragging = dragPaths.length > 0 && !uploads(p.position);
          if (!dragging) {
            layout.fileDrop = null;
            return;
          }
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
          if (uploads(p.position)) return;
          await takeDrop();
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

  const uploads = (at: { x: number; y: number }) => !!uploadsAt(at.x / (window.devicePixelRatio || 1), at.y / (window.devicePixelRatio || 1));

  // A physical drop position as the split view's hit test sees it (CSS px): the pane under it,
  // and its tab row, centre or edge.
  function hitAt(px: number, py: number): Hit | null {
    const dpr = window.devicePixelRatio || 1;
    return hitTest(document, px / dpr, py / dpr);
  }
</script>

<svelte:window onkeydowncapture={handleKeydownFirst} onkeydown={handleAppKeydown} bind:innerWidth={windowWidth} />

<div class="app-layout">
  <!-- Custom title bar (macOS overlay traffic lights).
       One mousedown handler on the bar itself: it bubbles from the drag zones,
       and skips the buttons/search via a target check. -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="title-bar tk-topbar" class:tk-mac={isMac} class:warn={!!warning} style:--bar-warn={warning?.colour ?? null} onmousedown={onTitleBarMouseDown} bind:clientWidth={barWidth}>
    {#if !isMac}
      <WindowButtons
        onclose={() => void windowAction('close')}
        onminimise={() => void windowAction('minimize')}
        onmaximise={() => void windowAction('toggleMaximize')}
      />
      <AppMenu groups={menuGroups} allowkey={() => placeOf(document.activeElement) !== 'terminal'} />
    {/if}
    {#if warning?.label}<span class="warn-label" style:background={warning.colour} style:color={warning.text}>{warning.label}</span>{/if}
    <!-- Left drag zone -->
    <div class="title-drag"></div>

    <!-- Centered search -->
    <div class="title-search" class:expanded={query.length > 0 || omniOpen} bind:clientWidth={searchWidth}>
      <SearchInput
        bind:value={query}
        onchange={() => {}}
        placeholder={namesOnly ? 'Search file and folder names' : 'Search, or > @ # :'}
        shortcut={keyLabel('searchField')}
        toggles
        names
        onShiftEnter={() => { if (parsed.mode === 'search' && !namesOnly) sendQueryToFind(typed.text); }}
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
            {#if chip.icon === 'gone'}<TriangleAlert size={11} />{:else if chip.icon === 'follow'}<Logs size={11} />{:else if chip.icon === 'update'}<CircleArrowDown size={11} />{:else if chip.icon === 'down'}<Unplug size={11} />{:else if chip.icon === 'notices'}<Bell size={11} />{:else if chip.icon === 'tunnels'}<ArrowLeftRight size={11} />{:else}<FilePen size={11} />{/if}
          {/snippet}
        </BarChips>
      </div>
    {/if}

    <!-- Action buttons -->
    <div class="title-actions tk-bar-actions" bind:clientWidth={actionsWidth}>
      <!-- What acts on the tab in front, shown only while it can; it comes and goes left of the three
           that stay, so those keep their place (docs/one-app/PLAN.md §6, D13). -->
      {#if compare || comparePaths}
        <button class="tk-icon-btn" class:tk-on={!!compare} onclick={toggleCompare} title={compare ? 'Close compare' : 'Compare the two files'} aria-label="Compare" aria-pressed={!!compare}>
          <GitCompare size={14} />
        </button>
      {/if}
      {@render sessions.ui?.bar()}
      <button class="tk-icon-btn" class:tk-on={sidebarVisible} onclick={toggleSidebar} title={withKey('Toggle sidebar', 'toggleSidebar')}>
        <PanelLeft size={14} />
      </button>
      <!-- The family's split button: ⌘\ (a second view on the right); its arrow holds ⌘⇧\ and
           the layouts. -->
      <SplitButton
        onsplit={() => layout.split('right')}
        splitLabel="New Pane on the Right"
        ondown={() => layout.split('down')}
        rightKey={keyLabel('split')}
        downKey={keyLabel('splitDown')}
        current={layout.currentLayout}
        onlayout={(name) => layout.applyLayout(name)}
        oneven={() => layout.evenOut()}
      />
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
      onPick={(i, side) => { const item = omniItems[i]; if (item) runItem(item, side, true); }}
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
      searchTruncated={byName ? false : searchTruncated}
      searchUnread={byName ? 0 : searchUnread}
      searchError={byName ? nameSearch.error : searchError}
      {named}
      {namedFolders}
      onShowFolder={(p) => { omniOpen = false; blurField(); revealInSidebar(p, true); }}
      onRefresh={() => void handleRefresh()}
      onUsage={(folder) => void openSettings({ section: 'files', usage: true, folder })}
      onNewDocument={() => void handleNewDoc()}
      onAddFolder={() => void handleAddFolder()}
      pinned={appSettings.pinnedPaths}
      onPins={setPins}
      nameMarker={sidebarNameMarker}
      namesOnly={byName}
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

    <div class="main-column">
      {@render sessions.ui?.banner()}
      <div class="work-area">
        {#if SessionLayer}<SessionLayer placed={compare ? NOWHERE : placed} settings={appSettings} sidebar={sidebarVisible} />{/if}
        {#if compare}
          <DiffView a={compare.a} b={compare.b} settings={appSettings} onClose={() => (compare = null)} />
        {:else}
          <EditorArea query={contentQuery} settings={appSettings} bind:placed />
        {/if}
      </div>
    </div>
    {@render sessions.ui?.side()}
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

  /* A session of a folder that warns (SKEIN-44): the bar leans towards the folder's colour, as
     Skein's, and says its name. */
  .title-bar.warn {
    background: color-mix(in srgb, var(--bar-warn, var(--danger)) 16%, var(--bg-toolbar));
    border-bottom-color: color-mix(in srgb, var(--bar-warn, var(--danger)) 55%, var(--border-divider));
  }
  .warn-label {
    flex: 0 1 auto;
    min-width: 0;
    max-width: 160px;
    overflow: hidden;
    padding: 1px 7px;
    border-radius: 4px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    position: relative; /* for the ⌥⌘T picker */
  }

  .main-column {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .work-area {
    position: relative; /* the sessions' layer */
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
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
