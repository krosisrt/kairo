<script lang="ts">
  /**
   * A result's rows, and beside them the one selected, read as a record (OCU-105, proposal A): a column
   * under the other, long text and JSON in full. It follows the selection, and steps through the rows.
   */
  import { tick, untrack } from 'svelte';
  import type { DbObject } from './browse';
  import ColumnMenu from './ColumnMenu.svelte';
  import Icon from './Icon.svelte';
  import { leadsTo, shownValue, type Facts } from './record';
  import ResultGrid from './ResultGrid.svelte';
  import type { Column, Value } from './resultGrid';
  import { AS_IT_CAME, canSort, filterWords, nextSort, withFilter, type Listed, type Shaped } from './shape';

  let {
    columns,
    rows,
    first = 0,
    record,
    facts = null,
    oncopy,
    onclose,
    onfollow,
    shaped = AS_IT_CAME,
    onshape,
    values,
    onstop,
    quick = false,
    dialect = null,
    trouble = '',
  }: {
    columns: Column[];
    rows: Value[][];
    first?: number;
    /** The record is shown. */
    record: boolean;
    /** What is known of the table these are the rows of. */
    facts?: Facts | null;
    oncopy: (text: string) => void;
    onclose: () => void;
    /** The row a foreign key points to: its table, and the condition that finds it. */
    onfollow?: (to: DbObject, filter: string) => void;
    /** How the rows are sorted and filtered by their columns. */
    shaped?: Shaped;
    /** Asks the database for them another way; none: these cannot be. */
    onshape?: (next: Shaped) => void;
    /** A column's values. */
    values?: (column: number) => Promise<Listed>;
    onstop?: () => void;
    /** They are soon counted. */
    quick?: boolean;
    dialect?: string | null;
    /** Why the last change to it was not made. */
    trouble?: string;
  } = $props();

  let menu = $state.raw<{ column: number; left: number } | null>(null);
  let pane: HTMLElement;
  // Other rows, or none may be asked for: what it was opened for is gone.
  $effect(() => {
    void [columns, rows];
    untrack(() => (menu = null));
  });
  function change(next: Shaped) {
    if (menu) close();
    onshape?.(next);
  }
  function close() {
    menu = null;
    pane.querySelector<HTMLElement>('.result-grid')?.focus({ preventScroll: true });
  }
  const sortOf = (c: number) => (!canSort(columns[c], dialect) ? null : shaped.sort?.column !== c ? 'not' : shaped.sort.down ? 'down' : 'up');
  async function open(column: number, left: number) {
    const again = menu?.column === column;
    menu = null;
    if (again || !onshape) return;
    await tick();
    menu = { column, left: Math.max(4, Math.min(left, (box?.clientWidth ?? 900) - 268)) };
  }

  let grid: ResultGrid | undefined = $state();
  let current = $state<number | null>(null);
  const at = $derived(Math.max(0, Math.min(current ?? 0, rows.length - 1)));
  const row = $derived(rows[at] as Value[] | undefined);
  // Nothing selected: the first, so that the rows say which one is read.
  $effect(() => {
    if (record && current === null && rows.length) untrack(() => grid?.pick(0));
  });
  const fields = $derived.by(() => {
    if (!record || !row) return [];
    return columns.map((c, i) => {
      const v = row[i] ?? null;
      const link = facts?.links.find((l) => l.columns.includes(c.name));
      const filter = link ? leadsTo(link, columns, row, facts?.escapes) : null;
      return { c, v, shown: v === null ? null : shownValue(v), key: !!facts?.key.has(c.name), foreign: !!link, to: link && filter ? { object: link.to, filter } : null };
    });
  });

  const WIDTH = 'skein.sqlRecordWidth';
  let width = $state(readWidth());
  function readWidth(): number {
    try {
      return Number(localStorage.getItem(WIDTH)) || 340;
    } catch {
      return 340;
    }
  }
  let box: HTMLElement;
  function widen(w: number, keep = false) {
    width = Math.round(Math.max(200, Math.min(w, (box?.clientWidth ?? 900) * 0.7)));
    if (!keep) return;
    try {
      localStorage.setItem(WIDTH, String(width));
    } catch {
      /* a convenience only */
    }
  }
  function drag(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    const grip = e.currentTarget as HTMLElement;
    const [x, w] = [e.clientX, width];
    grip.setPointerCapture(e.pointerId);
    const go = (m: PointerEvent) => widen(w + x - m.clientX);
    grip.addEventListener('pointermove', go);
    grip.addEventListener(
      'lostpointercapture',
      () => {
        grip.removeEventListener('pointermove', go);
        widen(width, true);
      },
      { once: true },
    );
  }
</script>

<div class="shaped" bind:this={pane}>
{#if shaped.filters.length}
  <div class="chips" role="group" aria-label="Filters">
    {#each shaped.filters as f (f.column)}
      {@const name = columns[f.column]?.name ?? ''}
      <span class="chip" title={filterWords(f)}>
        <button type="button" class="words" disabled={!onshape} onclick={() => void open(f.column, 4)}><b>{name}</b> {filterWords(f)}</button>
        <button type="button" class="off" aria-label="Clear the filter on {name}" disabled={!onshape} onclick={() => change(withFilter(shaped, { column: f.column, kind: f.kind }))}><Icon name="close" size={11} /></button>
      </span>
    {/each}
    {#if shaped.filters.length > 1}<button type="button" class="link" disabled={!onshape} onclick={() => change({ ...shaped, filters: [] })}>Clear all</button>{/if}
  </div>
{/if}
{#if trouble}<p class="trouble tk-sel" role="alert">{trouble}</p>{/if}
<div class="record-rows" bind:this={box}>
  <ResultGrid
    bind:this={grid}
    {columns}
    {rows}
    {first}
    {oncopy}
    oncurrent={(r) => (current = r)}
    sort={shaped.sort}
    filtered={shaped.filters.map((f) => f.column)}
    onsort={onshape && ((c) => canSort(columns[c], dialect) && change({ ...shaped, sort: nextSort(shaped.sort, c) }))}
    onfilter={(c, left) => void open(c, left)}
  />
  {#if menu && values && columns[menu.column]}
    {@const c = menu.column}
    <ColumnMenu
      column={columns[c]}
      at={c}
      filter={shaped.filters.find((f) => f.column === c)}
      sort={sortOf(c)}
      left={menu.left}
      values={() => values(c)}
      {quick}
      onsort={(down) => change({ ...shaped, sort: { column: c, down } })}
      onapply={(f) => change(withFilter(shaped, f))}
      onclose={close}
      onstop={() => onstop?.()}
    />
  {/if}
  {#if record}
    <aside class="record" aria-label="Record" style:width="{width}px">
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="edge"
        role="separator"
        aria-orientation="vertical"
        aria-label="The record's width"
        aria-valuenow={width}
        tabindex="0"
        onpointerdown={drag}
        ondblclick={() => widen(340, true)}
        onkeydown={(e) => {
          if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
          e.preventDefault();
          widen(width + (e.key === 'ArrowLeft' ? 20 : -20), true);
        }}
      ></div>
      <div class="head">
        <span class="title">{row ? `Row ${(first + at + 1).toLocaleString('en-US')}` : 'No row'}</span>
        <button class="tk-icon-btn tk-small" aria-label="The row before" title="The row before" disabled={!row || at === 0} onclick={() => grid?.pick(at - 1)}><Icon name="up" size={12} /></button>
        <button class="tk-icon-btn tk-small" aria-label="The next row" title="The next row" disabled={!row || at >= rows.length - 1} onclick={() => grid?.pick(at + 1)}><Icon name="down" size={12} /></button>
        <button class="tk-icon-btn tk-small" aria-label="Close the record" title="Close the record" onclick={onclose}><Icon name="close" size={12} /></button>
      </div>
      <dl class="fields tk-scroll">
        {#each fields as f, i (i)}
          <div class="field">
            <dt>
              <b>{f.c.name}</b><span>{f.c.typeName}</span>
              {#if f.key}<i title="In the primary key">PK</i>{/if}
              {#if f.foreign}<i title="In a foreign key">FK</i>{/if}
              <span class="space"></span>
              {#if f.to && onfollow}
                {@const to = f.to}
                <button class="link" title="Show the row it points to, in {to.object.schema}.{to.object.name}" onclick={() => onfollow(to.object, to.filter)}>{to.object.name}<Icon name="follow" size={11} /></button>
              {/if}
              {#if f.v !== null}{@const v = f.v}<button class="link copy" aria-label="Copy {f.c.name}" onclick={() => oncopy(v)}>Copy</button>{/if}
            </dt>
            <dd class="tk-sel" class:nul={!f.shown}>{f.shown ? f.shown.text : 'null'}</dd>
            {#if f.shown?.left}<p>{f.shown.left.toLocaleString('en-US')} more characters: Copy takes all.</p>{/if}
          </div>
        {/each}
      </dl>
    </aside>
  {/if}
</div>
</div>

<style>
  .shaped {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .chips {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border-divider);
    background: var(--bg-bar);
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
  .chip button {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
  }
  .words {
    min-width: 0;
    padding: 0 2px 0 9px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .off {
    display: inline-flex;
    align-items: center;
    padding: 0 6px 0 3px;
  }
  .trouble {
    flex: none;
    margin: 0;
    padding: 4px 10px;
    border-bottom: 1px solid var(--border-divider);
    color: var(--danger);
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  .record-rows {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .record {
    position: relative;
    display: flex;
    flex: none;
    flex-direction: column;
    max-width: 70%;
    border-left: 1px solid var(--border-divider);
    background: var(--bg-code);
    font-size: 12px;
  }
  .edge {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -4px;
    z-index: 4;
    width: 7px;
    cursor: col-resize;
    touch-action: none;
  }
  .edge:hover,
  .edge:focus-visible {
    background: linear-gradient(to right, transparent 3px, var(--accent-line) 3px 5px, transparent 5px);
    outline: none;
  }
  /* In line with the names over the rows. */
  .head {
    display: flex;
    flex: none;
    align-items: center;
    height: 22px;
    padding: 0 2px 0 12px;
    border-bottom: 1px solid var(--border-divider);
    background: var(--bg-sidebar-solid);
  }
  .head .tk-icon-btn {
    height: 20px;
  }
  .title {
    flex: 1;
    overflow: hidden;
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fields {
    flex: 1;
    min-height: 0;
    margin: 0;
    overflow: hidden auto;
  }
  .field {
    padding: 5px 12px 6px;
    border-bottom: 1px solid var(--border-divider);
  }
  dt {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 16px;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  dt b {
    overflow: hidden;
    color: var(--text-secondary);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  dt > span {
    white-space: nowrap;
  }
  dt i {
    padding: 0 3px;
    border: 1px solid var(--border-subtle);
    border-radius: 3px;
    color: var(--text-secondary);
    font-size: 9px;
    font-style: normal;
    line-height: 12px;
  }
  .space {
    flex: 1;
  }
  .link {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-line);
    font: inherit;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .copy {
    opacity: 0;
  }
  .field:hover .copy,
  .copy:focus-visible {
    opacity: 1;
  }
  dd {
    margin: 2px 0 0;
    font-family: var(--font-mono);
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  dd.nul {
    color: var(--text-tertiary);
    font-style: italic;
  }
  .field p {
    margin: 2px 0 0;
    color: var(--text-secondary);
    font-size: 11px;
  }
</style>
