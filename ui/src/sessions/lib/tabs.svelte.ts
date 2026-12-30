import type { Side } from '@krosis/theme-kit';
import { layout, type Tab as LayoutTab } from '$lib/layout.svelte';
import type { TabDatabase } from './databases';
import type { TabState } from './exit';
import { type LiveSession, readLive, readSession, type SessionKind, type TabSession, uniqueTitle } from './tabInfo';

/** What a tab holds (SKEIN-41, 53, 68). */
export type TabKind = SessionKind;

/** A tab with a session, so a terminal. The others stay 'idle': nothing that works on sessions
 *  counts them. */
export const hasSession = (kind: TabKind | undefined) => kind === 'local' || kind === 'ssh';

/** One session's tab: a local shell, an ssh session or a Files tab, and how it stands (DESIGN §2a, §3). */
export interface Tab {
  key: number;
  /** The tab of the window's layout (`$lib/layout.svelte`) it is about. */
  id: string;
  kind: TabKind;
  /** What was typed for ssh: an alias or user@host:port. */
  target: string | null;
  /** As its layout tab's, which is what is drawn and saved: changed with `tabs.rename`. */
  title: string;
  /** The host's tab colour from its settings, for the tab's mark. */
  color: string | null;
  state: TabState;
  /** The backend session while it runs. */
  sessionId: number | null;
  logPath: string | null;
  /** Why the tab is not logged: off for the host, or the log could not be created. */
  logError: string | null;
  /** The log stopped mid-session (a write failed): logPath is where it stopped. */
  logFailed: boolean;
  /** How it ended, shown in the status bar. */
  endText: string | null;
  cols: number;
  rows: number;
  /** Receives broadcast input while broadcast is on (DESIGN §11). */
  inBroadcast: boolean;
  /** Restored at start: connects when first shown, not all at once. */
  deferred: boolean;
  /** A local shell started by `skein run --cwd` (SKEIN-2) starts in this folder. */
  cwd?: string | null;
  /** A live session handed over by another window (SKEIN-19): attached, not opened. */
  adopted?: LiveSession;
  /** Handed over to another window: its pane's end must not close the session. */
  handedOff?: boolean;
  /** A replay tab's session (SKEIN-53): its host folder and stem in the logs folder. */
  replay?: { host: string; stem: string };
  /** A SQLite file opened by itself, with no host. */
  file?: string;
  /** A query tab's connection and last result, in words (SKEIN-68). */
  db?: TabDatabase;
  /** A notice not seen yet (SKEIN-27): this tab's command ended (or went quiet) while it was in
   *  the background, or a highlight trigger acted there (`command`: the rule's name); cleared
   *  when the tab is looked at. */
  notice?: { kind: 'done' | 'failed' | 'quiet' | 'trigger'; exit: number | null; ranMs: number; command: string; at: number } | null;
  /** "Notify When Done" for this tab, over its host's `notices` until it closes; unset: the host's. */
  notify?: boolean;
  /** The jump hosts on the way, you first (SKEIN-26), from the session. */
  route?: string[];
  /** The shell's current directory, from OSC 7 (SKEIN-24: the Files panel follows it). */
  remoteCwd?: string | null;
  /** Debug mode (SKEIN-17): ssh's level 1-3 for this tab's connections (a reconnect too), and
   *  the current connection's debug file, shown in the panel under the terminal. */
  debug?: number;
  debugPath?: string | null;
  /** The background its terminal paints (the host's scheme, at the window's opacity): its tab
   *  joins it when active. */
  bg?: string;
  /** The title bar (SKEIN-44): the user the session logged in as ('' unknown), when it came
   *  up (null while it is not up), the command running in it (null at the prompt), and its
   *  group's warning (`warn`: the group's name and colour; null for none). */
  user?: string;
  connectedAt?: number | null;
  running?: { command: string; since: number } | null;
  warn?: { label: string | null; colour: string | null } | null;
}

/** Something is open in the tab: a session (one that ended too, until its tab goes), a host's files, a database. Not a
 *  tab restored at the start and not shown since, nor a replay. */
export const isOpen = (t: Tab): boolean => t.state !== 'idle' || t.kind === 'files' || t.db?.state === 'open';

/** How a session that is no longer up stands; '' for one that is. */
export function stateWords(t: Tab): string {
  if (t.state === 'closed') return 'Ended';
  if (t.state === 'disconnected') return 'Disconnected';
  return t.state === 'failed' ? 'Not connected' : '';
}

/** What is open of one host: its count in the host list, and how that is coloured. */
export interface OpenHere {
  count: number;
  /** One that dropped, or did not connect, comes first: it is what needs a look. */
  look: 'up' | 'dropped' | null;
  /** "2 open tabs, 1 not connected" */
  words: string;
}

/** The hosts with something open, by the name their tabs have. */
export function openHere(all: Tab[]): Record<string, OpenHere> {
  const of: Record<string, Tab[]> = {};
  for (const t of all) if (t.target && isOpen(t)) (of[t.target] ??= []).push(t);
  return Object.fromEntries(
    Object.entries(of).map(([host, open]) => {
      const dropped = open.filter((t) => t.state === 'disconnected' || t.state === 'failed').length;
      const up = open.some((t) => t.state === 'running' || t.kind === 'files' || t.db?.state === 'open');
      const words = `${open.length} open ${open.length === 1 ? 'tab' : 'tabs'}${dropped ? `, ${dropped} not connected` : ''}`;
      return [host, { count: open.length, look: dropped ? 'dropped' : up ? 'up' : null, words }];
    }),
  );
}

/** The tabs that receive what is typed in `from` while broadcasting: included, running, not
 *  `from` itself. */
export function broadcastTargets(all: Tab[], from: number): Tab[] {
  return all.filter((t) => t.key !== from && t.inBroadcast && t.state === 'running');
}

let nextKey = 1;

/** Sessions handed over to another window (SKEIN-19): their pane's end must not close them. A
 *  plain set, outside the reactive state: the Mac look of 58075ac showed the pane's teardown not
 *  seeing the tab's handedOff flag, and closing the moved session. */
export const handedOffSessions = new Set<number>();

/** Where a new session goes: a pane (the focused one by default), a place in its tabs, or a
 *  new pane beside it. */
export interface Where {
  pane?: string;
  index?: number;
  side?: Side;
}

/**
 * The window's sessions as they stand (docs/one-app/PLAN.md §2.1). Where each tab is, and its name,
 * are the layout's (`$lib/layout.svelte`), files and sessions alike; this keeps a record per
 * session tab, in the order they came. `sync` makes and drops records as tabs come and go: whoever
 * opens, moves or closes a tab needs only the layout.
 */
class TabStore {
  tabs = $state<Tab[]>([]);
  /** Input typed in one tab goes to every included tab of this window (red banner). */
  broadcast = $state(false);

  setBroadcast(on: boolean) {
    this.broadcast = on;
    if (on) for (const t of this.tabs) t.inBroadcast = true;
  }

  byKey(key: number): Tab | undefined {
    return this.tabs.find((t) => t.key === key);
  }

  /** The record of a layout's tab; none for a file's. */
  byId(id: string | null | undefined): Tab | undefined {
    return id ? this.tabs.find((t) => t.id === id) : undefined;
  }

  /** The focused pane's active tab, when it is a session: the one with the keys. */
  get current(): Tab | undefined {
    const t = layout.activeTab;
    return t?.session ? this.byId(t.id) : undefined;
  }

  get focus(): string {
    return layout.activePaneId;
  }

  /** The panes in reading order. */
  get panes(): string[] {
    return layout.panes.map((p) => p.id);
  }

  paneOf(key: number): string | null {
    const id = this.byKey(key)?.id;
    return layout.panes.find((p) => p.tabs.some((t) => t.id === id))?.id ?? null;
  }

  /** A pane's sessions, in their tab order. */
  tabsOf(paneId: string): Tab[] {
    return (layout.paneById(paneId)?.tabs ?? []).map((t) => this.byId(t.id)).filter((t): t is Tab => !!t);
  }

  /** The sessions the panes show, each with its pane. */
  get shown(): Map<number, string> {
    const out = new Map<number, string>();
    for (const p of layout.panes) {
      const t = this.byId(p.activeTabId);
      if (t) out.set(t.key, p.id);
    }
    return out;
  }

  /** The sessions that are connected, or about to be; of these layout tabs only, if given. */
  live(ids?: string[]): Tab[] {
    return this.tabs.filter((t) => (ids?.includes(t.id) ?? true) && (t.state === 'running' || t.state === 'starting'));
  }

  private record(at: LayoutTab & { session: TabSession }, deferred: boolean, color: string | null = null): Tab {
    const s = at.session;
    this.tabs.push({
      key: nextKey++,
      id: at.id,
      kind: s.kind,
      target: s.target,
      title: s.title,
      color,
      state: hasSession(s.kind) && !deferred ? 'starting' : 'idle',
      sessionId: null,
      logPath: null,
      logError: null,
      logFailed: false,
      endText: null,
      cols: 0,
      rows: 0,
      // Opened while broadcasting: left out until included (owner, 2026-11-30, SKEIN-9).
      inBroadcast: !this.broadcast,
      deferred,
      ...(s.replay ? { replay: { ...s.replay } } : {}),
      ...(s.file ? { file: s.file } : {}),
    });
    return this.tabs[this.tabs.length - 1];
  }

  /**
   * The records follow the layout. A session tab without one (restored, reopened, opened again
   * beside itself) gets one that connects when it is first shown; a record whose tab is gone goes,
   * and with it its terminal, which closes the session. True when something changed.
   */
  sync(): boolean {
    const there = layout.sessionTabs;
    const ids = new Set(there.map((t) => t.id));
    const gone = this.tabs.some((t) => !ids.has(t.id));
    if (gone) this.tabs = this.tabs.filter((t) => ids.has(t.id));
    // A file renamed in the sidebar: its tab goes with it.
    for (const at of there) {
      const t = at.session.file ? this.byId(at.id) : undefined;
      if (t && t.file !== at.session.file) [t.file, t.title] = [at.session.file, at.session.title];
    }
    const fresh = there.filter((t) => !this.byId(t.id));
    for (const t of fresh) this.record(t, true);
    return gone || fresh.length > 0;
  }

  /** A new session, focused: a tab of a pane (the focused one by default), or a new pane beside
   *  it. Its name is made unique. */
  open(kind: TabKind, target: string | null, title: string, color: string | null = null, where: Where = {}, replay?: Tab['replay'], file?: string): Tab {
    const id = layout.openSession({ kind, target, title, ...(replay ? { replay: { ...replay } } : {}), ...(file ? { file } : {}) }, where);
    return this.record(layout.tabById(id) as LayoutTab & { session: TabSession }, false, color);
  }

  /** A tab from another window (the hand-over message, windows.rs): a connected session goes on here,
   *  with its name; any other opens again. */
  receive(session: unknown, live: unknown, where: Where = {}): Tab | null {
    const s = readSession(session, Infinity);
    if (!s) return null;
    const t = this.open(s.kind, s.target, s.title, null, where, undefined, s.file);
    if (s.sql) layout.setSessionText(t.id, s.sql, s.query && s.was !== undefined ? { file: s.query, was: s.was } : null);
    const l = readLive(live);
    if (l) {
      t.adopted = l;
      if (l.debug) t.debug = l.debug;
    }
    return t;
  }

  /** Another name for a session (its shell's, once it has started), made unique. */
  rename(tab: Tab, title: string) {
    tab.title = uniqueTitle(
      title,
      layout.sessionTabs.filter((t) => t.id !== tab.id).map((t) => t.session.title),
    );
    layout.setSessionTitle(tab.id, tab.title);
  }

  /** The hosts are read after the tabs are restored: tabs without a colour take their host's. */
  colour(of: (target: string) => string | null) {
    for (const t of this.tabs) if (t.target && t.color === null) t.color = of(t.target);
  }

  /** Gives a session the keys (a click in its pane, its tab, a shortcut). */
  focusTab(key: number) {
    const t = this.byKey(key);
    if (t) layout.selectTab('', t.id);
  }
}

export const tabs = new TabStore();
