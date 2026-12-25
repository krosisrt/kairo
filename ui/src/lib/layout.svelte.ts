/**
 * Editor layout store: panes and tabs, on theme-kit's pane model (TK9).
 *
 * The window is a tree of panes (columns and rows, as many as fit: OCU-39); each pane holds a row of
 * tabs, one of them active, and one pane is focused (where newly opened files land). The model
 * and its operations are theme-kit's (`PaneModel`, panes.ts), shared with Skein; this store keeps
 * the model in `$state` and gives the app the operations it uses, in Kairo's words.
 */
import {
  activateTab,
  applyLayout as applyLayoutTo,
  canSplitPane,
  closeEmptyPane,
  closeTab as closeTabIn,
  closeTabs as closeTabsIn,
  createPanes,
  detachTab as detachTabFrom,
  duplicateTab,
  evenOutPanes,
  findTab,
  focusNeighbourPane,
  type Hit,
  focusPane,
  layoutOf,
  leaves,
  MIN_RATIO,
  mapTabs,
  moveTab as moveTabIn,
  neighbour,
  openTab,
  openTabBeside,
  type LayoutName,
  type PaneModel,
  paneOrder,
  removeTabsWhere,
  reopenTab,
  restorePanes,
  type SavedPanes,
  type Side,
  serializePanes,
  setPaneRatio,
  setTabPinned,
  splitOutTab,
  splitPane,
  type Tree,
} from '@krosis/theme-kit';
import { isWorkbook } from './preview';
import { readBook, readView, type TableView } from './table/model';
import type { BookView } from './table/sheet';

/** A tab shows either the file's source, or its rendered preview (md / PlantUML / a CSV's table). */
export type TabMode = 'source' | 'preview';

export interface Tab {
  id: string;
  path: string;
  mode: TabMode;
  /** Pinned tabs stay at the start of their row and survive bulk closes. */
  pinned?: boolean;
  /** Lines (from 1) where a folded block starts, kept across relaunches. */
  folds?: number[];
  /** A CSV's table: its filters, sort and columns, kept across relaunches (OCU-67). */
  table?: TableView;
  /** An Excel file: its sheet shown, and each sheet's view. */
  book?: BookView;
}

/** A pane as the app reads it: a live view of the model's pane. */
export interface Pane {
  readonly id: string;
  readonly tabs: Tab[];
  readonly activeTabId: string | null;
}

/** The smallest pane a split may make, in px. With theme-kit's depth limit (MAX_DEPTH), the only
 *  bound on panes: no count, as in Skein (OCU-39). */
export const MIN_PANE = { w: 220, h: 140 };
/** Below this a column (or row) of the root folds into a "+N" strip. */
export const MIN_FOLD = 300;

let _seq = 0;
function uid(prefix: string): string {
  _seq += 1;
  const rnd = (globalThis.crypto?.randomUUID?.() ?? Math.random().toString(36).slice(2)).slice(0, 8);
  return `${prefix}_${rnd}${_seq}`;
}

/** An Excel file has no text to show: it is always its table. */
const modeFor = (path: string, mode: TabMode): TabMode => (isWorkbook(path) ? 'preview' : mode);

function newTab(path: string, mode: TabMode = 'source'): Tab {
  return { id: uid('tab'), path, mode: modeFor(path, mode) };
}

/** A tab as it is saved. Plain strings are an older form. */
export interface SavedTab {
  path: string;
  mode?: TabMode;
  pinned?: boolean;
  folds?: number[];
  table?: TableView;
  book?: BookView;
}

/** The saved layout (0.20.0 on): theme-kit's tree, each pane's tabs, the focused pane. */
export type LayoutSnapshot = SavedPanes<SavedTab> & { v: 2 };

/** The layout as 0.19.0 and earlier saved it: one row of columns with their widths. */
export interface LegacySnapshot {
  panes: { tabs: (SavedTab | string)[]; active: number; size?: number }[];
  activePane: number;
}

function loadTab(t: SavedTab | string): Tab | null {
  if (typeof t === 'string') return t ? newTab(t) : null;
  if (!t || typeof t.path !== 'string' || !t.path) return null;
  const folds = Array.isArray(t.folds) ? t.folds.filter((n) => Number.isInteger(n) && n > 0) : [];
  const table = readView(t.table);
  const book = readBook(t.book);
  return {
    id: uid('tab'),
    path: t.path,
    mode: modeFor(t.path, t.mode === 'preview' ? 'preview' : 'source'),
    ...(t.pinned ? { pinned: true } : {}),
    ...(folds.length ? { folds } : {}),
    ...(table ? { table } : {}),
    ...(book ? { book } : {}),
  };
}

/** Untitled documents and tool tabs (kairo:…) live only in memory: they are not saved. */
function saveTab(t: Tab): SavedTab | null {
  if (t.path.startsWith('untitled:') || t.path.startsWith('kairo:')) return null;
  return {
    path: t.path,
    mode: t.mode,
    ...(t.pinned ? { pinned: true } : {}),
    ...(t.folds?.length ? { folds: t.folds } : {}),
    ...(t.table ? { table: t.table } : {}),
    ...(t.book ? { book: t.book } : {}),
  };
}

/**
 * A 0.19.0 layout as a tree: its columns side by side, each keeping its share of the width.
 * Empty columns are left out (0.15.0 could save one), and one empty pane stays when nothing is
 * left.
 */
export function fromLegacy(snap: LegacySnapshot): SavedPanes<SavedTab> {
  const cols = (snap.panes ?? []).map((p, i) => ({ p, i })).filter(({ p }) => (p?.tabs ?? []).length > 0);
  if (!cols.length) return { tree: { leaf: 'p1' }, panes: { p1: { tabs: [], active: 0 } }, focus: 'p1' };
  const ids = cols.map((_, k) => `p${k + 1}`);
  const size = cols.map(({ p }) => (typeof p.size === 'number' && p.size > 0 ? p.size : 1));
  const clamp = (r: number) => Math.min(1 - MIN_RATIO, Math.max(MIN_RATIO, r));
  const build = (k: number): Tree<string> => {
    if (k === cols.length - 1) return { leaf: ids[k] };
    const rest = size.slice(k).reduce((a, b) => a + b, 0);
    return { dir: 'row', ratio: clamp(size[k] / rest), a: { leaf: ids[k] }, b: build(k + 1) };
  };
  const panes: SavedPanes<SavedTab>['panes'] = {};
  cols.forEach(({ p }, k) => {
    panes[ids[k]] = {
      tabs: p.tabs.map((t) => (typeof t === 'string' ? { path: t } : t)),
      active: typeof p.active === 'number' ? p.active : 0,
    };
  });
  const focusAt = Math.max(0, cols.findIndex(({ i }) => i === snap.activePane));
  return { tree: build(0), panes, focus: ids[focusAt] };
}

class LayoutStore {
  /** theme-kit's pane model: the tree, each pane's tabs, the focus, the reopen stack. */
  m = $state<PaneModel<Tab>>(createPanes<Tab>());
  /** The split view's size in px (EditorArea measures it), for the room a new pane needs. */
  area = { w: 0, h: 0 };
  /** Where files dragged in from Finder would land (the split view draws it); null when none. */
  fileDrop = $state<{ hit: Hit; ok: boolean; label?: string } | null>(null);

  // ── Queries ──────────────────────────────────────────────────────────────
  /** A live view of pane `id`: reading it later reads the model as it is then. */
  private view(id: string): Pane {
    const store = this; // eslint-disable-line @typescript-eslint/no-this-alias
    return {
      id,
      get tabs() { return store.m.panes[id]?.tabs ?? []; },
      get activeTabId() { return store.m.panes[id]?.activeId ?? null; },
    };
  }

  /** The panes in reading order (left to right, top to bottom). */
  get panes(): Pane[] {
    return paneOrder(this.m).map((id) => this.view(id));
  }

  get activePaneId(): string {
    return this.m.focus;
  }

  get activePane(): Pane {
    return this.view(this.m.focus);
  }

  paneById(id: string): Pane | undefined {
    return this.m.panes[id] ? this.view(id) : undefined;
  }

  activePath(pane: Pane): string | null {
    return pane.tabs.find((t) => t.id === pane.activeTabId)?.path ?? null;
  }

  /** Path of the active tab in the focused pane (for the tree's highlight, etc.). */
  get selectedPath(): string | null {
    return this.activePath(this.activePane);
  }

  tabById(tabId: string): Tab | undefined {
    return findTab(this.m, (t) => t.id === tabId)?.tab;
  }

  /** How many tabs Reopen Closed Tab can bring back. */
  get closedCount(): number {
    return this.m.closed.length;
  }

  /** The preset the panes are laid out as now, for the layout menu's check. */
  get currentLayout(): LayoutName | null {
    return layoutOf(this.m.tree);
  }

  /** Whether a new pane fits beside `at` (no pane under MIN_PANE, the tree within theme-kit's
   *  depth limit); `moving` is a tab that would move into it. Without a measured area, only the
   *  depth is checked. */
  canSplit(at: string, side: Side, moving?: string): boolean {
    const area = this.area.w > 0 && this.area.h > 0 ? this.area : { w: 1e6, h: 1e6 };
    return canSplitPane(this.m, at, side, { area, min: MIN_PANE, moving });
  }

  // ── Opening ──────────────────────────────────────────────────────────────
  /** Open a file in the focused pane (or show its tab there, if it is open there already). */
  openFile(path: string, mode: TabMode = 'source'): void {
    const tab = newTab(path, mode);
    openTab(this.m, tab, { match: (t) => t.path === path && t.mode === tab.mode });
  }

  /**
   * Open a rendered preview of `path` in *another* pane: the one to the right, else the left,
   * else a new pane on the right. The focus stays in the source pane, so typing goes on there
   * with the preview in view. A preview of it open anywhere is shown instead.
   */
  openPreview(path: string): void {
    const same = (t: Tab) => t.path === path && t.mode === 'preview';
    const found = findTab(this.m, same);
    if (found) {
      const p = this.m.panes[found.paneId];
      if (p) p.activeId = found.tab.id;
      return;
    }
    const focus = this.m.focus;
    const target = neighbour(this.m.tree, focus, 'right') ?? neighbour(this.m.tree, focus, 'left');
    if (target) openTab(this.m, newTab(path, 'preview'), { pane: target, focus: false });
    else if (this.canSplit(focus, 'right')) openTabBeside(this.m, newTab(path, 'preview'), focus, 'right', { focus: false });
  }

  /**
   * Open a document in the pane beside the focused one (a new pane on the right when there is
   * none and there is room, else the neighbour on the left, else the focused pane) and focus it:
   * the new document is what you work on next.
   */
  openBeside(path: string): void {
    const focus = this.m.focus;
    const right = neighbour(this.m.tree, focus, 'right');
    if (right) { openTab(this.m, newTab(path), { pane: right }); return; }
    if (this.canSplit(focus, 'right')) { openTabBeside(this.m, newTab(path), focus, 'right'); return; }
    openTab(this.m, newTab(path), { pane: neighbour(this.m.tree, focus, 'left') ?? focus });
  }

  /**
   * ⌘\ (and ⌘⇧\ below): a new pane beside the focused one, holding a second view of its
   * document (VS Code's split); empty when the focused pane shows nothing.
   */
  split(side: Side = 'right'): void {
    const at = this.m.focus;
    if (!this.canSplit(at, side)) return;
    const p = this.m.panes[at];
    const active = p?.tabs.find((t) => t.id === p.activeId);
    if (active) openTabBeside(this.m, newTab(active.path, active.mode), at, side);
    else this.addEmptyPane(at, side);
  }

  /** An empty pane beside `at`, focused (files dropped on an edge open into it). */
  addEmptyPane(at: string, side: Side): boolean {
    if (!this.canSplit(at, side)) return false;
    return splitPane(this.m, at, side) !== null;
  }

  /** A tab dropped on this window from another one: into the pane under the pointer at that
   *  slot (`at`), else the focused pane's end. A document already open there the same way is
   *  shown instead of opened twice. That pane gets the focus. */
  receiveTab(path: string, mode: TabMode, at: { paneId: string; index?: number } | null): void {
    const tab = newTab(path, mode);
    openTab(this.m, tab, {
      pane: at?.paneId,
      index: at?.index,
      match: (t) => t.path === path && t.mode === tab.mode,
    });
  }

  // ── Focus and selection ──────────────────────────────────────────────────
  setActivePane(paneId: string): void {
    focusPane(this.m, paneId);
  }

  selectTab(_paneId: string, tabId: string): void {
    activateTab(this.m, tabId);
  }

  /** ⌘1–4: the pane at that place in reading order (the first four; more panes are reached with
   *  ⌘⌥ arrows or a click). */
  focusPaneAt(n: number): boolean {
    const id = paneOrder(this.m)[n];
    if (id === undefined) return false;
    focusPane(this.m, id);
    return true;
  }

  focusNeighbour(towards: Side): boolean {
    return focusNeighbourPane(this.m, towards);
  }

  // ── Closing ──────────────────────────────────────────────────────────────
  closeTab(_paneId: string, tabId: string): void {
    closeTabIn(this.m, tabId);
  }

  /** Take a tab out without a Reopen Closed Tab record: it went to another window. */
  detachTab(_paneId: string, tabId: string): void {
    detachTabFrom(this.m, tabId);
  }

  /** Close several tabs of one pane (Close Others, to the Right, …). */
  closeTabs(paneId: string, tabIds: string[]): void {
    closeTabsIn(this.m, paneId, tabIds);
  }

  /** Close an empty pane (its bar's ×, ⌘W). A pane with documents closes through its tabs
   *  (unsaved changes are asked about there), and the last pane always stays. */
  closePane(paneId: string): void {
    closeEmptyPane(this.m, paneId);
  }

  reopenClosed(): void {
    reopenTab(this.m);
  }

  /** Close every tab of a deleted path (or under it, for a folder), with no reopen record. */
  closePath(path: string, isDir = false): void {
    const prefix = path + '/';
    removeTabsWhere(this.m, (t) => t.path === path || (isDir && t.path.startsWith(prefix)));
  }

  // ── Moving ───────────────────────────────────────────────────────────────
  /** Pin (keep at the start, skip in bulk closes) or unpin a tab. */
  setPinned(_paneId: string, tabId: string, pinned: boolean): void {
    setTabPinned(this.m, tabId, pinned);
  }

  /** Move a tab to slot `toIndex` of `toPaneId`: a reorder in its own pane, or a move. */
  moveTab(_fromPaneId: string, tabId: string, toPaneId: string, toIndex?: number): void {
    moveTabIn(this.m, tabId, toPaneId, toIndex);
  }

  /** Move a tab into a new pane beside its own (or beside `at`). */
  moveTabToNewPane(paneId: string, tabId: string, side: Side = 'right', at: string = paneId): void {
    if (!this.canSplit(at, side, tabId)) return;
    splitOutTab(this.m, tabId, at, side);
  }

  /** A second view of a tab's document in a new pane beside it. */
  duplicateToNewPane(paneId: string, tabId: string, side: Side = 'right'): void {
    const tab = this.tabById(tabId);
    if (!tab || !this.canSplit(paneId, side)) return;
    duplicateTab(this.m, tabId, newTab(tab.path, tab.mode), side);
  }

  // ── Layouts ──────────────────────────────────────────────────────────────
  /** A preset from the split button's menu. No tab closes; missing panes start empty. */
  applyLayout(name: LayoutName): void {
    applyLayoutTo(this.m, name);
  }

  /** Even Sizes: every split (or the one at `path`) shared equally. */
  evenOut(path?: string): void {
    evenOutPanes(this.m, path);
  }

  setRatio(path: string, ratio: number): void {
    setPaneRatio(this.m, path, ratio);
  }

  // ── Tabs changed elsewhere ───────────────────────────────────────────────
  /** Set a tab's path (after Save As). */
  setTabPath(_paneId: string, tabId: string, newPath: string): void {
    const t = this.tabById(tabId);
    if (t) t.path = newPath;
  }

  /** Rewrite tab paths after a file or folder rename (folder prefixes included). */
  renamePath(oldPath: string, newPath: string): void {
    const prefix = oldPath + '/';
    mapTabs(this.m, (t) => {
      if (t.path === oldPath) t.path = newPath;
      else if (t.path.startsWith(prefix)) t.path = newPath + t.path.slice(oldPath.length);
      t.mode = modeFor(t.path, t.mode);
      return t;
    });
  }

  /** Remember which lines of a tab are folded (see CodeEditor). */
  setFolds(tabId: string, lines: number[]): void {
    const t = this.tabById(tabId);
    if (!t) return;
    if (lines.length) t.folds = lines;
    else delete t.folds;
  }

  /** Remember how a tab shows its table (see TableView). */
  setTable(tabId: string, view: TableView | undefined): void {
    const t = this.tabById(tabId);
    if (!t) return;
    if (view) t.table = view;
    else delete t.table;
  }

  /** Remember an Excel file's sheet and its views (see WorkbookView). */
  setBook(tabId: string, book: BookView): void {
    const t = this.tabById(tabId);
    if (t) t.book = book;
  }

  // ── Saving ───────────────────────────────────────────────────────────────
  serialize(): LayoutSnapshot {
    return { v: 2, ...serializePanes(this.m, saveTab) };
  }

  /** A saved layout: this version's, or 0.19.0's row of columns (read as a row of panes). */
  restore(snap: LayoutSnapshot | LegacySnapshot | unknown): void {
    if (!snap || typeof snap !== 'object') return;
    const raw = Array.isArray((snap as LegacySnapshot).panes) ? fromLegacy(snap as LegacySnapshot) : snap;
    const m = restorePanes<Tab, SavedTab | string>(raw, loadTab);
    if (m) this.m = m;
  }

  /** The number of panes (for menus that offer one more). */
  get paneCount(): number {
    return leaves(this.m.tree).length;
  }
}

export const layout = new LayoutStore();
