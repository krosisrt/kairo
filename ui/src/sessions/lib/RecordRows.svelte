<script lang="ts">
  /**
   * A result's rows, and beside them the one selected, read as a record (OCU-105, proposal A): a column
   * under the other, long text and JSON in full. It follows the selection, and steps through the rows.
   */
  import { untrack } from 'svelte';
  import type { DbObject } from './browse';
  import Icon from './Icon.svelte';
  import { leadsTo, shownValue, type Facts } from './record';
  import ResultGrid from './ResultGrid.svelte';
  import type { Column, Value } from './resultGrid';

  let {
    columns,
    rows,
    first = 0,
    record,
    facts = null,
    oncopy,
    onclose,
    onfollow,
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
  } = $props();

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

<div class="record-rows" bind:this={box}>
  <ResultGrid bind:this={grid} {columns} {rows} {first} {oncopy} oncurrent={(r) => (current = r)} />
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

<style>
  .record-rows {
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
