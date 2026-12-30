/**
 * Between the window and its sessions (docs/one-app/PLAN.md §2.1). The sessions' half
 * (`sessions/Sessions.svelte`: xterm, the hosts, their dialogs) is a chunk of its own, loaded with
 * the first session tab, or when the sidebar first shows the hosts. It hangs its functions and the pieces the window draws here; until then
 * `ui` is null, and nothing of it is in memory.
 */
import type { Snippet } from 'svelte';
import type { BarChip, Hit, Side } from '@krosis/theme-kit';
import type { DragSource, Verdict } from '@krosis/theme-kit/svelte';
import type { Command } from './palette';
import type { MenuEntry } from '$lib/contextMenu';
import { layout } from '$lib/layout.svelte';
import type { HandedTab } from '$lib/tauri';
import type { RunTab } from '$lib/runTerminal';
import type { ControlRun } from './control';

export interface SessionsUi {
  /** The keys to the session in front, unless a dialog of its own is up. */
  focus(): void;
  /** What only a session has in its tab's menu (Copy, Paste, its folder, macros). */
  menuEntries(tabId: string, at?: { x: number; y: number }): Promise<MenuEntry[]>;
  /** A connected session goes to another window through `send`, with its screen, and its tab leaves
   *  once that window has it. It rejects when it stays here. */
  handOver(tabId: string, send: (t: HandedTab) => Promise<unknown>): Promise<void>;
  /** A host dragged from the list over the panes. */
  checkHostDrop(source: DragSource, hit: Hit): Verdict | null;
  dropHost(source: DragSource, hit: Hit): void;
  /** A key of the terminal in front (shortcuts.json, `where: terminal`), or an item of the Session
   *  menu ($lib/commands). False: not one of them. */
  run(id: string): boolean;
  /** A host of the list, by its name: a tab of the focused pane, or a new pane beside it. */
  connect(alias: string, side: Side | null): void;
  /** Typed text (`user@host:port`, `ftp://…`). */
  connectTarget(text: string, side: Side | null): void;
  /** The hosts and databases to open, for the + beside the tabs. */
  openEntries(): Promise<MenuEntry[]>;
  /** Connect with Debug…, for a host. */
  debug(alias: string): void;
  /** What depends on what is open: macros, tunnels, saved queries, for the search field. */
  commands(): Command[];
  /** The title bar's chips for what needs you: sessions that dropped, notices not seen, tunnels down. */
  chips(): BarChip[];
  /** Their menu, for these kinds. */
  chipMenu(kinds: readonly string[]): MenuEntry[];
  /** A tab's tooltip: how its session stands. */
  tooltip(tabId: string): string | null;
  /** The folder of the host in front says to warn: its name, its colour, and a text colour on it. */
  warning(): { label: string; colour: string; text: string } | null;
  /** The terminals open in this window that can take text. */
  openTabs(): RunTab[];
  /** Text to run, from a note or another program; answers with `control_reply`. */
  runText(run: ControlRun): void;
  /** Nobody waits for that one any more: its question goes. */
  dropRun(id: number): void;
  /** The title bar's controls of the terminal in front. */
  bar: Snippet;
  /** Broadcast's red banner, over the panes. */
  banner: Snippet;
  /** The panel at the right: a host's files, macros, logs, saved queries. */
  side: Snippet;
  /** The sidebar's Hosts view: the host list with its footer. */
  hosts: Snippet;
}

class Bridge {
  #ui = $state.raw<SessionsUi | null>(null);
  /** Something of it was asked for before it was loaded: App loads it. */
  wanted = $state(false);
  #waiting: ((ui: SessionsUi) => void)[] = [];

  get ui(): SessionsUi | null {
    return this.#ui;
  }
  set ui(ui: SessionsUi | null) {
    this.#ui = ui;
    if (ui) for (const done of this.#waiting.splice(0)) done(ui);
  }

  /** The sessions' half, loaded first if it is not there. */
  want(): Promise<SessionsUi> {
    if (this.#ui) return Promise.resolve(this.#ui);
    this.wanted = true;
    return new Promise((done) => this.#waiting.push(done));
  }

  /** The keys back to the session in front, if a session is. */
  focus() {
    if (layout.activeTab?.session) this.ui?.focus();
  }

  /** A local shell, in this pane or the focused one. */
  newTerminal(pane?: string) {
    layout.openSession({ kind: 'local', target: null, title: 'shell' }, { pane });
  }
}

export const sessions = new Bridge();
