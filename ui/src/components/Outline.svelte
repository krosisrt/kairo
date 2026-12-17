<script lang="ts">
  /**
   * An outline rail: the headings of a markdown preview, or the symbols of a
   * code file (classes, functions, …) beside the source.
   *
   * Deliberately dumb: MainPanel collects the entries and tracks which one the
   * reader is in (the heading on screen, the symbol at the cursor); this only
   * draws them, keeping the current one in view.
   */
  import { tick } from 'svelte';
  import type { SymbolKind } from '$lib/tauri';
  import { KIND_STYLES } from '$lib/symbolKinds';

  interface Entry {
    id: string;
    /** Nesting: 1–6 for headings; 1 for top-level symbols, 2 for their members, … */
    level: number;
    text: string;
    /** A symbol's kind, drawn as its glyph. */
    kind?: SymbolKind;
  }

  interface Props {
    items: Entry[];
    activeId: string | null;
    onSelect: (id: string) => void;
    emptyText?: string;
    label?: string;
  }
  let { items, activeId, onSelect, emptyText = 'No headings', label = 'Document outline' }: Props = $props();

  // Indent relative to the shallowest entry present, so a document whose top
  // level is h2 doesn't start indented.
  const minLevel = $derived(
    items.length ? Math.min(...items.map((h) => h.level)) : 1
  );

  let rail = $state<HTMLElement>();
  $effect(() => {
    void activeId;
    tick().then(() => rail?.querySelector('.outline-item.active')?.scrollIntoView({ block: 'nearest' }));
  });
</script>

<nav class="outline-rail" aria-label={label} bind:this={rail}>
  {#if items.length === 0}
    <p class="outline-empty">{emptyText}</p>
  {:else}
    {#each items as h (h.id)}
      <button
        class="outline-item"
        class:active={h.id === activeId}
        style="padding-left:{10 + (h.level - minLevel) * 12}px"
        title={h.kind ? `${KIND_STYLES[h.kind].label} ${h.text}` : h.text}
        onclick={() => onSelect(h.id)}
      >
        {#if h.kind}
          {@const k = KIND_STYLES[h.kind]}
          <span class="outline-kind" style="color: {k.color}">{k.glyph}</span>
        {/if}
        {h.text}
      </button>
    {/each}
  {/if}
</nav>

<style>
  .outline-rail {
    width: 200px;
    flex-shrink: 0;
    align-self: stretch;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 6px 0;
    background: rgba(10, 10, 14, 0.30);
    border-left: 1px solid rgba(255, 255, 255, 0.05);
  }
  :global(:root[data-theme='light']) .outline-rail {
    background: rgba(220, 220, 228, 0.35);
    border-left: 1px solid rgba(0, 0, 0, 0.07);
  }

  .outline-item {
    display: block;
    width: 100%;
    padding: 3px 10px;
    border: none;
    border-left: 2px solid transparent;
    background: none;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    line-height: 1.45;
    text-align: left;
    /* One line per heading — the full text is in the tooltip. */
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
  }
  .outline-item:hover { color: var(--text-primary); background: var(--bg-item-hover); }
  .outline-item.active {
    color: var(--text-primary);
    border-left-color: var(--accent, #007aff);
    background: var(--bg-item-hover);
  }

  .outline-kind {
    display: inline-block;
    width: 14px;
    margin-right: 3px;
    text-align: center;
    font: 600 10px/1 var(--font-mono);
  }

  .outline-empty {
    margin: 8px 10px;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-style: italic;
  }
</style>
