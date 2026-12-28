<script lang="ts">
  import { isMac, withKey } from '$lib/shortcuts';
  /**
   * Find and replace in one document: the find row (query, options, hit
   * counter, previous / next, find in selection, select all hits, close) and,
   * when open, the replace row (replacement, preserve case, Replace, Replace
   * All). Replace syntax: $lib/replaceTemplate.
   *
   * Keys — find field: ⏎ next, ⇧⏎ previous, ⌥⏎ select all hits, ⌘⏎ replace
   * all; replace field: ⏎ replace, ⌘⏎ replace all; both: ↑ ↓ history. Esc is
   * left to the panel, which closes the bar.
   */
  import { ChevronDown, ChevronRight, ChevronUp, Replace, ReplaceAll, Search, TextCursor, TextSelect, X } from '$lib/icons';
  import SearchToggles from './SearchToggles.svelte';
  import { searchState } from '$lib/searchState.svelte';
  import { findHistory, replaceHistory, HistoryCursor } from '$lib/findHistory';

  interface Props {
    query: string;
    replacement: string;
    showReplace: boolean;
    /** Hits, and the current one's index (or -1). */
    total: number;
    current: number;
    /**
     * Whether replace (and the editor-only tools) apply: 'yes' in the source
     * editor of an editable document, 'readonly' when it can't be changed,
     * 'none' in a preview.
     */
    editable: 'yes' | 'readonly' | 'none';
    inSelection: boolean;
    /** Why the query can't run (an invalid regex). */
    error?: string | null;
    onPrev: () => void;
    onNext: () => void;
    onClose: () => void;
    onToggleSelection: () => void;
    onSelectAll: () => void;
    onReplace: () => void;
    onReplaceAll: () => void;
  }

  let {
    query = $bindable(''),
    replacement = $bindable(''),
    showReplace = $bindable(false),
    total, current, editable, inSelection, error = null,
    onPrev, onNext, onClose, onToggleSelection, onSelectAll, onReplace, onReplaceAll,
  }: Props = $props();

  let findInput: HTMLInputElement | undefined = $state();
  let replaceInput: HTMLInputElement | undefined = $state();

  const findCursor = new HistoryCursor(findHistory);
  const replaceCursor = new HistoryCursor(replaceHistory);

  const tools = $derived(editable !== 'none');
  const canReplace = $derived(editable === 'yes' && total > 0);
  const replaceTitle = $derived(editable === 'readonly' ? 'This document is read-only' : '');

  export function focusFind(select = true): void {
    findInput?.focus();
    if (select) findInput?.select();
  }

  export function focusReplace(): void {
    replaceInput?.focus();
    replaceInput?.select();
  }

  function remember(withReplacement: boolean) {
    findHistory.push(query);
    if (withReplacement) replaceHistory.push(replacement);
  }

  function replaceOne() {
    if (!canReplace) return;
    remember(true);
    onReplace();
  }

  function replaceAll() {
    if (!canReplace) return;
    remember(true);
    onReplaceAll();
  }

  function selectAll() {
    if (!tools || total === 0) return;
    remember(false);
    onSelectAll();
  }

  function stepHistory(e: KeyboardEvent, cursor: HistoryCursor, value: string, set: (v: string) => void): boolean {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return false;
    const next = e.key === 'ArrowUp' ? cursor.up(value) : cursor.down();
    if (next === null) return false;
    e.preventDefault();
    set(next);
    return true;
  }

  function onFindKeydown(e: KeyboardEvent) {
    if (stepHistory(e, findCursor, query, (v) => (query = v))) return;
    if (e.key !== 'Enter') return;
    e.preventDefault();
    if (e.altKey) selectAll();
    else if (e.metaKey || e.ctrlKey) { if (showReplace) replaceAll(); }
    else {
      remember(false);
      if (e.shiftKey) onPrev(); else onNext();
    }
  }

  function onReplaceKeydown(e: KeyboardEvent) {
    if (stepHistory(e, replaceCursor, replacement, (v) => (replacement = v))) return;
    if (e.key !== 'Enter') return;
    e.preventDefault();
    if (e.metaKey || e.ctrlKey) replaceAll();
    else replaceOne();
  }

  // Buttons keep the focus where it was (in a field, or in the editor).
  const keepFocus = (e: MouseEvent) => e.preventDefault();
</script>

<div class="find-wrap">
  <div class="find-row">
    {#if tools}
      <button
        class="tk-icon-btn tk-small twisty"
        onmousedown={keepFocus}
        onclick={() => (showReplace = !showReplace)}
        title={showReplace ? 'Hide replace' : withKey('Show replace', 'findReplace')}
        aria-expanded={showReplace}
      >
        {#if showReplace}<ChevronDown size={13} />{:else}<ChevronRight size={13} />{/if}
      </button>
    {:else}
      <span class="lead"><Search size={12} /></span>
    {/if}
    <input
      bind:this={findInput}
      bind:value={query}
      class="find-input"
      class:invalid={!!error}
      placeholder={inSelection ? 'Find in selection…' : 'Find in file…'}
      aria-label="Find in file"
      title={error ?? ''}
      spellcheck="false"
      autocomplete="off"
      oninput={() => findCursor.reset()}
      onkeydown={onFindKeydown}
    />
    <SearchToggles />
    <span class="match-counter" class:none={!!query && total === 0}>
      {total > 0 ? `${current + 1}/${total}` : (query ? (error ? 'error' : '0/0') : '')}
    </span>
    <button class="tk-icon-btn tk-small" onmousedown={keepFocus} onclick={onPrev} disabled={total === 0} title="Previous (⇧⏎)">
      <ChevronUp size={14} />
    </button>
    <button class="tk-icon-btn tk-small" onmousedown={keepFocus} onclick={onNext} disabled={total === 0} title="Next (⏎)">
      <ChevronDown size={14} />
    </button>
    {#if tools}
      <button
        class="tk-icon-btn tk-small"
        class:tk-on={inSelection}
        onmousedown={keepFocus}
        onclick={onToggleSelection}
        aria-pressed={inSelection}
        title={inSelection ? 'Find in the whole file' : 'Find in selection'}
      >
        <TextSelect size={14} />
      </button>
      <button class="tk-icon-btn tk-small" onmousedown={keepFocus} onclick={selectAll} disabled={total === 0} title="Select all matches (⌥⏎)">
        <TextCursor size={14} />
      </button>
    {/if}
    <button class="tk-icon-btn tk-small" onmousedown={keepFocus} onclick={onClose} title="Close (Esc)">
      <X size={14} />
    </button>
  </div>

  {#if tools && showReplace}
    <div class="find-row" title={replaceTitle}>
      <span class="lead"></span>
      <span class="replace-field">
        <input
          bind:this={replaceInput}
          bind:value={replacement}
          class="find-input"
          placeholder={searchState.options.regex ? 'Replace ($1, ${name}, \\n, \\U…)' : 'Replace'}
          aria-label="Replace with"
          spellcheck="false"
          autocomplete="off"
          disabled={editable === 'readonly'}
          oninput={() => replaceCursor.reset()}
          onkeydown={onReplaceKeydown}
        />
        <button
          type="button"
          class="toggle"
          class:on={searchState.preserveCase}
          aria-pressed={searchState.preserveCase}
          title="Preserve case"
          onmousedown={keepFocus}
          onclick={() => searchState.togglePreserveCase()}
        >AB</button>
      </span>
      <button class="text-btn" onmousedown={keepFocus} onclick={replaceOne} disabled={!canReplace} title="Replace (⏎)">
        <Replace size={13} /> Replace
      </button>
      <button class="text-btn" onmousedown={keepFocus} onclick={replaceAll} disabled={!canReplace} title="Replace all ({isMac ? '⌘' : 'Ctrl+'}⏎)">
        <ReplaceAll size={13} /> Replace All
      </button>
    </div>
  {/if}
</div>

<style>
  .find-wrap {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding: 4px 10px;
    border-bottom: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    flex-shrink: 0;
    color: var(--text-secondary);
  }
  .find-row {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .twisty, .lead {
    width: 18px !important;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .find-input {
    flex: 1;
    background: var(--bg-code);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    outline: none;
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    font-family: var(--font-system);
    padding: 3px 7px;
    min-width: 0;
  }
  .find-input:focus { border-color: var(--accent, #007aff); }
  .find-input.invalid { border-color: var(--red, #ff3b30); }
  .find-input::placeholder { color: var(--text-secondary); opacity: 0.6; }
  .find-input:disabled { opacity: 0.5; }

  .replace-field {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 3px;
  }

  .match-counter {
    font-size: 10px;
    color: var(--text-secondary);
    white-space: nowrap;
    min-width: 34px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .match-counter.none { color: var(--red, #ff3b30); }

  /* AB: the same look as the Aa / ab / .* toggles. */
  .toggle {
    min-width: 21px;
    height: 17px;
    padding: 0 3px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: none;
    color: var(--text-secondary);
    font: 600 10px/1 var(--font-mono);
    cursor: pointer;
    flex-shrink: 0;
  }
  .toggle:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .toggle.on {
    color: var(--text-primary);
    border-color: var(--accent, #007aff);
    background: rgba(0, 122, 255, 0.15); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 18%, transparent);
  }

  .text-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 21px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-primary);
    font-size: var(--font-size-xs);
    font-family: var(--font-system);
    white-space: nowrap;
    cursor: pointer;
    flex-shrink: 0;
  }
  .text-btn:hover:not(:disabled) { background: var(--bg-item-hover); }
  .text-btn:disabled { opacity: 0.4; cursor: default; }
</style>
