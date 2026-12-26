<script lang="ts" module>
  import type { SymbolKind } from '$lib/tauri';
  import type { Icon } from '$lib/icons';
  import { isMac } from '$lib/shortcuts';

  /** One row of the search field's list. */
  export interface OmniItem {
    key: string;
    /** The group it is shown under ("Files", "Commands"…). */
    section: string;
    label: string;
    /** Matched parts of `label`, drawn bold. */
    marks?: [number, number][];
    /** Beside the label, quieter: a folder, a menu. */
    description?: string;
    /** On the right: keys, a line. */
    detail?: string;
    /** A code symbol's kind (its glyph); or a file's kind (its icon). */
    symbolKind?: SymbolKind;
    fileKind?: string;
    /** A folder (its icon). */
    folder?: boolean;
    /** Another icon, and its colour (a host's). */
    icon?: Icon;
    color?: string | null;
    /** Shown, but nothing to run (a note such as "No symbols"). */
    disabled?: boolean;
    run?: () => void;
    /** ⌘⏎ (Ctrl on Linux), with ⇧ below: a host in a new pane; a saved query run instead of loaded. */
    beside?: (side: 'right' | 'down') => void;
    /** The same by a click, where that is something else. */
    besideClick?: () => void;
    /** ⌥⏎: Connect with Debug…. */
    debug?: () => void;
  }

  /** Where a press or a click opens: ⌘ (Ctrl on Linux) right, with ⇧ below; null: as usual. */
  export const sideOf = (e: KeyboardEvent | MouseEvent): 'right' | 'down' | null =>
    (isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey) ? (e.shiftKey ? 'down' : 'right') : null;
</script>

<script lang="ts">
  /**
   * The list under the title-bar search field (⌘K): files by name, symbols,
   * commands and the content search, in sections. The field keeps the focus
   * and the keys (App moves `selected`); clicks here never take the focus.
   */
  import { tick } from 'svelte';
  import { KIND_STYLES } from '$lib/symbolKinds';
  import { Folder } from '$lib/icons';
  import { kindIcon, kindClass } from '$lib/fileKind.svelte';

  interface Props {
    items: OmniItem[];
    /** The highlighted row; -1 = none. */
    selected: number;
    /** Key hints along the bottom. */
    hints: string[];
    onPick: (index: number, side: 'right' | 'down' | null) => void;
    onHover: (index: number) => void;
  }

  let { items, selected, hints, onPick, onHover }: Props = $props();
  let list = $state<HTMLElement>();

  $effect(() => {
    void selected;
    tick().then(() => list?.querySelector('.selected')?.scrollIntoView({ block: 'nearest' }));
  });

  /** The label split into plain and matched parts (as text, never HTML). */
  function parts(text: string, marks: [number, number][] | undefined): { text: string; hit: boolean }[] {
    const out: { text: string; hit: boolean }[] = [];
    let pos = 0;
    for (const [s, e] of marks ?? []) {
      if (s < pos || e <= s) continue;
      if (s > pos) out.push({ text: text.slice(pos, s), hit: false });
      out.push({ text: text.slice(s, e), hit: true });
      pos = e;
    }
    if (pos < text.length) out.push({ text: text.slice(pos), hit: false });
    return out;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="omnibox tk-popover" onmousedown={(e) => e.preventDefault()}>
  <div class="om-list" bind:this={list} role="listbox" aria-label="Results">
    {#each items as item, i (item.key)}
      {#if i === 0 || items[i - 1].section !== item.section}
        <div class="om-section" role="presentation">{item.section}</div>
      {/if}
      <button
        class="om-item tk-list-row"
        class:selected={i === selected}
        class:tk-selected={i === selected}
        class:disabled={item.disabled}
        role="option"
        aria-selected={i === selected}
        aria-disabled={item.disabled}
        tabindex="-1"
        onmousemove={() => { if (!item.disabled && i !== selected) onHover(i); }}
        onclick={(e) => { if (!item.disabled) onPick(i, sideOf(e)); }}
      >
        {#if item.symbolKind}
          {@const k = KIND_STYLES[item.symbolKind]}
          <span class="om-kind" style="color: {k.color}" title={k.label}>{k.glyph}</span>
        {:else if item.folder}
          <span class="om-icon"><Folder size={13} /></span>
        {:else if item.icon}
          {@const Own = item.icon}
          <span class="om-icon" style:color={item.color}><Own size={13} /></span>
        {:else if item.fileKind}
          {@const Icon = kindIcon(item.fileKind)}
          <span class="om-icon {kindClass(item.fileKind)}"><Icon size={13} /></span>
        {/if}
        <span class="om-label">{#each parts(item.label, item.marks) as p, k (k)}{#if p.hit}<b>{p.text}</b>{:else}{p.text}{/if}{/each}</span>
        {#if item.description}<span class="om-desc">{item.description}</span>{/if}
        {#if item.detail}<span class="om-detail">{item.detail}</span>{/if}
      </button>
    {/each}
  </div>
  {#if hints.length}
    <div class="om-hints">
      {#each hints as h, i (i)}<span>{h}</span>{/each}
    </div>
  {/if}
</div>

<style>
  /* Hangs from the title-bar field, which is centred in the window (30px bar). */
  .omnibox {
    position: fixed;
    top: 33px;
    left: 50%;
    transform: translateX(-50%);
    width: min(540px, calc(100vw - 24px));
    max-height: min(460px, calc(100vh - 80px));
    display: flex;
    flex-direction: column;
    z-index: 60;
    /* The family's popover (theme-kit .tk-popover: the raised surface, radius 8, the popover
       shadow, 4 px inside); its rows are .tk-list-row. */
    overflow: hidden;
    font-family: var(--font-system);
    -webkit-app-region: no-drag;
  }
  .om-list { overflow-y: auto; }
  .om-section {
    padding: 7px 8px 3px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-secondary);
  }
  .om-item {
    width: 100%;
    border: none;
    background: none;
    color: var(--text-primary);
    font-family: inherit;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .om-item.selected .om-desc,
  .om-item.selected .om-detail,
  .om-item.selected .om-kind,
  .om-item.selected .om-icon { color: inherit !important; opacity: 0.85; }
  .om-item.disabled { cursor: default; color: var(--text-secondary); font-style: italic; }
  .om-kind {
    flex-shrink: 0;
    width: 16px;
    text-align: center;
    font: 600 11px/1 var(--font-mono);
  }
  .om-icon { display: flex; align-items: center; flex-shrink: 0; }
  .om-label {
    flex-shrink: 0;
    max-width: 60%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .om-label b { font-weight: 700; color: var(--accent-line, #007aff); }
  .om-item.selected .om-label b { color: inherit; }
  .om-desc {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
  }
  .om-detail {
    flex-shrink: 0;
    margin-left: auto;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }
  .om-hints {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    padding: 6px 12px;
    border-top: 1px solid var(--border-divider);
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
</style>
