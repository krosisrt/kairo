<script lang="ts">
  /**
   * The saved queries (SKEIN-68, docs/postgres/PROPOSAL.md §7; mockup docs/mockups/Postgres.html),
   * beside the tabs as the macro list is. **A click loads a query and never runs it**; its play
   * button and ⌘Enter run it, reading only; ⌘-click loads it in a new tab.
   */
  import { tick } from 'svelte';
  import { appHas } from './appKeys';
  import { oneLine } from './databases';
  import Icon from './Icon.svelte';
  import { showKeys } from './macros';
  import type { Platform } from './platform';
  import { findQueries, sections, whereOf, type Saved, type Way } from './queries';
  import { queries } from './queries.svelte';

  let {
    host,
    os,
    mod,
    onuse,
    onedit,
    ondelete,
    onnew,
    onclose,
  }: {
    /** The database in front, or null. */
    host: string | null;
    os: Platform;
    mod: string;
    onuse: (q: Saved, way: Way) => void;
    onedit: (q: Saved) => void;
    ondelete: (q: Saved) => void;
    onnew: () => void;
    onclose: () => void;
  } = $props();

  let typed = $state('');
  let at = $state(0);
  let othersOpen = $state(false);
  let list: HTMLElement;

  const found = $derived(findQueries(queries.files, typed));
  const parts = $derived(sections(found, host));
  // A search opens the others when only they match.
  const othersShown = $derived(othersOpen || (typed.trim() !== '' && !parts.here.length));
  const broken = $derived(queries.files.filter((f) => !f.query));
  const rows = $derived([...parts.here.flatMap((s) => s.items), ...(othersShown ? parts.others : [])]);

  function step(by: number) {
    at = Math.max(0, Math.min(rows.length - 1, at + by));
    void tick().then(() => list.querySelector('.at')?.scrollIntoView({ block: 'nearest' }));
  }
  const held = (e: KeyboardEvent | MouseEvent) => (mod === '⌘' ? e.metaKey : e.ctrlKey);
  function keys(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') step(1);
    else if (e.key === 'ArrowUp') step(-1);
    else if (e.key === 'Escape') {
      if (typed) typed = '';
      else onclose();
    } else if (e.key === 'Enter' && !e.isComposing) {
      if (rows[at]) onuse(rows[at], held(e) ? 'mod-enter' : 'enter');
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#snippet row(q: Saved, elsewhere: boolean)}
  <li class="query" class:at={rows[at] === q && typed !== ''}>
    <button type="button" class="main" title="Load it in the editor ({mod}click: in a new tab). It does not run." onclick={(e) => onuse(q, held(e) ? 'new-tab' : 'click')}>
      <span class="line1">
        <span class="name">{q.query.name}</span>
        {#if q.query.word}<span class="word" title="Its short word">{q.query.word}</span>{/if}
        <span class="grow"></span>
        {#if q.query.keys}<span class="keys" title={q.query.run ? 'Runs it, read-only' : 'Loads it'}>{#if q.query.run}<Icon name="play" size={9} /> {/if}{showKeys(q.query.keys, os)}</span>{/if}
      </span>
      <code class="sql">{oneLine(q.query.sql)}</code>
      {#if elsewhere}<span class="where">{whereOf(q.query)}</span>{/if}
      {#if q.problem ?? appHas(q.query.keys, os)}<span class="problem">{q.problem ?? appHas(q.query.keys, os)}</span>{/if}
    </button>
    <span class="actions">
      <button type="button" class="tk-icon-btn tk-small" aria-label="Run {q.query.name}" title="Run it now, read-only" onclick={() => onuse(q, 'play')}><Icon name="play" size={11} /></button>
      <button type="button" class="tk-icon-btn tk-small" aria-label="Edit {q.query.name}" title="Name, shortcut, where it applies…" onclick={() => onedit(q)}><Icon name="edit" size={12} /></button>
      <button type="button" class="tk-icon-btn tk-small" aria-label="Delete {q.query.name}" title="Delete…" onclick={() => ondelete(q)}><Icon name="trash" size={12} /></button>
    </span>
  </li>
{/snippet}

<aside class="queries" aria-label="Saved queries">
  <header>
    <Icon name="queries" size={13} />
    <span class="title">Queries</span>
    <span class="tab" title={host ?? ''}>{host?.split('/').pop() ?? ''}</span>
    <span class="grow"></span>
    <button class="tk-icon-btn tk-small" onclick={onnew} aria-label="New query" title="New query: a tab to write it in, then {mod}S"><Icon name="plus" size={12} /></button>
    <button class="tk-icon-btn tk-small" onclick={onclose} aria-label="Close the queries" title="Close"><Icon name="close" size={12} /></button>
  </header>
  <div class="search">
    <input bind:value={typed} placeholder="Find a query…" aria-label="Find a query" oninput={() => (at = 0)} onkeydown={keys} />
  </div>
  <div class="list" bind:this={list}>
    {#each parts.here as s (s.title)}
      <h3 class="group">{s.title}</h3>
      <ul>
        {#each s.items as q (q.file)}{@render row(q, false)}{/each}
      </ul>
    {:else}
      <p class="empty">
        {#if typed.trim()}Nothing here matches.{:else if queries.files.some((f) => f.query)}No query applies to this database.{:else}No saved queries yet. Write one in a database tab, then press {mod}S.{/if}
      </p>
    {/each}
    {#if parts.others.length}
      <button type="button" class="group fold" onclick={() => (othersOpen = !othersOpen)} aria-expanded={othersShown}>
        <span class="chev" class:open={othersShown}><Icon name="right" size={11} /></span>
        Other databases <span class="count">{parts.others.length}</span>
      </button>
      {#if othersShown}
        <ul>
          {#each parts.others as q (q.file)}{@render row(q, true)}{/each}
        </ul>
      {/if}
    {/if}
    {#if broken.length}
      <h3 class="group">Not read</h3>
      <ul>
        {#each broken as f (f.file)}
          <li class="broken tk-sel"><b>queries/{f.file}.sql</b><span class="problem">{f.problem}</span></li>
        {/each}
      </ul>
    {/if}
  </div>
  <p class="foot">Click loads · <Icon name="play" size={9} /> or {mod}⏎ runs it, read-only</p>
</aside>

<style>
  /* As the macro list: the sidebar's surface on the right, a divider on its left. */
  .queries {
    position: relative;
    display: flex;
    flex: none;
    flex-direction: column;
    width: 340px;
    min-height: 0;
    border-left: 1px solid var(--border-divider);
    background: var(--bg-sidebar);
    font-size: 12px;
  }
  header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: var(--bar-height);
    padding: 0 6px 0 10px;
    border-bottom: 1px solid var(--border-divider);
    color: var(--text-secondary);
  }
  .title {
    color: var(--text-primary);
  }
  .tab {
    overflow: hidden;
    color: var(--text-tertiary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .grow {
    flex: 1;
  }
  .search {
    flex: none;
    padding: 6px 8px 4px;
  }
  .search input {
    box-sizing: border-box;
    width: 100%;
    height: 24px;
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
    padding: 0 4px 6px;
    overflow-y: auto;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 8px 6px 4px;
    color: var(--text-tertiary);
    font-size: 11px;
    font-weight: 600;
  }
  .fold {
    width: calc(100% - 12px);
    padding: 0;
    border: 0;
    background: none;
    font-family: inherit;
  }
  .chev {
    display: inline-flex;
    transition: transform var(--motion-fast, 120ms) ease;
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .count {
    font-weight: 400;
  }
  .query {
    position: relative;
    border-radius: 5px;
  }
  .query:hover,
  .query.at {
    background: var(--bg-item-hover);
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    background: none;
    color: var(--text-primary);
    font: inherit;
    text-align: left;
  }
  .line1 {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    min-height: 18px;
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .word {
    flex: none;
    color: var(--text-secondary);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .keys {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .sql {
    overflow: hidden;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .where {
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .problem {
    color: var(--danger);
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  .actions {
    position: absolute;
    top: 4px;
    right: 4px;
    display: none;
    gap: 2px;
  }
  /* The buttons stand where the shortcut was. */
  .query:hover .actions,
  .query:focus-within .actions {
    display: inline-flex;
  }
  .query:hover .line1,
  .query:focus-within .line1 {
    padding-right: 70px;
  }
  .query:hover .keys,
  .query:focus-within .keys {
    display: none;
  }
  .broken {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 5px 8px;
    color: var(--text-secondary);
    user-select: text;
    -webkit-user-select: text;
  }
  .empty {
    margin: 10px 8px;
    color: var(--text-tertiary);
    line-height: 1.5;
  }
  .foot {
    flex: none;
    margin: 0;
    padding: 5px 10px;
    border-top: 1px solid var(--border-divider);
    color: var(--text-tertiary);
    font-size: 11px;
  }
</style>
