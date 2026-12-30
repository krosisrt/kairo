<script lang="ts">
  /**
   * The sessions' half of the window (docs/one-app/PLAN.md §2.1): every terminal, host files, replay
   * and query tab, in one flat layer under the split view, with the dialogs, prompts and menus they
   * need. Kairo's window loads it with the first session tab, or with
   * the sidebar's Hosts view (`App.svelte`) and never unmounts it.
   * Its tabs are the layout's; what the window draws for it (the banner, the side panel, the host list) and what it
   * asks of it go through `bridge.svelte.ts`. It was Skein's App.svelte.
   */
  import '@xterm/xterm/css/xterm.css';
  import './sessions.css';
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Icon from '$sessions/Icon.svelte';
  import TerminalPane from '$sessions/TerminalPane.svelte';
  import { modKey, plainKey, platform } from '$sessions/platform';
  import { plainInputs } from '$sessions/plainInput';
  import { linesToConfirm, preview } from '$sessions/paste';
  import { broadcastTargets, handedOffSessions, hasSession, openHere, tabs, type Tab, type TabKind, type Where } from '$sessions/tabs.svelte';
  import { UNCLEAR, unclearPassword, withoutPassword } from '$sessions/address';
  import { againTitle } from '$sessions/tabInfo';
  import { sessions } from '$sessions/bridge.svelte';
  import type { Hit, Rect, Side } from '@krosis/theme-kit';
  import { layout } from '$lib/layout.svelte';
  import { REVEAL, keysOf, label as keyLabel, withKey } from '$lib/shortcuts';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import { openTabMenu } from '$lib/tabMenu';
  import { type HandedTab, openSettingsWindow } from '$lib/tauri';
  import type { AppSettings } from '$lib/settings';
  import { DEFAULT_DIAGRAM_LOOKS } from '$lib/diagramLooks';
  import FolderInfo from '$sessions/FolderInfo.svelte';
  import HostInfo from '$sessions/HostInfo.svelte';
  import { duration, noticeText, type Notice } from '$sessions/notices';
  import StatusBar from '$sessions/StatusBar.svelte';
  import { counts, readableOn, sessionChips, sshCommand, whoOf, type BarMenu } from '$sessions/titleBar';
  import { fireText, type Fire } from '$sessions/triggers';
  import FilesPanel from '$sessions/FilesPanel.svelte';
  import FilesTab from '$sessions/FilesTab.svelte';
  import LogsPanel from '$sessions/LogsPanel.svelte';
  import ReplayTab from '$sessions/ReplayTab.svelte';
  import DatabaseTab from '$sessions/DatabaseTab.svelte';
  import QueryPick from '$sessions/QueryPick.svelte';
  import QuerySave from '$sessions/QuerySave.svelte';
  import QueryValues from '$sessions/QueryValues.svelte';
  import { action as queryAction, applies, ENGINES, isFile, isSaved, withKeys, type Engine, type Saved, type Way } from '$sessions/queries';
  import { queries, watchQueries } from '$sessions/queries.svelte';
  import { aboutText } from '$sessions/databases';
  import { clock, dayLabel, hostFolder, type LogSession } from '$sessions/logs';
  import LibraryPanel from '$sessions/LibraryPanel.svelte';
  import type { Entry } from '$sessions/library';
  import { requestMacroOpen } from '$sessions/macroOpen';
  import type { MacroData } from '$sessions/macroEdit';
  import { hasControls, inSight } from '$lib/controls';
  import { shellQuote } from '$sessions/files';
  import { DEBUG_LEVELS } from '$sessions/debuglog';
  import TunnelEditor from '$sessions/TunnelEditor.svelte';
  import { addressOf, isOn, tunnels, waitWords, type TunnelData, type TunnelInfo } from '$sessions/tunnels.svelte';
  import HostList from '$sessions/HostList.svelte';
  import Warnings from './lib/Warnings.svelte';
  import { withAll, type MenuItem } from './lib/sidebarFold';
  import { menuPath, underHome, type LocalPaths } from './lib/localPaths';
  import HostEditor from '$sessions/HostEditor.svelte';
  import SplitPicker from '$sessions/SplitPicker.svelte';
  import SyncReview from '$sessions/SyncReview.svelte';
  import { confirmAction, setAsker, type Question as DialogQuestion } from '$sessions/dialog';
  import type { Command } from '$sessions/palette';
  import { openMenu } from '$sessions/openMenu';
  import { canDebug, filesVia, hosts, isDatabase, isMissing, NO_FOLDER, opensAs, runsHere, type Host, type Kind } from '$sessions/hosts.svelte';
  import { followInterface, watchInterface } from '$sessions/interface.svelte';
  import { layoutMove } from '$sessions/motion.svelte';
  import { beginDrag, drag as kitDrag, fadeMotion, heightMotion, Segmented, type DragSource, type Verdict } from '@krosis/theme-kit/svelte';
  import { listTabs, withCwd, type ControlRun } from '$sessions/control';
  import { showKeys, type Macro } from '$sessions/macros';

  let {
    placed,
    settings,
    sidebar,
  }: {
    /** Where the split view has each pane, as fractions of it; empty while Compare covers it. */
    placed: Map<string, Rect>;
    settings: AppSettings;
    /** The sidebar is open: while it slides, the terminals keep their size. */
    sidebar: boolean;
  } = $props();

  const os = platform(navigator.userAgent);
  const mod = modKey(os);
  /** For the query tab and the queries, where no terminal takes the keys. */
  const plain = plainKey(os);

  const colourTabs = () => tabs.colour((target) => hosts.find(target)?.tabColor ?? null);
  // The records follow the layout's tabs; a new one takes its host's colour.
  $effect.pre(() => {
    void layout.sessionTabs;
    untrack(() => {
      tabs.sync();
      colourTabs();
    });
  });

  onMount(() => {
    void hosts.load().then(colourTabs);
    void hosts.watch();
    void watchQueries();
    void watchRenamed();
    // The at-start tunnels (SKEIN-29) once this window can ask for their logins.
    void watchPrompts().then(() => tunnels.launch());
    void watchMacroTest();
    void answerRecent();
    setAsker(ask);
    plainInputs();
  });

  // The interface is Kairo's: the terminals' colours follow it (the terminal's own settings are
  // Skein's, in hosts.toml).
  $effect.pre(() => followInterface(settings));
  onMount(() => watchInterface());

  let sidebarWas: boolean | null = null;
  $effect.pre(() => {
    const now = sidebar;
    untrack(() => {
      if (sidebarWas !== null && sidebarWas !== now) layoutMove('base');
      sidebarWas = now;
    });
  });

  // Per-viewer conveniences, kept in the browser's storage (may be unavailable).
  function stored(key: string, fallback: string): string {
    try {
      return localStorage.getItem(key) ?? fallback;
    } catch {
      return fallback;
    }
  }
  function store(key: string, value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {
      /* private window, blocked storage: not kept */
    }
  }

  // ---------------------------------------------------------------------------
  // Host list (the sidebar's Hosts view) and host details
  // ---------------------------------------------------------------------------
  let infoHost = $state<Host | null>(null);
  /** The folder whose settings are open; it and a host's details take turns in one place. */
  let infoFolder = $state<string | null>(null);
  function openFolderInfo(name: string) {
    infoHost = null;
    infoFolder = name;
  }
  $effect(() => {
    if (infoHost) infoFolder = null;
  });
  /** The ssh config editor: `{ host: null }` adds a host. */
  let editing = $state<{ host: Host | null; like?: Host; kind?: Kind; folder?: string | null } | null>(null);
  /** The sync's review sheet (SKEIN-40). */
  let reviewOpen = $state(false);

  const syncHosts = () => void invoke('store_sync_now').catch((e) => say(`Not synced: ${e}`));

  /** The host list's + (SKEIN-40, docs/connections/PLAN.md "Interface"): always shown. */
  function addMenuItems(): MenuItem[] {
    const review = hosts.list.review?.length ?? 0;
    return [
      { label: 'New SSH Host…', run: () => (editing = { host: null }) },
      // The other kinds (SKEIN-46), always kept in Skein.
      { label: 'New mosh Host…', run: () => (editing = { host: null, kind: 'mosh' }) },
      { label: 'New Local Shell…', run: () => (editing = { host: null, kind: 'local' }) },
      { label: 'New Command…', run: () => (editing = { host: null, kind: 'command' }) },
      // A file host (SKEIN-41): opens as a Files tab.
      { label: 'New FTP Host…', run: () => (editing = { host: null, kind: 'ftp' }) },
      // The databases (SKEIN-68): they open as query tabs.
      { label: 'New PostgreSQL Host…', run: () => (editing = { host: null, kind: 'postgres' }) },
      { label: 'New SQLite Database…', run: () => (editing = { host: null, kind: 'sqlite' }) },
      { label: 'New Folder…', rule: true, run: () => void newFolder() },
      { label: 'Quick Connect…', run: () => void quickConnect() },
      ...(review ? [{ label: `Review Changes (${review})…`, rule: true, run: () => (reviewOpen = true) }] : []),
      {
        label: 'Sync with ~/.ssh/config Now',
        rule: !review,
        run: syncHosts,
      },
      { label: logsOpen ? 'Hide Session Logs' : 'Session Logs', rule: true, run: () => toggleLogs(!logsOpen) },
      { label: 'Connections Settings…', run: () => openSettings('connections') },
    ];
  }

  // ----- Folders (SKEIN-62): kept in Skein, `~/.ssh/config` never written -----

  let hostList: HostList | undefined = $state();

  /** Asks for a folder's name until `use` takes it (its error is shown) or the user cancels. */
  async function askFolder(title: string, text: string, ok: string, value: string, use: (name: string) => Promise<unknown>) {
    for (let said = text; ; ) {
      const name = await ask({ title, text: said, input: true, value, ok });
      if (name === null) return;
      try {
        return await use(name);
      } catch (e) {
        said = e instanceof Error ? e.message : String(e);
        value = name;
      }
    }
  }
  const newFolder = () => askFolder('New Folder', 'It stays in the list while it is empty.', 'Create', '', (name) => invoke('folder_create', { name }));
  function moveHost(h: Host, folder: string | null) {
    void hosts.move(h, folder).catch((e) => say(`${h.alias} was not moved: ${e}`));
  }
  /** Move to Folder ▸: the folders, the one it is in marked. */
  function moveItems(h: Host): MenuItem[] {
    const names = hosts.folderNames();
    const row = (label: string, folder: string | null): MenuItem => ({
      label: `${h.group === folder ? '✓ ' : ''}${label}`,
      disabled: h.group === folder,
      run: () => moveHost(h, folder),
    });
    return [
      row('None', null),
      ...names.map((n, i) => ({ ...row(n, n), rule: i === 0 })),
      {
        label: 'New Folder…',
        rule: true,
        run: () =>
          void askFolder(`Move ${h.title ?? h.alias} to a New Folder`, 'The name of the folder.', 'Move', '', async (name) => {
            await invoke('folder_create', { name });
            await hosts.move(h, name.trim());
          }),
      },
      ...(h.moved
        ? [{ label: 'Follow the SSH Config', rule: true, run: () => void invoke('conn_follow', { id: h.id }).catch((e) => say(`${h.alias} was not moved: ${e}`)) }]
        : []),
    ];
  }
  /** A folder heading's own entries, or (null) the space's under the list. */
  function folderItems(name: string | null): MenuItem[] {
    const make = { label: 'New Folder…', run: () => void newFolder() };
    if (name === null) return [make];
    const here = { label: 'New Host Here…', rule: true, run: () => (editing = { host: null, folder: name === NO_FOLDER ? null : name }) };
    if (name === NO_FOLDER) return [here, make];
    const count = hosts.list.hosts.filter((h) => h.group === name).length;
    return [
      here,
      make,
      { label: 'Folder Settings…', rule: true, run: () => openFolderInfo(name) },
      {
        label: 'Rename Folder…',
        run: () =>
          void askFolder(`Rename “${name}”`, 'In Kairo only: headings in ~/.ssh/config stay as they are.', 'Rename', name, async (to) => {
            const now = await invoke<string>('folder_rename', { name, to });
            hostList?.folderRenamed(name, now);
            if (infoFolder === name) infoFolder = now;
          }),
      },
      {
        label: count ? 'Delete Folder…' : 'Delete Folder',
        run: async () => {
          const [what, them] = count === 1 ? ['Its host moves', 'it'] : [`Its ${count} hosts move`, 'them'];
          if (count && (await ask({ title: `Delete the folder “${name}”?`, text: `${what} to “${NO_FOLDER}”. No host is deleted, and ~/.ssh/config stays as it is. The folder’s own settings (warning, look, macros) no longer apply to ${them}.`, input: false, ok: 'Delete Folder' })) === null) return;
          await invoke('folder_delete', { name }).then(() => infoFolder === name && (infoFolder = null), (e) => say(`Not deleted: ${e}`));
        },
      },
    ];
  }

  /** Sessions open now, for the host list's status line. */
  const runningSessions = $derived(tabs.tabs.filter((t) => t.state === 'running').length);

  const openCounts = $derived(openHere(tabs.tabs));

  /** A Files tab (SKEIN-41): the host's files in a pane tab of their own, no terminal (an account
   *  with no shell, or browsing alone). */
  function openFilesTab(target: string) {
    const h = hosts.find(target);
    tabs.open('files', target, `${h?.title ?? target} · Files`, h?.tabColor ?? null);
  }

  function connectHost(h: Host, side: Side | null = null) {
    const { kind, title } = opensAs(h);
    openSession(kind, h.alias, title, h.tabColor, side);
  }

  // ----- Debug mode (SKEIN-17, DESIGN §11): ssh's -v…, a connection of its own, its output in a
  // panel under the terminal. Started from a host's right-click menu or ⌘K (owner, 2026-12-13).
  let debugAsk = $state<{ target: string; level: number; error: string } | null>(null);
  let debugFocus: HTMLInputElement | undefined = $state();
  function askDebug(target: string) {
    debugAsk = { target, level: 1, error: '' };
    void tick().then(() => debugFocus?.focus());
  }
  function connectDebug() {
    const a = debugAsk;
    if (!a) return;
    if (unclearPassword(a.target.trim())) {
      a.error = `${UNCLEAR}.`;
      return;
    }
    const target = withoutPassword(a.target.trim());
    if (!target || /\s/.test(target) || target.startsWith('-')) {
      a.error = 'A host: an alias, or user@host:port.';
      return;
    }
    const h = hosts.list.hosts.find((x) => x.alias === target);
    if (h && !canDebug(h.kind)) {
      a.error = `Debug mode is for ssh, and ${target} does not connect with it.`;
      return;
    }
    debugAsk = null;
    const t = tabs.open('ssh', target, target, h?.tabColor ?? null, { pane: tabs.focus });
    t.debug = a.level;
  }
  function closeDebugAsk() {
    debugAsk = null;
    focusTerminal();
  }

  // ----- Notices (SKEIN-27): an OS notification when a background tab's command ends -----
  async function osNotify(t: Tab, n: Notice) {
    try {
      const { isPermissionGranted, requestPermission, sendNotification } = await import('@tauri-apps/plugin-notification');
      let ok = await isPermissionGranted();
      if (!ok) ok = (await requestPermission()) === 'granted';
      if (!ok) return;
      sendNotification({ title: `${t.title} · ${noticeText(n)}`, body: n.command || t.title });
    } catch (e) {
      console.warn(`notification: ${e}`);
    }
  }
  /** A highlight trigger asks for an OS notification: "host · rule", the line under it. */
  async function triggerNotify(t: Tab, f: Fire) {
    try {
      const { isPermissionGranted, requestPermission, sendNotification } = await import('@tauri-apps/plugin-notification');
      let ok = await isPermissionGranted();
      if (!ok) ok = (await requestPermission()) === 'granted';
      if (!ok) return;
      sendNotification(fireText(t.title, f));
    } catch (e) {
      console.warn(`notification: ${e}`);
    }
  }
  /** "Notify When Done" for a tab: over its host's setting until the tab closes. */
  function toggleNotify(key: number) {
    const t = tabs.byKey(key);
    if (t) t.notify = t.notify ? undefined : true;
  }

  // ----- Beside the terminals, on the right: the Files panel (SKEIN-24), the Library
  // (macros, queries and aliases; docs/commands/PROPOSAL.md) or the session logs (SKEIN-53), one at a
  // time. Files and Logs open from the toolbar, the Library from the button at the right end of a
  // terminal's or a database's bar; each from a shortcut and the palette (owner, 2026-12-17: no switch in the
  // panel's header, no second toolbar button for macros) -----
  const SIDE_PANEL = 'skein.sidePanel';
  /** 'macros' and 'queries' are both the Library: which of them it was opened for. */
  type SidePanel = 'files' | 'macros' | 'logs' | 'queries';
  let sidePanel = $state<SidePanel | null>(readSidePanel());
  const filesOpen = $derived(sidePanel === 'files');
  const logsOpen = $derived(sidePanel === 'logs');
  function readSidePanel(): SidePanel | null {
    try {
      const v = localStorage.getItem(SIDE_PANEL);
      if (v === 'files' || v === 'macros' || v === 'logs' || v === 'queries') return v;
      if (v === 'snippets') return 'macros'; // before 2026-12-17
      // Before SKEIN-30 only Files had the place.
      return localStorage.getItem('skein.filesOpen') === '1' ? 'files' : null;
    } catch {
      return null;
    }
  }
  function showSide(panel: SidePanel | null) {
    sidePanel = panel;
    try {
      localStorage.setItem(SIDE_PANEL, panel ?? '');
    } catch {
      /* not kept */
    }
    if (!panel) void tick().then(focusTerminal);
  }
  function toggleFiles(open: boolean) {
    showSide(open ? 'files' : sidePanel === 'files' ? null : sidePanel);
  }
  function toggleLibrary(open: boolean) {
    if (open) libraryAsked = !libraryTab;
    showSide(open ? (panelTab && libraryDatabase === null ? 'macros' : 'queries') : isLibrary(sidePanel) ? null : sidePanel);
  }
  const isLibrary = (p: SidePanel | null) => p === 'macros' || p === 'queries';
  function toggleLogs(open: boolean) {
    showSide(open ? 'logs' : sidePanel === 'logs' ? null : sidePanel);
  }
  /** The host folder the Logs panel starts on: the focused tab's log's, else its host's. */
  const logsHost = $derived.by(() => {
    const t = tabs.current ?? panelTab;
    if (!t) return null;
    const folder = hostFolder(t.logPath);
    if (folder) return folder;
    if (t.kind === 'local') return t.target || 'local';
    return t.target?.replace(/^.*@/, '').replace(/:\d+$/, '') || null;
  });
  /** A session's replay (SKEIN-53) in a tab of the focused pane; the same session's tab again
   *  if one is open. */
  function openReplay(s: LogSession) {
    const open = tabs.tabs.find((t) => t.kind === 'replay' && t.replay?.host === s.host && t.replay.stem === s.stem && tabs.paneOf(t.key) !== null);
    if (open) {
      tabs.focusTab(open.key);
      return;
    }
    const day = dayLabel(s.started, Date.now());
    tabs.open('replay', s.host, `${s.tab} · ${day === 'Today' ? '' : `${day} `}${clock(s.started)}`, hosts.find(s.host)?.tabColor ?? null, {}, { host: s.host, stem: s.stem });
  }
  /** The Library's button in a pane: the list is the focused tab's, so a press in another pane focuses
   *  that one (the list follows it) rather than closing it. */
  function libraryFrom(key: number) {
    if (libraryOpen && tabs.current?.key !== key) tabs.focusTab(key);
    else toggleLibrary(!libraryOpen);
  }
  /** The terminal the panels at the right (files, macros) are about: the one in front or, while a
   *  document or another tab is, the last one that was, one that a pane shows before any other. */
  let lastTerminal = $state<number | null>(null);
  $effect(() => {
    if (hasSession(tabs.current?.kind)) lastTerminal = tabs.current!.key;
  });
  const terminals = $derived(tabs.tabs.filter((t) => hasSession(t.kind)));
  const lastOf = (list: Tab[]) => list.find((t) => t.key === lastTerminal) ?? list.at(-1);
  const panelTab = $derived(hasSession(tabs.current?.kind) ? tabs.current : (lastOf(terminals.filter((t) => tabs.shown.has(t.key))) ?? lastOf(terminals)));
  /** Whether a pane shows it, with the keys or without: else the panels about it are out of sight until
   *  one does (owner, 2026-12-29). */
  const terminalSeen = $derived(!!panelTab && tabs.shown.has(panelTab.key));
  /** The database in front. */
  const database = $derived(tabs.current?.kind === 'database' ? (tabs.current.file ?? tabs.current.target ?? null) : null);
  /** What the Library is about: the terminal or database with the keys or, beside a document, the last
   *  one that had them, while a pane shows it. */
  const forLibrary = (t: Tab | undefined) => hasSession(t?.kind) || t?.kind === 'database';
  let lastForLibrary = $state<number | null>(null);
  $effect(() => {
    if (forLibrary(tabs.current)) lastForLibrary = tabs.current!.key;
  });
  const libraryTab = $derived.by(() => {
    if (forLibrary(tabs.current)) return tabs.current;
    const seen = tabs.tabs.filter((t) => forLibrary(t) && tabs.shown.has(t.key));
    return seen.find((t) => t.key === lastForLibrary) ?? seen.at(-1);
  });
  const libraryDatabase = $derived(libraryTab?.kind === 'database' ? (libraryTab.file ?? libraryTab.target ?? null) : null);
  /** Opened with only documents in sight: it stays until a terminal or a database has been there. */
  let libraryAsked = $state(false);
  $effect(() => {
    if (libraryTab) libraryAsked = false;
  });
  const libraryOpen = $derived(isLibrary(sidePanel) && (!!libraryTab || libraryAsked));
  /** The database the Library is about, brought to the front: a query chosen there goes to it. */
  function toLibraryDatabase() {
    if (libraryTab && libraryDatabase !== null && tabs.current?.key !== libraryTab.key) tabs.focusTab(libraryTab.key);
  }
  /** That terminal, brought to the front: what is run or typed from a panel is seen there. */
  function paneOfPanel(): TerminalPane | undefined {
    if (panelTab && tabs.current?.key !== panelTab.key) tabs.focusTab(panelTab.key);
    return panelTab ? panes[panelTab.key] : undefined;
  }
  /** A click on a macro in the Library: as ⌘K runs a macro (every broadcast tab that has it). */
  function runFromLibrary(name: string) {
    const pane = paneOfPanel();
    if (!runMacroEverywhere(name)) pane?.runMacroNamed(name);
    focusTerminal();
  }
  async function typeFromLibrary(m: MacroData): Promise<string | null> {
    const pane = paneOfPanel();
    if (!pane) return 'There is no tab to type into.';
    return pane.typeMacro(m);
  }
  /** A click on an alias in the Library (SKEIN-49): its text typed into the focused tab. */
  function typeAliasText(text: string): string | null {
    const pane = paneOfPanel();
    if (!pane) return 'There is no tab to type into.';
    return pane.typeText(text);
  }
  /** Settings › Library on a macro or a query, or on a new draft (Save Selection as Macro, a recording). */
  function editMacro(req: Parameters<typeof requestMacroOpen>[0]) {
    void requestMacroOpen(req).catch((e) => console.error('open the macro failed:', e));
  }
  /** Save Selection as Macro (SKEIN-30): a draft with one `send` step, the selection's lines
   *  joined by Enter. Applies to this tab's host when it is an ssh tab. */
  function selectionAsMacro(key: number, text: string) {
    const t = tabs.byKey(key);
    const lines = text.replace(/\r\n?/g, '\n').replace(/\n+$/, '');
    if (!lines) return;
    const first = lines.split('\n')[0].trim().split(/\s+/).slice(0, 2).join(' ');
    editMacro({
      draft: {
        name: first || 'selection',
        bar: false,
        steps: [{ send: `${lines.replaceAll('\n', '\r')}\r` }],
        ...(t?.kind === 'ssh' && t.target ? { hosts: [t.target] } : {}),
      },
    });
  }
  /** cd here: typed into the panel's terminal, without Enter (the user runs it). */
  function cdHere(path: string) {
    // Another user may have named it: such a name is keys, not a name.
    if (hasControls(path)) return say('The folder’s name has control characters in it, so it is not typed into the terminal.');
    void paneOfPanel()?.pasteText(`cd ${shellQuote(path)}`);
    void tick().then(focusTerminal);
  }

  // ----- Tunnels (SKEIN-23): the sidebar's section, their menu, the editor, ⌘K -----
  onMount(() => {
    const un = tunnels.watch();
    return () => void un.then((f) => f());
  });
  /** The editor: the tunnel edited (null: a new one), and a new one's host. */
  let tunnelEdit = $state<{ old: TunnelData | null; host: string } | null>(null);
  function editTunnel(old: TunnelData | null, host = '') {
    tunnelEdit = { old, host };
  }
  function tunnelRun(t: TunnelInfo, go: boolean) {
    void (go ? tunnels.start(t) : tunnels.stop(t)).catch((e) => say(`Tunnel ${t.name}: ${e}`));
  }
  function tunnelMenuItems(t: TunnelInfo) {
    const on = isOn(t);
    const address = addressOf(t);
    return withAll([
      { label: on ? 'Stop' : 'Start', run: () => tunnelRun(t, !on) },
      ...(address ? [{ label: `Copy Address (${address})`, run: () => void clipboardWrite(address) }] : []),
      { label: 'Edit…', rule: true, disabled: on, run: () => editTunnel(t) },
      {
        label: 'Delete…',
        run: () =>
          void ask({ title: `Delete the tunnel “${t.name}”?`, text: `${t.describe}, through ${t.host}.${on ? ' It is stopped first.' : ''}`, input: false, ok: 'Delete' }).then(
            (yes) => {
              if (yes !== null) void tunnels.remove(t).catch((e) => say(`Not deleted: ${e}`));
            },
          ),
      },
    ]);
  }

  /** Gives the keys back to the current tab's terminal, unless Settings covers it: keys must
   *  never reach a shell the user cannot see (Mac re-check of 2a9c848: typing after a Settings
   *  dialog ran in the hidden shell and went into its log). */
  function focusTerminal() {
    if (!tabs.current) return;
    (panes[tabs.current.key] ?? databases[tabs.current.key])?.focus();
  }

  /** After a dialog: back to what had the focus before it, if still on screen; else the terminal. */
  function restoreFocus(prev: Element | null) {
    const usable = prev instanceof HTMLElement && prev.isConnected && prev !== document.body && !prev.closest('.xterm');
    if (usable) prev.focus();
    else focusTerminal();
  }

  /** Each tab's terminal pane, by tab key. */
  const panes: Record<number, TerminalPane | undefined> = $state({});
  /** Each query tab's editor and rows (SKEIN-68), by tab key. */
  const databases: Record<number, DatabaseTab | undefined> = $state({});

  // ---------------------------------------------------------------------------
  // Saved queries (SKEIN-68): chosen in the list, on a tab's bar, in ⌘K or by shortcut, they go to
  // a query tab, which loads or runs them (`queries.ts`). A macro or a trigger has no way here.
  // ---------------------------------------------------------------------------
  type Given = { text: string; none: boolean };
  let queryPick = $state<{ q: Saved; way: Way } | null>(null);
  let queryValues = $state.raw<{ name: string; database: string; labels: string[]; fallbacks: Record<string, string>; last: Record<string, Given>; resolve: (v: Record<string, Given> | null) => void } | null>(null);
  let querySave = $state.raw<{ sql: string; host: Host | null; resolve: (file: string | null) => void } | null>(null);
  const queryDialog = $derived(!!queryPick || !!queryValues || !!querySave);

  /** The Library goes with the last database tab (owner, 2026-12-27), when it was opened for one. */
  const databaseTabs = $derived(tabs.tabs.filter((t) => t.kind === 'database').length);
  let hadDatabases = false;
  $effect(() => {
    if (hadDatabases && !databaseTabs) untrack(() => sidePanel === 'queries' && showSide(null));
    hadDatabases = databaseTabs > 0;
  });

  /** Sends a query to the tab in front when it applies there, else opens a tab for it: on its
   *  only database, or the one chosen. */
  function chooseQuery(q: Saved, way: Way) {
    if (way !== 'new-tab' && applies(q, database) && tabs.current) return void databases[tabs.current.key]?.take(q, way);
    if (way === 'new-tab' && database && applies(q, database)) return void queryTab(q, way, database);
    if (!q.databases.length) return say(`“${q.query.name}” applies to no database in the host list.`);
    if (q.databases.length === 1) return void queryTab(q, way, q.databases[0].host);
    queryPick = { q, way };
  }
  /** A new tab on a database host, or on a SQLite file by its path. */
  function openDatabase(on: string): Tab | null {
    if (isFile(on)) return tabs.open('database', null, on.slice(on.lastIndexOf('/') + 1), null, { pane: tabs.focus }, undefined, on);
    const h = hosts.find(on);
    return h ? tabs.open('database', h.alias, h.title ?? h.alias, h.tabColor, { pane: tabs.focus }) : null;
  }
  async function queryTab(q: Saved, way: Way, host: string) {
    const t = openDatabase(host);
    if (!t) return;
    await tick();
    await databases[t.key]?.take(q, way);
  }
  function askValues(name: string, database: string, labels: string[], fallbacks: Record<string, string>, last: Record<string, Given>) {
    return new Promise<Record<string, Given> | null>((done) => {
      queryValues?.resolve(null);
      queryValues = {
        name,
        database,
        labels,
        fallbacks,
        last,
        resolve(v) {
          queryValues = null;
          done(v);
          if (!v) void tick().then(focusTerminal);
        },
      };
    });
  }
  function saveQuery(sql: string, host: string | null) {
    return new Promise<string | null>((done) => {
      querySave?.resolve(null);
      querySave = {
        sql,
        host: (host && hosts.find(host)) || null,
        resolve(file) {
          querySave = null;
          done(file);
          void tick().then(focusTerminal);
        },
      };
    });
  }
  /** A query was given another name: its file is the name's, and the tabs that hold it follow. */
  async function watchRenamed() {
    const { listen } = await import('@tauri-apps/api/event');
    await listen<{ from: string; to: string }>('query-renamed', ({ payload }) => {
      for (const d of Object.values(databases)) d?.renamed(payload.from, payload.to);
    });
  }
  async function deleteEntry(e: Entry) {
    const after = e.kind === 'query' ? `Its file queries/${e.file}.sql is deleted. Text already in an editor stays there.` : `Its file macros/${e.file}.toml is deleted.`;
    if (!(await confirmAction(`Delete the ${e.kind} “${e.name}”?`, after, 'Delete'))) return;
    await invoke(e.kind === 'query' ? 'query_delete' : 'macro_delete', { file: e.file }).catch((err) => say(`Not deleted: ${err}`));
  }
  /** The list's +: a tab to write in, on the database in front or the only one. */
  function newQuery() {
    const all = hosts.list.hosts.filter((h) => isDatabase(h.kind));
    const on = database ?? (all.length === 1 ? all[0].alias : null);
    if (!on || !openDatabase(on)) say(all.length ? 'Open the database to write it for, then press ' + plain + 'S.' : 'Add a database to the host list first.');
  }
  const queryEngines = $derived([...new Set(hosts.list.hosts.map((h) => h.kind as string).filter((k): k is Engine => k in ENGINES))]);

  // ---------------------------------------------------------------------------
  // The bar (the ⚡ icon): macros under every terminal, queries under every database, each shown or hidden
  // ---------------------------------------------------------------------------
  let macroBar = $state(stored('skein.macroBar', '0') === '1');
  function toggleMacroBar() {
    macroBar = !macroBar;
    store('skein.macroBar', macroBar ? '1' : '0');
    // Keys go back to the terminal, not to the icon (Mac check: Enter toggled the bar again).
    focusTerminal();
  }
  /** Until it is shown or hidden by hand: there once a query is on it. */
  let queryBarSet = $state(stored('kairo.queryBar', ''));
  const queryBar = $derived(queryBarSet ? queryBarSet === '1' : queries.files.some((f) => isSaved(f) && f.query.bar));
  function toggleQueryBar() {
    queryBarSet = queryBar ? '0' : '1';
    store('kairo.queryBar', queryBarSet);
  }
  // ---------------------------------------------------------------------------
  // Broadcast (DESIGN §11): what is typed in one tab goes to every included tab
  // ---------------------------------------------------------------------------
  function toggleBroadcast() {
    layoutMove('base'); // the banner slides in or out and the panes move with it
    tabs.setBroadcast(!tabs.broadcast);
    focusTerminal();
  }

  function broadcastFrom(key: number, data: string) {
    for (const t of broadcastTargets(tabs.tabs, key)) panes[t.key]?.inject(data);
  }

  /** Runs a macro in the current tab, and with broadcast on in every included tab that has it.
   *  Returns true when broadcast took it. */
  function runMacroEverywhere(name: string): boolean {
    const from = tabs.current;
    if (!tabs.broadcast || !from?.inBroadcast) return false;
    panes[from.key]?.runMacroNamed(name);
    for (const t of broadcastTargets(tabs.tabs, from.key)) {
      if (panes[t.key]?.macroList().some((m) => m.name === name)) panes[t.key]?.runMacroNamed(name);
    }
    return true;
  }

  // What the banner counts: sessions, and the panes they are in.
  const broadcastCount = $derived(tabs.broadcast ? tabs.tabs.filter((t) => t.inBroadcast && t.state === 'running').length : 0);
  const broadcastPanes = $derived(
    tabs.broadcast ? tabs.panes.filter((p) => tabs.tabsOf(p).some((t) => t.inBroadcast && t.state === 'running')).length : 0,
  );

  const currentMacros = $derived(panelTab ? (panes[panelTab.key]?.macroList() ?? []) : []);
  const currentAliases = $derived(panelTab ? (panes[panelTab.key]?.aliasList() ?? []) : []);

  // ---------------------------------------------------------------------------
  // Settings (⌘,): highlighting, macros, secrets
  // ---------------------------------------------------------------------------
  // One settings window for both (ui/src/settings/SettingsApp.svelte).
  function openSettings(section: string) {
    void openSettingsWindow({ section }).catch((e) => console.error('open settings failed:', e));
  }
  const recentLines = () => (tabs.current ? (panes[tabs.current.key]?.recentLines(200) ?? []) : []);

  /** The settings window's rule preview asks every window for its current tab's last lines, and takes
   *  those of the window used last. */
  let usedAt = Date.now();
  async function answerRecent() {
    try {
      const { listen, emitTo } = await import('@tauri-apps/api/event');
      await listen('settings-recent-request', () => {
        const lines = recentLines();
        if (lines.length) void emitTo('settings', 'settings-recent', { at: usedAt, lines });
      });
    } catch {
      /* outside Tauri */
    }
  }

  /** What the sessions add to the search field's commands: the ones that depend on what is open. The
   *  others are the Session menu's ($lib/commands). */
  const commands: Command[] = $derived([
    ...(tabs.current
      ? [{ id: 'notify', label: tabs.current.notify ? 'Stop notifying when done (this tab)' : 'Notify when done (this tab)', run: () => tabs.current && toggleNotify(tabs.current.key) }]
      : []),
    ...(tabs.current?.kind === 'ssh' && tabs.current.target
      ? [{ id: 'files-tab', label: `Open Files of ${tabs.current.target} in a Tab`, run: () => tabs.current?.target && openFilesTab(tabs.current.target) }]
      : []),
    ...tunnels.list.map((t) => {
      const on = isOn(t);
      return { id: `tunnel:${t.host}:${t.name}`, label: `${on ? 'Stop' : 'Start'} tunnel: ${t.name} on ${t.host}`, run: () => tunnelRun(t, !on) };
    }),
    ...(tabs.current ? [{ id: 'record', label: 'Record macro in this tab', run: () => tabs.current && panes[tabs.current.key]?.startRecording() }] : []),
    ...queries.files
      .filter(isSaved)
      .filter((q) => (database ? applies(q, database) : q.databases.length > 0))
      .map((q) => ({
        id: `query:${q.file}`,
        label: `Query: ${q.query.name}`,
        hint: q.query.keys ? showKeys(q.query.keys, os) : '',
        run: () => chooseQuery(q, 'palette'),
        second: () => chooseQuery(q, 'palette-mod-enter'),
        secondClick: () => chooseQuery(q, 'new-tab'),
      })),
    ...currentMacros.map((m) => ({
      id: `macro:${m.name}`,
      label: `Run macro ${m.name}`,
      run: () => {
        if (!runMacroEverywhere(m.name) && tabs.current) panes[tabs.current.key]?.runMacroNamed(m.name);
      },
    })),
  ]);

  // ---------------------------------------------------------------------------
  // Tabs
  // ---------------------------------------------------------------------------

  /** The keys to a session whose pane, or status bar, was pressed. */
  function focused(key: number) {
    if (tabs.current?.key !== key) tabs.focusTab(key);
  }

  function newLocalTab() {
    tabs.open('local', null, 'shell'); // renamed after the shell (zsh, bash…) once it starts
  }

  /** The height of a pane's tab row, and of its status bar (theme-kit's --bar-height). */
  const ROW = 26;

  /** A short message over the terminal, gone by itself. */
  let notice = $state('');
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string) {
    notice = text;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = ''), 4000);
  }

  /** A new session: a tab of a pane (the focused one unless told), or a new pane beside it. */
  function openSession(kind: TabKind, target: string | null, title: string, color: string | null, side: Side | null, pane = tabs.focus) {
    if (side && !layout.canSplit(pane, side)) return say('No room for another pane there.');
    tabs.open(kind, target, title, color, side ? { pane, side } : { pane });
  }

  /** Something covers the terminals: a drop there would be blind. */
  const covered = () => !!(login || question || pasteAsk || runSheet || editing || infoHost || infoFolder);

  /** A host from the list starts a drag (theme-kit's, as a tab's; Ctrl+click is the menu). */
  function dragHost(e: PointerEvent, h: Host | null) {
    if (os === 'mac' && e.ctrlKey) return;
    beginDrag(e, { kind: 'host', id: h?.alias ?? '', label: h ? (h.title ?? h.alias) : 'Local shell', colour: h?.tabColor ?? null, data: h });
  }

  const sideWords: Record<Side, string> = { left: 'New pane on the left', right: 'New pane on the right', up: 'New pane above', down: 'New pane below' };

  /** Whether a place under a dragged host takes it, and what it would do. */
  function checkHostDrop(s: DragSource, hit: Hit): Verdict | null {
    if (covered()) return null;
    if (hit.zone === 'row') return { ok: true };
    if (hit.zone === 'centre') return { ok: true, label: `Open ${s.label} here` };
    const ok = layout.canSplit(hit.paneId, hit.zone);
    return { ok, label: ok ? sideWords[hit.zone] : 'No room' };
  }

  function dropHost(s: DragSource, hit: Hit) {
    const h = s.data as Host | null;
    const { kind, title } = h ? opensAs(h) : { kind: 'local' as const, title: 'shell' };
    const target = h ? h.alias : null;
    const color = h ? h.tabColor : null;
    if (hit.zone === 'row') tabs.open(kind, target, title, color, { pane: hit.paneId, index: hit.index });
    else if (hit.zone === 'centre') tabs.open(kind, target, title, color, { pane: hit.paneId });
    else tabs.open(kind, target, title, color, { pane: hit.paneId, side: hit.zone });
    void tick().then(focusTerminal);
  }

  /**
   * A connected session goes to another window (Move to New Window, a tab dragged out; SKEIN-19). In
   * this order nothing is lost (docs/one-app/PLAN.md §2.1): its output is held, this window draws
   * what it was sent, the screen goes along, the other window attaches. The tab leaves once that
   * window says so; without that within 10 s the session stays here. It never reconnects.
   */
  async function handOver(tabId: string, send: (t: HandedTab) => Promise<unknown>): Promise<void> {
    const t = tabs.byId(tabId);
    const session = layout.tabById(tabId)?.session;
    const pane = t ? panes[t.key] : undefined;
    if (!t || !session || !pane || t.sessionId === null) throw 'It is not connected.';
    const id = t.sessionId;
    const { listen } = await import('@tauri-apps/api/event');
    let taken = () => {};
    const adopted = new Promise<void>((r) => (taken = r));
    const un = await listen<number>('session-adopted', ({ payload }) => payload === id && taken());
    try {
      const sent = await invoke<number>('session_hold', { id });
      try {
        const { screen, user } = await pane.handOver(sent);
        await send({
          kind: 'session',
          session,
          live: { id, screen, user, logPath: t.logPath, logError: t.logError, debug: t.debug, debugPath: t.debugPath, route: t.route },
        });
        await Promise.race([adopted, new Promise((_, no) => setTimeout(() => no('the other window did not take it'), 10_000))]);
      } catch (e) {
        // Called off, unless the other window took it at the last moment.
        if (await invoke<boolean>('session_release', { id })) throw e;
      }
    } finally {
      un();
    }
    handedOffSessions.add(id);
    t.handedOff = true;
    layout.detachTab('', tabId);
    void tick().then(focusTerminal);
  }

  /** A tab picked in its row: its pane gets the keys. */
  function selectTab(key: number) {
    tabs.focusTab(key);
    if (!covered()) void tick().then(focusTerminal);
  }

  /** How a query tab's connection stands, in words (SKEIN-68). */
  const dbState = (t: Tab) => ({ opening: 'connecting', open: 'connected', lost: 'disconnected', closed: 'not connected' })[t.db?.state ?? 'closed'];

  // A host's right-click menu (the host list; Pin / Unpin: theme-kit TK11, owner 2026-12-13).
  function hostMenuItems(h: Host): MenuItem[] {
    const pinned = hosts.isPinned(h.alias);
    // Expand All / Collapse All after, as every sidebar menu (SKEIN-36).
    return withAll([
      ...(h.state && h.state !== 'in_step' ? [{ label: 'Review…', run: () => (reviewOpen = true) }] : []),
      // What the kind can do: a file host opens as files only (SKEIN-41); files, ssh's debug and
      // tunnels are ssh's and mosh's, not a local shell's or a command's (SKEIN-46).
      ...(h.kind === 'ftp'
        ? [{ label: 'Open Files', run: () => openFilesTab(h.alias) }]
        : isDatabase(h.kind)
          ? [
              { label: 'Open', run: () => connectHost(h) },
              { label: 'Open in a New Pane on the Right', run: () => connectHost(h, 'right') },
            ]
          : [
            { label: 'Connect', run: () => connectHost(h) },
            { label: 'Connect in a New Pane on the Right', run: () => connectHost(h, 'right') },
            ...(runsHere(h.kind)
              ? []
              : [
                  { label: 'Open Files', run: () => openFilesTab(h.alias) },
                  ...(canDebug(h.kind) ? [{ label: 'Connect with Debug…', run: () => askDebug(h.alias) }] : []),
                  { label: 'Add Tunnel…', run: () => editTunnel(null, h.alias) },
                ]),
          ]),
      { label: pinned ? 'Unpin' : 'Pin', rule: true, run: () => (pinned ? hosts.unpin(h.alias) : hosts.pin(h.alias)) },
      ...(h.id ? [{ label: 'Move to Folder', items: moveItems(h), run: () => {} }] : []),
      // Its connection's own form; of one gone from the ssh config the review sheet asks first.
      ...(isMissing(h)
        ? []
        : [
            { label: 'Edit…', rule: true, run: () => (editing = { host: h }) },
            { label: 'Duplicate…', run: () => (editing = { host: null, like: h }) },
          ]),
      { label: 'Details and Settings…', rule: isMissing(h), run: () => (infoHost = h) },
    ]);
  }
  /** Where the sidebar's warnings are open; shut with the sidebar, and when none is left. */
  let warningsAt = $state<{ x: number; y: number } | null>(null);
  $effect(() => {
    if (!sidebar || !hosts.list.warnings.length) warningsAt = null;
  });
  /** A menu of the host list or of a status bar: native, as every menu of the window. */
  function showMenu(items: MenuItem[], x: number, y: number) {
    void showContextMenu(toEntries(items), { x, y }).catch((e) => console.error('menu:', e));
  }

  function reconnectTab(key: number) {
    panes[key]?.reconnect();
  }
  /** The host list's entry for an ssh tab, for Details and Settings. */
  function hostOf(t: Tab): Host | undefined {
    if (t.kind === 'database') return hosts.find(t.target ?? '');
    if (t.kind !== 'ssh' || !t.target) return undefined;
    const { host } = whoOf(t.target);
    return hosts.list.hosts.find((h) => h.alias === host);
  }
  function noticeWords(t: Tab): string {
    const n = t.notice;
    if (!n) return '';
    return n.kind === 'trigger' ? `trigger “${n.command}” acted` : noticeText({ ...n, kind: n.kind });
  }
  // The title bar's chips: what needs you among the sessions of this window (SKEIN-44, SKEIN-65).
  const needs = $derived(counts(tabs.tabs, tunnels.list));
  /** The menu of one chip, or of several in one (a narrow bar): each kind after a line. */
  function chipMenu(kinds: readonly string[]): MenuEntry[] {
    const items: Record<string, () => MenuItem[]> = {
      down: () => [
        ...needs.down.map((x) => ({
          label: `Reconnect ${x.title}`,
          hint: stateLabel[x.state],
          run: () => {
            selectTab(x.key);
            reconnectTab(x.key);
          },
        })),
        ...(needs.down.length > 1 ? [{ label: 'Reconnect All', rule: true, run: () => needs.down.forEach((x) => reconnectTab(x.key)) }] : []),
      ],
      notices: () => needs.notices.map((x) => ({ label: x.title, hint: noticeWords(x), run: () => selectTab(x.key) })),
      tunnels: () =>
        needs.tunnels.problems.map((u) =>
          u.state === 'failed'
            ? { label: `Start ${u.name}`, hint: `failed, ${u.host}`, run: () => tunnelRun(u, true) }
            : // Its own menu is in the host list's Tunnels section.
              { label: u.name, hint: waitWords(u, Date.now()), disabled: true, run: () => {} },
        ),
    };
    const parts = kinds.map((k) => toEntries(items[k]?.() ?? [])).filter((p) => p.length);
    return parts.flatMap((p, i) => (i ? ['separator', ...p] : p));
  }

  /** A tab's tooltip: its title and how it stands. */
  function tooltip(tabId: string): string | null {
    const t = tabs.byId(tabId);
    if (!t) return null;
    if (t.kind === 'files') return `${t.title}\nFiles on ${t.target ?? ''}`;
    if (t.kind === 'replay') return `${t.title}\nReplay of a session logged on ${t.target ?? ''}`;
    if (t.kind === 'database') return `${t.title}\n${t.file ? `${t.file}\n` : ''}${t.db?.about ? aboutText(t.db.about) : dbState(t)}`;
    const via = t.route?.length ? ` via ${t.route.join(', ')}` : '';
    return `${t.title}: ${stateLabel[t.state]}${t.target ? `\n${t.target}${via}` : ''}`;
  }

  /** The folder's warning on the session in front: the bar takes its colour and says its name. */
  function warning(): { label: string; colour: string; text: string } | null {
    const w = tabs.current?.warn;
    return w ? { label: w.label ?? '', colour: w.colour ?? 'var(--danger)', text: readableOn(w.colour ?? null) } : null;
  }

  function barMenuItems(kind: BarMenu): MenuItem[] {
    const t = tabs.current;
    switch (kind) {
      case 'host': {
        if (!t) return [];
        const since = t.kind === 'database' ? dbState(t) : t.connectedAt ? `Connected for ${duration(Date.now() - t.connectedAt)}` : stateLabel[t.state];
        const items: MenuItem[] = [{ label: since, disabled: true, run: () => {} }];
        if (t.state === 'disconnected' || t.state === 'failed' || t.state === 'closed') items.push({ label: 'Reconnect', run: () => reconnectTab(t.key) });
        if (t.kind === 'ssh' && t.target) {
          const target = t.target;
          const { user, host } = whoOf(target, t.user ?? '');
          items.push({ label: 'Copy user@host', rule: true, run: () => void clipboardWrite(user ? `${user}@${host}` : host) });
          items.push({ label: 'Copy the ssh Command', run: () => void clipboardWrite(sshCommand(target)) });
        }
        if (t.kind === 'local') items.push(...folderEntries(barLocal));
        else if (t.remoteCwd) items.push({ label: 'Show in Files', rule: true, run: () => toggleFiles(true) });
        const h = hostOf(t);
        if (h) items.push({ label: 'Details and Settings…', rule: !t.remoteCwd, run: () => (infoHost = h) });
        return items;
      }
      case 'command': {
        if (!t?.running) return [];
        const command = t.running.command;
        return [
          { label: `Running for ${duration(Date.now() - t.running.since)}`, disabled: true, run: () => {} },
          { label: `${t.notify ? '✓ ' : ''}Notify When Done`, rule: true, run: () => toggleNotify(t.key) },
          ...(command ? [{ label: 'Copy the Command', run: () => void clipboardWrite(command) }] : []),
          // Skein guessed wrong that it still runs (a prompt it does not know, SKEIN-48).
          { label: 'Dismiss', hint: 'not running', rule: true, run: () => panes[t.key]?.dismissRunning() },
        ];
      }
    }
  }
  function showBarMenu(kind: BarMenu, at: { x: number; y: number }) {
    const open = () => {
      const items = barMenuItems(kind);
      if (items.length) showMenu(items, at.x, at.y);
    };
    const t = tabs.current;
    const pane = t ? panes[t.key] : undefined;
    if (kind === 'host' && t?.kind === 'local' && pane) {
      void pane.localPaths().then((local) => {
        barLocal = local;
        open();
      });
    } else open();
  }
  /** The folder of the local tab whose menu the title bar opens (SKEIN-61). */
  let barLocal: LocalPaths | null = null;

  // The right-click menu of a terminal and of its tab: one, the window's own (`$lib/tabMenu`), with
  // these entries first (SKEIN-5).
  function showPaneMenu(key: number, x: number, y: number) {
    const t = tabs.byKey(key);
    const pane = tabs.paneOf(key);
    if (!t || !pane) return;
    tabs.focusTab(key);
    void openTabMenu(pane, t.id, { x, y });
  }

  async function menuEntries(tabId: string, at?: { x: number; y: number }): Promise<MenuEntry[]> {
    const t = tabs.byId(tabId);
    const pane = t ? panes[t.key] : undefined;
    if (t?.kind === 'database') return [databases[t.key]?.reconnectEntry()].filter((e) => !!e);
    // A host's files, a replay or a query tab has no terminal: its menu is the tab's own (SKEIN-41).
    if (!t || !pane || !hasSession(t.kind)) return [];
    const selection = pane.selection();
    // A local tab's menu names its folder and the path under the pointer (SKEIN-61): asked first; a
    // slow disk does not keep the menu from opening.
    const late = new Promise<null>((r) => setTimeout(() => r(null), 250));
    const local = t.kind === 'local' ? await Promise.race([pane.localPaths(at), late]) : null;
    return [
      { label: 'Copy', accelerator: keysOf('terminalCopy'), enabled: !!selection, action: () => void clipboardWrite(selection) },
      { label: 'Paste', accelerator: keysOf('terminalPaste'), action: () => void clipboardRead().then((text) => pane.pasteText(text)) },
      { label: 'Select All', action: () => pane.selectAll() },
      { label: 'Find…', accelerator: keysOf('terminalFind'), action: () => pane.openFind() },
      'separator',
      ...toEntries(pathEntries(local)),
      ...toEntries(folderEntries(local)),
      'separator',
      { label: 'Save Selection as Macro…', enabled: !!selection.trim(), action: () => selectionAsMacro(t.key, selection) },
      pane.recording()
        ? { label: 'Stop Recording', action: () => pane.stopRecording() }
        : { label: 'Record Macro…', action: () => pane.startRecording() },
      { label: 'Open Logs', enabled: !!t.logPath, action: () => void invoke('logs_open_session', { logPath: t.logPath }).catch((e) => say(`Not opened: ${e}`)) },
      { label: 'Notify When Done', checked: !!t.notify, action: () => toggleNotify(t.key) },
    ];
  }
  const toEntries = (items: MenuItem[]): MenuEntry[] =>
    items.flatMap((i): MenuEntry[] => {
      // A native entry has no second column: the hint follows the label. A tick is the menu's own.
      const ticked = i.label.startsWith('✓ ');
      const label = `${ticked ? i.label.slice(2) : i.label}${i.hint ? ` (${i.hint})` : ''}`;
      const entry: MenuEntry = i.items
        ? { label, enabled: !i.disabled, submenu: toEntries(i.items) }
        : { label, enabled: !i.disabled, action: i.run, ...(ticked ? { checked: true } : {}) };
      return i.rule ? ['separator', entry] : [entry];
    });

  // A local tab's folder and paths (SKEIN-61).
  function showLocal(path: string, inside: boolean) {
    void invoke('local_show', { path, inside }).catch((e) => say(`Not shown: ${e}`));
  }
  function folderEntries(local: LocalPaths | null): MenuItem[] {
    const cwd = local?.cwd;
    if (!cwd) return [];
    return [
      { label: 'Copy Current Path', hint: menuPath(underHome(cwd, local.home), 28), rule: true, run: () => void clipboardWrite(cwd) },
      { label: os === 'mac' ? 'Reveal Current Folder in Finder' : 'Reveal Current Folder in the File Manager', run: () => showLocal(cwd, true) },
    ];
  }
  function pathEntries(local: LocalPaths | null): MenuItem[] {
    const path = local?.path;
    if (!path) return [];
    return [
      { label: menuPath(underHome(path, local.home)), rule: true, disabled: true, run: () => {} },
      { label: 'Copy Full Path', run: () => void clipboardWrite(path) },
      { label: REVEAL, run: () => showLocal(path, false) },
      ...(local.mayOpen ? [{ label: 'Open', run: () => void invoke('local_open', { path }).catch((e) => say(`Not opened: ${e}`)) }] : []),
    ];
  }
  /** The status bar's folder was clicked: the Files panel, or for a local tab Finder. */
  async function showFolder() {
    const t = tabs.current;
    if (t?.kind !== 'local') {
      toggleFiles(true);
      return;
    }
    const cwd = (await panes[t.key]?.localPaths())?.cwd;
    if (cwd) showLocal(cwd, true);
  }

  /** Connects to typed text (an alias, host, user@host or user@host:port; `ftp://` or `ftps://`
   *  opens a Files tab on that FTP server, SKEIN-41); returns an error. */
  function connectTarget(text: string, side: Side | null = null): string {
    if (unclearPassword(text.trim())) return UNCLEAR;
    const target = withoutPassword(text.trim());
    if (!target || /\s/.test(target) || target.startsWith('-')) return 'Type an ssh alias or user@host:port';
    if (/^ftps?:\/\/[^/\s]+/i.test(target)) {
      openFilesTab(target);
      return '';
    }
    const host = target.replace(/^.*@/, '').replace(/^\[([^\]]+)\].*$/, '$1').replace(/:\d+$/, '');
    openSession('ssh', target, host || target, hosts.find(target)?.tabColor ?? null, side);
    return '';
  }
  /** Quick Connect…: asks until what is typed can be connected to. */
  async function quickConnect() {
    const text = 'An alias of the SSH config, or user@host:port. ftp:// and ftps:// open a server’s files.';
    for (let said = text, value = ''; ; ) {
      const typed = await ask({ title: 'Quick Connect', text: said, input: true, value, ok: 'Connect' });
      if (typed === null) return;
      const wrong = connectTarget(typed);
      if (!wrong) return void tick().then(focusTerminal);
      said = `${wrong}.`;
      value = typed;
    }
  }

  // ---------------------------------------------------------------------------
  // Multi-line paste confirmation (DESIGN §3, "Input")
  // ---------------------------------------------------------------------------
  let pasteAsk = $state<{ lines: number; preview: string[]; resolve: (ok: boolean) => void } | null>(null);
  let pasteTurn: Promise<unknown> = Promise.resolve();
  let pasteOk: HTMLButtonElement | undefined = $state();

  function confirmPaste(text: string): Promise<boolean> {
    const lines = linesToConfirm(text);
    if (lines === 0) return Promise.resolve(true);
    // One at a time: a macro with {{clipboard}} in several broadcast tabs asks for each.
    const asked = pasteTurn.then(
      () =>
        new Promise<boolean>((resolve) => {
          pasteAsk = { lines, preview: preview(text), resolve };
          void tick().then(() => pasteOk?.focus());
        }),
    );
    pasteTurn = asked;
    return asked;
  }

  function answerPaste(ok: boolean) {
    pasteAsk?.resolve(ok);
    pasteAsk = null;
  }

  // ---------------------------------------------------------------------------
  // Questions from a tab: a macro's {{ask:Label}}, a secret's first use on a host
  // ---------------------------------------------------------------------------
  type Question = DialogQuestion;
  let question = $state<(Question & { value: string; resolve: (v: string | null) => void }) | null>(null);
  let questionFocus: HTMLElement | undefined = $state();

  let questionReturn: Element | null = null;

  function ask(q: Question): Promise<string | null> {
    return new Promise((resolve) => {
      if (!question) questionReturn = document.activeElement;
      question?.resolve(null);
      question = { ...q, value: q.value ?? '', resolve };
      void tick().then(() => {
        questionFocus?.focus();
        // A name to edit (Rename…): its part before the extension selected, as Finder does.
        if (q.input && q.value && questionFocus instanceof HTMLInputElement) {
          const dot = q.value.lastIndexOf('.');
          questionFocus.setSelectionRange(0, dot > 0 ? dot : q.value.length);
        }
      });
    });
  }

  function answer(ok: boolean) {
    question?.resolve(ok ? question.value : null);
    question = null;
    restoreFocus(questionReturn);
    questionReturn = null;
  }

  // ---------------------------------------------------------------------------
  // Login prompts from ssh (DESIGN §8): skein's dialog, one at a time
  // ---------------------------------------------------------------------------
  interface LoginPrompt {
    id: number;
    alias: string;
    /** ssh's own words, shown as they are; empty with `words`. */
    prompt: string;
    /** What Skein asks itself (FTP, a database). */
    words: { title: string; error: string | null; text: string | null; note: string | null; code: string | null } | null;
    kind: 'hostkey' | 'confirm' | 'notice' | 'password' | 'passphrase' | 'other';
    canRemember: boolean;
  }
  let loginQueue = $state<LoginPrompt[]>([]);
  const login = $derived(loginQueue[0] ?? null);
  let loginValue = $state('');
  let loginRemember = $state(false);
  let loginFocus: HTMLElement | undefined = $state();
  let loginReturn: Element | null = null;

  function queuePrompt(p: LoginPrompt) {
    if (loginQueue.some((q) => q.id === p.id)) return;
    if (loginQueue.length === 0) loginReturn = document.activeElement;
    loginQueue = [...loginQueue, p];
    if (loginQueue.length === 1) void tick().then(() => loginFocus?.focus());
  }

  async function watchPrompts() {
    try {
      // This window's own: a global listen() would also hear prompts sent to other windows.
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      await getCurrentWebviewWindow().listen<LoginPrompt>('askpass-prompt', (e) => queuePrompt(e.payload));
      // Asked before this page listened (a Files tab restored in front asks as it loads, SKEIN-41).
      for (const p of await invoke<LoginPrompt[]>('askpass_waiting')) queuePrompt(p);
    } catch {
      /* outside Tauri */
    }
  }

  async function answerLogin(answer: string | null) {
    const p = loginQueue[0];
    if (!p) return;
    try {
      await invoke('askpass_answer', { id: p.id, answer, remember: answer !== null && loginRemember });
    } catch (err) {
      console.error('askpass_answer failed:', err);
    }
    loginValue = '';
    loginRemember = false;
    loginQueue = loginQueue.slice(1);
    if (loginQueue.length) void tick().then(() => loginFocus?.focus());
    else restoreFocus(loginReturn);
  }

  // ---------------------------------------------------------------------------
  // Text to run from a note, or from another program (`kairo run`, SKEIN-2; src-tauri/src/control.rs,
  // which says whether the sheet comes first).
  interface RunSheet {
    id: number;
    where: string;
    host: string | null;
    text: string;
    enter: boolean;
    note: boolean;
    resolve: (choice: 'run' | 'trust' | null) => void;
  }
  let runSheets = $state<RunSheet[]>([]);
  const runSheet = $derived(runSheets[0] ?? null);
  let runTrust = $state(false);
  let runFocus: HTMLElement | undefined = $state();
  let runReturn: Element | null = null;

  async function controlReply(id: number, code: number, error: string | null = null, data: unknown = null) {
    try {
      await invoke('control_reply', { id, code, error, data });
    } catch (err) {
      console.error('control_reply failed:', err);
    }
  }

  /** Before a text goes in: 'gone' when nobody waits for the answer any more. A caller that was told
   *  "failed" may have tried again, so it must not run then. 'no': its host is another by now, which is said. */
  async function takeRun(id: number, trust = false): Promise<'yes' | 'gone' | 'no'> {
    try {
      return (await invoke<boolean>('control_take', { id, trust })) ? 'yes' : 'gone';
    } catch (err) {
      say(`${err}. Nothing was run.`);
      await controlReply(id, 1, String(err));
      return 'no';
    }
  }

  async function watchMacroTest() {
    try {
      const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
      const here = getCurrentWebviewWindow();
      // Settings › Library's Run on the current tab (SKEIN-13): sent to this window only.
      await here.listen<Macro>('macro-test', ({ payload }) => {
        const t = tabs.current;
        const pane = t ? panes[t.key] : undefined;
        if (pane) pane.runMacroNow(payload);
        else say('There is no tab here to run the macro on.');
      });
    } catch {
      /* outside Tauri */
    }
  }

  /** Brings the window forward for `kairo run`. macOS (14+) may refuse while the calling app
   *  keeps the focus (cooperative activation: the caller should yield to Kairo
   *  first); then a sheet that waits for an answer bounces the Dock icon, so it is not left
   *  unseen behind the caller. */
  async function bringToFront(attention: boolean) {
    try {
      const { getCurrentWindow, UserAttentionType } = await import('@tauri-apps/api/window');
      const w = getCurrentWindow();
      await w.unminimize();
      await w.show();
      await w.setFocus();
      if (!attention) return;
      await new Promise((r) => setTimeout(r, 300));
      if (!(await w.isFocused())) await w.requestUserAttention(UserAttentionType.Informational);
    } catch (err) {
      console.error('bring the window forward:', err);
    }
  }

  function askRun(id: number, where: string, host: string | null, text: string, enter: boolean, note: boolean): Promise<'run' | 'trust' | null> {
    return new Promise((resolve) => {
      if (runSheets.length === 0) runReturn = document.activeElement;
      runSheets = [...runSheets, { id, where, host, text, enter, note, resolve }];
      if (runSheets.length === 1) void tick().then(() => runFocus?.focus());
    });
  }

  function answerRun(choice: 'run' | null) {
    const sheet = runSheets[0];
    if (!sheet) return;
    sheet.resolve(choice === 'run' && runTrust && sheet.host ? 'trust' : choice);
    runTrust = false;
    runSheets = runSheets.slice(1);
    if (runSheets.length) void tick().then(() => runFocus?.focus());
    else restoreFocus(runReturn);
  }

  /** The program that asked gave up, or has waited too long: its question goes, unanswered. */
  function dropRun(id: number) {
    const front = runSheets[0]?.id === id;
    runSheets.find((s) => s.id === id)?.resolve(null);
    runSheets = runSheets.filter((s) => s.id !== id);
    if (!front) return;
    runTrust = false;
    if (runSheets.length) void tick().then(() => runFocus?.focus());
    else restoreFocus(runReturn);
  }

  /** The pane of a tab just added: it mounts on the next render. */
  async function paneFor(key: number, limit = 5000): Promise<TerminalPane | undefined> {
    const start = Date.now();
    while (!panes[key] && Date.now() - start < limit) await new Promise((r) => setTimeout(r, 50));
    return panes[key];
  }

  const canTakeText = (key: number) => tabs.tabs.some((t) => t.key === key && (t.state === 'running' || t.state === 'starting'));

  async function controlRun(r: ControlRun) {
    const isNew = r.tab === 'new';
    const open = isNew ? undefined : tabs.tabs.find((t) => String(t.sessionId) === r.tab);
    if (!isNew && (!open || !canTakeText(open.key))) return controlReply(r.id, 4, `tab ${r.tab} is not open any more`);
    const { host } = r;
    if (isNew && host && !hosts.loaded) await hosts.load();
    // Beside the note, not over it. Before the sheet: it has the focus after.
    const where: Where = r.note ? layout.beside() : {};
    // A new local shell starts in --cwd; anywhere else a cd goes first, and the sheet shows it.
    const text = isNew && host === null ? r.text : withCwd(r.cwd, r.text);
    if (!r.note) await bringToFront(r.ask);
    if (r.ask) {
      const choice = await askRun(r.id, open ? `the open tab “${open.title}”` : `a new tab on ${host}`, host, text, r.enter, r.note);
      if (choice === null) return controlReply(r.id, 2, 'refused in Kairo');
      const taken = await takeRun(r.id, choice === 'trust');
      if (taken === 'gone') return say('What asked for this gave up meanwhile. Nothing was run.');
      if (taken === 'no') return;
      if (open && !canTakeText(open.key)) return controlReply(r.id, 4, `tab ${r.tab} closed meanwhile`);
    } else if ((await takeRun(r.id)) !== 'yes') return;
    let key: number;
    if (open) {
      key = open.key;
      tabs.focusTab(key);
    } else {
      const h = host ? hosts.list.hosts.find((x) => x.alias === host) : undefined;
      // A local shell profile or a command of the store (SKEIN-46) opens as a local tab running it.
      const t = !host
        ? tabs.open('local', null, 'shell', null, where)
        : runsHere(h?.kind)
          ? tabs.open('local', host, h?.title ?? host, h?.tabColor ?? null, where)
          : tabs.open('ssh', host, host, h?.tabColor ?? null, where);
      if (!host && r.cwd) t.cwd = r.cwd;
      key = t.key;
    }
    // Closed by the person before the text went in: they know, so a note says nothing (as for No).
    const closed = () => !tabs.byKey(key) && controlReply(r.id, r.note ? 2 : 1, 'its tab was closed');
    const pane = await paneFor(key);
    if (!pane) return closed() || controlReply(r.id, 1, 'the tab did not open');
    const err = await pane.runFromApp(text, r.enter, isNew);
    return (err && closed()) || controlReply(r.id, err ? 1 : 0, err);
  }

  // ---------------------------------------------------------------------------
  // Keys of the dialogs, before anything under them. The window's own list has the rest.
  // ---------------------------------------------------------------------------
  function onWindowKey(e: KeyboardEvent) {
    if (kitDrag.source) return; // the drag takes the keys (Esc cancels it)
    if (login) {
      if (e.key === 'Escape') {
        e.preventDefault();
        void answerLogin(null);
      }
      return;
    }
    if (question) {
      if (e.key === 'Escape') {
        e.preventDefault();
        answer(false);
      }
      return;
    }
    if (debugAsk) {
      if (e.key === 'Escape') {
        e.preventDefault();
        closeDebugAsk();
      }
      return;
    }
    if (tunnelEdit) return; // the editor takes its own keys
    if (pasteAsk) {
      if (e.key === 'Escape') {
        e.preventDefault();
        answerPaste(false);
      }
      return;
    }
    if (queryDialog || editing || document.querySelector('.tk-backdrop, [aria-modal="true"]')) return; // their own keys
    const q = withKeys(queries.files, e, database);
    if (!q) return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) chooseQuery(q, 'shortcut');
  }

  // Linux copy and paste go through the clipboard plugin: WebKitGTK may refuse navigator.clipboard.
  async function clipboardWrite(text: string) {
    try {
      const { writeText } = await import('@tauri-apps/plugin-clipboard-manager');
      await writeText(text);
    } catch (err) {
      console.error('copy failed:', err);
      say(`Couldn't copy: ${err}`); // not silent (SKEIN-50, as Kairo OCU-54)
    }
  }

  async function clipboardRead(): Promise<string> {
    try {
      const { readText } = await import('@tauri-apps/plugin-clipboard-manager');
      return (await readText()) ?? '';
    } catch (err) {
      console.error('paste failed:', err);
      say(`Couldn't paste: ${err}`);
      return '';
    }
  }

  const stateLabel: Record<string, string> = {
    idle: 'not connected yet: click to connect',
    starting: 'connecting',
    running: 'connected',
    closed: 'closed',
    disconnected: 'disconnected',
    failed: 'failed',
  };

  /** What a pane's status bar says of a tab with no terminal. */
  function filesText(t: Tab): string | null {
    if (t.kind === 'files') return `${filesVia(t.target)} ${t.target}: files${filesVia(t.target) === 'ftp' ? ', unencrypted' : ''}`;
    if (t.kind === 'replay') return `▶ replay of ${t.title}`;
    return t.kind === 'database' ? [dbState(t), t.db?.result].filter(Boolean).join(' · ') : null;
  }

  /** Where a session is drawn; null: its tab is not the one its pane shows. */
  function placeOf(tab: Tab): Rect | null {
    const pane = tabs.shown.get(tab.key);
    return (pane && placed.get(pane)) || null;
  }

  /** The keys of the terminal in front. */
  function run(id: string): boolean {
    const pane = tabs.current ? panes[tabs.current.key] : undefined;
    switch (id) {
      case 'terminalFind':
        pane?.openFind();
        return true;
      case 'terminalCopy': {
        const text = pane?.selection();
        if (text) void clipboardWrite(text);
        return true;
      }
      case 'terminalPaste':
        void clipboardRead().then((text) => pane?.pasteText(text));
        return true;
      case 'hostFiles':
        if (terminalSeen) toggleFiles(!filesOpen);
        return true;
      case 'macroList':
        toggleLibrary(!libraryOpen);
        return true;
      case 'sessionLogs':
        toggleLogs(!logsOpen);
        return true;
      case 'quickConnect':
        void quickConnect();
        return true;
      case 'newHost':
        editing = { host: null };
        return true;
      case 'syncHosts':
        syncHosts();
        return true;
      case 'splitWith':
        openPicker();
        return true;
      case 'debugConnect':
        askDebug(sshTarget());
        return true;
      case 'newTunnel':
        editTunnel(null, sshTarget());
        return true;
      case 'broadcast':
        toggleBroadcast();
        return true;
      case 'macroBar':
        if (database !== null) toggleQueryBar();
        else toggleMacroBar();
        return true;
    }
    return false;
  }
  /** The host in front, for a question that names one. */
  const sshTarget = () => (tabs.current?.kind === 'ssh' ? (tabs.current.target ?? '') : '');

  // ----- Split with…: what goes beside the focused pane (SplitPicker) -----
  let picker = $state<{ pane: string; key: number | null; side: 'right' | 'down' } | null>(null);
  function openPicker() {
    const pane = tabs.focus;
    const side = layout.canSplit(pane, 'right') ? 'right' : layout.canSplit(pane, 'down') ? 'down' : null;
    if (!side) return say('No room for another pane there.');
    picker = { pane, side, key: tabs.current?.key ?? null };
  }
  function closePicker(refocus: boolean) {
    picker = null;
    if (refocus) void tick().then(focusTerminal);
  }
  /** An open session goes beside that pane, still connected. */
  function moveBeside(key: number, pane: string, side: Side) {
    const id = tabs.byKey(key)?.id;
    const from = tabs.paneOf(key);
    if (!id || !from) return;
    if (!layout.canSplit(pane, side, id)) return say('No room for another pane there.');
    layout.moveTabToNewPane(from, id, side, pane);
    void tick().then(focusTerminal);
  }

  sessions.ui = {
    focus: () => {
      if (!covered()) void tick().then(focusTerminal);
    },
    menuEntries,
    handOver,
    run,
    connect(alias, side) {
      const h = hosts.find(alias);
      if (h) connectHost(h, side);
    },
    connectTarget(text, side) {
      const wrong = connectTarget(text, side);
      if (wrong) say(`${wrong}.`);
    },
    async openEntries() {
      if (!hosts.loaded) await hosts.load();
      return openMenu(hosts.list.hosts, hosts.list.folders ?? [], (h) => connectHost(h));
    },
    debug: askDebug,
    commands: () => commands,
    chips: () => sessionChips(needs),
    chipMenu,
    tooltip,
    warning,
    openTabs: () => listTabs(tabs.tabs),
    runText: (r) => void controlRun(r),
    dropRun,
    checkHostDrop,
    dropHost,
    bar,
    banner,
    side,
    hosts: hostsView,
  };
  onDestroy(() => (sessions.ui = null));
</script>

<svelte:window onkeydowncapture={onWindowKey} onfocus={() => (usedAt = Date.now())} />

<!-- In the title bar (App.svelte), while a terminal or a database is in front. Broadcast stays while it is on. -->
{#snippet bar()}
  {@const terminal = hasSession(tabs.current?.kind)}
  {#if terminal || tabs.broadcast}
    {@const label = tabs.broadcast ? 'Stop broadcast' : 'Broadcast: type in all the tabs'}
    <button class="tk-icon-btn" class:tk-on={tabs.broadcast} class:tk-danger-on={tabs.broadcast} aria-label={label} title={label} aria-pressed={tabs.broadcast} onclick={toggleBroadcast}><Icon name="broadcast" /></button>
  {/if}
  {#if terminal}
    <button class="tk-icon-btn" class:tk-on={macroBar} aria-label="Macro bar" title="Macro bar" aria-pressed={macroBar} onclick={toggleMacroBar}><Icon name="macros" /></button>
    <button class="tk-icon-btn" class:tk-on={filesOpen} aria-label="The host’s files" title={withKey('The host’s files', 'hostFiles', os, 'terminal')} aria-pressed={filesOpen} onclick={() => toggleFiles(!filesOpen)}><Icon name="files" /></button>
  {:else if database !== null}
    <button class="tk-icon-btn" class:tk-on={queryBar} aria-label="Query bar" title="Query bar" aria-pressed={queryBar} onclick={toggleQueryBar}><Icon name="macros" /></button>
  {/if}
{/snippet}

<!-- Over the panes, and pushing them down (App.svelte). -->
{#snippet banner()}
  {#if tabs.broadcast}
    <!-- The family's error banner (STYLE.md, Banners; owner, 2026-12-13): a mode that changes
         where typing goes. -->
    <div class="broadcast-banner tk-banner tk-error" role="status" transition:heightMotion>
        <Icon name="broadcast" size={13} />
        <span class="tk-banner-text"
          >Broadcast: what you type goes to {broadcastPanes <= 1
            ? `${broadcastCount} ${broadcastCount === 1 ? 'session' : 'sessions'}`
            : `${broadcastCount} sessions in ${broadcastPanes} panes`}</span
        >
        <button class="tk-btn" onclick={toggleBroadcast}>Stop</button>
      </div>
  {/if}
{/snippet}

<!-- At the right of the panes, one at a time (App.svelte). -->
{#snippet side()}
  {#if filesOpen && panelTab}
    <!-- Out of sight, not gone: its folder and its transfers are as they were when it is back. -->
    <div class="side-hold" class:away={!terminalSeen}>
      <FilesPanel
        host={panelTab.kind === 'ssh' ? (panelTab.target ?? null) : null}
        cwd={panelTab.remoteCwd ?? null}
        {mod}
        showing={terminalSeen}
        onclose={() => toggleFiles(false)}
        oncd={cdHere}
        copy={(text) => void clipboardWrite(text)}
      />
    </div>
  {:else if libraryOpen}
    <LibraryPanel
      database={libraryDatabase}
      here={currentMacros.map((m) => m.name)}
      hereAliases={currentAliases}
      aliasHost={(panelTab && panes[panelTab.key]?.aliasHost()) ?? null}
      terminal={!panelTab ? null : panelTab.kind === 'ssh' ? (panelTab.target ?? panelTab.title) : 'Local shell'}
      {os}
      mod={plain}
      onrun={runFromLibrary}
      oninsert={typeFromLibrary}
      onquery={(q, way) => { toLibraryDatabase(); chooseQuery(q, way); }}
      ontypetext={typeAliasText}
      onedit={(e) => editMacro(e.kind === 'query' ? { query: e.file } : { file: e.file })}
      ondelete={(e) => void deleteEntry(e)}
      oneditaliases={() => editMacro({ aliases: true })}
      onnew={(kind) => { if (kind !== 'query') return openSettings('macros'); toLibraryDatabase(); newQuery(); }}
      onclose={() => toggleLibrary(false)}
    />
  {:else if logsOpen}
    <LogsPanel host={logsHost} {os} onreplay={openReplay} onclose={() => toggleLogs(false)} />
  {/if}
{/snippet}

<!-- In the sidebar (Sidebar.svelte). -->
{#snippet hostsView()}
  <HostList
    bind:this={hostList}
    {mod}
    sessions={runningSessions}
    {openCounts}
    onconnect={(h) => connectHost(h)}
    oninfo={(h) => (infoHost = h)}
    onlocal={newLocalTab}
    onadd={(x, y) => showMenu(addMenuItems(), x, y)}
    onreview={() => (reviewOpen = true)}
    ondrag={dragHost}
    onmenu={(h, x, y) => showMenu(hostMenuItems(h), x, y)}
    ontunnelmenu={(t, x, y) => showMenu(tunnelMenuItems(t), x, y)}
    onaddtunnel={() => editTunnel(null, tabs.current?.kind === 'ssh' ? (tabs.current.target ?? '') : '')}
    onsidemenu={showMenu}
    onwarnings={(x, y) => (warningsAt = warningsAt ? null : { x, y })}
    warningsOpen={!!warningsAt}
    foldermenu={folderItems}
    onmove={moveHost}
    onfoldermove={(name, index) => void hosts.moveFolder(name, index).catch((e) => say(`The folder was not moved: ${e}`))}
  />
{/snippet}

<!-- The terminals stay mounted in one flat layer, keyed by session: unmounting one closes its
     session (SKEIN-18). Each pane's active one sits under its pane's tab row; the split view above
     them (EditorArea) draws the tab rows, dividers, +N strips and drop targets, and lets the pointer
     through where a pane shows a session. -->
<div class="terms">
    {#each tabs.tabs as tab (tab.key)}
      {@const r = placeOf(tab)}
      {#if tab.kind === 'replay'}
        <ReplayTab
          {tab}
          active={tabs.current?.key === tab.key}
          shown={!!r}
          rect={r}
          inset={ROW}
          foot={ROW}
          framed={!!r && tabs.panes.length > 1}
          onfocused={() => focused(tab.key)}
        />
      {:else if tab.kind === 'database'}
        <DatabaseTab
          {tab}
          active={tabs.current?.key === tab.key}
          shown={!!r}
          rect={r}
          inset={ROW}
          foot={ROW}
          framed={!!r && tabs.panes.length > 1}
          mod={plain}
          copy={(text) => void clipboardWrite(text)}
          onfocused={() => focused(tab.key)}
          showBar={queryBar}
          listOpen={libraryOpen && tabs.current?.key === tab.key}
          onlist={() => libraryFrom(tab.key)}
          onquery={(q, way) => (way === 'new-tab' ? void queryTab(q, way, tab.file ?? tab.target ?? '') : void databases[tab.key]?.take(q, way))}
          onsaveas={saveQuery}
          askvalues={askValues}
          looks={settings.diagramLooks ?? DEFAULT_DIAGRAM_LOOKS}
          textSize={{ font: settings.fontSize, line: Math.round(settings.fontSize * settings.lineHeight) }}
          onnotone={() => layout.showAsFile(tab.id)}
          bind:this={databases[tab.key]}
        />
      {:else if tab.kind === 'files'}
        <FilesTab
          {tab}
          active={tabs.current?.key === tab.key}
          shown={!!r}
          rect={r}
          inset={ROW}
          foot={ROW}
          framed={!!r && tabs.panes.length > 1}
          {mod}
          copy={(text) => void clipboardWrite(text)}
          onfocused={() => focused(tab.key)}
        />
      {:else if r || !tab.deferred}
      <!-- A restored one is made when it is first shown (it connects then, and is no longer deferred):
           a start with many tabs does not wait for terminals nobody looks at. -->
      <TerminalPane
        {tab}
        active={tabs.current?.key === tab.key}
        shown={!!r}
        rect={r}
        inset={ROW}
          foot={ROW}
        framed={!!r && tabs.panes.length > 1}
        onfocused={() => focused(tab.key)}
        onmenu={(x, y) => showPaneMenu(tab.key, x, y)}
        {os}
        {confirmPaste}
        {ask}
        showBar={macroBar}
        listOpen={libraryOpen && tabs.current?.key === tab.key}
        onlist={() => libraryFrom(tab.key)}
        onbroadcast={(data) => broadcastFrom(tab.key, data)}
        onrunmacro={runMacroEverywhere}
        onnotify={(n) => void osNotify(tab, n)}
        ontrigger={(f) => void triggerNotify(tab, f)}
        bind:this={panes[tab.key]}
      />
      {/if}
      {#if r}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="foot"
          style:left="{r.x * 100}%"
          style:width="{r.w * 100}%"
          style:top="calc({(r.y + r.h) * 100}% - {ROW}px)"
          onpointerdowncapture={() => focused(tab.key)}
        >
          <StatusBar
            {tab}
            who={tab.kind === 'ssh' ? `${hosts.find(tab.target ?? '')?.kind === 'mosh' ? 'mosh' : 'ssh'} ${tab.target}` : (tab.target ?? 'local shell')}
            label={stateLabel[tab.state]}
            filesText={filesText(tab)}
            lock={tab.db?.state === 'open' ? (tab.db.unlocked ? { text: 'Can change data', warn: true } : { text: 'Read-only', warn: false }) : null}
            right={tab.db?.about ? { text: aboutText(tab.db.about), title: tab.db.about.protection.detail, warn: tab.db.about.protection.warn } : null}
            onmenu={showBarMenu}
            onfiles={() => void showFolder()}
          />
        </div>
      {/if}
    {/each}
</div>

{#if notice}<p class="notice" role="status">{notice}</p>{/if}

    {#if tunnelEdit}
      <TunnelEditor
        old={tunnelEdit.old}
        host={tunnelEdit.host}
        onclose={() => {
          tunnelEdit = null;
          focusTerminal();
        }}
      />
    {/if}

    {#if warningsAt}
      <Warnings
        x={warningsAt.x}
        y={warningsAt.y}
        warnings={hosts.list.warnings}
        onclose={(refocus) => {
          warningsAt = null;
          if (refocus) void tick().then(focusTerminal);
        }}
      />
    {/if}

    {#if pasteAsk}
      <div class="modal-back tk-backdrop">
        <div class="modal tk-dialog-box" role="alertdialog" aria-modal="true" aria-labelledby="paste-title">
          <h2 id="paste-title">Paste {pasteAsk.lines} {pasteAsk.lines === 1 ? 'line' : 'lines'}?</h2>
          <p>Pasted lines can run as commands: a shell without bracketed paste runs each one as it arrives.</p>
          <pre>{pasteAsk.preview.join('\n')}</pre>
          <div class="modal-buttons tk-dialog-actions">
            <button class="tk-btn tk-dialog" onclick={() => answerPaste(false)}>Cancel</button>
            <button class="tk-btn tk-dialog tk-primary" bind:this={pasteOk} onclick={() => answerPaste(true)}>Paste</button>
          </div>
        </div>
      </div>
    {/if}

    {#if login}
      <div class="modal-back login tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
        <form
          class="modal tk-dialog-box"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="login-title"
          aria-describedby="login-text"
          onsubmit={(e) => {
            e.preventDefault();
            void answerLogin(login.kind === 'hostkey' ? 'yes' : login.kind === 'confirm' ? '' : loginValue);
          }}
        >
          {#if login.words}
            {@const w = login.words}
            <h2 id="login-title">{w.title}</h2>
            <div id="login-text">
              {#if w.error}<p class="login-line error"><Icon name="alert" size={13} /><span>{w.error}</span></p>{/if}
              {#if w.text}<p>{w.text}</p>{/if}
              {#if w.note}<p class="login-line note"><Icon name="alert" size={13} /><span>{w.note}</span></p>{/if}
              {#if w.code}<pre>{w.code}</pre>{/if}
            </div>
          {:else}
            <h2 id="login-title">ssh {login.alias}</h2>
            <pre id="login-text">{login.prompt.trim()}</pre>
          {/if}
          {#if login.kind === 'hostkey' || login.kind === 'confirm'}
            <div class="modal-buttons tk-dialog-actions">
              <button class="tk-btn tk-dialog" type="button" onclick={() => answerLogin(login.kind === 'hostkey' ? 'no' : null)}>{login.words ? 'Cancel' : 'No'}</button>
              <button type="submit" class="tk-btn tk-dialog tk-primary" bind:this={loginFocus}>{login.words ? 'Trust and Connect' : login.kind === 'hostkey' ? 'Yes, connect' : 'Yes'}</button>
            </div>
          {:else}
            {#if login.words}<label class="login-label" for="login-field">Password</label>{/if}
            <input id="login-field" class="question-input" class:under-words={!login.words} type="password" bind:value={loginValue} bind:this={loginFocus} aria-label={login.words ? undefined : login.prompt} autocomplete="off" />
            {#if login.canRemember}
              <label class="remember"><input type="checkbox" bind:checked={loginRemember} /> Remember in the keychain</label>
            {/if}
            <div class="modal-buttons tk-dialog-actions">
              <button class="tk-btn tk-dialog" type="button" onclick={() => answerLogin(null)}>Cancel</button>
              <button type="submit" class="tk-btn tk-dialog tk-primary">Log in</button>
            </div>
          {/if}
        </form>
      </div>
    {/if}

    {#if runSheet}
      <div class="modal-back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
        <form
          class="modal tk-dialog-box"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="run-title"
          onsubmit={(e) => {
            e.preventDefault();
            answerRun('run');
          }}
          onkeydown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault();
              answerRun(null);
            }
          }}
        >
          <h2 id="run-title">Run in {runSheet.where}?</h2>
          <p>{runSheet.note ? 'Kairo will type this' : 'Another program asks Kairo to type this'}{runSheet.host ? ` on ${runSheet.host}` : ''}{runSheet.enter ? ' and press Enter' : ''}:</p>
          <pre>{inSight(runSheet.text)}</pre>
          {#if runSheet.host}
            <label class="remember"><input type="checkbox" bind:checked={runTrust} /> Don't ask again for {runSheet.host}</label>
          {/if}
          <div class="modal-buttons tk-dialog-actions">
            <!-- Cancel has the focus: a stray Enter must not run anything. -->
            <button class="tk-btn tk-dialog" type="button" bind:this={runFocus} onclick={() => answerRun(null)}>Cancel</button>
            <button type="submit" class="tk-btn tk-dialog tk-primary">Run</button>
          </div>
        </form>
      </div>
    {/if}

    {#if question}
      <div class="modal-back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
        <form
          class="modal tk-dialog-box"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="question-title"
          onsubmit={(e) => {
            e.preventDefault();
            answer(true);
          }}
        >
          <h2 id="question-title">{question.title}</h2>
          <p>{question.text}</p>
          {#if question.input}
            <input class="question-input" bind:value={question.value} bind:this={questionFocus} spellcheck="false" placeholder={question.fallback} />
          {/if}
          <div class="modal-buttons tk-dialog-actions">
            <button class="tk-btn tk-dialog" type="button" onclick={() => answer(false)}>Cancel</button>
            {#if question.input}
              <button type="submit" class="tk-btn tk-dialog tk-primary">{question.ok ?? 'OK'}</button>
            {:else}
              <button type="submit" class="tk-btn tk-dialog tk-primary" bind:this={questionFocus}>{question.ok ?? 'Send'}</button>
            {/if}
          </div>
        </form>
      </div>
    {/if}

    {#if debugAsk}
      <div class="modal-back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
        <form
          class="modal tk-dialog-box"
          role="dialog"
          aria-modal="true"
          aria-labelledby="debug-title"
          onsubmit={(e) => {
            e.preventDefault();
            connectDebug();
          }}
        >
          <h2 id="debug-title">Connect with Debug</h2>
          <p>
            A connection of its own, not shared with other tabs. ssh's debug output shows in a panel under the terminal,
            coloured by severity, and is kept with the session's logs. Read that file before you share it: it names key files
            and the server, and repeats the ssh config's lines for this host.
          </p>
          <label class="debug-field">
            <span>Host</span>
            <input class="question-input" bind:value={debugAsk.target} bind:this={debugFocus} spellcheck="false" placeholder="alias or user@host:port" />
          </label>
          {#if debugAsk.error}<p class="debug-error">{debugAsk.error}</p>{/if}
          <div class="debug-level">
            <Segmented
              label="Debug level"
              bind:value={debugAsk.level}
              options={DEBUG_LEVELS.map((l) => ({ value: l.level as number, label: l.flag }))}
            />
            <span class="debug-what">{DEBUG_LEVELS[debugAsk.level - 1]?.what}</span>
          </div>
          <div class="modal-buttons tk-dialog-actions">
            <button class="tk-btn tk-dialog" type="button" onclick={closeDebugAsk}>Cancel</button>
            <button type="submit" class="tk-btn tk-dialog tk-primary">Connect</button>
          </div>
        </form>
      </div>
    {/if}

    {#if editing}
      <HostEditor
        host={editing.host}
        like={editing.like}
        initialKind={editing.kind}
        initialFolder={editing.folder}
        onclose={() => {
          editing = null;
          infoHost = null;
          focusTerminal();
        }}
      />
    {/if}

    {#if reviewOpen}
      <SyncReview
        onclose={() => {
          reviewOpen = false;
          focusTerminal();
        }}
      />
    {/if}

    {#if infoHost}
      <HostInfo host={infoHost} onclose={() => (infoHost = null)} onconnect={(h) => connectHost(h)} onedit={(h) => (editing = { host: h })} onhost={(h) => (infoHost = h)} onreview={() => (reviewOpen = true)} onfolder={openFolderInfo} />
    {/if}
    {#if infoFolder}
      <FolderInfo name={infoFolder} onclose={() => (infoFolder = null)} />
    {/if}

<!-- While something is dragged, a layer takes the pointer, so no motion reaches a program that
     reads the mouse; theme-kit draws the ghost and the targets. -->
{#if kitDrag.source}
  <div class="drag-layer" aria-hidden="true"></div>
{/if}

{#if picker}
  {@const p = picker}
  {@const from = p.key === null ? null : (tabs.byKey(p.key) ?? null)}
  <div class="split-with">
    <SplitPicker
      bind:side={p.side}
      {from}
      open={tabs.tabs.filter((t) => t.key !== p.key)}
      onsame={() => {
        const pane = layout.paneById(p.pane);
        if (pane && from && layout.canSplit(p.pane, p.side)) layout.duplicateToNewPane(p.pane, from.id, p.side);
        else say('No room for another pane there.');
      }}
      onmove={(key) => moveBeside(key, p.pane, p.side)}
      onhost={(h) => connectHost(h, p.side)}
      onlocal={() => openSession('local', null, 'shell', null, p.side, p.pane)}
      onclose={closePicker}
    />
  </div>
{/if}

<!-- Saved queries (SKEIN-68): over the whole window, as a tab's own layer is under the split. -->
{#if queryPick}
  {@const p = queryPick}
  <QueryPick
    name={p.q.query.name}
    running={queryAction(p.q.query, p.way) === 'run'}
    databases={p.q.databases.map((d) => ({ host: d.host, label: hosts.find(d.host)?.title ?? d.host }))}
    onanswer={(host) => {
      queryPick = null;
      if (host) void queryTab(p.q, p.way, host);
      else void tick().then(focusTerminal);
    }}
  />
{/if}
{#if queryValues}
  <QueryValues name={queryValues.name} database={queryValues.database} labels={queryValues.labels} fallbacks={queryValues.fallbacks} last={queryValues.last} onanswer={queryValues.resolve} />
{/if}
{#if querySave}
  <QuerySave sql={querySave.sql} host={querySave.host} engines={queryEngines} {os} onclose={querySave.resolve} />
{/if}

<style>
  .side-hold { display: contents; }
  .side-hold.away { display: none; }
  /* Under the search field, as its list. */
  .split-with {
    position: fixed;
    top: 3px;
    left: calc(50% - 150px);
    z-index: 60;
    width: 300px;
  }
  /* A stacking context of its own, under the split view that comes after it. */
  .terms {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
  }
  .foot {
    position: absolute;
    z-index: 1;
  }

  /* theme-kit draws the dialogs (.tk-backdrop, .tk-dialog-box, .tk-dialog-actions and
     .tk-btn.tk-dialog; STYLE.md, Dialogs and popovers); over Settings' confirmations too. */
  .modal-back {
    z-index: 1000;
  }
  /* Asked while another dialog is open (a database host's Test): over it. */
  .modal-back.login {
    z-index: 1001;
  }
  .modal p {
    margin: 0 0 10px;
    color: var(--text-secondary);
  }
  .modal pre {
    margin: 0;
    padding: 8px 10px;
    max-height: 160px;
    overflow: auto;
    background: var(--bg-code);
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 12px;
    color: var(--text-primary);
    white-space: pre-wrap;
    /* Between words; only what is wider than the box (a fingerprint, a path) is broken inside. */
    overflow-wrap: anywhere;
  }
  .modal .login-line {
    display: flex;
    gap: 6px;
  }
  .login-line :global(svg) {
    flex: none;
    margin-top: 3px;
  }
  .login-line.error {
    color: var(--danger);
  }
  .login-line.note {
    color: var(--group-staging);
  }
  .login-label {
    display: block;
    margin-bottom: 4px;
    color: var(--text-secondary);
  }
  .question-input.under-words {
    margin-top: 10px;
  }
  .remember {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: -4px 0 12px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .debug-field {
    display: block;
  }
  .debug-field > span {
    display: block;
    margin-bottom: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .debug-error {
    margin: -6px 0 10px;
    color: var(--danger);
    font-size: 12px;
  }
  .debug-level {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 14px;
  }
  .debug-what {
    font-size: 12px;
    color: var(--text-tertiary);
  }
  .question-input {
    width: 100%;
    height: 30px;
    margin-bottom: 12px;
    padding: 0 8px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font: inherit;
    box-sizing: border-box;
  }

  /* Over the top of the terminal area (the panes move down by the bar's height); theme-kit's
     .tk-banner draws it. */
  .broadcast-banner {
    flex: none;
    height: var(--bar-height);
  }
  /* The tint over an opaque ground: it lies over the terminal, which must not show through. */
  .broadcast-banner.tk-banner.tk-error {
    background:
      linear-gradient(color-mix(in srgb, var(--danger) 14%, transparent), color-mix(in srgb, var(--danger) 14%, transparent)),
      var(--bg-app);
  }

  /* Over everything while something is dragged, so the pointer reaches no terminal. */
  .drag-layer {
    position: fixed;
    inset: 0;
    z-index: 60;
    cursor: grabbing;
  }
  .notice {
    position: absolute;
    bottom: 12px;
    left: 50%;
    transform: translateX(-50%);
    z-index: 7;
    margin: 0;
    padding: 5px 12px;
    background: var(--bg-raised);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    font-size: 12px;
  }
</style>
