<script lang="ts">
  import SearchToggles from './SearchToggles.svelte';
  import { searchState } from '$lib/searchState.svelte';

  interface Props {
    value: string;
    onchange: (v: string) => void;
    placeholder?: string;
    hideIcon?: boolean;
    /** Show the match case / whole word / regex toggles. */
    toggles?: boolean;
    /** Key chip shown at rest (e.g. "⌘/"), in place of the toggles. */
    shortcut?: string;
    /** ⇧⏎ in the field: take the query further (to the Find & Replace view). */
    onShiftEnter?: (value: string) => void;
    /** Show the Name toggle too, and answer ⌥⌘N (the title-bar search). */
    names?: boolean;
    /** A key in the field, before the field's own handling; true = handled. */
    onKey?: (e: KeyboardEvent) => boolean;
    /** The field gained or lost focus. */
    onFocusChange?: (focused: boolean) => void;
  }

  let {
    value = $bindable(''),
    onchange,
    placeholder = 'Search…',
    hideIcon = false,
    toggles = false,
    shortcut,
    onShiftEnter,
    names = false,
    onKey,
    onFocusChange,
  }: Props = $props();

  const nameMode = $derived(names && searchState.namesOnly);

  let input: HTMLInputElement | undefined = $state();
  let focused = $state(false);
  /**
   * The toggles take the space the placeholder needs, so at rest (empty, not
   * focused, no option on) they give way to the shortcut chip. An option that
   * is on stays visible: it changes what a search finds.
   */
  const anyOption = $derived(Object.values(searchState.options).some(Boolean) || nameMode);
  const showToggles = $derived(toggles && (focused || !!value || anyOption || !shortcut));

  function handleInput(e: Event) {
    value = (e.target as HTMLInputElement).value;
    onchange(value);
  }

  function clear() {
    value = '';
    if (input) input.value = '';
    onchange('');
    // blur so containers that expand on focus collapse back down
    input?.blur();
  }

  // Keyboard shortcut: ⌘K and ⌘/ focus the input from anywhere; plain ⌘F does
  // too unless an open document claimed it for find-in-file (MainPanel stops
  // that event from reaching here). ⌥⌘N switches the Name toggle.
  //
  // The modifier is required: "/" alone used to focus the search, which
  // swallowed the character whenever it was typed into a document.
  function onWindowKeydown(e: KeyboardEvent) {
    if (!(e.metaKey || e.ctrlKey)) return;
    if (names && e.altKey && !e.shiftKey && e.code === 'KeyN') {
      e.preventDefault();
      searchState.toggleNamesOnly();
      return;
    }
    if (!e.shiftKey && !e.altKey && e.code === 'KeyK') {
      if (e.defaultPrevented) return;
      e.preventDefault();
      input?.focus();
      input?.select();
      return;
    }
    if (e.key !== '/' && e.key.toLowerCase() !== 'f') return;
    // ⇧⌘F is Find in Files, ⌥⌘F find and replace: not this field.
    if (e.key !== '/' && (e.shiftKey || e.altKey)) return;
    e.preventDefault();
    input?.focus();
    input?.select();
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="search-wrap" class:no-icon={hideIcon} class:with-toggles={showToggles} class:with-names={showToggles && names}>
  {#if nameMode}
    <!-- A page: the field matches file names only. -->
    <svg class="icon-search" class:hidden={hideIcon} width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" aria-hidden="true">
      <path d="M4 1.5h5.5L13 5v9.5H4z"/>
      <path d="M9.5 1.5V5H13"/>
    </svg>
  {:else}
    <svg class="icon-search" class:hidden={hideIcon} width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
      <circle cx="7" cy="7" r="5"/>
      <line x1="11" y1="11" x2="15" y2="15"/>
    </svg>
  {/if}

  <input
    bind:this={input}
    type="search"
    class="search-input"
    {placeholder}
    {value}
    oninput={handleInput}
    onkeydown={(e) => {
      if (onKey?.(e)) return;
      if (e.key === 'Enter' && e.shiftKey && onShiftEnter && value.trim()) {
        e.preventDefault();
        onShiftEnter(value);
      }
    }}
    onfocus={() => { focused = true; onFocusChange?.(true); }}
    onblur={() => { focused = false; onFocusChange?.(false); }}
    autocomplete="off"
    autocorrect="off"
    spellcheck="false"
  />

  {#if showToggles}
    <!-- mousedown keeps focus in the field, so clicking a toggle doesn't hide them -->
    <span class="toggles-slot" onmousedown={(e) => e.preventDefault()} role="presentation"><SearchToggles {names} /></span>
  {:else if shortcut && !value}
    <kbd class="shortcut" aria-hidden="true">{shortcut}</kbd>
  {/if}

  {#if value}
    <button class="clear-btn" onclick={clear} aria-label="Clear search" tabindex="-1">
      <svg width="8" height="8" viewBox="0 0 10 10" fill="none">
        <path d="M1.5 1.5l7 7M8.5 1.5l-7 7" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"/>
      </svg>
    </button>
  {/if}
</div>

<style>
  .search-wrap {
    position: relative;
    display: flex;
    align-items: center;
    margin: 8px 10px;
  }

  .icon-search {
    position: absolute;
    left: 8px;
    color: var(--text-secondary);
    pointer-events: none;
    flex-shrink: 0;
  }
  .icon-search.hidden { display: none; }

  .search-input {
    width: 100%;
    padding: 6px 28px 6px 28px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background: var(--bg-panel);
    color: var(--text-primary);
    font-size: var(--font-size-md);
    font-family: var(--font-system);
    outline: none;
    -webkit-appearance: none;
    appearance: none;
  }
  .no-icon .search-input { padding-left: 10px; }
  .with-toggles .search-input { padding-right: 92px; }
  .with-names .search-input { padding-right: 128px; }
  .toggles-slot {
    position: absolute;
    right: 25px;
    display: flex;
    align-items: center;
  }
  .shortcut {
    position: absolute;
    right: 8px;
    padding: 0 5px;
    font-family: var(--font-system);
    font-size: var(--font-size-xs);
    line-height: 16px;
    color: var(--text-secondary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    background: var(--bg-sidebar);
    pointer-events: none;
  }
  .search-input:focus {
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(0, 122, 255, 0.2); /* fallback */
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent, #007aff) 20%, transparent);
  }
  .search-input::placeholder { color: var(--text-secondary); }
  /* Remove the native clear button from WebKit */
  .search-input::-webkit-search-cancel-button { display: none; }

  .clear-btn {
    position: absolute;
    right: 7px;
    display: grid;
    place-items: center;
    width: 14px;
    height: 14px;
    border: none;
    border-radius: 50%;
    background: var(--text-secondary);
    color: rgba(0, 0, 0, 0.8);
    cursor: pointer;
    padding: 0;
    opacity: 0.75;
  }
  .clear-btn:hover { opacity: 1; }
</style>
