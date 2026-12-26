<script lang="ts">
  /**
   * A database's query history (SKEIN-68, docs/postgres/PROPOSAL.md §4): the statements run on it,
   * the last first, in a popover with a search field. A choice goes into the editor and is never
   * run. Without results: only when, how long and how many rows.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { onMount, tick } from 'svelte';
  import Icon from './Icon.svelte';
  import { findRan, oneLine, rowsText, took, ranText, type Ran } from './databases';

  let {
    of,
    kept,
    onpick,
    onsave,
    onclear,
    onclose,
  }: {
    /** The host or the file it is of. */
    of: { host: string } | { file: string };
    /** The host keeps a history (its switch, in the host's fields). */
    kept: boolean;
    onpick: (sql: string) => void;
    /** Save as Query… */
    onsave: (sql: string) => void;
    onclear: () => void;
    /** `refocus`: closed by the keyboard, so the editor takes the keys. */
    onclose: (refocus: boolean) => void;
  } = $props();

  let all = $state.raw<Ran[] | null>(null);
  let error = $state('');
  let typed = $state('');
  let at = $state(0);
  let box: HTMLElement;
  let field: HTMLInputElement;
  let list: HTMLElement | undefined = $state();
  const found = $derived(findRan(all ?? [], typed));

  onMount(() => {
    field.focus();
    invoke<Ran[]>('db_history', { ...of })
      .then((r) => (all = r))
      .catch((e) => (error = String(e)));
  });

  function outcome(r: Ran): string {
    if (r.outcome === 'done') return `${rowsText(r.rows, r.more)}, ${took(r.elapsedMs)}`;
    // `unknown`: the connection went while it was being committed.
    const said = { failed: 'failed', stopped: 'stopped', rolledback: 'rolled back', unknown: 'may be done or not' }[r.outcome];
    return `${said}, ${took(r.elapsedMs)}`;
  }

  function step(by: number) {
    at = Math.max(0, Math.min(found.length - 1, at + by));
    void tick().then(() => list?.querySelector('.tk-selected')?.scrollIntoView({ block: 'nearest' }));
  }

  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose(true);
    else if (e.key === 'ArrowDown') step(1);
    else if (e.key === 'ArrowUp') step(-1);
    else if (e.key === 'PageDown') step(10);
    else if (e.key === 'PageUp') step(-10);
    else if (e.key === 'Enter' && !e.isComposing && !(e.target as HTMLElement).closest('footer')) {
      const r = found[at];
      if (r) onpick(r.sql);
    } else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window
  onpointerdowncapture={(e) => {
    // The History button closes it itself.
    if (!box.contains(e.target as Node) && !(e.target as Element).closest?.('.history-btn')) onclose(false);
  }}
/>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="query-history tk-popover" role="dialog" aria-label="Query history" tabindex="-1" bind:this={box} onkeydown={keys} transition:fadeMotion>
  <input
    class="tk-popover-field"
    placeholder="Find a statement…"
    aria-label="Find a statement"
    spellcheck="false"
    autocomplete="off"
    bind:this={field}
    bind:value={typed}
    oninput={() => (at = 0)}
  />
  {#if error}
    <p class="say">{error}</p>
  {:else if all && !found.length}
    <p class="say">{typed.trim() ? 'No statement holds that.' : kept ? 'Nothing has run here yet.' : 'The history is off for this host (Edit… in its details).'}</p>
  {:else}
    <div class="list" role="listbox" aria-label="Statements" bind:this={list}>
      {#each found as r, i (r.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="tk-list-row" class:tk-selected={i === at} role="option" aria-selected={i === at} tabindex="-1" title={r.sql.slice(0, 2000)} onpointermove={() => (at = i)} onclick={() => onpick(r.sql)}>
          <span class="sql">{oneLine(r.sql)}</span>
          <span class="how">{outcome(r)}</span>
          <span class="when">{ranText(r.ranAt)}</span>
          {#if i === at}
            <button
              class="tk-icon-btn tk-small"
              tabindex="-1"
              aria-label="Save as Query…"
              title="Save as Query…"
              onclick={(e) => {
                e.stopPropagation();
                onsave(r.sql);
              }}><Icon name="save" size={12} /></button
            >
          {/if}
        </div>
      {/each}
    </div>
  {/if}
  <footer>
    <span>A choice goes into the editor; it does not run. Statements with PASSWORD, or with a login in an address, are not kept.</span>
    <button class="tk-btn" disabled={!all?.length} onclick={onclear}>Clear History…</button>
  </footer>
</div>

<style>
  .query-history {
    position: absolute;
    top: calc(var(--bar-height) + 2px);
    right: 8px;
    z-index: 20;
    display: flex;
    flex-direction: column;
    width: min(640px, calc(100% - 16px));
    max-height: min(420px, calc(100% - var(--bar-height) - 12px));
  }
  input {
    flex: none;
    height: 28px;
    padding: 0 8px;
    border: 0;
    border-bottom: 1px solid var(--border-divider);
    background: transparent;
    color: var(--text-primary);
    font: inherit;
  }
  .list {
    flex: 1;
    min-height: 0;
    padding: 4px 0;
    overflow-y: auto;
  }
  .sql {
    flex: 1;
    font-family: var(--font-mono);
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .how,
  .when {
    flex: none;
    color: var(--text-tertiary);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .tk-selected .how,
  .tk-selected .when {
    color: inherit;
  }
  .say {
    margin: 0;
    padding: 12px 8px;
    color: var(--text-secondary);
  }
  footer {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 0 8px;
    border-top: 1px solid var(--border-divider);
    color: var(--text-tertiary);
    font-size: 11px;
  }
  footer span {
    flex: 1;
  }
</style>
