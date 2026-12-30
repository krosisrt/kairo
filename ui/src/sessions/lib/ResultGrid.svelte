<script lang="ts">
  /**
   * A result's rows (SKEIN-68; mockup docs/mockups/Postgres.html): only those in view are on the
   * page, in a set of rows reused while scrolling, and only the columns in view. The header and the
   * row numbers stay in place (sticky). Measured with 10,000 rows of 30 columns: ui/bench.
   */
  import { onMount, untrack } from 'svelte';
  import Icon from './Icon.svelte';
  import { boxOf, colCount, colWindow, copyText, edges, firstWidths, fitText, PAD, ROW, rowAt, rowWindow, type Column, type Selection, type Value } from './resultGrid';

  let { columns, rows, first = 0, oncopy, oncurrent, sort = null, filtered = [], onsort, onfilter }: { columns: Column[]; rows: Value[][]; /** Rows on the pages before this one, for the numbers. */ first?: number; oncopy?: (text: string) => void; /** The row the selection ends in; null: nothing is selected. */ oncurrent?: (r: number | null) => void;
    /** The column the rows are in the order of, and those with a filter. */
    sort?: { column: number; down: boolean } | null;
    filtered?: readonly number[];
    /** A column's name was clicked; without it the rows stay as they came. */
    onsort?: (c: number) => void;
    /** Its funnel was: `left`, where the column begins in the grid. */
    onfilter?: (c: number, left: number) => void } = $props();

  let box: HTMLDivElement | undefined = $state();
  let top = $state(0);
  let left = $state(0);
  let height = $state(0);
  let width = $state(0);
  let widths = $state.raw<number[]>([]);
  let sel = $state.raw<Selection | null>(null);

  /** Text in the grid's font: read from the page, since the first widths come before the grid is on it. */
  let ctx: CanvasRenderingContext2D | null = null;
  const measure = (t: string) => ctx?.measureText(t).width ?? t.length * 7.3;
  let char = $state(7.3);
  function font() {
    ctx ??= document.createElement('canvas').getContext('2d');
    if (ctx) ctx.font = `12px ${getComputedStyle(document.documentElement).getPropertyValue('--font-mono').trim() || 'monospace'}`;
    char = measure('0'.repeat(50)) / 50 || 7.3;
  }

  // The app's font may still be loading for the first result: measured again with it.
  let sized = false;
  onMount(() => {
    if (!ctx) return;
    void document.fonts.load(ctx.font).then(() => {
      const was = char;
      font();
      if (char !== was && !sized) widths = firstWidths(columns, rows, char);
    });
  });

  // A new result: its own widths, from its start, nothing selected. The same columns again (the
  // query run again) keep the widths the user gave them.
  let shape = '';
  $effect.pre(() => {
    const [c, r] = [columns, rows];
    untrack(() => {
      const now = c.map((x) => `${x.name}\0${x.typeName}`).join('\0');
      if (now !== shape || !widths.length) {
        shape = now;
        font();
        widths = firstWidths(c, r, char);
        if (box) box.scrollLeft = 0;
      }
      sel = null;
      if (box) box.scrollTop = 0;
    });
  });

  const gutter = $derived(Math.max(36, String(first + rows.length).length * 8 + 16));
  const at = $derived(edges(widths));
  const win = $derived(rowWindow(top, height - ROW, rows.length));
  const from = $derived(win.from);
  const n = $derived(win.n);
  /** The rows' numbers, as one text. */
  const numbers = $derived(Array.from({ length: n }, (_, i) => first + from + i + 1).join('\n'));
  const slots = $derived(Array.from({ length: n }, (_, i) => i));
  const cn = $derived(colCount(width, at));
  const cFrom = $derived(colWindow(left, width, at, cn).from);
  const cSlots = $derived(Array.from({ length: cn }, (_, i) => i));
  const chosen = $derived(sel ? boxOf(sel) : null);

  function scrolled() {
    if (!box) return;
    top = box.scrollTop;
    left = box.scrollLeft;
  }

  $effect(() => {
    const r = sel ? sel.r1 : null;
    untrack(() => oncurrent?.(r));
  });
  /** Selects a whole row, and has it in view. */
  export function pick(r: number) {
    if (!rows[r] || !columns.length) return;
    sel = { r0: r, c0: 0, r1: r, c1: columns.length - 1 };
    reveal(r);
  }

  /** The cell under the pointer; column -1 is the row's number. */
  function cellAt(e: PointerEvent): { r: number; c: number } | null {
    if (!box) return null;
    const b = box.getBoundingClientRect();
    const [x, y] = [e.clientX - b.left, e.clientY - b.top - ROW];
    if (x >= box.clientWidth || e.clientY - b.top >= box.clientHeight || y < 0) return null;
    const r = Math.floor((y + box.scrollTop) / ROW);
    if (r >= rows.length) return null;
    if (x < gutter) return { r, c: -1 };
    const inside = x - gutter + box.scrollLeft;
    const c = at.findIndex((a, i) => i < columns.length && inside >= a && inside < at[i + 1]);
    return c < 0 ? null : { r, c };
  }

  let dragging = false;
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest('.head')) return;
    const p = cellAt(e);
    if (!p) return;
    const last = columns.length - 1;
    const old = e.shiftKey ? sel : null;
    if (p.c < 0) sel = { r0: old?.r0 ?? p.r, c0: 0, r1: p.r, c1: last };
    else sel = { r0: old?.r0 ?? p.r, c0: old?.c0 ?? p.c, r1: p.r, c1: p.c };
    dragging = true;
    box?.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!dragging || !sel) return;
    const p = cellAt(e);
    if (!p) return;
    const whole = sel.c0 === 0 && p.c < 0;
    sel = { ...sel, r1: p.r, c1: whole ? columns.length - 1 : Math.max(0, p.c) };
  }

  function reveal(r: number) {
    if (!box) return;
    const y = r * ROW;
    if (y < box.scrollTop) box.scrollTop = y;
    else if (y + 2 * ROW > box.scrollTop + box.clientHeight) box.scrollTop = y + 2 * ROW - box.clientHeight;
  }
  function show(r: number, c: number) {
    if (!box) return;
    reveal(r);
    if (at[c] < box.scrollLeft) box.scrollLeft = at[c];
    else if (at[c + 1] + gutter > box.scrollLeft + box.clientWidth) box.scrollLeft = Math.min(at[c], at[c + 1] + gutter - box.clientWidth);
  }

  function keys(e: KeyboardEvent) {
    const [rn, all] = [rows.length, columns.length];
    if (!rn || !all) return;
    const mod = e.metaKey || e.ctrlKey;
    if (mod && !e.altKey && e.key.toLowerCase() === 'c') {
      if (!sel) return;
      e.preventDefault();
      e.stopPropagation();
      oncopy?.(copyText(columns, rows, sel));
      return;
    }
    if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      sel = { r0: 0, c0: 0, r1: rn - 1, c1: all - 1 };
      return;
    }
    if (e.altKey) return;
    const page = Math.max(1, Math.floor((height - ROW) / ROW) - 1);
    const by: Record<string, [number, number]> = {
      ArrowUp: [mod ? -rn : -1, 0],
      ArrowDown: [mod ? rn : 1, 0],
      ArrowLeft: [0, mod ? -all : -1],
      ArrowRight: [0, mod ? all : 1],
      PageUp: [-page, 0],
      PageDown: [page, 0],
      Home: [mod ? -rn : 0, -all],
      End: [mod ? rn : 0, all],
    };
    const d = by[e.key];
    if (!d) return;
    e.preventDefault();
    const r = Math.max(0, Math.min(rn - 1, sel ? sel.r1 + d[0] : 0));
    const c = Math.max(0, Math.min(all - 1, sel ? sel.c1 + d[1] : 0));
    sel = e.shiftKey && sel ? { ...sel, r1: r, c1: c } : { r0: r, c0: c, r1: r, c1: c };
    show(r, c);
  }

  /** A column's right edge dragged. */
  function resize(e: PointerEvent, c: number) {
    e.preventDefault();
    e.stopPropagation();
    const grip = e.currentTarget as HTMLElement;
    const [x, w] = [e.clientX, widths[c]];
    grip.setPointerCapture(e.pointerId);
    sized = true;
    const go = (m: PointerEvent) => (widths = widths.map((old, i) => (i === c ? Math.max(32, w + m.clientX - x) : old)));
    grip.addEventListener('pointermove', go);
    grip.addEventListener('lostpointercapture', () => grip.removeEventListener('pointermove', go), { once: true });
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="result-grid tk-mono"
  role="grid"
  aria-label="Result"
  aria-rowcount={rows.length}
  aria-colcount={columns.length}
  tabindex="0"
  bind:this={box}
  bind:clientHeight={height}
  bind:clientWidth={width}
  onscroll={scrolled}
  onpointerdown={down}
  onpointermove={move}
  onlostpointercapture={() => (dragging = false)}
  onkeydown={keys}
  oncopy={(e) => {
    // Edit › Copy, from the menu.
    if (!sel) return;
    e.preventDefault();
    oncopy?.(copyText(columns, rows, sel));
  }}
>
  <div class="head" role="row" style:width="{gutter + at[at.length - 1]}px">
    <div class="no" style:width="{gutter}px"></div>
    {#each cSlots as slot (slot)}
      {@const c = rowAt(slot, cFrom, cn)}
      <div class="th" class:num={columns[c].numeric} role="columnheader" style:left="{gutter + at[c]}px" style:width="{widths[c]}px" title="{columns[c].name} {columns[c].typeName}{onsort ? ' · click to sort' : ''}" aria-sort={sort?.column === c ? (sort.down ? 'descending' : 'ascending') : undefined}>
        {#if onsort}
          <button type="button" class="name" onclick={() => onsort(c)}>
            <span>{columns[c].name}<i>{columns[c].typeName}</i></span>
            {#if sort?.column === c}<Icon name={sort.down ? 'moveDown' : 'moveUp'} size={11} />{/if}
          </button>
          <button type="button" class="funnel" class:on={filtered.includes(c)} aria-label="Filter {columns[c].name}" title="Filter this column" onclick={() => onfilter?.(c, gutter + at[c] - left)}><Icon name="filter" size={11} /></button>
        {:else}
          <span>{columns[c].name}<i>{columns[c].typeName}</i></span>
        {/if}
        <div class="grip" role="presentation" onpointerdown={(e) => resize(e, c)}></div>
      </div>
    {/each}
  </div>
  <div class="rows" style:width="{gutter + at[at.length - 1]}px" style:height="{rows.length * ROW}px">
    <div class="nos" style:width="{gutter}px"><pre style:top="{from * ROW - 1}px" aria-hidden="true">{numbers}</pre></div>
    {#each slots as slot (slot)}
      {@const r = rowAt(slot, from, n)}
      {@const row = rows[r]}
      <div class="tr" role="row" aria-rowindex={r + 1} style:top="{r * ROW}px" style:left="{gutter + at[cFrom]}px">
        {#each cSlots as cs (cs)}
          {@const c = rowAt(cs, cFrom, cn)}
          {@const v = row?.[c]}
          <div class="td" class:num={columns[c].numeric} class:nul={v === null} role="gridcell" style:order={c} style:width="{widths[c]}px">{v == null
              ? 'null'
              : fitText(v, widths[c] - PAD, char, measure)}</div>
        {/each}
      </div>
    {/each}
    {#if chosen}
      <div
        class="chosen"
        style:top="{chosen.top * ROW}px"
        style:height="{(chosen.bottom - chosen.top + 1) * ROW}px"
        style:left="{gutter + at[chosen.left]}px"
        style:width="{at[chosen.right + 1] - at[chosen.left]}px"
      ></div>
    {/if}
  </div>
</div>

<style>
  .result-grid {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--bg-code);
    color: var(--text-primary);
    font-family: var(--font-mono);
    font-size: 12px;
    line-height: 21px;
    user-select: none;
    -webkit-user-select: none;
  }
  .result-grid:focus-visible {
    outline-offset: -2px;
  }
  /* What the rows scroll under is solid: the window's opacity would show them through. */
  .head {
    position: sticky;
    top: 0;
    z-index: 3;
    min-width: 100%;
    height: 22px;
    background: var(--bg-sidebar-solid);
    border-bottom: 1px solid var(--border-divider);
    /* A pane can start between two pixels of the screen: the rows showed in the one above the names. */
    box-shadow: 0 -1px 0 var(--bg-sidebar-solid);
    font-family: var(--font-system);
    font-size: 11px;
    font-weight: 600;
  }
  .th {
    position: absolute;
    top: 0;
    height: 21px;
    padding: 0 12px;
    border-right: 1px solid var(--border-divider);
    white-space: nowrap;
    overflow: hidden;
  }
  .th span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    width: calc(100% + 24px);
    height: 100%;
    margin: 0 -12px;
    padding: 0 12px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .num .name {
    flex-direction: row-reverse;
  }
  .name span {
    min-width: 0;
  }
  .name :global(svg) {
    flex: none;
  }
  .name:focus-visible,
  .funnel:focus-visible {
    outline-offset: -2px;
  }
  /* Over the end of the name, so a column needs no more room for it. */
  .funnel {
    position: absolute;
    top: 2px;
    right: 6px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 17px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: var(--bg-sidebar-solid);
    color: var(--text-secondary);
    opacity: 0;
  }
  .th:hover .funnel,
  .funnel:focus-visible,
  .funnel.on {
    opacity: 1;
  }
  .funnel:hover {
    color: var(--text-primary);
  }
  .funnel.on {
    color: var(--accent-line);
  }
  .th i {
    margin-left: 6px;
    font-style: normal;
    font-weight: 400;
    color: var(--text-tertiary);
  }
  .rows {
    position: relative;
    min-width: 100%;
  }
  /* Scrolling costs what changes, and WebKit counts layers (fitText): a row is one, its cells are
     none. No position, overflow or opacity on a cell. */
  .tr {
    position: absolute;
    display: flex;
    height: 22px;
    border-bottom: 1px solid var(--border-divider);
  }
  .td {
    flex: none;
    height: 21px;
    padding: 0 12px;
    border-right: 1px solid var(--border-divider);
    white-space: pre;
  }
  .num {
    text-align: right;
  }
  .nul {
    color: var(--text-tertiary);
    font-style: italic;
  }
  .grip {
    position: absolute;
    top: 0;
    right: 0;
    width: 7px;
    height: 100%;
    cursor: col-resize;
  }
  /* One strip for every row's number, over the cells that scroll under it. */
  .nos,
  .head .no {
    position: sticky;
    left: 0;
    z-index: 2;
    background: var(--bg-sidebar-solid);
    border-right: 1px solid var(--border-divider);
  }
  .nos {
    height: 100%;
  }
  .nos pre {
    position: absolute;
    right: 0;
    margin: 0;
    padding: 0 8px;
    font: inherit;
    line-height: 22px;
    text-align: right;
    color: var(--text-tertiary);
  }
  .head .no {
    height: 21px;
  }
  .chosen {
    position: absolute;
    z-index: 1;
    pointer-events: none;
    background: color-mix(in srgb, var(--accent) 24%, transparent);
    box-shadow: inset 0 0 0 1px var(--accent-line);
  }
</style>
