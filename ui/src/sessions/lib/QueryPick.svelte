<script lang="ts">
  /** On which database a saved query opens, when it applies to several and none is in front. */
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { onMount } from 'svelte';

  let { name, running, databases, onanswer }: { name: string; running: boolean; databases: { host: string; label: string }[]; onanswer: (host: string | null) => void } = $props();
  let at = $state(0);
  let list: HTMLElement;
  onMount(() => list.focus());

  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') onanswer(null);
    else if (e.key === 'ArrowDown') at = Math.min(at + 1, databases.length - 1);
    else if (e.key === 'ArrowUp') at = Math.max(at - 1, 0);
    else if (e.key === 'Enter' && !(e.target as HTMLElement).closest('button')) onanswer(databases[at].host);
    else return;
    e.preventDefault();
    e.stopPropagation();
    list.children[at]?.scrollIntoView({ block: 'nearest' });
  }
</script>

<svelte:window onkeydowncapture={keys} />

<div class="back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
  <div class="box tk-dialog-box" role="dialog" aria-modal="true" aria-labelledby="pick-title">
    <h2 id="pick-title">{running ? 'Run' : 'Load'} “{name}” on which database?</h2>
    <div class="list" role="listbox" tabindex="0" aria-label="Databases" bind:this={list}>
      {#each databases as d, i (d.host)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="tk-list-row" class:tk-selected={i === at} role="option" aria-selected={i === at} tabindex="-1" onpointermove={() => (at = i)} onclick={() => onanswer(d.host)}>{d.label}</div>
      {/each}
    </div>
    <div class="tk-dialog-actions">
      <button class="tk-btn tk-dialog" type="button" onclick={() => onanswer(null)}>Cancel</button>
    </div>
  </div>
</div>

<style>
  .back {
    z-index: 1000;
  }
  .box.tk-dialog-box {
    width: min(380px, calc(100% - 32px));
  }
  h2 {
    overflow-wrap: anywhere;
  }
  .list {
    max-height: 40vh;
    margin: 4px 0 12px;
    overflow-y: auto;
    outline: none;
  }
</style>
