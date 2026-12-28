<script lang="ts">
  /**
   * A new saved query's name and settings (SKEIN-68), from the editor or the history; one that is there
   * is edited in Settings › Library, with the same fields. The core checks and writes its file.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { onMount } from 'svelte';
  import type { Host } from './hosts.svelte';
  import { appHas } from './appKeys';
  import KeysField from './KeysField.svelte';
  import LookField from './LookField.svelte';
  import { whyNotKeys } from './macros';
  import type { Platform } from './platform';
  import { keysTaken, scopes, type Engine, type Query } from './queries';

  let {
    sql,
    host,
    engines,
    os,
    onclose,
  }: {
    sql: string;
    /** The database it was written on. */
    host: Host | null;
    /** The kinds of database there are hosts of. */
    engines: Engine[];
    os: Platform;
    /** Its file once saved, else null. */
    onclose: (file: string | null) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  const all = scopes(host, null, engines);
  let name = $state('');
  let description = $state('');
  let icon = $state('');
  let color = $state('');
  let scope = $state(all[0].id);
  let keys = $state('');
  let word = $state('');
  let bar = $state(false);
  let run = $state(false);
  let error = $state('');
  let saving = $state(false);
  let first: HTMLInputElement;
  onMount(() => first.focus());

  let recording = $state(false);
  function onKey(e: KeyboardEvent) {
    // Escape ends the recording first (KeysField), or closes the colours.
    if (e.key !== 'Escape' || recording || e.defaultPrevented || document.querySelector('.tk-colour-pop')) return;
    e.preventDefault();
    e.stopPropagation();
    onclose(null);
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
    const query: Query = { name: name.trim(), description: description.trim() || null, icon: icon || null, color: color || null, word: word.trim() || null, keys: keys || null, bar, run, engine: s.engine, hosts: s.hosts, groups: s.groups, sql };
    saving = true;
    try {
      onclose(await invoke<string>('query_save', { file: null, query }));
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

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
    <h2 id="query-title">Save Query</h2>
    <div class="grid">
      <label for="q-name">Name</label>
      <input id="q-name" bind:value={name} bind:this={first} />
      <label for="q-description">Description</label>
      <input id="q-description" bind:value={description} maxlength="200" placeholder="One line, shown in the Library" />
      <label for="q-scope">Applies to</label>
      <select id="q-scope" bind:value={scope}>
        {#each all as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
      </select>
      <span class="label">Keys</span>
      <KeysField bind:value={keys} bind:recording {os} refuse={(e, k) => keysTaken(e, os) || whyNotKeys(k)} onrefused={(why) => (error = why)} />
      <span class="label top">Look</span>
      <LookField bind:icon bind:color name={name.trim() || 'New query'} kind="query" />
      <label for="q-word">Short word</label>
      <input id="q-word" class="mono short" bind:value={word} />
      <span></span>
      <p class="help">Typed in the editor, it is offered to be replaced by the query.</p>
      <span></span>
      <div class="boxes">
        <label><input type="checkbox" bind:checked={bar} /> Show on the bar under the results</label>
        <label><input type="checkbox" bind:checked={run} /> Run when chosen</label>
        <p class="help">A click in the Library, its shortcut and its button on the bar then run it at once, read-only, instead of loading it.</p>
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
    width: min(520px, calc(100% - 32px));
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
  .top {
    align-self: start;
    padding-top: 6px;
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
