<script lang="ts">
  /**
   * Settings › Shortcuts (docs/one-app/PLAN.md §8): every key of the app, to find and to change. Each
   * change is saved at once and works at once, in every window. A key that something else has is named
   * before it is taken; those of the system and the editor are listed, not changed.
   */
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { X, Undo2 } from '$lib/icons';
  import { own, type KeyMap } from '$lib/customKeys.svelte';
  import { TEXT_KEYS } from '$lib/editor/textKeys';
  import { foldingKeymap } from '$lib/editor/folding';
  import { clashes, editorKeys, fixed, hasTerminal, recorded, refusal, taken, withKeys, type Field } from '$lib/ownKeys';
  import { OS, SHORTCUTS, keysAt, shown, usual, type Shortcut } from '$lib/shortcuts';
  import { SHORTCUT_GROUPS, wordsOf } from '$lib/shortcutWords';
  import { setShortcuts } from '$lib/tauri';
  import { sameKeys, type KeyOwner } from '$sessions/appKeys';

  let { onsaved, show = null }: {
    onsaved: () => void;
    /** The one item to show, asked for from another page. */
    show?: string | null;
  } = $props();

  const text = editorKeys([...TEXT_KEYS, ...foldingKeymap], OS);
  const byId = new Map(SHORTCUTS.map((s) => [s.id, s]));

  /** With the mouse, or while a search is open: listed, not changed. */
  const mac = OS === 'mac';
  const OTHERS: [keys: string, what: string][] = [
    [mac ? '⌘ click' : 'Ctrl click', 'Go to definition / open a path in a trace'],
    [mac ? '⌥⌘ click' : 'Ctrl+Alt click', 'Inspect the value clicked'],
    [mac ? '⌥ click' : 'Alt click', 'Add a cursor'],
    [mac ? '⇧⌥ drag' : 'Shift+Alt drag', 'Select a block'],
    [mac ? '⌘ scroll' : 'Ctrl scroll', 'Zoom in / out'],
    [mac ? '⌥⌘1–5' : 'Ctrl+Alt+1–5', 'Fold to level'],
    ['⏎', 'Next match'],
    [mac ? '⇧⏎' : 'Shift+⏎', 'Previous match'],
    ['Esc', 'Close find'],
  ];

  // svelte-ignore state_referenced_locally
  let search = $state(show ? wordsOf(show) : '');
  /** Waiting for a press: the item, and which of its keys. */
  let recording = $state<{ id: string; field: Field } | null>(null);
  /** What a row says: a refusal, or a question with the map it would save. */
  let note = $state<{ id: string; text: string; next?: KeyMap; yes?: string } | null>(null);
  let failed = $state('');
  let swallowUp = false;

  /** Macros and saved queries with a key of their own. */
  let theirs = $state.raw<KeyOwner[]>([]);
  async function readTheirs() {
    const [m, q] = await Promise.all([
      invoke<{ files: { macro: { name: string; keys?: string } | null }[] }>('macros_list').catch(() => ({ files: [] })),
      invoke<{ query: { name: string; keys: string | null } | null }[]>('queries_list').catch(() => []),
    ]);
    theirs = [
      ...m.files.flatMap(({ macro }) => (macro?.keys ? [{ kind: 'macro' as const, name: macro.name, keys: macro.keys }] : [])),
      ...q.flatMap(({ query }) => (query?.keys ? [{ kind: 'query' as const, name: query.name, keys: query.keys }] : [])),
    ];
  }
  onMount(() => {
    void readTheirs();
    const un = listen('hosts-changed', () => void readTheirs());
    return () => void un.then((f) => f());
  });

  const fieldKeys = (s: Shortcut, field: Field) => (field === 'terminal' ? keysAt(s, OS, 'terminal') : usual(s, OS));
  const say = (keys: string[]) => keys.map((k) => shown(k, OS)).join(', ');
  const changed = $derived(Object.keys(own.map).length);

  const words = $derived(search.trim().toLowerCase().split(/\s+/).filter(Boolean));
  const others = $derived(OTHERS.filter(([keys, what]) => words.every((w) => `mouse search ${what} ${keys}`.toLowerCase().includes(w))));
  const groups = $derived.by(() => {
    return SHORTCUT_GROUPS.map((g) => ({
      title: g.title,
      items: Object.keys(g.items).flatMap((id) => {
        const s = byId.get(id);
        if (!s) return [];
        const all = `${g.title} ${wordsOf(id)} ${say([...usual(s, OS), ...keysAt(s, OS, 'terminal')])}`.toLowerCase();
        return words.every((w) => all.includes(w)) ? [s] : [];
      }),
    })).filter((g) => g.items.length);
  });

  async function save(next: KeyMap) {
    note = null;
    failed = '';
    try {
      own.map = (await setShortcuts(next)).shortcuts;
      onsaved();
    } catch (e) {
      failed = String(e);
    }
  }

  /** Saves the map, or says first who loses a key by it. */
  function propose(s: Shortcut, next: KeyMap) {
    const all = clashes(next, s, OS);
    const stuck = all.find((c) => fixed(c.other, OS));
    if (stuck) {
      note = { id: s.id, text: `${shown(stuck.keys, OS)} is “${wordsOf(stuck.other.id)}”, which can’t be changed.` };
      return;
    }
    const said = [...new Set(all.map((c) => `${shown(c.keys, OS)} is “${wordsOf(c.other.id)}”, which would lose it.`))];
    // A macro's key works in a terminal, a saved query's everywhere.
    const now = [...usual(s, OS), ...keysAt(s, OS, 'terminal')];
    for (const t of theirs) {
      const has = t.kind === 'macro' ? keysAt(s, OS, 'terminal', next) : [...usual(s, OS, next), ...keysAt(s, OS, 'terminal', next)];
      const hit = has.find((k) => sameKeys(k, t.keys));
      if (hit && !now.some((k) => sameKeys(k, t.keys))) said.push(`${shown(hit, OS)} ${t.kind === 'macro' ? 'runs the macro' : 'is the saved query'} “${t.name}”: give that one another key.`);
    }
    if (said.length) note = { id: s.id, text: said.join(' '), next: taken(next, all, OS), yes: 'Use it anyway' };
    else void save(next);
  }

  const change = (s: Shortcut, field: Field, keys: string[] | undefined) => propose(s, withKeys(own.map, s, OS, field, keys));
  function back(s: Shortcut) {
    const next = { ...own.map };
    delete next[s.id];
    propose(s, next);
  }

  function start(id: string, field: Field) {
    note = null;
    recording = recording?.id === id && recording.field === field ? null : { id, field };
  }
  function onKey(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      recording = null;
      return;
    }
    const keys = recorded(e);
    const s = byId.get(recording.id);
    if (!keys || !s) return;
    const { field } = recording;
    recording = null;
    swallowUp = true;
    const no = refusal(keys, s, OS, field, text);
    if (no) note = { id: s.id, text: `${shown(keys, OS)}: ${no}` };
    else change(s, field, [keys]);
  }
  // Space let go would click the button that has the focus.
  function onUp(e: KeyboardEvent) {
    if (!swallowUp) return;
    e.preventDefault();
    swallowUp = false;
  }
</script>

<svelte:window onkeydowncapture={onKey} onkeyupcapture={onUp} onblur={() => (recording = null)} />

{#snippet cap(s: Shortcut, field: Field)}
  {@const keys = fieldKeys(s, field)}
  {@const on = recording?.id === s.id && recording.field === field}
  <span class="cell">
    {#if fixed(s, OS)}
      <span class="cap fixed" title="The system or the editor has this one">{keys[0] ? shown(keys[0], OS) : ''}</span>
    {:else}
      <button
        type="button"
        class="tk-btn cap"
        class:on
        class:none={!keys.length && !on}
        title={keys.length > 1 ? `${say(keys)}. Click to change` : 'Click to change'}
        aria-label="{wordsOf(s.id)}{field === 'terminal' ? ' in a terminal' : ''}: {say(keys) || 'no key'}"
        onclick={() => start(s.id, field)}>{on ? 'Press the keys…' : keys[0] ? shown(keys[0], OS) : 'None'}</button>
      {#if keys.length && !on}
        <button type="button" class="tk-icon-btn tk-small quiet" title="Remove the key" aria-label="Remove the key of {wordsOf(s.id)}{field === 'terminal' ? ' in a terminal' : ''}" onclick={() => change(s, field, [])}><X size={11} /></button>
      {/if}
    {/if}
  </span>
{/snippet}

<div class="shortcuts tk-scroll" class:linux={OS === 'linux'}>
  <div class="top">
    <input class="find" type="search" placeholder="Search by name or key" aria-label="Search the shortcuts" bind:value={search} spellcheck="false" />
    <button type="button" class="tk-btn" disabled={!changed} onclick={() => void save({})}>All back to default</button>
  </div>
  <p class="hint">Click a key, then press the new one. Esc leaves it as it is.</p>
  {#if failed}<p class="note bad" role="alert">{failed}</p>{/if}

  {#each groups as g (g.title)}
    <section>
      <div class="head" class:two={OS === 'linux'}>
        <h3>{g.title}</h3>
        {#if OS === 'linux'}<span>Key</span><span>In a terminal</span>{/if}
      </div>
      <div class="rows">
      {#each g.items as s (s.id)}
        <div class="item">
        <div class="row" class:two={OS === 'linux'} data-shortcut={s.id}>
          <span class="name">{wordsOf(s.id)}</span>
          {#if OS === 'linux' && s.where === 'terminal'}
            <span class="cell"></span>{@render cap(s, 'keys')}
          {:else}
            {@render cap(s, 'keys')}
            {#if OS === 'linux'}{#if hasTerminal(s, OS)}{@render cap(s, 'terminal')}{:else}<span class="cell"></span>{/if}{/if}
          {/if}
          <span class="back">
            {#if own.map[s.id]}
              <button type="button" class="tk-icon-btn tk-small" title="Back to default" aria-label="{wordsOf(s.id)}: back to default" onclick={() => back(s)}><Undo2 size={12} /></button>
            {/if}
          </span>
        </div>
        {#if note?.id === s.id}
          <div class="note" role="alert">
            <span>{note.text}</span>
            {#if note.next}
              {@const next = note.next}
              <button type="button" class="tk-btn" onclick={() => void save(next)}>{note.yes}</button>
              <button type="button" class="tk-btn" onclick={() => (note = null)}>Cancel</button>
            {/if}
          </div>
        {/if}
        </div>
      {/each}
      </div>
    </section>
  {/each}
  {#if others.length}
    <section>
      <div class="head"><h3>With the mouse, and in a search</h3></div>
      <div class="rows">
        {#each others as [keys, what] (what)}
          <div class="item"><div class="row"><span class="name">{what}</span><span class="cell"><span class="cap fixed">{keys}</span></span></div></div>
        {/each}
      </div>
    </section>
  {:else if !groups.length}
    <p class="hint">Nothing matches.</p>
  {/if}
</div>

<style>
  .shortcuts { flex: 1; overflow-y: auto; padding: 14px 20px; }
  .top { display: flex; gap: 8px; align-items: center; }
  .find {
    flex: 1;
    min-width: 0;
    height: 24px;
    padding: 0 8px;
    font: inherit;
    font-size: var(--font-size-sm);
    color: var(--text-primary);
    background: var(--bg-input, transparent);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
  }
  .hint { margin: 8px 0 0; font-size: var(--font-size-xs); color: var(--text-secondary); }
  section { margin-top: 18px; }
  /* Two columns in each group, read downwards (owner, 2026-12-26). One on Linux: with two keys an item
     takes the window's whole width, and that has one size. */
  .rows { columns: 290px; column-gap: 28px; }
  .item { break-inside: avoid; }
  .linux .rows { columns: auto; }
  .head, .row { display: grid; grid-template-columns: minmax(0, 1fr) 118px 20px; gap: 6px; align-items: center; }
  .head.two, .row.two { grid-template-columns: minmax(0, 1fr) 170px 170px 20px; }
  .head { padding-bottom: 4px; margin-bottom: 4px; border-bottom: 1px solid var(--border-divider); font-size: var(--font-size-xs); color: var(--text-secondary); }
  h3 { margin: 0; font-size: 11px; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: var(--text-secondary); }
  .row { min-height: 28px; line-height: 1.25; font-size: var(--font-size-sm); }
  .cell { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .cap { min-width: 94px; justify-content: center; }
  .linux .cap { min-width: 110px; }
  .cap.on { border-color: var(--accent-line); color: var(--accent-line); }
  .cap.none { color: var(--text-secondary); }
  .cap.fixed { display: inline-flex; color: var(--text-secondary); font-size: 12px; }
  .quiet { opacity: 0; }
  .row:hover .quiet, .quiet:focus-visible { opacity: 1; }
  .note { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin: 2px 0 8px; font-size: var(--font-size-xs); color: var(--text-primary); }
  .note.bad { color: var(--red); }
</style>
