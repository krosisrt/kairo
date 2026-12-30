<script lang="ts">
  /**
   * One table or view (SKEIN-68, P4; mockup docs/mockups/Postgres.html): its rows, a page at a
   * time in the order of its key, with a filter in SQL; and its structure. It only reads,
   * and what it reads is not in the history: the user wrote no statement.
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import { isView, kindText, objectText, pageText, type DbObject, type Named, type Page, type Start, type Structure } from './browse';
  import { asDbError, errorText, leftOut, took, type DbError } from './databases';
  import Icon from './Icon.svelte';
  import { factsOf, type Facts, type Keys } from './record';
  import RecordRows from './RecordRows.svelte';
  import { AS_IT_CAME, listed, toCount, toShape, type Listed, type Shaped } from './shape';

  let {
    object,
    view,
    shown,
    ask,
    busy,
    connected,
    copy,
    onwords,
    onreading,
    hasRows = $bindable(false),
    record,
    onrecord,
    onfollow,
    dialect,
  }: {
    object: DbObject;
    view: 'rows' | 'structure';
    /** Its relations take its place otherwise: nothing is read until it is back. */
    shown: boolean;
    ask: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    /** A statement of the editor is running, or its change waits: this waits for its end. */
    busy: boolean;
    connected: boolean;
    copy: (text: string) => void;
    /** What is shown, for the status bar. */
    onwords: (words: string | null) => void;
    /** Rows are being read: the connection is taken. */
    onreading: (reading: boolean) => void;
    /** There is a row to be shown as a record. */
    hasRows?: boolean;
    /** The selected row is shown as a record too; `onrecord`: it was closed. */
    record: boolean;
    onrecord: () => void;
    /** A foreign key was followed. */
    onfollow: (to: DbObject, filter: string) => void;
    dialect: string | null;
  } = $props();

  let filter = $state('');
  /** The filter the rows are of. */
  let applied = $state('');
  let lastFirst = $state(false);
  /** The order and the filters the rows are in, by their columns; and why another was not taken. */
  let shaped = $state.raw<Shaped>(AS_IT_CAME);
  let refused = $state('');
  /** The table's columns, kept when a mistake in the filter takes the rows away. */
  let columns = $state.raw<Page['rows']['columns']>([]);
  let page = $state.raw<Page | null>(null);
  /** Where each page up to this one began, and the rows before it. */
  let trail = $state.raw<{ start: Start; first: number }[]>([]);
  let failure = $state.raw<DbError | null>(null);
  let reading = $state.raw<{ id: number; since: number; stopping: boolean; /** Only a column's values: the rows stay. */ values?: boolean } | null>(null);
  let now = $state(0);
  let field: HTMLInputElement | undefined = $state();
  let grid: HTMLElement | undefined = $state();
  const slow = $derived(!!reading && !reading.values && now - reading.since >= 300);
  const here = $derived(trail[trail.length - 1]);
  const cut = $derived(page?.rows.cut ? leftOut({ ...page.rows, more: false }) : null);

  $effect(() => {
    if (!reading) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });

  /** The table each view was last read for. */
  let rowsOf: DbObject | null = null;
  let structureOf: DbObject | null = null;

  let turn = 0;
  /** `want`: another order or other filters by column. When the database refuses them, all stays as it was. */
  async function read(next: { start: Start; first: number }[], want?: Shaped) {
    // Another choice while one is read: the old one is stopped, not waited for.
    const mine = ++turn;
    if (reading) await stop();
    if (mine !== turn) return;
    reading = { id: mine, since: Date.now(), stopping: false };
    onreading(true);
    refused = '';
    const as = want ?? shaped;
    const asked = { schema: object.schema, name: object.name, filter: want ? applied : filter, start: next[next.length - 1].start, lastFirst, shape: toShape(columns, as) };
    try {
      const p = await ask<Page>('db_page', { ask: asked });
      if (mine !== turn) return;
      [page, trail, applied, failure, shaped, columns] = [p, next, asked.filter, null, as, p.rows.columns];
    } catch (e) {
      if (mine !== turn) return;
      const error = asDbError(e);
      // The rows on screen stay when the connection goes: the tab says so above.
      if (error.kind !== 'ended' && want && page) refused = error.kind === 'stopped' ? '' : `Not done: ${errorText(error)}`;
      else if (error.kind !== 'ended') [failure, page] = [error, null];
      // Nothing was read yet: it is, once there is a connection again.
      else if (!page) rowsOf = null;
    } finally {
      if (reading?.id === mine) reading = null;
      if (mine === turn) onreading(false);
    }
  }
  const start = (want?: Shaped) => read([{ start: 'first', first: 0 }], want);
  async function values(column: number): Promise<Listed> {
    if (reading) throw { kind: 'other', message: 'The rows are still being read.' } satisfies DbError;
    const mine = ++turn;
    reading = { id: mine, since: Date.now(), stopping: false, values: true };
    onreading(true);
    try {
      const p = await ask<Page>('db_page', { ask: { schema: object.schema, name: object.name, filter: applied, start: 'first', lastFirst, shape: toCount(columns, shaped, column) } });
      return listed(p.rows.rows, p.rows.more);
    } finally {
      if (reading?.id === mine) reading = null;
      if (mine === turn) onreading(false);
    }
  }
  const later = () => page?.next && here && void read([...trail, { start: page.next, first: here.first + page.rows.rows.length }]);
  const earlier = () => trail.length > 1 && void read(trail.slice(0, -1));

  export async function stop() {
    if (!reading || reading.stopping) return;
    reading = { ...reading, stopping: true };
    await ask('db_stop').catch(() => {});
  }
  /** The rows as they are shown, for an export. */
  export function shownRows(): Record<string, unknown> {
    return { schema: object.schema, name: object.name, filter: applied, start: 'first', lastFirst, shape: toShape(columns, shaped) };
  }
  export function focus() {
    if (view === 'rows') (grid?.querySelector<HTMLElement>('.result-grid') ?? field)?.focus();
  }

  /** Counting a column's values reads every row: without being asked only where that is soon done. All of a
   *  table on one page is; else PostgreSQL has an estimate. */
  const isSmall = $derived(!!page && page.rows.elapsedMs < 1000 && ((trail.length === 1 && !page.next && !shaped.filters.length && !applied.trim()) || (object.rows !== null && object.rows >= 0 && object.rows <= 100_000)));

  /** For the moment between two tables: the record still reads its rows when the page is gone. */
  const NONE: never[] = [];

  // ----- The record: the table's keys, asked for once it is shown -----

  let facts = $state.raw<{ of: DbObject; are: Facts | null } | null>(null);
  $effect(() => {
    const o = object;
    if (!record || view !== 'rows' || !shown || busy || !connected || !page || reading || facts?.of === o) return;
    facts = { of: o, are: null };
    if (isView(o.kind) || o.partition) return;
    ask<Keys>('db_keys', { schema: o.schema, name: o.name }).then(
      (r) => {
        if (object === o) facts = { of: o, are: factsOf(r, dialect) };
      },
      // The record is whole without them.
      () => {},
    );
  });
  $effect(() => {
    hasRows = !!page?.rows.rows.length;
  });
  /** The filter the next table opens with. */
  let nextFilter = '';
  export function openWith(f: string) {
    nextFilter = f;
  }

  // ----- The structure -----

  let structure = $state.raw<Structure | null>(null);
  const comments = $derived(!!structure?.columns.some((c) => c.comment));
  let trouble = $state('');
  let asking = 0;
  async function describe() {
    const mine = ++asking;
    structure = null;
    trouble = '';
    try {
      const s = await ask<Structure>('db_structure', { schema: object.schema, name: object.name });
      if (mine === asking) structure = s;
    } catch (e) {
      if (mine === asking) trouble = errorText(asDbError(e));
    }
  }

  // Another table, or the other view of it for the first time.
  $effect(() => {
    const [o, v] = [object, view];
    if (busy || !connected || !shown) return;
    untrack(() => {
      if (v === 'rows' && rowsOf !== o) {
        rowsOf = o;
        [filter, applied, lastFirst, page, trail, failure] = [nextFilter, '', false, null, [], null];
        nextFilter = '';
        [shaped, columns, refused] = [AS_IT_CAME, [], ''];
        void start();
      } else if (v === 'structure' && structureOf !== o) {
        structureOf = o;
        void describe();
      }
    });
  });
  /** Both are read again when next shown. */
  export function refresh() {
    structureOf = null;
    if (view === 'structure') {
      structureOf = object;
      void describe();
    } else if (trail.length) void read(trail);
  }

  $effect(() => {
    if (view === 'structure') onwords(kindText(object));
    else if (slow) onwords('reading');
    else if (failure) onwords(failure.kind === 'stopped' ? 'stopped' : 'failed');
    else if (page && here) onwords(`${pageText(here.first, page.rows.rows.length)} · ${took(page.rows.elapsedMs)}`);
    else onwords(null);
  });
  onDestroy(() => {
    turn++;
    asking++;
    if (reading) void stop();
    onreading(false);
    onwords(null);
  });

  async function turnOrder() {
    lastFirst = !lastFirst;
    await tick();
    void start();
  }
</script>

{#snippet named(title: string, items: Named[])}
  {#if items.length}
    <h3>{title}</h3>
    <table>
      <tbody>
        {#each items as n, i (i)}<tr><td>{n.name}</td><td class="wide">{n.definition}</td></tr>{/each}
      </tbody>
    </table>
  {/if}
{/snippet}

<section class="table-view" aria-label="{object.schema}.{object.name}">
  {#if view === 'rows'}
    <div class="tools" role="toolbar" aria-label="Rows">
      <input
        class="filter"
        bind:this={field}
        bind:value={filter}
        placeholder="Filter: status = 'waiting'"
        aria-label="Filter: a condition in SQL"
        title="A condition in SQL, as after “where”. Enter applies it."
        spellcheck="false"
        autocomplete="off"
        onkeydown={(e) => {
          if (e.isComposing || (e.key !== 'Enter' && e.key !== 'Escape')) return;
          if (e.key === 'Escape') {
            if (!filter && !applied) return;
            filter = '';
          }
          e.preventDefault();
          e.stopPropagation();
          if (connected && !busy && (e.key === 'Enter' || applied)) void start();
        }}
      />
      {#if shaped.sort}
        <span class="quiet">sorted by {columns[shaped.sort.column]?.name}</span>
      {:else if page?.key.length}
        <button class="tk-btn" title="In the order of {page.key.join(', ')}" disabled={!connected || busy || !!reading} onclick={() => void turnOrder()}>
          <Icon name={lastFirst ? 'moveDown' : 'moveUp'} size={11} />{lastFirst ? 'Highest first' : 'Lowest first'}
        </button>
      {:else if page}
        <span class="quiet" title="There is no key to go by: the database gives the rows in any order, and a page may repeat or miss some.">no order</span>
      {/if}
      <span class="space"></span>
      <span class="pages">
        {#if page && here}<span class="quiet">{pageText(here.first, page.rows.rows.length)}</span>{/if}
        <button class="tk-icon-btn tk-small" aria-label="The page before" title="The page before" disabled={!connected || busy || !!reading || trail.length < 2} onclick={earlier}><Icon name="up" size={12} /></button>
        <button class="tk-icon-btn tk-small" aria-label="The next page" title="The next page" disabled={!connected || busy || !!reading || !page?.next} onclick={later}><Icon name="down" size={12} /></button>
      </span>
    </div>
    {#if slow || (busy && !page)}
      <div class="wait" role="status">
        <span class="spin" aria-hidden="true"></span>
        <span>{busy ? 'Waiting for the editor’s statement' : 'Reading the rows…'}</span>
        {#if slow && !busy}<button class="tk-btn tk-danger" disabled={reading?.stopping} onclick={() => void stop()}><Icon name="stop" size={11} /> {reading?.stopping ? 'Stopping…' : 'Stop'}</button>{/if}
      </div>
    {:else if failure}
      <div class="failure" role="alert">
        <p class="wrong tk-sel">{failure.kind === 'stopped' ? 'Stopped.' : errorText(failure)}</p>
        {#if failure.kind === 'statement'}
          {#if failure.detail}<p class="tk-sel">{failure.detail}</p>{/if}
          {#if failure.hint}<p class="tk-sel">Hint: {failure.hint}</p>{/if}
          <p class="where">{#if failure.place}Column {failure.place[1]} of the filter{' · '}{/if}{failure.system} {failure.code}</p>
        {/if}
        <p><button class="tk-btn" disabled={!connected || busy} onclick={() => {
          // A column may be gone: without what was asked of it.
          shaped = AS_IT_CAME;
          void start();
        }}>Try Again</button></p>
      </div>
    {/if}
    {#if page && !failure}
      {#if cut && !slow}<p class="note">{cut}</p>{/if}
      <!-- Read again it stays as it is: its columns' widths, and where it was scrolled to. -->
      <div class="grid" class:under={slow} inert={slow} bind:this={grid}>
        <RecordRows columns={page?.rows.columns ?? NONE} rows={page?.rows.rows ?? NONE} first={here?.first ?? 0} {record} facts={facts?.of === object ? facts.are : null} oncopy={copy} onclose={onrecord} {onfollow} {shaped} {dialect} {values} quick={isSmall} trouble={refused} onstop={() => void stop()} onshape={(next) => connected && !busy && void start(next)} />
        {#if !page.rows.rows.length}<p class="none">{applied.trim() || shaped.filters.length ? 'No row passes the filter.' : 'No rows.'}</p>{/if}
      </div>
    {/if}
  {:else}
    <div class="structure tk-sel">
      <p class="about">{objectText(structure ? { ...object, rows: structure.rows } : object)}{structure?.partitionedBy ? `, partitioned by ${structure.partitionedBy}` : ''}</p>
      {#if trouble}
        <p class="wrong" role="alert">{trouble}</p>
        <button class="tk-btn" disabled={!connected} onclick={() => void describe()}>Try Again</button>
      {:else if !structure}
        <p class="quiet">{busy ? 'Waiting for the editor’s statement.' : 'Reading…'}</p>
      {:else}
        {#if structure.comment}<p>{structure.comment}</p>{/if}
        <h3>Columns</h3>
        <table>
          <thead><tr><th>Name</th><th>Type</th><th>Null</th><th>Default</th>{#if comments}<th>Comment</th>{/if}</tr></thead>
          <tbody>
            {#each structure.columns as c (c.name)}
              <tr>
                <td>{c.name}{#if c.key}<span class="key" title="In the primary key"><Icon name="secrets" size={11} /></span>{/if}</td>
                <td>{c.typeName}</td>
                <td>{c.nullable ? 'yes' : 'no'}</td>
                <td class="wide">{c.default ?? ''}</td>
                {#if comments}<td class="wide words">{c.comment ?? ''}</td>{/if}
              </tr>
            {/each}
          </tbody>
        </table>
        {#if structure.indexes.length}
          <h3>Indexes</h3>
          <table>
            <tbody>
              {#each structure.indexes as i (i.name)}
                <tr><td>{i.name}</td><td class="words">{[i.primary ? 'primary key' : i.unique ? 'unique' : '', i.valid ? '' : 'not in use: its build did not end'].filter(Boolean).join(', ')}</td><td class="wide">{i.definition}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
        {@render named('Constraints', structure.constraints)}
        {@render named('Referenced by', structure.referencedBy)}
        {@render named(structure.morePartitions ? `The first ${structure.partitions.length} partitions` : 'Partitions', structure.partitions)}
        {#if structure.query}
          <h3>{isView(structure.kind) ? 'Query' : 'Definition'}</h3>
          <pre>{structure.query}</pre>
        {/if}
      {/if}
    </div>
  {/if}
</section>

<style>
  .table-view {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg-code);
  }
  .tools {
    display: flex;
    flex: none;
    align-items: center;
    /* A narrow pane: a second line, or the page buttons are cut off. */
    flex-wrap: wrap;
    gap: 4px 6px;
    box-sizing: border-box;
    min-height: 30px;
    padding: 3px 6px;
    border-bottom: 1px solid var(--border-divider);
    white-space: nowrap;
    background: var(--bg-bar);
  }
  .tools .tk-btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
  }
  .filter {
    box-sizing: border-box;
    flex: 0 1 420px;
    min-width: 80px;
    height: 22px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    background: var(--bg-app);
    color: var(--text-primary);
    font: 12px var(--font-mono);
  }
  .space {
    flex: 1;
  }
  /* The count and its two arrows go to the next line together. */
  .pages {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }
  .quiet {
    color: var(--text-tertiary);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .grid {
    position: relative;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .under {
    position: absolute;
    inset: 0;
    visibility: hidden;
  }
  .none {
    position: absolute;
    inset: 40px 0 auto;
    margin: 0;
    color: var(--text-tertiary);
    text-align: center;
    pointer-events: none;
  }
  .note {
    margin: 0;
    padding: 4px 10px;
    color: var(--text-secondary);
    font-size: 11px;
  }
  .wait {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--text-secondary);
  }
  .spin {
    width: 12px;
    height: 12px;
    border: 2px solid var(--border-subtle);
    border-top-color: var(--accent-line);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .failure {
    padding: 10px 12px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .failure p {
    margin: 0 0 4px;
  }
  .wrong {
    color: var(--danger);
  }
  .where {
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .structure {
    flex: 1;
    min-height: 0;
    padding: 10px 14px 20px;
    overflow: auto;
    line-height: 1.5;
  }
  .tk-sel {
    user-select: text;
    -webkit-user-select: text;
  }
  .structure p {
    margin: 0 0 6px;
  }
  .about {
    color: var(--text-secondary);
  }
  h3 {
    margin: 14px 0 4px;
    font-size: 12px;
    font-weight: 600;
  }
  table {
    border-collapse: collapse;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  th {
    color: var(--text-tertiary);
    font-family: var(--font-system);
    font-size: 11px;
    font-weight: 500;
    text-align: left;
  }
  th,
  td {
    padding: 2px 18px 2px 0;
    border-bottom: 1px solid var(--border-divider);
    vertical-align: top;
    white-space: nowrap;
  }
  .wide {
    max-width: 620px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .words {
    color: var(--text-secondary);
    font-family: var(--font-system);
  }
  .key {
    display: inline-block;
    margin-left: 6px;
    color: var(--text-tertiary);
    vertical-align: -1px;
  }
  .structure pre {
    margin: 0;
    font: 12px/19px var(--font-mono);
    white-space: pre-wrap;
  }
</style>
