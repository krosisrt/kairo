<script lang="ts">
  /**
   * The Library (docs/commands/PROPOSAL.md; owner, 2026-12-27): macros, saved queries and aliases as one
   * searchable list at the right of the tabs, from ⌘⇧S, a terminal's macro bar or a database tab. What
   * is for the tab in front comes first, the rest is folded. Every row has the same two actions: Run, and
   * Insert, which puts it where it can be changed first. A click runs a macro; it runs a query (reading only)
   * when the query says so, and else loads it (`queries.ts`, `action`).
   */
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { Segmented } from '@krosis/theme-kit/svelte';
  import { onMount, tick } from 'svelte';
  import { HELP_TOPICS } from '$lib/guide/store.svelte';
  import { label as keyLabel } from '$lib/shortcuts';
  import { appHas } from './appKeys';
  import Icon from './Icon.svelte';
  import LibraryAliases from './LibraryAliases.svelte';
  import { find, keyOf, kindsText, macroEntries, queryEntries, type Entry, type Filter } from './library';
  import LucideIcon from './LucideIcon.svelte';
  import { iconNode } from './lucide.svelte';
  import type { AliasData, MacroData, MacroFile } from './macroEdit';
  import { showKeys } from './macros';
  import type { Platform } from './platform';
  import type { Saved, Way } from './queries';
  import { queries } from './queries.svelte';
  import { typeRefusal } from './snippets';

  let {
    database,
    here,
    hereAliases,
    aliasHost,
    terminal,
    os,
    mod,
    onrun,
    oninsert,
    onquery,
    ontypetext,
    onedit,
    ondelete,
    oneditaliases,
    onnew,
    onclose,
  }: {
    /** The database in front, by its host or file, or null: then the list is about the terminal. */
    database: string | null;
    /** The names of the macros the terminal has (empty: there is none). */
    here: string[];
    /** The aliases that expand in it. */
    hereAliases: AliasData[];
    /** The host "this host only" names in aliases.toml, or null (no terminal). */
    aliasHost: string | null;
    /** The terminal in words ("prod-db-1", "Local shell"), or null. */
    terminal: string | null;
    os: Platform;
    mod: string;
    onrun: (macro: string) => void;
    /** Types a macro without its last Enter; resolves to why not, or null. */
    oninsert: (macro: MacroData) => Promise<string | null>;
    onquery: (q: Saved, way: Way) => void;
    /** Types text into the terminal (an alias's expansion); why not, or null. */
    ontypetext: (text: string) => string | null;
    onedit: (e: Entry) => void;
    ondelete: (e: Entry) => void;
    /** Settings › Library › Aliases. */
    oneditaliases: () => void;
    onnew: (kind: 'macro' | 'query') => void;
    onclose: () => void;
  } = $props();

  let files = $state<MacroFile[]>([]);
  let aliases = $state<AliasData[]>([]);
  let aliasWarnings = $state<string[]>([]);
  let typed = $state('');
  let filter = $state<Filter>('all');
  let note = $state('');
  let othersOpen = $state(false);
  let at = $state(0);
  let list: HTMLElement;
  let aliasPart = $state<LibraryAliases>();

  async function load() {
    try {
      const got = await invoke<{ files: MacroFile[]; aliases: AliasData[]; aliasWarnings: string[] }>('macros_list');
      files = got.files;
      aliases = got.aliases;
      aliasWarnings = got.aliasWarnings;
    } catch (e) {
      note = String(e);
    }
  }
  onMount(() => {
    void load();
    const un = listen('hosts-changed', () => void load());
    return () => void un.then((f) => f());
  });

  // Beside a database the macros of the terminal behind it are not "here": a click must not leave the tab.
  const all = $derived([...macroEntries(files, database === null ? here : []), ...queryEntries(queries.files, database)].filter((e) => filter === 'all' || e.kind === filter));
  const found = $derived(find(all, typed));
  const mine = $derived(found.filter((e) => e.here));
  const others = $derived(found.filter((e) => !e.here));
  // With nothing for this tab, what was looked for may be there.
  const othersShown = $derived(othersOpen || !mine.length);
  const rows = $derived([...mine, ...(othersShown ? others : [])]);
  const entriesShown = $derived(filter !== 'alias');
  const aliasesShown = $derived(filter === 'alias' || (filter === 'all' && database === null));
  const broken = $derived([
    ...(filter === 'all' || filter === 'macro' ? files.filter((f) => !f.macro).map((f) => ({ path: `macros/${f.file}.toml`, problem: f.problem })) : []),
    ...(filter === 'all' || filter === 'query' ? queries.files.filter((f) => !f.query).map((f) => ({ path: `queries/${f.file}.sql`, problem: f.problem })) : []),
  ]);
  const front = $derived(database === null ? terminal : (database.split('/').pop() ?? database));
  /** What a new one is: the kind shown, else the one for the tab in front. */
  const newKind = $derived(filter === 'macro' || filter === 'query' ? filter : database === null ? 'macro' : 'query');

  const held = (e: KeyboardEvent | MouseEvent) => (mod === '⌘' ? e.metaKey : e.ctrlKey);
  async function insert(e: Entry) {
    note = '';
    if (e.kind === 'query') return onquery(e.query, 'insert');
    if (database !== null) return void (note = `${e.name} is a macro: it is typed in a terminal.`);
    note = (await oninsert(e.macro)) ?? '';
  }
  function run(e: Entry, way: Way) {
    note = '';
    if (e.kind === 'query') return onquery(e.query, way);
    if (e.here) return onrun(e.name);
    note = database === null ? `${e.name} is for ${e.where}, not this tab: Edit it to change where it applies.` : `${e.name} is a macro: it runs in a terminal.`;
  }
  function press(ev: MouseEvent, e: Entry) {
    if (ev.altKey) void insert(e);
    else run(e, held(ev) ? 'new-tab' : 'click');
  }

  function step(by: number) {
    at = Math.max(0, Math.min(rows.length - 1, at + by));
    void tick().then(() => list.querySelector('.at')?.scrollIntoView({ block: 'nearest' }));
  }
  function keys(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') step(1);
    else if (e.key === 'ArrowUp') step(-1);
    else if (e.key === 'Escape') {
      if (typed) typed = '';
      else onclose();
    } else if (e.key === 'Enter' && !e.isComposing) {
      const row = rows[at];
      if (row && e.altKey) void insert(row);
      else if (row) run(row, held(e) ? 'mod-enter' : 'enter');
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }

  const altKey = $derived(os === 'mac' ? '⌥' : 'Alt+');
  function hint(e: Entry): string {
    if (e.kind === 'macro') return e.here ? `Run in this tab · ${altKey}click types it without Enter` : `For ${e.where}`;
    return `${e.runs ? 'Run it, read-only' : 'Put it in the editor: it does not run'} · ${altKey}click: only put it there · ${mod}click: in a new tab`;
  }
  const closeKeys = $derived(keyLabel('macroList', os, 'terminal'));
</script>

{#snippet row(e: Entry)}
  {@const icon = e.icon && iconNode(e.icon) ? e.icon : null}
  {@const refusal = e.kind === 'macro' ? typeRefusal(e.macro) : null}
  {@const problem = e.problem ?? (e.kind === 'query' ? appHas(e.keys, os) : '')}
  <li class="entry" class:elsewhere={!e.here && e.kind === 'macro'} class:at={rows[at] === e && typed !== ''}>
    <button type="button" class="main" title={hint(e)} onclick={(ev) => press(ev, e)}>
      <span class="line1">
        {#if icon}<LucideIcon name={icon} size={13} color={e.color ?? 'currentColor'} />
        {:else}<span class="kind"><Icon name={e.kind === 'macro' ? 'macros' : 'queries'} size={12} /></span>{/if}
        <span class="name" style:color={icon ? null : e.color}>{e.name}</span>
        {#if e.word}<span class="word" title="Its short word">{e.word}</span>{/if}
        {#if e.kind === 'macro' && e.secret}<span class="lock" title="Sends a secret from the keychain"><Icon name="lock" size={11} /></span>{/if}
        <span class="grow"></span>
        {#if e.kind === 'query' && e.runs}<span class="keys" title="Choosing it runs it, read-only"><Icon name="play" size={9} /></span>{/if}
        {#if e.keys}<span class="keys">{showKeys(e.keys, os)}</span>{/if}
      </span>
      {#if e.description}<span class="desc">{e.description}</span>{/if}
      {#if e.line}<code class="send">{e.line}</code>{/if}
      {#if !e.here}<span class="where">{e.where}</span>{/if}
      {#if problem}<span class="problem">{problem}</span>{/if}
    </button>
    <span class="actions">
      <button type="button" class="tk-icon-btn tk-small" disabled={e.kind === 'macro' && !e.here} aria-label="Run {e.name}" title={e.kind === 'macro' ? 'Run in this tab' : 'Run it now, read-only'} onclick={() => run(e, 'play')}><Icon name="play" size={11} /></button>
      <button type="button" class="tk-icon-btn tk-small" disabled={refusal !== null} aria-label="Insert {e.name}" title={refusal ?? (e.kind === 'macro' ? 'Type it without Enter' : 'Put it in the editor, below what is there')} onclick={() => void insert(e)}><Icon name="type" size={12} /></button>
      <button type="button" class="tk-icon-btn tk-small" aria-label="Edit {e.name}" title="Edit in Settings › Library" onclick={() => onedit(e)}><Icon name="edit" size={12} /></button>
      <button type="button" class="tk-icon-btn tk-small" aria-label="Delete {e.name}" title="Delete…" onclick={() => ondelete(e)}><Icon name="trash" size={12} /></button>
    </span>
  </li>
{/snippet}

<aside class="library" aria-label="Library" data-help={database === null ? HELP_TOPICS.macros : HELP_TOPICS.queries}>
  <header>
    <Icon name="library" size={13} />
    <span class="title">Library</span>
    <span class="tab" title={front ?? ''}>{front ?? ''}</span>
    <span class="grow"></span>
    <button class="tk-icon-btn tk-small" onclick={() => (filter === 'alias' ? void aliasPart?.startAdd() : onnew(newKind))} aria-label={filter === 'alias' ? 'New alias' : `New ${newKind}`} title={filter === 'alias' ? 'New alias' : newKind === 'macro' ? 'New macro' : `New query: a tab to write it in, then ${mod}S`}><Icon name="plus" size={12} /></button>
    <button class="tk-icon-btn tk-small" onclick={onclose} aria-label="Close the Library" title={database === null ? `Close (${closeKeys})` : 'Close'}><Icon name="close" size={12} /></button>
  </header>

  <div class="search">
    <input bind:value={typed} placeholder="Find by name, text or keys…" spellcheck="false" aria-label="Find in the Library" oninput={() => (at = 0)} onkeydown={keys} />
    <Segmented
      label="What is shown"
      bind:value={filter}
      options={[
        { value: 'all', label: 'All' },
        { value: 'macro', label: 'Macros' },
        { value: 'query', label: 'Queries' },
        { value: 'alias', label: 'Aliases' },
      ]}
    />
  </div>

  {#if note}
    <p class="note" role="status">
      {note}
      <button class="tk-icon-btn tk-small" onclick={() => (note = '')} aria-label="Dismiss"><Icon name="close" size={10} /></button>
    </p>
  {/if}

  <div class="list" bind:this={list}>
    {#if entriesShown}
      {#if mine.length}
        <h3 class="group">{front ? `For ${front}` : 'For this tab'}</h3>
        <ul>
          {#each mine as e (keyOf(e))}{@render row(e)}{/each}
        </ul>
      {:else}
        <p class="empty">
          {#if typed.trim()}{others.length ? 'Nothing for this tab matches.' : 'Nothing here matches.'}
          {:else if all.length}Nothing here is for {front ?? 'this tab'}.
          {:else if newKind === 'query'}No saved queries yet. Write one in a database tab, then press {mod}S.
          {:else}No macros yet. <button type="button" class="link" onclick={() => onnew('macro')}>New macro…</button>{/if}
        </p>
      {/if}
      {#if others.length}
        <button type="button" class="group fold" onclick={() => (othersOpen = !othersOpen)} aria-expanded={othersShown}>
          <span class="chev" class:open={othersShown}><Icon name="right" size={11} /></span>
          Other {kindsText(others)} <span class="count">{others.length}</span>
        </button>
        {#if othersShown}
          <ul>
            {#each others as e (keyOf(e))}{@render row(e)}{/each}
          </ul>
        {/if}
      {/if}
      {#if broken.length}
        <h3 class="group">Not read</h3>
        <ul>
          {#each broken as f (f.path)}
            <li class="broken tk-sel"><b>{f.path}</b><span class="problem">{f.problem}</span></li>
          {/each}
        </ul>
      {/if}
    {/if}
    {#if aliasesShown}
      <LibraryAliases bind:this={aliasPart} {aliases} {aliasWarnings} here={hereAliases} {aliasHost} query={typed} {ontypetext} {oneditaliases} onnote={(t) => (note = t)} />
    {/if}
  </div>

  <!-- One row: the whole of it is in its tooltip. -->
  {#if database === null}
    <p class="foot" title="A click runs a macro and types an alias. {altKey}click only types it, without Enter.">Click runs it · {altKey}click only types it</p>
  {:else}
    <p class="foot" title="A click puts a query in the editor. With the mark of a run it also runs, reading only.">Click puts it in the editor · <Icon name="play" size={9} /> also runs it</p>
  {/if}
</aside>

<style>
  /* As the Files panel: the sidebar's surface on the right, a divider on its left. */
  .library {
    position: relative;
    flex: none;
    width: 340px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg-sidebar);
    border-left: 1px solid var(--border-divider);
    font-size: 12px;
  }
  header {
    flex: none;
    height: var(--bar-height);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 6px 0 10px;
    border-bottom: 1px solid var(--border-divider);
    color: var(--text-secondary);
    background: var(--bg-bar);
  }
  .title {
    color: var(--text-primary);
  }
  .tab {
    color: var(--text-tertiary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .search {
    flex: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 8px 4px;
  }
  .search input {
    box-sizing: border-box;
    width: 100%;
    height: 24px;
    padding: 0 8px;
    background: var(--bg-app);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    font: inherit;
  }
  .note {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    margin: 2px 8px 4px;
    padding: 4px 4px 4px 8px;
    background: var(--bg-raised);
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    color: var(--text-secondary);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 4px 6px;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* The rows and headings, the aliases' too (LibraryAliases.svelte). */
  .library :global(.grow) {
    flex: 1;
  }
  .library :global(.group) {
    display: flex;
    align-items: center;
    gap: 4px;
    margin: 8px 6px 4px;
    color: var(--text-tertiary);
    font-size: 11px;
    font-weight: 600;
  }
  .library :global(.fold) {
    width: calc(100% - 12px);
    padding: 0;
    border: 0;
    background: none;
    font-family: inherit;
  }
  .library :global(.chev) {
    display: inline-flex;
    transition: transform var(--motion-fast, 120ms) ease;
  }
  .library :global(.chev.open) {
    transform: rotate(90deg);
  }
  .library :global(.count) {
    font-weight: 400;
  }
  .library :global(.entry) {
    position: relative;
    border-radius: 5px;
  }
  .library :global(.entry:hover),
  .entry.at {
    background: var(--bg-item-hover);
  }
  .library :global(.entry .main) {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 5px 8px;
    border: 0;
    background: none;
    color: var(--text-primary);
    font: inherit;
    text-align: left;
  }
  .library :global(.elsewhere .name) {
    color: var(--text-secondary);
  }
  .library :global(.line1) {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    min-height: 18px;
  }
  .library :global(.name) {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .library :global(.send) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .library :global(.where) {
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .library :global(.actions) {
    position: absolute;
    top: 4px;
    right: 4px;
    display: none;
    gap: 2px;
  }
  .library :global(.entry:hover .actions),
  .library :global(.entry:focus-within .actions) {
    display: inline-flex;
  }
  .library :global(.empty) {
    margin: 6px 8px;
    color: var(--text-tertiary);
    line-height: 1.5;
  }
  .library :global(.link) {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-line, var(--accent));
    font: inherit;
  }
  .library :global(.problem) {
    margin: 0;
    color: var(--danger);
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  /* The buttons stand where the keys were. */
  .entry:hover .line1,
  .entry:focus-within .line1 {
    padding-right: 94px;
  }
  .entry:hover .keys,
  .entry:focus-within .keys {
    display: none;
  }
  .kind,
  .lock {
    display: inline-flex;
    flex: none;
    color: var(--text-tertiary);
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
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .desc {
    color: var(--text-secondary);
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
  .foot {
    flex: none;
    margin: 0;
    padding: 5px 10px;
    border-top: 1px solid var(--border-divider);
    color: var(--text-tertiary);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
