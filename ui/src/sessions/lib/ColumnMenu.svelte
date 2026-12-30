<script lang="ts">
  /**
   * One column's order and filter (OCU-131), as the filter of a CSV file's table (components/TableView.svelte).
   * Here each change is a question to the database, so a filter is asked for with Apply, not at every key.
   */
  import { onMount, untrack } from 'svelte';
  import { asDbError, errorText } from './databases';
  import Icon from './Icon.svelte';
  import type { Column } from './resultGrid';
  import { isEmpty, isTicked, kindOf, tick, valueText, type ColumnFilter, type Listed } from './shape';

  let {
    column,
    at,
    filter,
    sort,
    left,
    values,
    quick,
    onsort,
    onapply,
    onclose,
    onstop,
  }: {
    column: Column;
    /** Its place among the columns. */
    at: number;
    filter: ColumnFilter | undefined;
    /** Null: it cannot be sorted by. */
    sort: 'up' | 'down' | 'not' | null;
    left: number;
    values: () => Promise<Listed>;
    /** Its values are soon counted: they are asked for at once. */
    quick: boolean;
    onsort: (down: boolean) => void;
    onapply: (f: ColumnFilter) => void;
    onclose: () => void;
    /** Closed while its values are counted: they are not wanted any more. */
    onstop: () => void;
  } = $props();

  // It is made anew for each column.
  const kind = untrack(() => kindOf(column));
  const none = untrack((): ColumnFilter => ({ column: at, kind }));
  let draft = $state.raw<ColumnFilter>(untrack(() => ({ ...none, ...filter })));
  let list = $state.raw<Listed | null>(null);
  let trouble = $state('');
  let asking = $state(false);
  let gone = false;
  let box: HTMLDivElement;

  async function load() {
    if (asking) return;
    [asking, trouble] = [true, ''];
    try {
      const got = await values();
      if (!gone) list = got;
    } catch (e) {
      const error = asDbError(e);
      trouble = error.kind === 'stopped' ? 'Stopped.' : errorText(error);
    }
    asking = false;
  }
  onMount(() => {
    box.querySelector<HTMLElement>('.field')?.focus();
    if (quick) void load();
    return () => {
      gone = true;
      if (asking) onstop();
    };
  });

  const shown = $derived.by(() => {
    const has = draft.has?.toLowerCase();
    return list?.values.filter(([v]) => !has || (v ?? '').toLowerCase().includes(has)) ?? [];
  });
  const most = $derived(Math.max(1, ...(list?.values.map(([, n]) => n) ?? [])));
  const words = $derived(kind === 'date' ? ['Oldest', 'Newest'] : kind === 'number' || column.numeric ? ['Lowest', 'Highest'] : ['A to Z', 'Z to A']);
  const ranged = $derived(kind !== 'text' || column.numeric);
  const set = (part: 'has' | 'from' | 'to', v: string) => (draft = { ...draft, [part]: v || undefined });
  const only = (v: ColumnFilter['only']) => {
    const { only: _, not: __, ...rest } = draft;
    draft = v ? { ...rest, only: v } : rest;
  };
</script>

<svelte:window
  onpointerdown={(e) => {
    const t = e.target as Element;
    if (!box.contains(t) && !t.closest?.('.funnel')) onclose();
  }}
/>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="column-menu tk-popover"
  role="dialog"
  aria-label="Filter {column.name}"
  tabindex="-1"
  bind:this={box}
  style:left="{left}px"
  onkeydown={(e) => {
    if (e.isComposing) return;
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement) onapply(draft);
    else if (e.key !== 'Escape') return;
    else onclose();
    e.preventDefault();
    e.stopPropagation();
  }}
>
  {#if sort}
    <div class="pair">
      <button class="tk-btn" class:tk-on={sort === 'up'} aria-pressed={sort === 'up'} onclick={() => onsort(false)}><Icon name="moveUp" size={11} /> {words[0]}</button>
      <button class="tk-btn" class:tk-on={sort === 'down'} aria-pressed={sort === 'down'} onclick={() => onsort(true)}><Icon name="moveDown" size={11} /> {words[1]}</button>
    </div>
  {/if}
  {#if ranged}
    <div class="pair">
      <input class="field" type="text" aria-label="From" placeholder={kind === 'date' ? '2026-01-31' : 'From'} spellcheck="false" value={draft.from ?? ''} oninput={(e) => set('from', e.currentTarget.value)} />
      <span>to</span>
      <input class="field" type="text" aria-label="To" placeholder={kind === 'date' ? '2026-12-31' : 'To'} spellcheck="false" value={draft.to ?? ''} oninput={(e) => set('to', e.currentTarget.value)} />
    </div>
  {:else}
    <input class="field" type="text" aria-label="Contains" placeholder="Contains…" spellcheck="false" value={draft.has ?? ''} oninput={(e) => set('has', e.currentTarget.value)} />
  {/if}
  {#if list}
    <div class="all">
      <button class="link" onclick={() => only(undefined)}>All</button>
      <button class="link" onclick={() => only([])}>None</button>
      <span class="space"></span>
      {list.more ? `the ${list.values.length} most frequent` : `${list.values.length} ${list.values.length === 1 ? 'value' : 'values'}`}
    </div>
    <div class="values tk-scroll">
      {#each shown as [v, n] (v === null ? 'null' : `=${v}`)}
        <label class="value">
          <input type="checkbox" checked={isTicked(draft, v)} onchange={(e) => (draft = tick(draft, v, e.currentTarget.checked, list?.more ? null : (list?.values.map(([x]) => x) ?? null)))} />
          <span class="text" class:dim={!v}>{valueText(v)}</span>
          <span class="bar"><i style:width="{(n / most) * 100}%"></i></span>
          <span class="count">{n.toLocaleString('en-US')}</span>
        </label>
      {/each}
    </div>
  {:else if asking}
    <p role="status">Counting its values…</p>
  {:else}
    {#if trouble}<p class="wrong" role="alert">{trouble}</p>{/if}
    <button class="tk-btn" title="Reads all the rows: in a large table this can take a while" onclick={() => void load()}>List Its Values</button>
  {/if}
  <div class="pair foot">
    <button class="tk-btn" disabled={!filter && isEmpty(draft)} onclick={() => (filter ? onapply(none) : onclose())}>Clear Filter</button>
    <button class="tk-btn tk-primary" onclick={() => onapply(draft)}>Apply</button>
  </div>
</div>

<style>
  .column-menu {
    position: absolute;
    top: 24px;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 7px;
    box-sizing: border-box;
    width: 264px;
    max-height: calc(100% - 30px);
    min-height: 0;
    padding: 8px;
    font-size: 12px;
    outline: none;
  }
  .pair {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }
  .pair .tk-btn {
    display: inline-flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .field {
    box-sizing: border-box;
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 7px;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: var(--bg-app);
    color: var(--text-primary);
    font: inherit;
  }
  .column-menu > .field {
    flex: none;
  }
  .all {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    color: var(--text-secondary);
    font-size: 11px;
  }
  .space {
    flex: 1;
  }
  .link {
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
  .values {
    flex: 0 1 auto;
    min-height: 44px;
    max-height: 220px;
    overflow: hidden auto;
  }
  .value {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 22px;
    padding: 0 4px;
    border-radius: 5px;
  }
  .value:hover {
    background: var(--bg-item-hover);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dim {
    color: var(--text-tertiary);
    font-style: italic;
  }
  .bar {
    width: 44px;
    height: 4px;
    overflow: hidden;
    border-radius: 2px;
    background: var(--border-divider);
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    opacity: 0.6;
  }
  .count {
    min-width: 26px;
    color: var(--text-secondary);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  p {
    margin: 0;
    color: var(--text-secondary);
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  .wrong {
    color: var(--danger);
  }
</style>
