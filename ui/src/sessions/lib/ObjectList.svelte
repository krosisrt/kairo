<script lang="ts">
  /**
   * What a database holds (SKEIN-68, P4; mockup docs/mockups/Postgres.html): its schemas, and the
   * tables and views of those that are open. A schema is read when it is opened, and only the rows
   * in view are on the page, so thousands of tables cost no more than ten. The search asks the
   * database, in every schema.
   */
  import { onDestroy, untrack } from 'svelte';
  import { isView, listRows, objectText, roughly, stepRow, type DbObject, type ListRow, type Objects, type Opened, type Schema } from './browse';
  import { asDbError, errorText } from './databases';
  import Icon from './Icon.svelte';
  import { ROW, rowAt, rowWindow } from './resultGrid';

  let {
    ask,
    session,
    busy,
    current,
    open = $bindable(null),
    onopen,
    onrefresh,
  }: {
    /** A question to the tab's connection. */
    ask: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    /** Another number for each connection; 0: none yet. */
    session: number;
    /** A statement is running: a question waits for its end. */
    busy: boolean;
    /** The table shown beside it. */
    current: DbObject | null;
    /** The schemas that are open, kept by the tab while the list is hidden; null: not read yet. */
    open?: string[] | null;
    onopen: (o: DbObject) => void;
    onrefresh: () => void;
  } = $props();

  let schemas = $state.raw<Schema[]>([]);
  let opened = $state.raw<Record<string, Opened>>({});
  let trouble = $state('');
  let loading = $state(false);
  let typed = $state('');
  let found = $state.raw<Objects | null>(null);
  let at = $state(-1);

  const rows = $derived(listRows(schemas, opened, found));

  /** Which reading an answer is of: a refresh or a new connection makes the others old. */
  let reading = 0;
  async function load() {
    const mine = ++reading;
    loading = true;
    trouble = '';
    try {
      const all = await ask<Schema[]>('db_schemas');
      if (mine !== reading) return;
      schemas = all;
      const show = all.filter((s) => (open ? open.includes(s.name) : s.first));
      open = show.map((s) => s.name);
      opened = Object.fromEntries(show.map((s) => [s.name, { shown: true, objects: opened[s.name]?.objects ?? null, error: null }]));
      await Promise.all(show.map((s) => read(s.name, mine)));
      if (typed.trim() && mine === reading) await search();
    } catch (e) {
      if (mine === reading) trouble = errorText(asDbError(e));
    } finally {
      if (mine === reading) loading = false;
    }
  }
  async function read(schema: string, mine: number) {
    let next: Opened;
    try {
      next = { shown: true, objects: await ask<Objects>('db_objects', { schema }), error: null };
    } catch (e) {
      next = { shown: true, objects: null, error: errorText(asDbError(e)) };
    }
    // It may have been shut meanwhile.
    if (mine === reading) opened = { ...opened, [schema]: { ...next, shown: opened[schema]?.shown ?? true } };
  }
  $effect(() => {
    if (session) untrack(() => void load());
  });

  function toggle(name: string, shown = !opened[name]?.shown) {
    const was = opened[name];
    if (!!was?.shown === shown) return;
    opened = { ...opened, [name]: { objects: was?.objects ?? null, error: null, shown } };
    open = Object.keys(opened).filter((n) => opened[n].shown);
    if (shown && !was?.objects) void read(name, reading);
  }

  // ----- The search -----

  let wait: ReturnType<typeof setTimeout> | undefined;
  let asked = 0;
  function look() {
    clearTimeout(wait);
    at = -1;
    if (!typed.trim()) {
      asked++;
      found = null;
    } else wait = setTimeout(() => void search(), 150);
  }
  async function search() {
    const mine = ++asked;
    try {
      const f = await ask<Objects>('db_find', { text: typed });
      if (mine === asked) [found, trouble] = [f, ''];
    } catch (e) {
      if (mine === asked) trouble = errorText(asDbError(e));
    }
  }
  onDestroy(() => {
    clearTimeout(wait);
    reading++;
    asked++;
  });

  // ----- The rows on the page -----

  let box: HTMLElement;
  let top = $state(0);
  let height = $state(0);
  const win = $derived(rowWindow(top, height, rows.length));
  const slots = $derived(Array.from({ length: win.n }, (_, i) => i));

  function show(i: number) {
    at = i;
    const y = i * ROW;
    if (y < box.scrollTop) box.scrollTop = y;
    else if (y + ROW > box.scrollTop + box.clientHeight) box.scrollTop = y + ROW - box.clientHeight;
  }
  function choose(r: ListRow | undefined) {
    if (r?.kind === 'schema') toggle(r.schema.name);
    else if (r?.kind === 'object') onopen(r.object);
  }
  function keys(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const inField = e.target instanceof HTMLInputElement;
    const r = rows[at];
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const by = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page, Home: -rows.length, End: rows.length }[e.key];
    if (by !== undefined && !(inField && (e.key === 'Home' || e.key === 'End'))) {
      const to = stepRow(rows, at < 0 && by > 0 ? -1 : at, by);
      if (to >= 0) show(to);
    } else if (e.key === 'Enter' && !e.isComposing) choose(r ?? (inField ? rows[stepRow(rows, -1, 1)] : undefined));
    else if (e.key === 'Escape' && typed) {
      typed = '';
      look();
    } else if (!inField && r && (e.key === 'ArrowRight' || e.key === 'ArrowLeft')) {
      if (r.kind === 'schema') toggle(r.schema.name, e.key === 'ArrowRight');
      else if (e.key === 'ArrowLeft') {
        for (let i = at; i >= 0; i--)
          if (rows[i].kind === 'schema') {
            show(i);
            break;
          }
      }
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
  const isCurrent = (o: DbObject) => current?.name === o.name && current.schema === o.schema;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="objects" onkeydown={keys}>
  <div class="find">
    <input bind:value={typed} oninput={look} placeholder="Find a table…" aria-label="Find a table or view" title="In every schema; sales.ord looks in the schemas that hold “sales”" spellcheck="false" autocomplete="off" />
    <button class="tk-icon-btn tk-small" aria-label="Read the list again" title="Read the list again" disabled={!session || loading} onclick={() => (onrefresh(), void load())}><Icon name="refresh" size={12} /></button>
  </div>
  {#if trouble}<p class="say wrong tk-sel" role="alert">{trouble}</p>{/if}
  {#if busy && (loading || rows.some((r) => r.kind === 'say' && r.text === 'Reading…'))}<p class="say">Waiting for the statement that is running.</p>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="list tk-scroll"
    role="tree"
    aria-label="Tables and views"
    tabindex="0"
    bind:this={box}
    bind:clientHeight={height}
    onscroll={() => (top = box.scrollTop)}
  >
    <div class="all" style:height="{rows.length * ROW}px">
      {#each slots as slot (slot)}
        {@const i = rowAt(slot, win.from, win.n)}
        {@const r = rows[i]}
        {#if r?.kind === 'schema'}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div class="row schema" class:at={i === at} role="treeitem" aria-expanded={r.shown} aria-selected="false" aria-level="1" tabindex="-1" style:top="{i * ROW}px" title={r.schema.name} onclick={() => ((at = i), choose(r))}>
            <span class="tk-chev" class:tk-open={r.shown}>›</span><span class="name">{r.schema.name}</span>
          </div>
        {:else if r?.kind === 'object'}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div class="row object" class:far={r.far} class:at={i === at} class:on={isCurrent(r.object)} role="treeitem" aria-selected={isCurrent(r.object)} aria-level="2" tabindex="-1" style:top="{i * ROW}px" title={objectText(r.object)} onclick={() => ((at = i), choose(r))}>
            <Icon name={isView(r.object.kind) ? 'view' : 'table'} size={13} />
            <span class="name">{r.object.name}</span>
            <small>{r.far ? r.object.schema : r.object.rows !== null ? roughly(r.object.rows) : isView(r.object.kind) ? 'view' : ''}</small>
          </div>
        {:else if r}
          <div class="row note" class:wrong={r.wrong} style:top="{i * ROW}px" title={r.text}><span class="name">{r.text}</span></div>
        {/if}
      {/each}
    </div>
  </div>
</div>

<style>
  .objects {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg-sidebar);
  }
  .find {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    padding: 4px 4px 4px 6px;
  }
  .find input {
    box-sizing: border-box;
    flex: 1;
    min-width: 0;
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: var(--bg-app);
    color: var(--text-primary);
    font: inherit;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow: hidden auto;
  }
  .list:focus-visible {
    outline-offset: -2px;
  }
  .all {
    position: relative;
  }
  .row {
    position: absolute;
    right: 2px;
    left: 4px;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 6px;
    border-radius: 4px;
    white-space: nowrap;
  }
  .object {
    padding-left: 20px;
  }
  .far {
    padding-left: 6px;
  }
  .schema {
    color: var(--text-secondary);
    font-weight: 600;
  }
  .row :global(svg) {
    flex: none;
    color: var(--text-tertiary);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row small {
    flex: none;
    max-width: 45%;
    margin-left: auto;
    overflow: hidden;
    color: var(--text-tertiary);
    font-size: 11px;
    text-overflow: ellipsis;
  }
  .schema:hover,
  .object:hover {
    background: var(--bg-item-hover);
    color: var(--text-primary);
  }
  /* Where the arrow keys are, from the field too. */
  .objects:focus-within .at {
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }
  .on,
  .on:hover {
    background: var(--bg-item-sel);
    color: var(--text-selected);
  }
  .on small,
  .on :global(svg) {
    color: inherit;
  }
  .note,
  .say {
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .note {
    padding-left: 20px;
  }
  .say {
    flex: none;
    margin: 0;
    padding: 2px 10px 6px;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .wrong {
    color: var(--danger);
  }
</style>
