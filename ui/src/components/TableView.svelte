<script lang="ts">
  /**
   * A CSV as a table (OCU-67): sort, a filter per column, find, totals of the cells selected,
   * grouping by a column, duplicate rows,
   * copying, one row as a card, and editing, which changes the file's text ($lib/table/edit). It draws a `TableData` and knows nothing of CSV beyond
   * the one call that reads it ($lib/table/csv, json or sheet); the rules are in $lib/table/model.
   *
   * Only the rows and columns in view are drawn. Each row holds a strip that stays at the left (the
   * line number and the columns kept in place); its other cells sit at their column's offset.
   */
  import { onDestroy, tick, untrack, type Snippet } from 'svelte';
  import { ArrowDown, ArrowUp, ChevronDown, ChevronUp, Copy, EyeOff, Funnel, Plus, Table2, TriangleAlert, X } from '$lib/icons';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { writeText } from '@tauri-apps/plugin-clipboard-manager';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import type { Matcher } from '$lib/searchQuery';
  import { csvTable, delimiterOf } from '$lib/table/csv';
  import { jsonTable } from '$lib/table/json';
  import { sheetTable, type SheetData } from '$lib/table/sheet';
  import { addRow, deleteRows, duplicateRows, setCells, type TableHistory, type TextEdit } from '$lib/table/edit';
  import { toCsv } from '$lib/tools/csv';
  import type { ColorRule } from '$lib/highlightRules';
  import {
    cardParts, cellParts, copyText, duplicateSets, filterRows, filterWords, findCells, fitView, groupTable, isFilterEmpty, isTicked, matchingRows,
    shownText, sortRows, spread, toggleValue, totals, valueCounts,
    type Cell, type CellPart, type ColumnFilter, type CopyFormat, type TableView as View,
  } from '$lib/table/model';

  interface Props {
    text: string;
    /** The text is JSON, not CSV: one list, or an entry on each line. Read-only. */
    json?: 'list' | 'lines';
    /** An Excel sheet, instead of a text. Read-only; its "lines" are the rows' numbers in Excel. */
    sheet?: SheetData;
    /** The workbook's other sheets, drawn over the status line. */
    sheetStrip?: Snippet;
    /** How this tab showed the table last (read once), and where to keep it. */
    saved?: View;
    onView: (view: View | undefined) => void;
    /** What is searched for (the find bar's terms, or the sidebar's), and the current hit. */
    matcher: Matcher | null;
    current: number;
    onHits: (count: number) => void;
    /** The highlight rules that colour its cells (Settings › Highlighting). */
    rules?: readonly ColorRule[];
    zoom?: number;
    /** Added to the line numbers shown: the text starts further down in its file (Follow). */
    lineBase?: number;
    /** Only the first part of the file was read. */
    truncated?: boolean;
    /** The file is followed: stay at the end while there. */
    following?: boolean;
    /** Takes the text an edit makes; absent: the table is read-only. */
    onEdit?: (text: string) => void;
    /** The edits made in this file's table, to undo. */
    history: TableHistory;
    /** Save these rows as a file of their own. */
    onSaveRows: (csv: string) => void;
    /** The focus left the table. */
    onLeave?: () => void;
    onGoToLine: (line: number) => void;
    onFlash: (message: string) => void;
    onWheel?: (e: WheelEvent) => void;
  }
  let {
    text, json, sheet, sheetStrip, saved, onView, matcher, current, onHits, rules = [], zoom = 1, lineBase = 0, truncated = false, following = false,
    onEdit, history, onSaveRows, onLeave, onGoToLine, onFlash, onWheel,
  }: Props = $props();

  // ── What is shown ──────────────────────────────────────────────────────────
  // Each step is its own derived value, so a change redoes only what depends on it: a filter
  // neither reads the text again nor sorts again.
  let own = $state.raw<View>(untrack(() => $state.snapshot(saved) as View | undefined) ?? {});
  const header = $derived(own.header);
  const headerRow = $derived(own.headerRow);
  const showHidden = $derived(own.showHidden);
  /** The first row can be told to name the columns, or not: a JSON list's keys always do. */
  const headed = $derived(!json);
  /** The file's rows. `table`, below, is what is drawn: these, or their groups. */
  const data = $derived(sheet ? sheetTable(sheet, { header, headerRow, showHidden })
    : json ? jsonTable(text, json === 'lines', truncated) : csvTable(text, header));
  const view = $derived(fitView(own, data.columns));
  const filters = $derived(view.filters);
  const sort = $derived(view.sort);
  const hidden = $derived(view.hidden);
  /** The file's columns not hidden. */
  const dataCols = $derived.by(() => {
    const off = new Set(hidden);
    return data.columns.map((_, c) => c).filter((c) => !off.has(c));
  });
  const groupCol = $derived(view.group && view.group.col < data.columns.length ? view.group.col : -1);
  const grouped = $derived(groupCol >= 0);

  let unevenOnly = $state(false);
  let onlyMatching = $state(false);

  /** Duplicates only: of whole rows (in the columns shown), or of one column's values. */
  let doubles = $state.raw<{ col: number | null } | null>(null);

  const order = $derived(sortRows(data, data.rows.map((_, i) => i), sort));
  const passing = $derived.by(() => {
    if (!unevenOnly && !Object.values(filters ?? {}).some((f) => !isFilterEmpty(f))) return order;
    const pass = new Set(filterRows(data, filters));
    return order.filter((i) => pass.has(i) && (!unevenOnly || data.uneven.has(i)));
  });
  const found = $derived(onlyMatching && matcher ? matchingRows(data, passing, dataCols, matcher) : passing);
  const copies = $derived(doubles ? findDoubles(doubles.col) : null);
  const matching = $derived(copies ? copies.rows : found);
  function findDoubles(col: number | null) {
    return duplicateSets(data, found, col === null ? dataCols : [col], col !== null);
  }

  const table = $derived(grouped ? groupTable(data, matching, groupCol, dataCols) : data);
  const cols = $derived(grouped ? table.columns.map((_, c) => c) : dataCols);
  /** The groups, the largest first unless sorted otherwise. */
  const groupSort = $derived(view.group?.sort && view.group.sort.col < table.columns.length ? view.group.sort : { col: 1, dir: -1 as const });
  /** The sort of what is drawn. */
  const drawnSort = $derived(grouped ? groupSort : sort);
  const groups = $derived(grouped ? sortRows(table, table.rows.map((_, i) => i), groupSort) : null);
  /** A summary is not edited: its rows are not the file's. */
  const editable = $derived(!!onEdit && !grouped);
  /**
   * After an edit the rows stay where they are, as in Excel: a cell corrected in a filtered or
   * sorted column must not make its row jump away. Until the view changes, or the text elsewhere.
   */
  let held = $state.raw<{ text: string; rows: number[]; total: number } | null>(null);
  // `total`: an edit that left another number of rows than meant (a lone cell emptied is no row).
  const shown = $derived(groups ?? (held?.text === text && held.total === data.rows.length ? held.rows : matching));
  const stale = $derived(!grouped && shown !== matching && (shown.length !== matching.length || shown.some((r, i) => r !== matching[i])));
  const hits = $derived(matcher ? findCells(table, shown, cols, matcher) : []);
  $effect(() => { const n = hits.length; untrack(() => onHits(n)); });

  function change(patch: Partial<View>, keepSelection = false) {
    if (!keepSelection) held = null;
    own = { ...view, ...patch, names: 'header' in patch || 'headerRow' in patch ? undefined : data.columns };
    if (!keepSelection) selection = null;
    const { names: _, ...rest } = own;
    const empty = Object.values(rest).every((v) => v === undefined || v === 0 || (typeof v === 'object' && !Object.keys(v).length));
    onView(empty ? undefined : own);
  }
  function setFilter(c: number, f: ColumnFilter) {
    const next = { ...filters };
    if (isFilterEmpty(f)) delete next[c];
    else next[c] = f;
    change({ filters: next });
  }
  /** Sort what is drawn by one of its columns. */
  function setSort(col: number, dir: 1 | -1 | 0) {
    if (grouped) change({ group: { col: groupCol, sort: dir ? { col, dir } : undefined } });
    else change({ sort: dir ? { col, dir } : undefined });
  }
  function hide(c: number) {
    if (dataCols.length > 1) change({ hidden: [...(hidden ?? []), c] });
  }
  function clearAll() {
    unevenOnly = false;
    onlyMatching = false;
    doubles = null;
    change({ filters: undefined, hidden: undefined, group: undefined });
  }
  /** Group by a column of the file, or stop. */
  function groupBy(c: number | null) {
    groupWidths = {};
    menu = null;
    change({ group: c === null ? undefined : { col: c } });
    if (grid) grid.scrollTop = grid.scrollLeft = 0;
  }
  function showDoubles(col: number | null) {
    if (doubles && doubles.col === col) doubles = null;
    else if (findDoubles(col).sets) doubles = { col };
    else {
      onFlash(col !== null ? `No value of “${data.columns[col]}” comes twice`
        : dataCols.length < data.columns.length ? 'No two rows are the same in the columns shown' : 'No duplicate rows');
      return;
    }
    held = null;
    selection = null;
    if (grid) grid.scrollTop = 0;
  }
  /** From a group to its rows: the filter that leaves only them. */
  function openGroup(r: number) {
    const value = table.rows[shown[r]]?.[0];
    if (value === undefined) return;
    change({ group: undefined, filters: { ...filters, [groupCol]: { ...rest(filters?.[groupCol]), in: [value] } } });
    if (grid) grid.scrollTop = grid.scrollLeft = 0;
  }

  // ── Where everything sits ──────────────────────────────────────────────────
  const rowH = $derived(Math.round(22 * zoom));
  const headH = $derived(Math.round(26 * zoom));
  const gutter = $derived(Math.round((14 + 7.2 * Math.max(3, String((table.lines.at(-1) ?? 0) + lineBase).length)) * zoom));

  let grid: HTMLDivElement | undefined = $state();
  let viewW = $state(0);
  let viewH = $state(0);
  let scrollTop = $state(0);
  let scrollLeft = $state(0);

  const pen = document.createElement('canvas').getContext('2d');
  function textWidth(s: string): number {
    if (!pen) return s.length * 6.5;
    if (grid) pen.font = `12px ${getComputedStyle(grid).fontFamily}`;
    return pen.measureText(s).width;
  }
  /** A column's width to fit its name and `rows` first rows. */
  function fitWidth(c: number, rows: number, max: number): number {
    // The longest texts by length, then measured: measuring every cell would be slow.
    const texts: string[] = [];
    for (let i = 0; i < Math.min(rows, table.rows.length); i++) texts.push((shownText(table, i, c) ?? '').slice(0, 120));
    texts.sort((a, b) => b.length - a.length);
    const cells = Math.max(0, ...texts.slice(0, 8).map(textWidth));
    return Math.round(Math.min(max, Math.max(60, cells + 18, textWidth(table.columns[c]) * 1.08 + 46)));
  }
  const autoWidths = $derived.by(() => { void grid; return table.columns.map((_, c) => fitWidth(c, 200, 320)); });
  let resizing = $state<{ col: number; width: number } | null>(null);
  const widthOf = (c: number) =>
    Math.round((resizing?.col === c ? resizing.width : (grouped ? groupWidths : view.widths)?.[c] ?? autoWidths[c]) * zoom);
  /** The summary's widths set by hand: until the grouping changes. */
  let groupWidths = $state.raw<Record<number, number>>({});
  function setWidth(c: number, width: number) {
    if (grouped) groupWidths = { ...groupWidths, [c]: width };
    else change({ widths: { ...view.widths, [c]: width } }, true);
  }

  /** Where each shown column starts, and the end of the last. */
  const offsets = $derived.by(() => {
    const o = [0];
    for (const c of cols) o.push(o[o.length - 1] + widthOf(c));
    return o;
  });
  /** Columns kept in place, never more than leave room for the others. */
  const frozen = $derived.by(() => {
    let n = Math.min(grouped ? 1 : view.frozen ?? 0, cols.length);
    while (n > 0 && viewW && gutter + offsets[n] > viewW * 0.7) n--;
    return n;
  });
  const totalW = $derived(gutter + offsets[cols.length]);
  const totalH = $derived(headH + shown.length * rowH);

  const firstRow = $derived(Math.max(0, Math.floor(scrollTop / rowH) - 8));
  const lastRow = $derived(Math.min(shown.length, Math.ceil((scrollTop + viewH - headH) / rowH) + 8));
  const drawnRows = $derived.by(() => {
    const out = Array.from({ length: Math.max(0, lastRow - firstRow) }, (_, k) => firstRow + k);
    // The cell being edited stays, however far the table is scrolled.
    if (editing && !out.includes(editing.r)) out.push(editing.r);
    return out;
  });
  const drawnCols = $derived.by(() => {
    const out: number[] = [];
    for (let k = frozen; k < cols.length; k++) {
      if (offsets[k + 1] < scrollLeft - 200) continue;
      if (offsets[k] > scrollLeft + viewW + 200) break;
      out.push(k);
    }
    if (editing && editing.c >= frozen && !out.includes(editing.c)) out.push(editing.c);
    return out;
  });
  const frozenCols = $derived(Array.from({ length: frozen }, (_, k) => k));

  let atEnd = false;
  function onScroll() {
    if (!grid) return;
    scrollTop = grid.scrollTop;
    scrollLeft = grid.scrollLeft;
    atEnd = grid.scrollTop + grid.clientHeight >= grid.scrollHeight - 2 * rowH;
  }
  $effect(() => {
    void shown.length;
    if (following && atEnd) void tick().then(() => { if (grid) grid.scrollTop = grid.scrollHeight; });
  });

  /** Scroll the least that brings a cell into view. */
  function bringIntoView(r: number, c: number, centre = false) {
    if (!grid) return;
    const top = r * rowH;
    const room = grid.clientHeight - headH;
    if (top < grid.scrollTop || top + rowH > grid.scrollTop + room) {
      grid.scrollTop = centre ? top - room / 2 : top < grid.scrollTop ? top : top + rowH - room;
    }
    if (c < frozen) return;
    const from = offsets[c] - offsets[frozen];
    const width = grid.clientWidth - gutter - offsets[frozen];
    const to = offsets[c + 1] - offsets[frozen];
    if (from < grid.scrollLeft) grid.scrollLeft = from;
    else if (to > grid.scrollLeft + width) grid.scrollLeft = Math.min(from, to - width);
  }

  // ── The selection: a block of cells, by their place in the table as shown ──
  let selection = $state.raw<{ from: Cell; to: Cell } | null>(null);
  const box = $derived.by(() => {
    if (!selection || !shown.length || !cols.length) return null;
    const r = (n: number) => Math.min(shown.length - 1, n);
    const c = (n: number) => Math.min(cols.length - 1, n);
    const { from, to } = selection;
    return {
      r0: r(Math.min(from.r, to.r)), r1: r(Math.max(from.r, to.r)),
      c0: c(Math.min(from.c, to.c)), c1: c(Math.max(from.c, to.c)),
      at: { r: r(to.r), c: c(to.c) },
    };
  });
  const several = $derived(!!box && (box.r0 !== box.r1 || box.c0 !== box.c1));
  const selected = $derived(
    box ? { rows: shown.slice(box.r0, box.r1 + 1), cols: cols.slice(box.c0, box.c1 + 1) } : { rows: [], cols: [] },
  );
  const sums = $derived(several ? totals(table, selected.rows, selected.cols) : null);
  const inBox = (r: number, c: number) => !!box && r >= box.r0 && r <= box.r1 && c >= box.c0 && c <= box.c1;

  /** The cell under a pointer; the column is -1 on the line numbers. */
  function cellAt(e: MouseEvent): Cell | null {
    if (!grid || !shown.length) return null;
    const b = grid.getBoundingClientRect();
    const x = e.clientX - b.left - gutter;
    const y = e.clientY - b.top - headH + grid.scrollTop;
    const r = Math.max(0, Math.min(shown.length - 1, Math.floor(y / rowH)));
    if (x < 0) return { r, c: -1 };
    const px = x < offsets[frozen] ? x : x + grid.scrollLeft;
    let c = 0;
    while (c < cols.length - 1 && offsets[c + 1] <= px) c++;
    return { r, c };
  }
  let dragging: { rows: boolean; x: number; y: number } | null = null;
  let scroller = 0;
  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0 || e.ctrlKey || !grid || (e.target as Element).closest('.head, textarea')) return;
    const b = grid.getBoundingClientRect();
    // On a scrollbar, or below the last row.
    if (e.clientX - b.left >= grid.clientWidth || e.clientY - b.top >= Math.min(grid.clientHeight, totalH - grid.scrollTop)) return;
    const at = cellAt(e);
    if (!at) return;
    const rows = at.c < 0;
    const to = { r: at.r, c: rows ? cols.length - 1 : at.c };
    const from = e.shiftKey && selection ? selection.from : { r: at.r, c: rows ? 0 : at.c };
    selection = { from: rows ? { ...from, c: 0 } : from, to };
    dragging = { rows, x: e.clientX, y: e.clientY };
    grid.setPointerCapture(e.pointerId);
    scroller = requestAnimationFrame(dragScroll);
  }
  function onPointerMove(e: PointerEvent) {
    if (!dragging || !selection) return;
    dragging.x = e.clientX;
    dragging.y = e.clientY;
    extend();
  }
  function extend() {
    if (!dragging || !selection) return;
    const at = cellAt(new MouseEvent('move', { clientX: dragging.x, clientY: dragging.y }));
    if (!at) return;
    const c = dragging.rows ? cols.length - 1 : Math.max(0, at.c);
    if (at.r !== selection.to.r || c !== selection.to.c) selection = { from: selection.from, to: { r: at.r, c } };
  }
  /** Held past an edge, the table scrolls and the selection goes on. */
  function dragScroll() {
    if (!dragging || !grid) return;
    const b = grid.getBoundingClientRect();
    const past = (v: number, lo: number, hi: number) => (v < lo ? v - lo : v > hi ? v - hi : 0);
    const dy = past(dragging.y, b.top + headH, b.bottom - 8);
    const dx = dragging.rows ? 0 : past(dragging.x, b.left + gutter, b.right - 8);
    if (dx || dy) {
      grid.scrollTop += dy / 2;
      grid.scrollLeft += dx / 2;
      extend();
    }
    scroller = requestAnimationFrame(dragScroll);
  }
  function endDrag() {
    dragging = null;
    cancelAnimationFrame(scroller);
  }
  onDestroy(endDrag);

  // The menu bar's Copy: WebKit offers it without selected text only if this event is taken.
  $effect(() => {
    const el = grid;
    const take = (e: Event) => { if (box && !editing) e.preventDefault(); };
    el?.addEventListener('beforecopy', take);
    return () => el?.removeEventListener('beforecopy', take);
  });

  function select(r: number, c: number, extending = false) {
    const to = { r: Math.max(0, Math.min(shown.length - 1, r)), c: Math.max(0, Math.min(cols.length - 1, c)) };
    selection = { from: extending && selection ? selection.from : to, to };
    bringIntoView(to.r, to.c);
  }

  // ── Editing ────────────────────────────────────────────────────────────────
  let editing = $state.raw<Cell | null>(null);
  let draft = $state('');
  /** The text the cell was opened on: its place means nothing in another. */
  let draftOf = '';

  /** Take edits of the text; `rows` is what is shown after them, of a table `added` rows longer. */
  function edit(edits: TextEdit[], rows: number[], added = 0) {
    if (!onEdit || !edits.length) return;
    // A first row guessed to be data stays data, whatever is typed in it.
    if (own.header === undefined && !table.header) change({ header: false }, true);
    const next = history.apply(text, edits);
    held = { text: next, rows, total: table.rows.length + added };
    onEdit(next);
  }
  // Edit Cell of the menu's key (App.svelte).
  $effect(() => {
    const node = grid;
    const go = () => { if (box && !editing) startEdit(box.at.r, box.at.c); };
    node?.addEventListener('edit-cell', go);
    return () => node?.removeEventListener('edit-cell', go);
  });
  function startEdit(r: number, c: number) {
    if (grouped) return;
    if (!onEdit || !table.starts) { onFlash(sheet ? 'Excel files are read-only in Kairo' : json ? 'A JSON list is changed in its text' : 'This file is read-only'); return; }
    select(r, c);
    draft = table.rows[shown[r]][cols[c]] ?? '';
    draftOf = text;
    editing = { r, c };
  }
  /** Write the cell being edited, then go on to another cell. */
  function commit(dr = 0, dc = 0) {
    const at = editing;
    if (!at) return;
    editing = null;
    if (text !== draftOf) { onFlash('The file changed meanwhile: the cell was left as it is'); return; }
    const row = shown[at.r];
    const c = cols[at.c];
    if (draft !== (table.rows[row][c] ?? '')) {
      edit(setCells(text, delimiterOf(text), table.starts![row], new Map([[c, draft]])), shown);
    }
    if (dr || dc) select(at.r + dr, at.c + dc);
  }
  function clearCells() {
    if (!editable || !table.starts || !box) return;
    const empty = new Map(selected.cols.map((c) => [c, '']));
    const delim = delimiterOf(text);
    const rows = [...selected.rows].sort((a, b) => a - b);
    edit(rows.flatMap((r) => setCells(text, delim, table.starts![r], empty)), shown);
  }
  /** An empty row below the selection, or at the end; its first cell opens for typing. */
  function addOne() {
    if (!editable || !table.starts || table.columns.length < 2) return;
    const below = box ? shown[box.r1] : table.rows.length - 1;
    const at = box ? box.r1 + 1 : shown.length;
    const rows = shown.map((r) => (r > below ? r + 1 : r));
    rows.splice(at, 0, below + 1);
    edit(addRow(text, delimiterOf(text), table.starts[below], table.width), rows, 1);
    void tick().then(() => startEdit(at, 0));
  }
  function duplicate() {
    if (!editable || !table.starts || !box) return;
    const picked = [...selected.rows].sort((a, b) => a - b);
    const last = picked[picked.length - 1];
    const n = picked.length;
    const at = box.r1 + 1;
    const rows = shown.map((r) => (r > last ? r + n : r));
    rows.splice(at, 0, ...picked.map((_, i) => last + 1 + i));
    const c1 = cols.length - 1;
    edit(duplicateRows(text, delimiterOf(text), picked.map((r) => table.starts![r])), rows, n);
    selection = { from: { r: at, c: 0 }, to: { r: at + n - 1, c: c1 } };
  }
  function removeRows() {
    if (!editable || !table.starts || !box) return;
    const gone = [...selected.rows].sort((a, b) => a - b);
    const drop = new Set(gone);
    // How many of the rows taken out come before each row that stays.
    const before = new Map<number, number>();
    let k = 0;
    for (let r = 0; r < table.rows.length; r++) {
      if (drop.has(r)) k++;
      else before.set(r, k);
    }
    const at = box.r0;
    const rows = shown.filter((r) => !drop.has(r)).map((r) => r - before.get(r)!);
    edit(deleteRows(text, delimiterOf(text), gone.map((r) => table.starts![r])), rows, -gone.length);
    selection = rows.length ? { from: { r: at, c: 0 }, to: { r: at, c: 0 } } : null;
    onFlash(`Deleted ${count(gone.length, 'row')}`);
  }
  function undo(redo = false) {
    if (!onEdit || grouped) return;
    const total = table.rows.length;
    const rows = shown;
    const next = history.step(text, redo);
    if (next === null) { onFlash(redo ? 'Nothing to redo in the table' : 'Nothing to undo in the table'); return; }
    // The same rows as before stay in place; rows that came or went are looked up again.
    held = { text: next, rows, total };
    onEdit(next);
    // Rows came or went: the selection would be on others.
    void tick().then(() => { if (table.rows.length !== total) selection = null; });
  }
  function onDraftKeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.isComposing) return;
    const mod = e.metaKey || e.ctrlKey;
    if (e.key === 'Escape') editing = null;
    else if (e.key === 'Enter' && (e.altKey || e.shiftKey)) {
      const f = e.currentTarget as HTMLTextAreaElement;
      f.setRangeText('\n', f.selectionStart, f.selectionEnd, 'end');
      draft = f.value;
      e.preventDefault();
      return;
    } else if (e.key === 'Enter') commit(1, 0);
    else if (e.key === 'Tab') commit(0, e.shiftKey ? -1 : 1);
    else if (mod && e.code === 'KeyS') {
      // The cell first, then the panel saves the file.
      commit();
      const again = new KeyboardEvent('keydown', e);
      void tick().then(() => { grid?.focus(); grid?.dispatchEvent(again); });
      e.preventDefault();
      return;
    } else return;
    e.preventDefault();
    grid?.focus();
  }
  function takeDraft(node: HTMLTextAreaElement) {
    node.focus();
    node.select();
  }
  /** The rows shown, with the columns shown, as a CSV of their own. */
  function saveRows() {
    const body = shown.map((r) => cols.map((c) => table.rows[r][c] ?? ''));
    onSaveRows(toCsv(table.header ? [cols.map((c) => table.columns[c]), ...body] : body, json || sheet ? ',' : delimiterOf(text)));
  }

  function onKeydown(e: KeyboardEvent) {
    const mod = e.metaKey || e.ctrlKey;
    // A button of the header takes its own keys.
    if ((e.key === ' ' || e.key === 'Enter') && (e.target as Element).closest('.head')) return;
    if (mod && !e.altKey && !e.shiftKey && e.code === 'KeyA') {
      selection = { from: { r: 0, c: 0 }, to: { r: shown.length - 1, c: cols.length - 1 } };
    } else if (mod && !e.altKey && !e.shiftKey && e.code === 'KeyC') {
      if (!box) return;
      void copy('cells');
    } else if (mod && !e.altKey && e.code === 'KeyZ') {
      if (!editable) return;
      undo(e.shiftKey);
    } else if (e.key === 'Enter' && grouped && box && !matcher && !mod && !e.altKey) {
      openGroup(box.at.r);
    } else if ((e.key === 'Enter' && !matcher && !mod && !e.altKey) || e.key === 'F2') {
      if (!box || grouped) return; // read-only: startEdit says so
      startEdit(box.at.r, box.at.c);
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && !mod && !e.altKey) {
      if (!box || !editable) return;
      clearCells();
    } else if (e.key === 'Escape') {
      // One thing at a time; with nothing left here, the panel closes the find bar.
      if (menu) menu = null;
      else if (card) card = false;
      else if (selection && !matcher) selection = null;
      else return;
    } else if (e.key === ' ' && !mod && !e.altKey) {
      if (!box) return;
      card = !card;
    } else {
      if (e.altKey || !shown.length) return;
      const at = box?.at ?? { r: -1, c: 0 };
      const page = Math.max(1, Math.floor((viewH - headH) / rowH) - 1);
      const end = { r: shown.length - 1, c: cols.length - 1 };
      let to: Cell;
      switch (e.key) {
        case 'ArrowDown': to = { r: mod ? end.r : at.r + 1, c: at.c }; break;
        case 'ArrowUp': to = { r: mod ? 0 : at.r - 1, c: at.c }; break;
        case 'ArrowRight': to = { r: at.r, c: mod ? end.c : at.c + 1 }; break;
        case 'ArrowLeft': to = { r: at.r, c: mod ? 0 : at.c - 1 }; break;
        case 'PageDown': to = { r: at.r + page, c: at.c }; break;
        case 'PageUp': to = { r: at.r - page, c: at.c }; break;
        case 'Home': to = mod ? { r: 0, c: 0 } : { r: at.r, c: 0 }; break;
        case 'End': to = mod ? end : { r: at.r, c: end.c }; break;
        default: return;
      }
      select(to.r, to.c, e.shiftKey);
    }
    e.preventDefault();
    e.stopPropagation();
  }

  async function copy(format: CopyFormat) {
    const { rows, cols: cs } = selected;
    // One cell is its text alone, without the quotes a cell of several lines needs among others.
    const out = format === 'cells' && rows.length === 1 && cs.length === 1
      ? table.rows[rows[0]][cs[0]] ?? ''
      : copyText(table, rows, cs, format);
    try {
      await writeText(out);
      if (several) onFlash(`Copied ${rows.length.toLocaleString()} × ${cs.length} cells`);
    } catch (err) {
      onFlash(`Couldn't copy: ${err instanceof Error ? err.message : String(err)}`);
    }
  }
  const copyAs = (): MenuEntry[] => [
    { label: 'Cells for a Spreadsheet', action: () => void copy('cells') },
    { label: 'CSV', action: () => void copy('csv') },
    { label: 'Markdown Table', action: () => void copy('markdown') },
    { label: 'JSON', action: () => void copy('json') },
  ];

  // ── Find: the current hit is brought into view and selected ────────────────
  let lastHit = '';
  $effect(() => {
    const hit = hits[current];
    const key = hit && matcher ? `${matcher.regexes.map(String).join('\n')}\n${current}\n${shown[hit.r]}\n${cols[hit.c]}` : '';
    if (key === lastHit) return;
    lastHit = key;
    if (!hit) return;
    void tick().then(() => {
      selection = { from: hit, to: hit };
      bringIntoView(hit.r, hit.c, true);
    });
  });
  const currentHit = $derived(hits[current] ?? null);

  // ── Menus ──────────────────────────────────────────────────────────────────
  /** The table's columns, to show and hide: the toolbar's button. */
  export function columnsMenu(at: { x: number; y: number }) {
    const off = new Set(hidden);
    void showContextMenu([
      ...data.columns.map((name, c) => ({
        label: name,
        checked: !off.has(c),
        enabled: off.has(c) || dataCols.length > 1,
        action: () => (off.has(c) ? change({ hidden: hidden?.filter((h) => h !== c) }) : hide(c)),
      })),
      'separator',
      { label: 'Show All Columns', enabled: off.size > 0, action: () => change({ hidden: undefined }) },
      { label: 'Keep First Column in Place', checked: (view.frozen ?? 0) > 0, enabled: !grouped, action: () => change({ frozen: view.frozen ? 0 : 1 }, true) },
      ...(!headed ? [] : [{ label: 'First Row Is a Header', checked: data.header, action: () => setHeader(!data.header) }]),
    ], at);
  }
  /** Rows by group, or only those that come twice: the toolbar's button. */
  export function groupMenu(at: { x: number; y: number }) {
    void showContextMenu([
      { label: 'Group By', submenu: dataCols.map((c) => ({
        label: data.columns[c], checked: c === groupCol, action: () => groupBy(c === groupCol ? null : c),
      })) },
      { label: 'Stop Grouping', enabled: grouped, action: () => groupBy(null) },
      'separator',
      { label: 'Find Duplicate Rows', checked: doubles?.col === null, action: () => showDoubles(null) },
    ], at);
  }
  /** The columns get other names but stay where they are, and so do their settings. */
  const setHeader = (on: boolean) => change({ header: on, headerRow: undefined });

  /** Where a right-click was: the menu opens just below, so the click's release chooses nothing. */
  const pointOf = (e: MouseEvent) => ({ x: e.clientX, y: e.clientY });

  function headMenu(e: MouseEvent, k: number) {
    e.preventDefault();
    const c = cols[k];
    const dir = drawnSort?.col === c ? drawnSort.dir : 0;
    if (grouped) {
      void showContextMenu([
        { label: 'Sort Ascending', checked: dir === 1, action: () => setSort(c, 1) },
        { label: 'Sort Descending', checked: dir === -1, action: () => setSort(c, -1) },
        ...(k ? [] : [{ label: 'Filter…', action: () => openFilter(groupCol) }]),
        'separator',
        { label: 'Stop Grouping', action: () => groupBy(null) },
      ], pointOf(e));
      return;
    }
    void showContextMenu([
      { label: 'Sort Ascending', checked: dir === 1, action: () => setSort(c, dir === 1 ? 0 : 1) },
      { label: 'Sort Descending', checked: dir === -1, action: () => setSort(c, dir === -1 ? 0 : -1) },
      { label: 'Filter…', action: () => openFilter(c) },
      ...(isFilterEmpty(filters?.[c]) ? [] : [{ label: 'Clear Filter', action: () => setFilter(c, {}) }]),
      'separator',
      { label: 'Group by This Column', action: () => groupBy(c) },
      { label: 'Find Duplicate Values', checked: doubles?.col === c, action: () => showDoubles(c) },
      'separator',
      { label: 'Select Column', action: () => {
        selection = { from: { r: 0, c: k }, to: { r: shown.length - 1, c: k } };
        grid?.focus();
      } },
      { label: 'Hide Column', enabled: cols.length > 1, action: () => hide(c) },
      k + 1 === (view.frozen ?? 0)
        ? { label: 'Stop Keeping Columns in Place', action: () => change({ frozen: 0 }, true) }
        : { label: 'Keep in Place up to Here', action: () => change({ frozen: k + 1 }, true) },
      'separator',
      ...(!headed ? [] : [{ label: 'First Row Is a Header', checked: data.header, action: () => setHeader(!data.header) }]),
    ], pointOf(e));
  }

  function cellMenu(e: MouseEvent) {
    if ((e.target as Element).closest('.head, textarea')) return;
    e.preventDefault();
    const at = cellAt(e);
    if (!at) return;
    if (at.c < 0) {
      if (!box || at.r < box.r0 || at.r > box.r1) selection = { from: { r: at.r, c: 0 }, to: { r: at.r, c: cols.length - 1 } };
    } else if (!inBox(at.r, at.c)) select(at.r, at.c);
    if (grouped) {
      void showContextMenu([
        { label: 'Copy', accelerator: 'CmdOrCtrl+C', action: () => void copy('cells') },
        { label: 'Copy As', submenu: copyAs() },
        'separator',
        { label: 'Show the Rows of This Group', action: () => openGroup(at.r) },
      ], pointOf(e));
      return;
    }
    const row = shown[at.r];
    const c = cols[Math.max(0, at.c)];
    const value = table.rows[row][c] ?? '';
    const line = table.lines[row];
    void showContextMenu([
      { label: 'Copy', accelerator: 'CmdOrCtrl+C', action: () => void copy('cells') },
      { label: 'Copy As', submenu: copyAs() },
      'separator',
      ...(at.c < 0 ? [] : [
        { label: 'Filter by This Value', action: () => setFilter(c, { ...rest(filters?.[c]), in: [value] }) },
        { label: 'Exclude This Value', action: () => setFilter(c, toggleValue(filters?.[c], value, false, Infinity)) },
      ]),
      'separator',
      ...(onEdit ? [
        ...(at.c < 0 ? [] : [{ label: 'Edit Cell', accelerator: 'F2', action: () => startEdit(at.r, at.c) }]),
        { label: 'Add Row Below', enabled: table.columns.length > 1, action: addOne },
        { label: rowsWord('Duplicate'), action: duplicate },
        { label: rowsWord('Delete'), action: removeRows },
        'separator' as const,
      ] : []),
      { label: 'Show Row', action: () => { selection = { from: at, to: at }; card = true; } },
      sheet ? { label: 'Use This Row as Header', action: () => change({ headerRow: line, header: undefined }) }
        : { label: `Go to Line ${(line + lineBase).toLocaleString()} in the Text`, action: () => onGoToLine(line) },
    ], pointOf(e));
  }
  const rowsWord = (verb: string) => (selected.rows.length > 1 ? `${verb} ${selected.rows.length.toLocaleString()} Rows` : `${verb} Row`);
  /** A filter without its ticked values. */
  function rest(f: ColumnFilter | undefined): ColumnFilter {
    const { in: _in, not: _not, ...r } = f ?? {};
    return r;
  }

  // ── A column's filter ──────────────────────────────────────────────────────
  const MAX_VALUES = 200;
  /** For numbers and dates, values to tick are offered up to this many different ones. */
  const TICK_NUMBERS = 30;
  let menu = $state.raw<{ col: number } | null>(null);
  let menuEl: HTMLDivElement | undefined = $state();

  /** Of a column of the file, also while its rows are grouped. */
  function openFilter(c: number) {
    if (menu?.col === c) { menu = null; return; }
    menu = { col: c };
    void tick().then(() => menuEl?.querySelector<HTMLInputElement>('input')?.focus());
  }
  /** Under its column's name, as far as the table is wide. */
  const menuLeft = $derived.by(() => {
    const k = !menu ? -1 : grouped ? (menu.col === groupCol ? 0 : -1) : cols.indexOf(menu.col);
    if (k < 0) return 4;
    return Math.max(4, Math.min(gutter + offsets[k] - (k < frozen ? 0 : scrollLeft), viewW - 268));
  });
  function onWindowPointerDown(e: PointerEvent) {
    const t = e.target as Element;
    if (menu && !menuEl?.contains(t) && !t.closest?.('.funnel')) menu = null;
  }
  /** What the open filter lists: the values left by the other columns' filters. */
  const facts = $derived.by(() => {
    if (!menu) return null;
    const rows = filterRows(data, filters, menu.col);
    const kind = data.kinds[menu.col];
    const values = valueCounts(data, rows, menu.col);
    return {
      kind,
      values,
      list: kind === 'text' || values.length <= TICK_NUMBERS,
      top: values[0]?.[1] ?? 1,
      spread: kind === 'text' ? null : spread(data, rows, menu.col),
    };
  });
  const menuFilter = $derived(menu ? filters?.[menu.col] : undefined);
  /** How the open filter's values are written in their cells ("25%" for 0.25). */
  const written = $derived.by(() => {
    const out = new Map<string, string>();
    if (menu && facts?.list && data.shown) {
      const c = menu.col;
      data.shown.forEach((r, i) => { const s = r[c]; if (s && !out.has(data.rows[i][c])) out.set(data.rows[i][c], s); });
    }
    return out;
  });
  const listed = $derived.by(() => {
    if (!facts?.list) return [];
    const has = menuFilter?.has?.toLowerCase();
    return has ? facts.values.filter(([v]) => (written.get(v) ?? v).toLowerCase().includes(has)) : facts.values;
  });
  const setPart = (part: 'has' | 'min' | 'max', v: string) => {
    if (menu) setFilter(menu.col, { ...menuFilter, [part]: v || undefined });
  };
  const kindWord = { text: 'text', number: 'number', date: 'date' } as const;
  const edge = (v: number) =>
    facts?.kind === 'date' ? new Date(v - new Date(v).getTimezoneOffset() * 60_000).toISOString().slice(0, 10) : String(v);

  // ── A row as a card ────────────────────────────────────────────────────────
  let card = $state(false);
  export function toggleCard() {
    card = !card;
    if (card && !selection && shown.length) select(Math.floor(scrollTop / rowH), 0);
  }
  // The card takes some of the table's width: keep the selected cell in view.
  $effect(() => {
    if (card) void tick().then(() => requestAnimationFrame(() => { if (box) bringIntoView(box.at.r, box.at.c); }));
  });
  const cardRow = $derived(card && box ? shown[box.at.r] : -1);
  const cardCells = $derived(cardRow < 0 ? [] : table.columns.map((_, c) => shownText(table, cardRow, c) ?? (table.loose ? '' : undefined)));
  const cardMarked = $derived(cardParts(cardCells, matcher, rules));

  /**
   * Show the row a line of the text belongs to; false when it isn't shown. Its first cell with a
   * hit is selected, and the hit's place among all returned; without one, the row is.
   */
  export function showLine(line: number): boolean | number {
    if (grouped) groupBy(null);
    // A search finds the rows hidden in Excel too: then they are shown.
    if (sheet?.hidden_rows.some((i) => sheet.numbers[i] === line)) change({ showHidden: true });
    let row = -1;
    for (let i = 0; i < table.lines.length && table.lines[i] <= line; i++) row = i;
    const r = shown.indexOf(Math.max(0, row));
    if (r < 0) return false;
    const hit = hits.findIndex((h) => h.r === r);
    selection = hit < 0 ? { from: { r, c: 0 }, to: { r, c: cols.length - 1 } } : { from: hits[hit], to: hits[hit] };
    bringIntoView(r, hit < 0 ? 0 : hits[hit].c, true);
    grid?.focus();
    return hit < 0 ? true : hit;
  }
  export function focus() { grid?.focus(); }

  // ── Column widths ──────────────────────────────────────────────────────────
  function startResize(e: PointerEvent, c: number) {
    e.preventDefault();
    e.stopPropagation();
    const handle = e.currentTarget as HTMLElement;
    const from = e.clientX;
    const width = widthOf(c) / zoom;
    handle.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => (resizing = { col: c, width: Math.max(36, width + (m.clientX - from) / zoom) });
    const done = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', done);
      handle.removeEventListener('pointercancel', done);
      if (resizing) setWidth(c, Math.round(resizing.width));
      resizing = null;
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', done);
    handle.addEventListener('pointercancel', done);
  }

  // ── Drawing ────────────────────────────────────────────────────────────────
  /** A cell on one line; the row's card shows the whole of it. */
  const MAX_DRAWN = 400;
  const oneLine = (s: string) => s.replace(/\r\n|\r|\n/g, ' ↵ ');
  const parts = (v: string) => cellParts(v.length > MAX_DRAWN ? `${v.slice(0, MAX_DRAWN)}…` : v, matcher, rules);
  const count = (n: number, one: string) => `${n.toLocaleString()} ${one}${n === 1 ? '' : 's'}`;
  const exact = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 15 });
  const rough = new Intl.NumberFormat(undefined, { maximumFractionDigits: 4 });
  const small = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 5 });
  const average = (v: number) => (Math.abs(v) >= 1 || v === 0 ? rough : small).format(v);
  const chips = $derived(Object.entries(filters ?? {}).filter(([, f]) => !isFilterEmpty(f)).map(([c, f]) => ({ c: Number(c), f })));
  /** The file's rows shown, or in the groups shown. */
  const rowsShown = $derived(grouped ? matching.length : shown.length);
  const hiddenCount = $derived(data.columns.length - dataCols.length);
  /** Every second set of copies is shaded, so that one ends where the next begins. */
  const shaded = (r: number) => {
    const set = grouped ? undefined : copies?.set.get(shown[r]);
    return (set ?? r) % 2 === 1;
  };
  /** The one selected cell, when what it shows is not all there is: its formula, or its exact value. */
  const behind = $derived.by(() => {
    if (!box || several || grouped) return null;
    const r = selected.rows[0];
    const c = selected.cols[0];
    const formula = table.formulas?.[r]?.[c];
    if (formula) return { name: 'Formula', text: formula };
    return table.shown?.[r]?.[c] ? { name: 'Value', text: table.rows[r][c] } : null;
  });
  const hiddenRows = $derived(data.hiddenRows ?? 0);
  const showBar = $derived(hiddenRows > 0 || !!showHidden || !!headerRow || chips.length > 0 || grouped || !!doubles || hiddenCount > 0 || unevenOnly || !!matcher || stale);
</script>

<svelte:window onpointerdown={onWindowPointerDown} />

<!-- A search hit keeps its own colours. -->
{#snippet marked(list: CellPart[], as: (s: string) => string)}
  {#each list as p, i (i)}{#if p.hit}<mark class="find-hit">{as(p.text)}</mark>{:else if p.color}<span class="rule" style:color={p.color}>{as(p.text)}</span>{:else}{as(p.text)}{/if}{/each}
{/snippet}

{#snippet text1(v: string)}
  {@render marked(parts(v), oneLine)}
{/snippet}

{#snippet headCell(k: number, left: number)}
  {@const c = cols[k]}
  {@const source = grouped ? (k ? -1 : groupCol) : c}
  {@const active = !isFilterEmpty(filters?.[source])}
  <div
    class="th"
    class:num={table.kinds[c] === 'number'}
    class:active
    style="left:{left}px; width:{offsets[k + 1] - offsets[k]}px"
    role="columnheader"
    tabindex="-1"
    aria-sort={drawnSort?.col === c ? (drawnSort.dir === 1 ? 'ascending' : 'descending') : 'none'}
    oncontextmenu={(e) => headMenu(e, k)}
  >
    <button
      class="name"
      title="{table.columns[c]} · {kindWord[table.kinds[c]]} · click to sort"
      onclick={() => setSort(c, drawnSort?.col !== c ? 1 : drawnSort.dir === 1 ? -1 : grouped ? 1 : 0)}
    >
      <span class="label">{oneLine(table.columns[c])}</span>
      {#if drawnSort?.col === c}
        {#if drawnSort.dir === 1}<ArrowUp size={11} />{:else}<ArrowDown size={11} />{/if}
      {/if}
    </button>
    {#if source >= 0}
      <button class="funnel" class:on={active || menu?.col === source} title="Filter this column" aria-label="Filter {table.columns[c]}" onclick={() => openFilter(source)}>
        <Funnel size={11} />
      </button>
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <span
      class="edge"
      title="Drag to resize, double-click to fit"
      onpointerdown={(e) => startResize(e, c)}
      ondblclick={() => setWidth(c, fitWidth(c, 5000, 700))}
    ></span>
  </div>
{/snippet}

{#snippet cell(r: number, k: number, left: number)}
  {@const c = cols[k]}
  {@const v = shownText(table, shown[r], c)}
  {@const isEdited = editing?.r === r && editing.c === k}
  <div
    class="td"
    class:num={table.kinds[c] === 'number'}
    class:missing={v === undefined && !table.loose}
    class:sel={inBox(r, k)}
    class:at={box?.at.r === r && box.at.c === k}
    class:hit={currentHit?.r === r && currentHit.c === k}
    style="left:{left}px; width:{offsets[k + 1] - offsets[k]}px"
    role="gridcell"
    aria-selected={inBox(r, k)}
    title={v === undefined && !table.loose ? 'This row has no such cell' : undefined}
    class:edited={isEdited}
  >{#if isEdited}
      <textarea class="draft" rows={Math.min(8, draft.split('\n').length)} spellcheck="false" aria-label={table.columns[c]}
        bind:value={draft} use:takeDraft onkeydown={onDraftKeydown} onblur={() => commit()}></textarea>
    {:else if v}{@render text1(v)}{:else if grouped && k === 0}<span class="dim">(empty)</span>{/if}</div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="table-view" style="--z:{zoom}"
  onfocusout={(e) => { if (!(e.relatedTarget instanceof Node) || !e.currentTarget.contains(e.relatedTarget)) onLeave?.(); }}>
  {#if showBar}
    <div class="chips">
      {#each chips as { c, f } (c)}
        <span class="chip" title={filterWords(f)}>
          <button class="chip-text" onclick={() => { const k = grouped ? -1 : cols.indexOf(c); if (k >= 0) bringIntoView(Math.floor(scrollTop / rowH), k); void tick().then(() => openFilter(c)); }}>
            <b>{data.columns[c]}</b> {filterWords(f)}
          </button>
          <button class="chip-x" aria-label="Clear the filter on {data.columns[c]}" onclick={() => setFilter(c, {})}><X size={11} /></button>
        </span>
      {/each}
      {#if grouped}
        <span class="chip"><span class="chip-text">Grouped by <b>{data.columns[groupCol]}</b></span>
          <button class="chip-x" aria-label="Stop grouping" onclick={() => groupBy(null)}><X size={11} /></button></span>
      {/if}
      {#if doubles && copies}
        <span class="chip"><span class="chip-text">{#if doubles.col === null}Duplicate rows only{:else}Duplicates of <b>{data.columns[doubles.col]}</b> only{/if} · {count(copies.sets, 'set')}</span>
          <button class="chip-x" aria-label="Show all rows" onclick={() => doubles && showDoubles(doubles.col)}><X size={11} /></button></span>
      {/if}
      {#if unevenOnly}
        <span class="chip"><span class="chip-text">Uneven rows only</span>
          <button class="chip-x" aria-label="Show all rows" onclick={() => { unevenOnly = false; held = null; selection = null; }}><X size={11} /></button></span>
      {/if}
      {#if hiddenCount}
        <span class="chip"><span class="chip-text">{count(hiddenCount, 'hidden column')}</span>
          <button class="chip-x" aria-label="Show all columns" onclick={() => change({ hidden: undefined })}><X size={11} /></button></span>
      {/if}
      {#if headerRow}
        <span class="chip"><span class="chip-text">Header in row {headerRow.toLocaleString()}</span>
          <button class="chip-x" aria-label="Start at the first row again" onclick={() => change({ headerRow: undefined })}><X size={11} /></button></span>
      {/if}
      {#if hiddenRows || showHidden}
        <span class="chip"><span class="chip-text">{showHidden ? 'Rows hidden in Excel shown' : `${count(hiddenRows, 'row')} hidden in Excel`}</span>
          <button class="chip-x" onclick={() => change({ showHidden: showHidden ? undefined : true })}>{showHidden ? 'Hide' : 'Show'}</button></span>
      {/if}
      {#if matcher}
        <label class="only"><input type="checkbox" bind:checked={onlyMatching} onchange={() => { held = null; selection = null; }} /> Only matching rows</label>
      {/if}
      <span class="grow"></span>
      {#if stale}
        <button class="link" title="Rows stay in place while you edit: filter and sort them again" onclick={() => { held = null; selection = null; }}>Reapply</button>
      {/if}
      {#if chips.length || hiddenCount || unevenOnly || grouped || doubles}
        <button class="link" onclick={clearAll}>Clear all</button>
      {/if}
    </div>
  {/if}

  <div class="middle">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="grid"
      bind:this={grid}
      bind:clientWidth={viewW}
      bind:clientHeight={viewH}
      role="grid"
      tabindex="0"
      aria-label="Table"
      aria-rowcount={shown.length}
      aria-colcount={cols.length}
      aria-multiselectable="true"
      onscroll={onScroll}
      onwheel={onWheel}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={endDrag}
      onpointercancel={endDrag}
      ondblclick={(e) => {
        if ((e.target as Element).closest('.head, textarea')) return;
        const at = cellAt(e);
        if (!at) return;
        if (grouped) openGroup(at.r);
        else if (at.c < 0 || !onEdit) card = true;
        else startEdit(at.r, at.c);
      }}
      onkeydown={onKeydown}
      oncontextmenu={cellMenu}
      oncopy={(e) => { if (box && !editing) { e.preventDefault(); void copy('cells'); } }}
    >
      {#if table.columns.length}
        <div class="sheet" style="width:{totalW}px; height:{totalH}px">
          <div class="head" style="height:{headH}px" role="row">
            {#each drawnCols as k (cols[k])}{@render headCell(k, gutter + offsets[k])}{/each}
            <div class="keep" class:frozen={frozen > 0} style="width:{gutter + offsets[frozen]}px">
              <div class="corner" style="width:{gutter}px"></div>
              {#each frozenCols as k (cols[k])}{@render headCell(k, gutter + offsets[k])}{/each}
            </div>
          </div>
          {#each drawnRows as r (r)}
            <div class="tr" class:odd={shaded(r)} class:raised={editing?.r === r} style="top:{headH + r * rowH}px; height:{rowH}px" role="row" aria-rowindex={r + 1}>
              {#each drawnCols as k (cols[k])}{@render cell(r, k, gutter + offsets[k])}{/each}
              <div class="keep" class:frozen={frozen > 0} style="width:{gutter + offsets[frozen]}px">
                <div class="line" class:uneven={table.uneven.has(shown[r])} class:sel={!!box && r >= box.r0 && r <= box.r1} style="width:{gutter}px" role="rowheader"
                  title={table.uneven.has(shown[r]) ? 'This row has more or fewer cells than the header' : undefined}>
                  {grouped ? r + 1 : table.lines[shown[r]] + lineBase}
                </div>
                {#each frozenCols as k (cols[k])}{@render cell(r, k, gutter + offsets[k])}{/each}
              </div>
            </div>
          {/each}
        </div>
        {#if !shown.length}
          <div class="none tk-empty">
            {data.rows.length ? (doubles ? 'No duplicates left' : 'No row passes the filters') : 'Only a header: no rows yet'}
          </div>
        {/if}
      {:else}
        <div class="none tk-empty"><Table2 size={32} strokeWidth={1.5} />{data.error ?? 'No rows to show'}</div>
      {/if}
    </div>

    {#if card}
      <aside class="card" aria-label="Row">
        <div class="card-head">
          <span class="card-title">{cardRow < 0 ? 'Row' : grouped ? 'Group' : `${sheet ? 'Row' : 'Line'} ${(table.lines[cardRow] + lineBase).toLocaleString()}`}</span>
          <button class="tk-icon-btn tk-small" title="Previous row" aria-label="Previous row" disabled={!box || box.at.r === 0}
            onclick={() => box && select(box.at.r - 1, box.at.c)}><ChevronUp size={14} /></button>
          <button class="tk-icon-btn tk-small" title="Next row" aria-label="Next row" disabled={!box || box.at.r >= shown.length - 1}
            onclick={() => box && select(box.at.r + 1, box.at.c)}><ChevronDown size={14} /></button>
          <button class="tk-icon-btn tk-small" title="Close" aria-label="Close" onclick={() => (card = false)}><X size={14} /></button>
        </div>
        {#if cardRow < 0}
          <div class="card-none tk-empty">Select a cell to see its row</div>
        {:else}
          <dl class="card-body selectable">
            {#each table.columns as name, c (c)}
              {@const v = cardCells[c]}
              {@const formula = table.formulas?.[cardRow]?.[c]}
              <dt class:here={box && cols[box.at.c] === c}>{name}</dt>
              <dd class:dim={!v}>{#if v === undefined}no cell{:else if v === ''}empty{:else}{@render marked(cardMarked[c], (s) => s)}{/if}{#if formula && formula !== v}<span class="formula">{formula}</span>{/if}</dd>
            {/each}
          </dl>
          {#if grouped || !sheet}
            <div class="card-foot">
              {#if grouped}<button class="tk-btn" onclick={() => box && openGroup(box.at.r)}>Show the Rows of This Group</button>
              {:else}<button class="tk-btn" onclick={() => onGoToLine(table.lines[cardRow])}>Go to Line in the Text</button>{/if}
            </div>
          {/if}
        {/if}
      </aside>
    {/if}

    {#if menu && facts}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="filter tk-popover" bind:this={menuEl} style="left:{menuLeft}px; top:{headH + 2}px; max-height:{Math.max(160, viewH - headH - 10)}px" transition:fadeMotion
        onkeydown={(e) => { if (e.key === 'Escape' || (e.key === 'Enter' && e.target instanceof HTMLInputElement)) { e.stopPropagation(); e.preventDefault(); menu = null; grid?.focus(); } }}>
        {#if !grouped}<div class="pair">
          <button class="tk-btn" onclick={() => menu && setSort(menu.col, 1)}><ArrowUp size={11} /> {facts.kind === 'text' ? 'A to Z' : facts.kind === 'date' ? 'Oldest' : 'Lowest'}</button>
          <button class="tk-btn" onclick={() => menu && setSort(menu.col, -1)}><ArrowDown size={11} /> {facts.kind === 'text' ? 'Z to A' : facts.kind === 'date' ? 'Newest' : 'Highest'}</button>
        </div>{/if}
        {#if facts.kind === 'text'}
          <input class="field" type="text" placeholder="Contains…" value={menuFilter?.has ?? ''} oninput={(e) => setPart('has', e.currentTarget.value)} />
        {:else if facts.spread}
          <div class="bars" aria-hidden="true">
            {#each facts.spread.bins as n, i (i)}<i style="height:{n ? Math.max(6, (n / Math.max(...facts.spread.bins)) * 100) : 0}%"></i>{/each}
          </div>
          <div class="pair">
            <input class="field" type="text" aria-label="From" placeholder={edge(facts.spread.min)} value={menuFilter?.min ?? ''} oninput={(e) => setPart('min', e.currentTarget.value)} />
            <span>to</span>
            <input class="field" type="text" aria-label="To" placeholder={edge(facts.spread.max)} value={menuFilter?.max ?? ''} oninput={(e) => setPart('max', e.currentTarget.value)} />
          </div>
        {/if}
        {#if facts.list}
          <div class="all">
            <button class="link" onclick={() => menu && setFilter(menu.col, rest(menuFilter))}>All</button>
            <button class="link" onclick={() => menu && setFilter(menu.col, { ...rest(menuFilter), in: [] })}>None</button>
            <span class="grow"></span>{count(listed.length, 'value')}
          </div>
          <div class="values tk-scroll">
            {#each listed.slice(0, MAX_VALUES) as [v, n] (v)}
              <label class="value">
                <input type="checkbox" checked={isTicked(menuFilter, v)}
                  onchange={(e) => { if (menu && facts) setFilter(menu.col, toggleValue(menuFilter, v, e.currentTarget.checked, facts.values.length)); }} />
                <span class="value-text" class:dim={!v}>{v ? oneLine((written.get(v) ?? v).slice(0, 120)) : '(empty)'}</span>
                <span class="value-bar"><i style="width:{(n / facts.top) * 100}%"></i></span>
                <span class="value-count">{n.toLocaleString()}</span>
              </label>
            {/each}
            {#if listed.length > MAX_VALUES}
              <div class="more">{(listed.length - MAX_VALUES).toLocaleString()} more: type above to find them</div>
            {/if}
          </div>
        {/if}
        <div class="pair foot">
          <button class="tk-btn" disabled={isFilterEmpty(menuFilter)} onclick={() => menu && setFilter(menu.col, {})}>Clear Filter</button>
          <button class="tk-btn" disabled={dataCols.length < 2} onclick={() => { if (menu) { hide(menu.col); menu = null; } }}><EyeOff size={11} /> Hide Column</button>
        </div>
      </div>
    {/if}
  </div>

  {@render sheetStrip?.()}
  <div class="status">
    <span class="fact">
      {#if grouped}{count(shown.length, 'group')} ·{/if}
      {rowsShown === data.rows.length ? count(rowsShown, 'row') : `${rowsShown.toLocaleString()} of ${count(data.rows.length, 'row')}`}
      {#if !sums && !grouped}· {count(data.columns.length, 'column')}{/if}
    </span>
    {#if data.uneven.size}
      <button class="warn" title="Rows with more or fewer cells than the header: click to show only these"
        onclick={() => { unevenOnly = !unevenOnly; held = null; selection = null; }}>
        <TriangleAlert size={11} /> {count(data.uneven.size, 'uneven row')}
      </button>
    {/if}
    {#if truncated}<span class="note" title="The file is larger than 8 MB: rows, filters and totals cover only its first part">First 8 MB only</span>{/if}
    {#if sheet?.truncated}<span class="note" title="The sheet is too large: rows, filters and totals cover only its first part">First part only</span>{/if}
    {#if behind}<span class="behind selectable" title={behind.text}>{behind.name} <b>{oneLine(behind.text.slice(0, 500))}</b></span>{/if}
    <span class="grow"></span>
    {#if (grouped || shown.length < data.rows.length) && !sums}
      <button class="link" title={grouped ? 'Save the groups as a new file' : 'Save the rows and columns shown as a new file'} onclick={saveRows}>{grouped ? 'Save Groups As…' : 'Save Rows As…'}</button>
    {/if}
    {#if editable && table.columns.length > 1 && !several}
      <button class="link" title="Add a row below the selected one, or at the end" onclick={addOne}><Plus size={11} /> Row</button>
    {/if}
    {#if sums}
      <span class="totals selectable" title={sums.numbers ? `Sum ${exact.format(sums.sum)} · average ${average(sums.sum / sums.numbers)} · lowest ${exact.format(sums.min)} · highest ${exact.format(sums.max)}` : undefined}>
        <span>Count <b>{sums.cells.toLocaleString()}</b></span>
        {#if sums.numbers}
          <span>Sum <b>{exact.format(sums.sum)}</b></span>
          <span>Average <b>{average(sums.sum / sums.numbers)}</b></span>
          <span>Lowest <b>{exact.format(sums.min)}</b></span>
          <span>Highest <b>{exact.format(sums.max)}</b></span>
        {/if}
      </span>
    {/if}
    {#if box}
      <button class="link" title="Copy the selected cells" onclick={(e) => {
        const b = e.currentTarget.getBoundingClientRect();
        void showContextMenu(copyAs(), { x: b.left, y: b.bottom + 2 });
      }}><Copy size={11} /> Copy As</button>
    {/if}
  </div>
</div>

<style>
  .table-view {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    min-width: 0;
    /* No background: the content area paints it, translucent as the text's. */
    color: var(--text-primary);
    font-size: 12px;
  }
  .grow { flex: 1; }
  .link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 4px;
    border: 0;
    background: none;
    color: var(--text-secondary);
    font: inherit;
    font-size: 11px;
    white-space: nowrap;
  }
  .link:hover { color: var(--text-primary); }

  /* ---------- the active filters ---------- */
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    flex-shrink: 0;
    min-height: var(--bar-height);
    padding: 2px 8px;
    box-sizing: border-box;
    border-bottom: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    font-size: 11px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    max-width: 320px;
    height: 20px;
    border-radius: 10px;
    background: var(--bg-item-active);
  }
  .chip-text {
    min-width: 0;
    padding: 0 2px 0 9px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip-text b { font-weight: 600; }
  .chip-x {
    display: inline-flex;
    align-items: center;
    height: 20px;
    padding: 0 6px 0 3px;
    border: 0;
    background: none;
    color: var(--text-secondary);
  }
  .chip-x:not(:has(svg)) { padding: 0 9px 0 5px; font: inherit; font-weight: 600; }
  .chip-x:hover { color: var(--text-primary); }
  .only { display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }

  /* ---------- the table ---------- */
  .middle { position: relative; display: flex; flex: 1; min-height: 0; }
  .grid {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: auto;
    outline: none;
    user-select: none;
    -webkit-user-select: none;
    cursor: default;
  }
  .sheet { position: relative; font-size: calc(12px * var(--z)); }
  .none { position: absolute; inset: 60px 0 auto; pointer-events: none; }
  .head {
    position: sticky;
    top: 0;
    z-index: 3;
    background: var(--bg-raised);
    box-shadow: inset 0 -1px var(--border-subtle);
  }
  .tr { position: absolute; left: 0; width: 100%; }
  .tr.odd { background: color-mix(in srgb, var(--text-primary) 2.5%, transparent); }
  /* The line number and the columns kept in place: solid, as the header, for the cells that scroll
     under them. */
  .keep { position: sticky; left: 0; z-index: 2; height: 100%; background: var(--bg-raised); }
  .keep.frozen { box-shadow: 1px 0 var(--border-subtle); }
  .corner, .line { position: absolute; left: 0; top: 0; height: 100%; box-sizing: border-box; border-right: 1px solid var(--border-divider); }
  .line {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-right: 7px;
    color: var(--text-tertiary);
    font-size: 0.9em;
    font-variant-numeric: tabular-nums;
  }
  .line.sel { color: var(--text-primary); }
  .line.uneven::before {
    content: '';
    position: absolute;
    left: 4px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: #ff9500;
  }
  .td, .th { position: absolute; top: 0; height: 100%; box-sizing: border-box; border-right: 1px solid var(--border-divider); }
  .td {
    padding: 0 8px;
    line-height: calc(22px * var(--z));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }
  .tr.raised { z-index: 3; }
  .td.edited { overflow: visible; padding: 0; }
  .draft {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 1;
    box-sizing: border-box;
    min-width: 100%;
    min-height: 100%;
    padding: 0 7px;
    border: 0;
    border-radius: 0;
    outline: 2px solid var(--accent-line);
    background: var(--bg-raised);
    color: var(--text-primary);
    font: inherit;
    line-height: inherit;
    white-space: pre;
    resize: none;
    field-sizing: content;
    user-select: text;
    -webkit-user-select: text;
  }
  .td.num { text-align: right; font-variant-numeric: tabular-nums; }
  .td.missing {
    background: repeating-linear-gradient(135deg, transparent 0 4px, var(--border-divider) 4px 5px);
  }
  .td.sel { background-color: color-mix(in srgb, var(--accent) 28%, transparent); }
  .td.at { box-shadow: inset 0 0 0 1px var(--accent-line); }
  .grid:focus .td.at { box-shadow: inset 0 0 0 2px var(--accent); }
  .td.hit :global(.find-hit) { background: #ff9500; color: #1c1c1e; }

  .th { display: flex; align-items: center; color: var(--text-secondary); font-weight: 600; }
  .th.active { color: var(--text-primary); }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 0 0 8px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  /* Over numbers the name ends where they end, the funnel on its other side. */
  .th.num { flex-direction: row-reverse; }
  .th.num .name { flex-direction: row-reverse; justify-content: flex-start; padding: 0 8px 0 0; }
  .th.num .funnel { margin: 0 0 0 4px; }
  .label { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .name :global(svg) { flex-shrink: 0; }
  .name:hover { color: var(--text-primary); }
  .funnel {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    width: 18px;
    height: 18px;
    margin-right: 4px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-tertiary);
    opacity: 0;
  }
  .th:hover .funnel, .funnel:focus-visible, .funnel.on { opacity: 1; }
  .funnel:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .funnel.on { color: var(--accent-line); }
  .edge { position: absolute; right: -3px; top: 0; z-index: 1; width: 7px; height: 100%; cursor: col-resize; }
  .edge:hover { box-shadow: inset -4px 0 0 -2px var(--accent-line); }

  /* ---------- a row as a card ---------- */
  .card {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    width: min(300px, 50%);
    box-sizing: border-box;
    border-left: 1px solid var(--border-divider);
    background: var(--bg-raised);
  }
  .card-head { display: flex; align-items: center; gap: 2px; height: 26px; padding: 0 6px 0 12px; box-shadow: inset 0 -1px var(--border-divider); }
  .card-title { flex: 1; font-weight: 600; }
  .card-none { flex: 1; font-size: 12px; }
  .card-body { flex: 1; min-height: 0; margin: 0; padding: 8px 12px; overflow: auto; }
  .card-body dt { color: var(--text-secondary); font-size: 11px; }
  .card-body dt.here { color: var(--text-primary); font-weight: 600; }
  .card-body dd { margin: 1px 0 9px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .dim { color: var(--text-tertiary); font-style: italic; }
  .formula { display: block; color: var(--text-secondary); font-size: 11px; font-style: normal; }
  .card-foot { padding: 8px 12px; border-top: 1px solid var(--border-divider); }

  /* ---------- the status line ---------- */
  .status {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-shrink: 0;
    height: var(--bar-height);
    box-sizing: border-box;
    padding: 0 8px 0 12px;
    border-top: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    color: var(--text-secondary);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
  }
  .totals { display: flex; gap: 12px; min-width: 0; overflow: hidden; }
  .totals b { color: var(--text-primary); font-weight: 600; font-variant-numeric: tabular-nums; }
  .behind { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .behind b { color: var(--text-primary); font-weight: 600; }
  .warn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }
  .warn :global(svg) { color: #ff9500; }
  .warn:hover { color: var(--text-primary); }

  /* ---------- a column's filter ---------- */
  .filter {
    position: absolute;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 7px;
    width: 264px;
    padding: 8px;
  }
  .pair { display: flex; align-items: center; gap: 6px; }
  .pair .tk-btn { display: inline-flex; align-items: center; justify-content: center; gap: 4px; flex: 1; }
  /* app.css centres a button's lone icon; these have a word beside it. */
  .pair .tk-btn :global(svg) { margin: 0; }
  .field {
    flex: 1;
    min-width: 0;
    height: 24px;
    box-sizing: border-box;
    padding: 0 7px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-solid);
    color: var(--text-primary);
    font: inherit;
  }
  .filter > .field { flex: none; }
  .bars { display: flex; align-items: flex-end; gap: 1px; height: 36px; }
  .bars i { flex: 1; border-radius: 1px 1px 0 0; background: var(--accent); opacity: 0.55; }
  .all { display: flex; align-items: center; color: var(--text-secondary); font-size: 11px; }
  .values { flex: 0 1 auto; min-height: 44px; max-height: 220px; }
  .value { display: flex; align-items: center; gap: 7px; height: 22px; padding: 0 4px; border-radius: var(--radius-sm); }
  .value:hover { background: var(--bg-item-hover); }
  .value-text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .value-bar { width: 44px; height: 4px; border-radius: 2px; background: var(--border-divider); overflow: hidden; }
  .value-bar i { display: block; height: 100%; background: var(--accent); opacity: 0.6; }
  .value-count { min-width: 26px; color: var(--text-secondary); font-size: 11px; font-variant-numeric: tabular-nums; text-align: right; }
  .more { padding: 4px; color: var(--text-secondary); font-size: 11px; }
</style>
