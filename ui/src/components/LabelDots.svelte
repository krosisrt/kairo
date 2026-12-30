<script lang="ts">
  /** A file's labels on its row: a dot each, three at most, then how many more. Their names are in the row's tooltip. */
  import { MAX_DOTS, labelWords } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';

  let { path }: { path: string } = $props();
  const own = $derived(labels.of(path));
</script>

{#if own.length}
  <span class="dots" role="img" aria-label={labelWords(own)}>
    {#each own.slice(0, MAX_DOTS) as l (l.id)}<span class="dot" style:background={l.colour}></span>{/each}
    {#if own.length > MAX_DOTS}<span class="more">+{own.length - MAX_DOTS}</span>{/if}
  </span>
{/if}

<style>
  .dots {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: none;
    margin-left: auto;
    padding-left: 4px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    /* A pale colour on a pale ground, and any on the selected row. */
    box-shadow: 0 0 0 0.5px color-mix(in srgb, currentColor 35%, transparent);
  }
  :global(.tk-side-row.tk-selected) .dot { box-shadow: 0 0 0 1px currentColor; }
  .more { font-size: 10px; opacity: 0.75; }
</style>
