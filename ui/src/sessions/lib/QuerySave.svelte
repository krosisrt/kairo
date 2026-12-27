<script lang="ts">
  /**
   * A saved query's name and settings (SKEIN-68; mockup docs/mockups/Postgres.html): a new one
   * from the editor or the history, or one of the list. The core checks and writes its file.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { onMount } from 'svelte';
  import type { Host } from './hosts.svelte';
  import { appHas } from './appKeys';
  import { keysFromEvent } from './macroEdit';
  import { showKeys, whyNotKeys } from './macros';
  import type { Platform } from './platform';
  import { keysTaken, scopeOf, scopes, type Engine, type Query, type Saved } from './queries';

  let {
    old,
    sql,
    host,
    engines,
    os,
    onclose,
  }: {
    /** The query edited, or null for a new one. */
    old: Saved | null;
    /** A new one's text. */
    sql: string;
    /** The database it was written on. */
    host: Host | null;
    /** The kinds of database there are hosts of. */
    engines: Engine[];
    os: Platform;
    /** Its file and text once saved, else null. */
    onclose: (file: string | null) => void;
  } = $props();

  /* A copy taken once: the dialog edits it. */
  // svelte-ignore state_referenced_locally
  const q: Query = old ? $state.snapshot(old.query) as Query : { name: '', bar: false, run: false, sql };
  // svelte-ignore state_referenced_locally
  const all = scopes(host, old ? q : null, engines);
  let name = $state(q.name);
  let scope = $state((old && scopeOf(q, all)?.id) || all[0].id);
  let keys = $state(q.keys ?? '');
  let word = $state(q.word ?? '');
  let bar = $state(q.bar);
  let run = $state(q.run);
  let error = $state('');
  let saving = $state(false);
  let first: HTMLInputElement;
  onMount(() => first.focus());

  // The recorder, as Settings › Macros'.
  let recording = $state(false);
  let swallowUp = false;
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      e.preventDefault();
      e.stopPropagation();
      if (recording) recording = false;
      else onclose(null);
      return;
    }
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    const k = keysFromEvent(e);
    if (!k) return;
    const taken = keysTaken(e, os) || whyNotKeys(k);
    error = taken ? `${showKeys(k, os)}: ${taken}` : '';
    if (!taken) keys = k;
    recording = false;
    swallowUp = true;
  }

  async function save() {
    if (saving) return;
    const s = all.find((x) => x.id === scope) ?? all[0];
    if (!name.trim()) {
      error = 'Give it a name.';
      return first.focus();
    }
    // Taken by the app since it was given, or written in the file by hand.
    error = appHas(keys, os);
    if (error) return;
    const query: Query = { name: name.trim(), word: word.trim() || null, keys: keys || null, bar, run, engine: s.engine, hosts: s.hosts, groups: s.groups, sql: q.sql };
    saving = true;
    try {
      onclose(await invoke<string>('query_save', { file: old?.file ?? null, query }));
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window
  onkeydowncapture={onKey}
  onkeyupcapture={(e) => {
    if (swallowUp) e.preventDefault();
    swallowUp = false;
  }}
/>

<div class="back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
  <form
    class="box tk-dialog-box"
    role="dialog"
    aria-modal="true"
    aria-labelledby="query-title"
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <h2 id="query-title">{old ? 'Edit Query' : 'Save Query'}</h2>
    <div class="grid">
      <label for="q-name">Name</label>
      <input id="q-name" bind:value={name} bind:this={first} />
      <label for="q-scope">Applies to</label>
      <select id="q-scope" bind:value={scope}>
        {#each all as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
      </select>
      <span class="label">Shortcut</span>
      <span class="keys">
        <button type="button" class="tk-btn" class:tk-on={recording} onclick={() => (recording = !recording)}>{recording ? 'Press the keys…' : keys ? showKeys(keys, os) : 'None'}</button>
        {#if keys && !recording}<button type="button" class="tk-btn" onclick={() => (keys = '')}>Clear</button>{/if}
      </span>
      <label for="q-word">Short word</label>
      <input id="q-word" class="mono short" bind:value={word} />
      <span></span>
      <p class="help">Typed in the editor, it is offered to be replaced by the query.</p>
      <span></span>
      <div class="boxes">
        <label><input type="checkbox" bind:checked={bar} /> Show on the bar under the results</label>
        <label><input type="checkbox" bind:checked={run} /> Run when chosen</label>
        <p class="help">Its shortcut and its button on the bar then run it at once, read-only, instead of loading it.</p>
      </div>
    </div>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="tk-dialog-actions">
      <button class="tk-btn tk-dialog" type="button" onclick={() => onclose(null)}>Cancel</button>
      <button type="submit" class="tk-btn tk-dialog tk-primary" disabled={saving}>Save</button>
    </div>
  </form>
</div>

<style>
  .back {
    z-index: 1000;
  }
  .box.tk-dialog-box {
    width: min(460px, calc(100% - 32px));
  }
  .grid {
    display: grid;
    grid-template-columns: 90px 1fr;
    gap: 8px 10px;
    align-items: center;
    margin: 4px 0 12px;
  }
  label,
  .label {
    color: var(--text-secondary);
  }
  input:not([type='checkbox']) {
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    font: inherit;
    font-size: 12px;
  }
  select {
    min-width: 0;
  }
  input.mono {
    font-family: var(--font-mono);
  }
  input.short {
    width: 120px;
  }
  .keys {
    display: flex;
    gap: 6px;
  }
  .boxes {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .boxes label {
    display: flex;
    align-items: center;
    color: var(--text-primary);
  }
  .help {
    margin: -2px 0 2px;
    color: var(--text-tertiary);
    font-size: 11px;
    line-height: 1.4;
  }
  .error {
    margin: 0 0 10px;
    color: var(--danger);
    overflow-wrap: anywhere;
  }
</style>
