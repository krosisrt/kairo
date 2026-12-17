<script lang="ts">
  /**
   * A small list to choose from, over the editor: several definitions of a
   * name, the symbols of a file. ↑/↓ move, Enter picks, Esc closes. With
   * `filter`, typing narrows the list (letters in order, as in VS Code).
   */
  import { onMount, tick } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import type { SymbolKind } from '$lib/tauri';
  import { KIND_STYLES } from '$lib/symbolKinds';

  export interface PickItem {
    label: string;
    /** Beside the label, quieter: a container, a path. */
    description?: string;
    /** On the right: a line number, say. */
    detail?: string;
    kind?: SymbolKind;
    /** Nesting, shown while nothing is typed. */
    indent?: number;
  }

  interface Props {
    items: PickItem[];
    title?: string;
    filter?: boolean;
    placeholder?: string;
    /** Told what is typed: for a list the caller fetches (it then filters, not this). */
    onQuery?: (query: string) => void;
    emptyText?: string;
    onPick: (index: number) => void;
    onClose: () => void;
  }

  let {
    items, title, filter = false, placeholder = '', onQuery, emptyText = 'Nothing matches', onPick, onClose,
  }: Props = $props();

  let query = $state('');
  let selected = $state(0);
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();

  /** Letters of `q` in order in `s`; consecutive and word-start letters score higher. */
  function score(s: string, q: string): number {
    if (!q) return 0;
    const lower = s.toLowerCase();
    let at = 0, total = 0, run = 0;
    for (const ch of q.toLowerCase()) {
      const i = lower.indexOf(ch, at);
      if (i < 0) return -1;
      run = i === at ? run + 1 : 1;
      const wordStart = i === 0 || /[^a-z0-9]/i.test(s[i - 1]) || (s[i] !== lower[i] && s[i - 1] === lower[i - 1]);
      total += run * 2 + (wordStart ? 3 : 0) - Math.min(i - at, 3);
      at = i + 1;
    }
    return total;
  }

  const shown = $derived.by(() => {
    const all = items.map((item, index) => ({ item, index }));
    if (!filter || !query.trim()) return all;
    const q = query.trim();
    return all
      .map((e) => ({ ...e, s: score(e.item.label, q) }))
      .filter((e) => e.s >= 0)
      .sort((a, b) => b.s - a.s || a.index - b.index);
  });

  $effect(() => { void query; selected = 0; });
  $effect(() => { onQuery?.(query); });

  async function keepInView() {
    await tick();
    list?.querySelector('.selected')?.scrollIntoView({ block: 'nearest' });
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      selected = Math.min(selected + 1, shown.length - 1);
      keepInView();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      selected = Math.max(selected - 1, 0);
      keepInView();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const pick = shown[selected];
      if (pick) onPick(pick.index);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
    }
  }

  onMount(() => {
    (filter ? input : list)?.focus();
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="quick-pick tk-popover" transition:fadeMotion|global onkeydown={onKeydown} onfocusout={(e) => {
  // Clicking elsewhere closes it; moving between its own parts doesn't.
  if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) onClose();
}}>
  {#if title}<div class="qp-title">{title}</div>{/if}
  {#if filter}
    <input class="qp-input tk-popover-field" bind:this={input} bind:value={query} {placeholder} spellcheck="false" autocomplete="off" />
  {/if}
  <div class="qp-list" bind:this={list} tabindex="-1" role="listbox">
    {#each shown as { item, index }, i (index)}
      <button
        class="qp-item tk-list-row"
        class:selected={i === selected}
        class:tk-selected={i === selected}
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        style={item.indent && !query.trim() ? `padding-left: ${8 + item.indent * 14}px` : undefined}
        onmousemove={() => (selected = i)}
        onclick={() => onPick(index)}
      >
        {#if item.kind}
          {@const k = KIND_STYLES[item.kind]}
          <span class="qp-kind" style="color: {k.color}" title={k.label}>{k.glyph}</span>
        {/if}
        <span class="qp-label">{item.label}</span>
        {#if item.description}<span class="qp-desc">{item.description}</span>{/if}
        {#if item.detail}<span class="qp-detail">{item.detail}</span>{/if}
      </button>
    {:else}
      <div class="qp-empty">{emptyText}</div>
    {/each}
  </div>
</div>

<style>
  .quick-pick {
    position: absolute;
    top: 8px;
    left: 50%;
    transform: translateX(-50%);
    width: min(560px, calc(100% - 32px));
    max-height: min(420px, 70%);
    display: flex;
    flex-direction: column;
    z-index: 30;
    /* The family's popover (theme-kit .tk-popover); its rows are .tk-list-row. */
    overflow: hidden;
  }
  .qp-title {
    padding: 7px 10px 5px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
  .qp-input {
    margin: 6px 8px;
    padding: 5px 8px;
    border: 1px solid var(--border-divider);
    border-radius: 5px;
    background: rgba(0, 0, 0, 0.2);
    color: var(--text-primary);
    font: inherit;
    font-size: var(--font-size-sm);
    outline: none;
  }
  .qp-input:focus { border-color: var(--accent); }
  .qp-list {
    overflow-y: auto;
    outline: none;
  }
  .qp-item {
    width: 100%;
    border: none;
    background: none;
    color: var(--text-primary);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  /* On the selected row (the accent) the details take its on-accent colour, whatever the accent. */
  .qp-item.selected .qp-kind,
  .qp-item.selected .qp-desc,
  .qp-item.selected .qp-detail { color: inherit !important; opacity: 0.85; }
  .qp-kind {
    flex-shrink: 0;
    width: 16px;
    text-align: center;
    font: 600 11px/1 var(--font-mono);
  }
  .qp-label {
    flex-shrink: 0;
    max-width: 50%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
  }
  .qp-desc {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    text-align: left;
  }
  .qp-detail {
    flex-shrink: 0;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  :global(:root[data-theme="light"]) .qp-input { background: rgba(255, 255, 255, 0.8); }

  .qp-empty {
    padding: 8px 10px;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-style: italic;
  }
</style>
