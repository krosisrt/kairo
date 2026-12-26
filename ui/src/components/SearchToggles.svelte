<script lang="ts">
  import { withKey } from '$lib/shortcuts';
  /**
   * Match case / Whole word / Regex, as in VS Code. One shared setting (see
   * $lib/searchState): the title-bar search and the find bar show the same one.
   * With `names`, a fourth: Name, the title-bar search on file names only;
   * match case and whole word don't apply to names, so they grey out with it.
   */
  import { searchState } from '$lib/searchState.svelte';

  let { names = false }: { names?: boolean } = $props();
  const nameMode = $derived(names && searchState.namesOnly);
</script>

<span class="toggles">
  <button
    type="button"
    class="toggle"
    class:on={searchState.options.matchCase}
    aria-pressed={searchState.options.matchCase}
    disabled={nameMode}
    title="Match case"
    onmousedown={(e) => e.preventDefault()}
    onclick={() => searchState.toggle('matchCase')}
  >Aa</button>
  <button
    type="button"
    class="toggle word"
    class:on={searchState.options.wholeWord}
    aria-pressed={searchState.options.wholeWord}
    disabled={nameMode}
    title="Match whole word"
    onmousedown={(e) => e.preventDefault()}
    onclick={() => searchState.toggle('wholeWord')}
  >ab</button>
  <button
    type="button"
    class="toggle"
    class:on={searchState.options.regex}
    aria-pressed={searchState.options.regex}
    title="Use regular expression"
    onmousedown={(e) => e.preventDefault()}
    onclick={() => searchState.toggle('regex')}
  >.*</button>
  {#if names}
    <button
      type="button"
      class="toggle name"
      class:on={searchState.namesOnly}
      aria-pressed={searchState.namesOnly}
      title={withKey('Search file names only', 'toggleNames')}
      onmousedown={(e) => e.preventDefault()}
      onclick={() => searchState.toggleNamesOnly()}
    >Name</button>
  {/if}
</span>

<style>
  .toggles {
    display: inline-flex;
    align-items: center;
    gap: 1px;
    flex-shrink: 0;
  }
  .toggle {
    min-width: 19px;
    height: 17px;
    padding: 0 3px;
    border: 1px solid transparent;
    border-radius: 3px;
    background: none;
    color: var(--text-secondary);
    font: 600 10px/1 var(--font-mono);
    cursor: pointer;
  }
  .toggle:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .toggle:disabled { opacity: 0.35; cursor: default; background: none; }
  .toggle.name {
    margin-left: 3px;
    font-family: var(--font-system);
    font-size: 10px;
  }
  .toggle.on {
    color: var(--text-primary);
    border-color: var(--accent, #007aff);
    background: rgba(0, 122, 255, 0.15); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 18%, transparent);
  }
  /* "ab" with a bar under it: the whole-word symbol. */
  .toggle.word { text-decoration: underline; text-underline-offset: 2px; }
</style>
