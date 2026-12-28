<script lang="ts">
  /**
   * The aliases in the Library (SKEIN-49): those that expand in the terminal in front, the others folded; a
   * click types the expansion, + adds one for every session or this host, Edit opens their table.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { Segmented } from '@krosis/theme-kit/svelte';
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import type { AliasData } from './macroEdit';
  import { aliasLibrary, aliasTypeText, newAliasProblem, searchAliases, withNewAlias, type AliasSnippet } from './snippets';

  let {
    aliases,
    aliasWarnings,
    here: hereAliases,
    aliasHost,
    query,
    ontypetext,
    oneditaliases,
    onnote,
  }: {
    aliases: AliasData[];
    aliasWarnings: string[];
    /** The ones that expand in the terminal in front (empty: none is). */
    here: AliasData[];
    /** The host "this host only" names in aliases.toml, or null (no terminal). */
    aliasHost: string | null;
    /** What is looked for. */
    query: string;
    /** Types text into the terminal in front; why not, or null. */
    ontypetext: (text: string) => string | null;
    /** Settings › Library › Aliases. */
    oneditaliases: () => void;
    onnote: (text: string) => void;
  } = $props();

  let aliasOthersOpen = $state(false);
  const allAliases = $derived(aliasLibrary(aliases, hereAliases));
  const shownAliases = $derived(searchAliases(allAliases, query));
  const aliasMine = $derived(shownAliases.filter((a) => a.here));
  const aliasOthers = $derived(shownAliases.filter((a) => !a.here));
  const aliasOthersShown = $derived(aliasOthersOpen || (query.trim() !== '' && aliasMine.length === 0));
  const aliasKey = (a: AliasSnippet) => `${a.alias.name}\n${a.where}\n${a.alias.expansion}`;
  /** "this host" in words: a local shell's tab is `local`. */
  const hostWords = $derived(aliasHost === 'local' ? 'local shells' : aliasHost);

  function typeAlias(a: AliasSnippet) {
    onnote(ontypetext(aliasTypeText(a.alias.expansion)) ?? '');
  }

  // Add: a word and what it expands to, for every session or this host only.
  let adding = $state(false);
  let newName = $state('');
  let newExpansion = $state('');
  let newScope = $state<'all' | 'host'>('all');
  let tried = $state(false);
  let saving = $state(false);
  let wordEl: HTMLInputElement | undefined = $state();
  const addHost = $derived(newScope === 'host' ? aliasHost : null);
  const addProblem = $derived(
    aliasWarnings.length
      ? 'aliases.toml has a problem Kairo could not read past: fix it in Settings › Library › Aliases first.'
      : newAliasProblem(newName, newExpansion, addHost, aliases),
  );
  // Shown once both fields hold something, or after Add was pressed.
  const shownProblem = $derived(addProblem && (tried || aliasWarnings.length > 0 || (newName.trim() !== '' && newExpansion.trim() !== '')) ? addProblem : null);

  export async function startAdd() {
    onnote('');
    adding = true;
    newName = '';
    newExpansion = '';
    newScope = 'all';
    tried = false;
    await tick();
    wordEl?.focus();
  }
  function cancelAdd() {
    adding = false;
  }
  async function addAlias() {
    if (addProblem) {
      tried = true;
      return;
    }
    saving = true;
    try {
      // The pane and this list follow the file through `hosts-changed`.
      await invoke('aliases_save', { aliases: withNewAlias(aliases, newName, newExpansion, addHost) });
      adding = false;
    } catch (e) {
      onnote(`The alias was not saved: ${e}`);
    } finally {
      saving = false;
    }
  }
  function formKeys(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      cancelAdd();
    }
  }

</script>

{#snippet aliasRow(a: AliasSnippet)}
  <li class="entry alias" class:elsewhere={!a.here}>
    <button type="button" class="main" onclick={() => typeAlias(a)} title="Type {aliasTypeText(a.alias.expansion)} in this tab">
      <span class="line1">
        <span class="name mono">{a.alias.name}</span>
        <span class="arrow" aria-hidden="true">→</span>
        <code class="send">{a.alias.expansion}</code>
      </span>
      {#if !a.here}<span class="where">{a.where}</span>{/if}
    </button>
    <span class="actions">
      <button type="button" class="tk-icon-btn tk-small" onclick={oneditaliases} aria-label="Edit the aliases" title="Edit in Settings › Library › Aliases"
        ><Icon name="edit" size={12} /></button
      >
    </span>
  </li>
{/snippet}

<h3 class="group with-action">
  Aliases
  <span class="grow"></span>
  <button type="button" class="tk-icon-btn tk-small" onclick={() => void startAdd()} disabled={adding} aria-label="Add an alias" title="Add an alias"
    ><Icon name="plus" size={12} /></button
  >
</h3>
{#if adding}
  <form
    class="add"
    aria-label="Add an alias"
    onsubmit={(e) => {
      e.preventDefault();
      void addAlias();
    }}
    onkeydown={formKeys}
  >
    <div class="fields">
      <input bind:this={wordEl} bind:value={newName} class="mono word" placeholder="lls" aria-label="Word" spellcheck="false" autocomplete="off" />
      <span class="arrow" aria-hidden="true">→</span>
      <input bind:value={newExpansion} class="mono" placeholder="ls -lathr" aria-label="Expands to" spellcheck="false" autocomplete="off" />
    </div>
    {#if aliasHost}
      <Segmented
        label="Where it expands"
        bind:value={newScope}
        options={[
          { value: 'all', label: 'Every session' },
          { value: 'host', label: 'This host' },
        ]}
      />
    {/if}
    <p class="hint">
      {addHost ? `Only in sessions on ${hostWords}.` : 'In every session, on every host and in local shells.'} Typed at the start of a line, it expands when you
      press Enter.
    </p>
    {#if shownProblem}<p class="problem" role="alert">{shownProblem}</p>{/if}
    <div class="add-actions">
      <button type="button" class="tk-btn" onclick={cancelAdd}>Cancel</button>
      <button type="submit" class="tk-btn tk-primary" disabled={saving}>Add</button>
    </div>
  </form>
{/if}
<ul>
  {#each aliasMine as a (aliasKey(a))}
    {@render aliasRow(a)}
  {:else}
    {#if !adding}
      <li class="empty">
        {#if query.trim() && aliases.length}
          No alias here matches.
        {:else if aliases.length}
          No alias expands in this tab.
        {:else}
          No aliases yet: a word you type at the start of a line, expanded when you press Enter, such as
          <code>lls</code> → <code>ls -lathr</code>.
        {/if}
        <button type="button" class="link" onclick={() => void startAdd()}>Add alias…</button>
      </li>
    {/if}
  {/each}
</ul>
{#if aliasOthers.length}
  <button type="button" class="group fold" onclick={() => (aliasOthersOpen = !aliasOthersOpen)} aria-expanded={aliasOthersShown}>
    <span class="chev" class:open={aliasOthersShown}><Icon name="right" size={11} /></span>
    Other hosts <span class="count">{aliasOthers.length}</span>
  </button>
  {#if aliasOthersShown}
    <ul>
      {#each aliasOthers as a (aliasKey(a))}
        {@render aliasRow(a)}
      {/each}
    </ul>
  {/if}
{/if}

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  /* Aliases (SKEIN-49). */
  .group.with-action {
    margin: 10px 2px 2px 6px;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .arrow {
    flex: none;
    color: var(--text-tertiary);
  }
  .alias .main,
  .alias.elsewhere .main {
    cursor: pointer;
  }
  .alias .line1 .send {
    flex: 1 1 auto;
    min-width: 0;
  }
  .alias .name {
    flex: none;
    max-width: 40%;
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 2px 4px 6px;
    padding: 8px;
    background: var(--bg-raised);
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
  }
  .fields {
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .fields input {
    box-sizing: border-box;
    flex: 1 1 auto;
    min-width: 0;
    height: 24px;
    padding: 0 8px;
    background: var(--bg-app);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 5px;
    font-size: 11px;
  }
  .fields input.word {
    flex: 0 0 76px;
  }
  .hint {
    margin: 0;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .problem {
    margin: 0;
    color: var(--danger);
    font-size: 11px;
  }
  .add-actions {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .empty code {
    font-family: var(--font-mono);
    font-size: 11px;
  }
</style>
