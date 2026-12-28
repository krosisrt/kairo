<script lang="ts">
  /**
   * Settings › Library (SKEIN-13, docs/macros/PLAN.md; docs/commands/PROPOSAL.md): one file per macro in
   * `macros/`, one per saved query in `queries/`, the aliases together in `aliases.toml`. The list on the
   * left; on the right the one being edited (Save writes it: it is several fields, and a half-typed one
   * must not run), or the aliases. Run on the current tab tries a macro as it stands, saved or not.
   */
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import Icon from '$sessions/Icon.svelte';
  import KeysField from '$sessions/KeysField.svelte';
  import LookField from '$sessions/LookField.svelte';
  import LucideIcon from '$sessions/LucideIcon.svelte';
  import { iconNode } from '$sessions/lucide.svelte';
  import { setMacroBar, ui } from '$sessions/interface.svelte';
  import { takeMacroOpen } from '$sessions/macroOpen';
  import { confirmAction } from '$sessions/dialog';
  import { appHas } from '$sessions/appKeys';
  import { showKeys, whyNotKeys } from '$sessions/macros';
  import { platform } from '$sessions/platform';
  import { flashSaved } from '$sessions/saved.svelte';
  import {
    aliasProblem,
    blankDraft,
    draftProblems,
    fromDraft,
    hasProblems,
    newStep,
    splitList,
    starterPicks,
    toDraft,
    whereText,
    type MacroData,
    type AliasData,
    type Draft,
    type MacroFile,
  } from '$sessions/macroEdit';
  import { ENGINES, keysTaken as queryKeysTaken, whereOf, type QueryFile } from '$sessions/queries';
  import { blankQuery, fromQueryDraft, queryProblems, toQueryDraft, type QueryDraft } from '$sessions/queryEdit';

  const os = platform(navigator.userAgent);

  let files = $state<MacroFile[]>([]);
  let queryFiles = $state<QueryFile[]>([]);
  let savedAliases = $state<AliasData[]>([]);
  let aliasWarnings = $state<string[]>([]);
  let splitNote = $state<string | null>(null);
  let noteShut = $state(false);
  let error = $state('');
  let notes = $state<string[]>([]);

  type Selection = { kind: 'macro' | 'query'; file: string } | { kind: 'new' | 'newQuery' } | { kind: 'aliases' } | { kind: 'starter' } | null;

  // ----- Starter macros (SKEIN-35, docs/macros/STARTER.md). Since SKEIN-38 (owner, 2026-12-15)
  // Skein adds them by itself at the first start; this list only brings back deleted ones. -----

  interface StarterItem {
    macro: MacroData;
    /** A macro of that name is there already (added before, or the user's own). */
    present: boolean;
  }
  let starter = $state<StarterItem[]>([]);
  /** The ones ticked, by name: all not yet present, to begin with. */
  let starterPick = $state<Record<string, boolean>>({});
  const starterPicked = $derived(starter.filter((x) => !x.present && starterPick[x.macro.name]).map((x) => x.macro.name));
  /** Starter macros not there (deleted): the list's row shows only when there are some. */
  const starterMissing = $derived(starter.filter((x) => !x.present).length);
  const STARTER_GROUPS: { place: '' | 'remote' | 'local'; title: string }[] = [
    { place: '', title: 'Every terminal' },
    { place: 'remote', title: 'ssh sessions (Linux servers)' },
    { place: 'local', title: os === 'mac' ? 'This Mac’s own shells' : 'Local shells' },
  ];

  /** A macro's command line, as the list shows it: its text steps, without the Enter. */
  function sendText(m: MacroData): string {
    return m.steps
      .flatMap((x) => ('send' in x ? [x.send.replace(/\r$/, '')] : []))
      .join(' ⏎ ');
  }

  /** `keep`: after an Add, the ticks stay as the user left them (the Mac look: an unticked
   *  one came back ticked). */
  async function loadStarter(keep = false) {
    const prev = keep ? $state.snapshot(starterPick) : undefined;
    starter = await invoke<StarterItem[]>('macros_starter');
    starterPick = starterPicks(
      starter.map((x) => ({ name: x.macro.name, present: x.present })),
      prev,
    );
  }

  async function pickStarter() {
    if (selected?.kind === 'starter') return;
    if (!(await leave())) return;
    error = '';
    notes = [];
    selected = { kind: 'starter' };
    draft = query = null;
    original = '';
    try {
      await loadStarter();
    } catch (e) {
      error = String(e);
    }
  }

  async function addStarter() {
    error = '';
    try {
      const added = await invoke<string[]>('macros_add_starter', { names: starterPicked });
      notes = [added.length === 1 ? `Added ${added[0]}.` : `Added ${added.length} macros: ${added.join(', ')}.`];
      await Promise.all([load(), loadStarter(true)]);
    } catch (e) {
      error = String(e);
    }
  }
  let selected = $state<Selection>(null);
  let draft = $state<Draft | null>(null);
  /** The query being edited; never both. */
  let query = $state<QueryDraft | null>(null);
  let original = $state('');
  const edited = $derived(draft ?? query);
  const dirty = $derived(edited !== null && JSON.stringify(edited) !== original);
  let recording = $state(false);
  /** Why the keys pressed for a query were not taken. */
  let keysNote = $state('');
  const queryWrong = $derived.by(() => {
    if (!query) return null;
    return { ...queryProblems(query), keys: keysNote || appHas(query.keys, os) || undefined };
  });
  const canSaveQuery = $derived(query !== null && dirty && queryWrong !== null && !queryWrong.name && !queryWrong.word && !queryWrong.sql && !appHas(query.keys, os));
  /** In a terminal, where a macro's key works, the app has it already. */
  const appKeys = (keys: string | null | undefined) => (keys && whyNotKeys(keys)) || appHas(keys, os, ['terminal']);
  const problems = $derived.by(() => {
    if (!draft) return null;
    const p = draftProblems(draft);
    return { ...p, keys: p.keys ?? (appKeys(draft.keys.trim()) || undefined) };
  });
  const canSave = $derived(draft !== null && dirty && problems !== null && !hasProblems(problems));
  /** Another macro on the same shortcut: said, not refused (one may be for other hosts). */
  const keysTaken = $derived.by(() => {
    const keys = draft?.keys.trim();
    if (!keys) return '';
    const own = selected?.kind === 'macro' ? selected.file : '';
    const other = files.find((f) => f.file !== own && f.macro?.keys?.toLowerCase() === keys.toLowerCase());
    return other?.macro?.name ?? '';
  });
  const current = $derived.by(() => {
    const sel = selected;
    return sel?.kind === 'macro' ? files.find((f) => f.file === sel.file) : undefined;
  });

  const currentQuery = $derived.by(() => {
    const sel = selected;
    return sel?.kind === 'query' ? queryFiles.find((f) => f.file === sel.file) : undefined;
  });

  // The aliases as edited: groups and hosts as typed.
  interface AliasRow {
    name: string;
    expansion: string;
    groups: string;
    hosts: string;
  }
  let aliasRows = $state<AliasRow[]>([]);
  let aliasOriginal = $state('[]');
  const aliasesDirty = $derived(JSON.stringify(aliasRows) !== aliasOriginal);
  const aliasProblems = $derived(aliasRows.map((a) => aliasProblem(a.name, a.expansion)));

  async function load() {
    try {
      const [list, saved] = await Promise.all([
        invoke<{ files: MacroFile[]; aliases: AliasData[]; aliasWarnings: string[]; splitNote: string | null }>('macros_list'),
        invoke<QueryFile[]>('queries_list'),
      ]);
      queryFiles = saved;
      files = list.files;
      savedAliases = list.aliases;
      aliasWarnings = list.aliasWarnings;
      splitNote = list.splitNote;
      await loadStarter(true);
      // The aliases follow the file unless they are being edited.
      if (selected?.kind !== 'aliases' || !aliasesDirty) resetAliases();
      // A macro being edited stays as it is; one only shown follows its file.
      const sel = selected;
      if (sel?.kind === 'macro' && !dirty) {
        const f = files.find((x) => x.file === sel.file);
        if (f) show(f);
        else selected = null;
      }
      if (sel?.kind === 'query' && !dirty) {
        const f = queryFiles.find((x) => x.file === sel.file);
        if (f) showQuery(f);
        else selected = query = null;
      }
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    void load().then(takeRequest);
    const un = listen('hosts-changed', () => void load());
    // The Library's Edit, Save Selection as Macro, a recording (SKEIN-30).
    const unOpen = listen('macro-open', () => void load().then(takeRequest));
    return () => {
      void un.then((f) => f());
      void unOpen.then((f) => f());
    };
  });

  /** Shows what the main window asked for: a macro's or a query's file, or a new draft (not saved). */
  async function takeRequest() {
    const req = takeMacroOpen();
    if (!req) return;
    if ('aliases' in req) {
      await pickAliases();
      return;
    }
    if ('query' in req) {
      const f = queryFiles.find((x) => x.file === req.query);
      if (f) await pickQuery(f);
      return;
    }
    if ('file' in req) {
      const f = files.find((x) => x.file === req.file);
      if (f) await pick(f);
      return;
    }
    if (!(await leave())) return;
    error = '';
    notes = [];
    selected = { kind: 'new' };
    query = null;
    draft = toDraft(req.draft);
    original = '';
  }

  function show(f: MacroFile) {
    selected = { kind: 'macro', file: f.file };
    query = null;
    draft = f.macro ? toDraft(f.macro) : null;
    original = JSON.stringify(draft);
    recording = false;
  }
  function showQuery(f: QueryFile) {
    selected = { kind: 'query', file: f.file };
    draft = null;
    query = f.query ? toQueryDraft(f.query) : null;
    original = JSON.stringify(query);
    keysNote = '';
    recording = false;
  }

  async function leave(): Promise<boolean> {
    const name = edited?.name.trim() || (query ? 'the new query' : 'the new macro');
    if (dirty && !(await confirmAction(`Discard the changes to ${name}?`, 'They have not been saved.', 'Discard'))) return false;
    if (selected?.kind === 'aliases' && aliasesDirty && !(await confirmAction('Discard the changes to the aliases?', 'They have not been saved.', 'Discard'))) return false;
    return true;
  }

  async function pick(f: MacroFile) {
    if (selected?.kind === 'macro' && selected.file === f.file) return;
    if (!(await leave())) return;
    error = '';
    notes = [];
    show(f);
  }
  async function pickQuery(f: QueryFile) {
    if (selected?.kind === 'query' && selected.file === f.file) return;
    if (!(await leave())) return;
    error = '';
    notes = [];
    showQuery(f);
  }

  async function startNewQuery(from?: QueryDraft) {
    if (!from && !(await leave())) return;
    error = '';
    notes = [];
    keysNote = '';
    selected = { kind: 'newQuery' };
    draft = null;
    // Nor does it take the short word: two queries on one word, and only one is offered.
    query = from ? { ...$state.snapshot(from), name: `${from.name} copy`, keys: '', word: '' } : blankQuery();
    original = from ? '' : JSON.stringify(query);
  }

  async function startNew(from?: Draft) {
    if (!from && !(await leave())) return;
    error = '';
    notes = [];
    selected = { kind: 'new' };
    // A copy does not take the original's shortcut (the Mac look: both ran on one key).
    query = null;
    draft = from ? { ...$state.snapshot(from), name: `${from.name} copy`, keys: '' } : blankDraft();
    original = from ? '' : JSON.stringify(draft);
  }

  async function pickAliases() {
    if (selected?.kind === 'aliases') return;
    if (!(await leave())) return;
    error = '';
    notes = [];
    selected = { kind: 'aliases' };
    draft = query = null;
    original = '';
  }

  async function save() {
    if (!draft || !canSave) return;
    try {
      const file = await invoke<string>('macro_save', { file: selected?.kind === 'macro' ? selected.file : null, item: fromDraft(draft) });
      error = '';
      original = JSON.stringify(draft);
      selected = { kind: 'macro', file };
      flashSaved();
      await load();
    } catch (e) {
      error = String(e);
    }
  }

  async function saveQuery() {
    if (!query || !canSaveQuery) return;
    try {
      const file = await invoke<string>('query_save', { file: selected?.kind === 'query' ? selected.file : null, query: fromQueryDraft(query) });
      error = '';
      original = JSON.stringify(query);
      selected = { kind: 'query', file };
      flashSaved();
      await load();
    } catch (e) {
      error = String(e);
    }
  }

  function revert() {
    keysNote = '';
    if (selected?.kind === 'new') draft = blankDraft();
    else if (selected?.kind === 'newQuery') query = blankQuery();
    else if (current?.macro) draft = toDraft(current.macro);
    else if (currentQuery?.query) query = toQueryDraft(currentQuery.query);
    original = JSON.stringify(draft ?? query);
  }

  async function remove() {
    if (selected?.kind !== 'macro' && selected?.kind !== 'query') return;
    const { kind, file } = selected;
    const name = (kind === 'macro' ? current?.macro?.name : currentQuery?.query?.name) ?? file;
    const path = kind === 'macro' ? `macros/${file}.toml` : `queries/${file}.sql`;
    if (!(await confirmAction(`Delete the ${kind} ${name}?`, `Its file, ${path}, is removed.`, 'Delete'))) return;
    try {
      await invoke(kind === 'macro' ? 'macro_delete' : 'query_delete', { file });
      selected = null;
      draft = query = null;
      original = '';
      await load();
    } catch (e) {
      error = String(e);
    }
  }

  async function run() {
    if (!draft || !problems || hasProblems(problems)) return;
    try {
      await invoke('macro_test', { item: fromDraft(draft) });
      error = '';
    } catch (e) {
      error = String(e);
    }
  }

  async function importFile() {
    if (!(await leave())) return;
    try {
      const got = await invoke<{ kind: 'macro' | 'query'; files: string[]; notes: string[] } | null>('macro_import');
      if (!got) return;
      error = '';
      await load();
      if (got.kind === 'query') {
        const q = queryFiles.find((f) => f.file === got.files[0]);
        const taken = appHas(q?.query?.keys, os);
        notes = [...got.notes, ...(taken ? [`${q!.query!.name}: ${taken}`] : [])];
        if (q) showQuery(q);
        return;
      }
      const keys = files.filter((f) => got.files.includes(f.file) && appKeys(f.macro?.keys)).map((f) => `${f.macro!.name}: ${appKeys(f.macro!.keys)}`);
      notes = [...got.notes, ...keys];
      const first = files.find((f) => f.file === got.files[0]);
      if (first) show(first);
    } catch (e) {
      error = String(e);
    }
  }

  async function exportFile() {
    if (selected?.kind !== 'macro' && selected?.kind !== 'query') return;
    try {
      await invoke<boolean>('macro_export', { kind: selected.kind, file: selected.file });
    } catch (e) {
      error = String(e);
    }
  }

  function moveStep(i: number, by: -1 | 1) {
    if (!draft) return;
    const s = draft.steps;
    const j = i + by;
    if (j < 0 || j >= s.length) return;
    [s[i], s[j]] = [s[j]!, s[i]!];
  }

  // ----- Aliases -----
  function resetAliases() {
    aliasRows = savedAliases.map((a) => ({ name: a.name, expansion: a.expansion, groups: (a.groups ?? []).join(', '), hosts: (a.hosts ?? []).join(', ') }));
    aliasOriginal = JSON.stringify(aliasRows);
  }

  async function saveAliases() {
    if (aliasProblems.some(Boolean)) return;
    const aliases: AliasData[] = aliasRows.map((a) => {
      const out: AliasData = { name: a.name.trim(), expansion: a.expansion };
      const groups = splitList(a.groups);
      const hosts = splitList(a.hosts);
      if (groups.length) out.groups = groups;
      if (hosts.length) out.hosts = hosts;
      return out;
    });
    try {
      await invoke('aliases_save', { aliases });
      error = '';
      aliasOriginal = JSON.stringify(aliasRows);
      flashSaved();
      await load();
    } catch (e) {
      error = String(e);
    }
  }
</script>

{#snippet mark(icon: string | null | undefined, color: string | null | undefined)}
  {#if icon && iconNode(icon)}<LucideIcon name={icon} size={13} color={color ?? 'currentColor'} />{/if}
{/snippet}

{#snippet rowEnd(keys: string | null | undefined, bar: boolean | undefined)}
  {#if keys}<span class="row-keys">{showKeys(keys, os)}</span>{/if}
  {#if bar}<span class="row-bar" title="On the bar"><Icon name="macros" size={11} /></span>{/if}
{/snippet}

{#snippet look(d: Draft | QueryDraft, kind: 'macro' | 'query')}
  <div class="field look">
    <span>Look</span>
    <LookField bind:icon={d.icon} bind:color={d.color} name={d.name.trim() || `New ${kind}`} {kind} />
  </div>
  <label class="field">
    <span>Bar shows</span>
    <select value={ui.macroBar} onchange={(e) => void setMacroBar(e.currentTarget.value).catch((err) => (error = String(err)))} aria-label="The bar shows">
      <option value="both">Icon and label</option>
      <option value="icon">Icon only</option>
      <option value="label">Label only</option>
    </select>
  </label>
  <p class="note-small">For every macro and query on its bar. One without an icon shows its label.</p>
{/snippet}

<div class="macros">
  <aside class="list tk-scroll" aria-label="Macros, queries and aliases">
    <div class="list-actions">
      <button type="button" class="tk-btn" onclick={() => startNew()}>New macro</button>
      <button type="button" class="tk-btn" onclick={() => startNewQuery()}>New query</button>
      <button type="button" class="tk-btn" onclick={importFile}>Import…</button>
    </div>
    <h3 class="tk-side-heading">Macros</h3>
    {#each files as f (f.file)}
      <button
        type="button"
        class="tk-side-row row"
        class:tk-selected={selected?.kind === 'macro' && selected.file === f.file}
        class:broken={!f.macro}
        title={f.macro ? whereText(f.macro.groups, f.macro.hosts, f.macro.where) : f.problem}
        onclick={() => pick(f)}
      >
        {@render mark(f.macro?.icon, f.macro?.color)}
        <span class="row-name">{f.macro?.name ?? `${f.file}.toml`}</span>
        {@render rowEnd(f.macro?.keys, f.macro?.bar)}
      </button>
    {:else}
      <p class="list-hint">No macros yet.</p>
    {/each}
    {#if selected?.kind === 'new'}
      <button type="button" class="tk-side-row row tk-selected"><span class="row-name">{draft?.name.trim() || 'New macro'}</span></button>
    {/if}
    {#if starterMissing > 0 || selected?.kind === 'starter'}
      <button type="button" class="tk-side-row row starter-row" class:tk-selected={selected?.kind === 'starter'} onclick={pickStarter}>
        <span class="row-name">Restore starter macros</span>
        {#if starterMissing}<span class="tk-badge" title="{starterMissing} deleted">{starterMissing}</span>{/if}
      </button>
    {/if}
    <h3 class="tk-side-heading">Queries</h3>
    {#each queryFiles as f (f.file)}
      <button
        type="button"
        class="tk-side-row row"
        class:tk-selected={selected?.kind === 'query' && selected.file === f.file}
        class:broken={!f.query}
        title={f.query ? (f.problem ?? whereOf(f.query)) : f.problem}
        onclick={() => pickQuery(f)}
      >
        {@render mark(f.query?.icon, f.query?.color)}
        <span class="row-name">{f.query?.name ?? `${f.file}.sql`}</span>
        {@render rowEnd(f.query?.keys, f.query?.bar)}
      </button>
    {:else}
      <p class="list-hint">No saved queries yet.</p>
    {/each}
    {#if selected?.kind === 'newQuery'}
      <button type="button" class="tk-side-row row tk-selected"><span class="row-name">{query?.name.trim() || 'New query'}</span></button>
    {/if}
    <h3 class="tk-side-heading">Aliases</h3>
    <button type="button" class="tk-side-row row" class:tk-selected={selected?.kind === 'aliases'} onclick={pickAliases}>
      <span class="row-name">Aliases</span>
      {#if savedAliases.length}<span class="tk-badge">{savedAliases.length}</span>{/if}
    </button>
  </aside>

  <section class="edit">
    {#if splitNote && !noteShut}
      <div class="tk-banner" role="status">
        <span class="tk-banner-text">{splitNote}</span>
        <button type="button" class="tk-icon-btn tk-small" aria-label="Dismiss" onclick={() => (noteShut = true)}><Icon name="close" size={12} /></button>
      </div>
    {/if}
    {#if error}
      <div class="tk-banner tk-error" role="alert">
        <span class="tk-banner-text">{error}</span>
        <button type="button" class="tk-icon-btn tk-small" aria-label="Dismiss" onclick={() => (error = '')}><Icon name="close" size={12} /></button>
      </div>
    {/if}
    {#each notes as n (n)}<p class="note">{n}</p>{/each}

    {#if selected?.kind === 'starter'}
      <div class="head">
        <h2>Restore starter macros</h2>
        <div class="head-actions">
          <button type="button" class="tk-btn tk-primary" disabled={!starterPicked.length} onclick={addStarter}>
            {starterPicked.length === 1 ? 'Add 1 macro' : `Add ${starterPicked.length} macros`}
          </button>
        </div>
      </div>
      <p class="hint">
        Kairo added these common commands when it first started. Each is a macro of your own, to change or delete like any other; one you
        delete does not come back by itself: tick it here to add it again. None goes on the bar or gets a shortcut: run them from the search field ({os === 'mac' ? '⌘K' : 'Ctrl+Shift+K'}) or the
        Library beside a terminal. Nothing that removes or installs passes <code>-f</code> or <code>-y</code>: Docker and apt ask first.
      </p>
      {#each STARTER_GROUPS as g (g.place)}
        {@const items = starter.filter((x) => (x.macro.where ?? '') === g.place)}
        {#if items.length}
          <h3 class="starter-title">{g.title}</h3>
          <ul class="starter">
            {#each items as x (x.macro.name)}
              <li>
                <label class:present={x.present}>
                  <input
                    type="checkbox"
                    checked={x.present || !!starterPick[x.macro.name]}
                    disabled={x.present}
                    onchange={(e) => (starterPick[x.macro.name] = e.currentTarget.checked)}
                  />
                  <span class="starter-name">{x.macro.name}</span>
                  <code class="starter-send" title={sendText(x.macro)}>{sendText(x.macro)}</code>
                  {#if x.present}<span class="starter-added">added</span>{/if}
                </label>
              </li>
            {/each}
          </ul>
        {/if}
      {/each}
    {:else if selected?.kind === 'aliases'}
      <div class="head">
        <h2>Aliases</h2>
        <div class="head-actions">
          <button type="button" class="tk-btn" disabled={!aliasesDirty} onclick={resetAliases}>Revert</button>
          <button type="button" class="tk-btn tk-primary" disabled={!aliasesDirty || aliasProblems.some(Boolean)} onclick={saveAliases}>Save</button>
        </div>
      </div>
      {#each aliasWarnings as w (w)}<p class="problem">{w}</p>{/each}
      <div class="aliases">
        <span class="col">Word</span><span class="col">Expands to</span><span class="col">Folders</span><span class="col">Hosts</span><span></span>
        {#each aliasRows as a, i (i)}
          <input bind:value={a.name} class="mono" aria-label="Word" spellcheck="false" placeholder="ll" />
          <input bind:value={a.expansion} class="mono" aria-label="Expands to" spellcheck="false" placeholder={'ls -la, or journalctl -fu {{1}}'} />
          <input bind:value={a.groups} aria-label="Folders" spellcheck="false" placeholder="all" />
          <input bind:value={a.hosts} aria-label="Hosts" spellcheck="false" placeholder="all" />
          <button type="button" class="tk-icon-btn tk-small" aria-label="Remove {a.name || 'this alias'}" title="Remove" onclick={() => aliasRows.splice(i, 1)}>
            <Icon name="close" size={12} />
          </button>
          {#if aliasProblems[i]}<p class="problem wide">{aliasProblems[i]}</p>{/if}
        {/each}
      </div>
      <button type="button" class="tk-btn add" onclick={() => aliasRows.push({ name: '', expansion: '', groups: '', hosts: '' })}>Add alias</button>
      <p class="hint">
        An alias is expanded when you press Enter on a line you typed; {os === 'mac' ? '⌃Space' : 'Ctrl+Space'} expands it in place first. It is left
        alone after arrow keys, Tab, history or a paste, in full-screen apps, when the remote does not echo (a password), and when the line
        starts with <code>\</code>. <code>{'{{1}}'}</code>, <code>{'{{2}}'}</code> take the words after it. Where two share a word, a host's wins over a
        folder's, a folder's over everywhere.
      </p>
    {:else if draft && problems}
      <div class="head">
        <h2>{draft.name.trim() || 'New macro'}{#if dirty}<span class="dot" title="Not saved">{' •'}</span>{/if}</h2>
        <div class="head-actions">
          <button type="button" class="tk-btn" disabled={hasProblems(problems)} onclick={run} title="Runs it on the current tab of the terminal window used last">
            Run on the current tab
          </button>
          <button type="button" class="tk-btn" disabled={!dirty} onclick={revert}>Revert</button>
          <button type="button" class="tk-btn tk-primary" disabled={!canSave} onclick={save}>Save</button>
        </div>
      </div>

      <div class="form">
        <label class="field">
          <span>Name</span>
          <input bind:value={draft.name} spellcheck="false" placeholder="e.g. pg-activity" />
        </label>
        {#if problems.name}<p class="problem">{problems.name}</p>{/if}
        <label class="field">
          <span>Description</span>
          <input bind:value={draft.description} spellcheck="true" maxlength="200" placeholder="One line, shown in the Library" />
        </label>

        <div class="field">
          <span>Keys</span>
          <KeysField bind:value={draft.keys} bind:recording {os} />
        </div>
        {#if problems.keys}<p class="problem">{problems.keys}</p>
        {:else if keysTaken}<p class="note-small">{showKeys(draft.keys, os)} also runs {keysTaken}: where both apply, the first in the list wins.</p>{/if}

        <label class="field check">
          <input type="checkbox" bind:checked={draft.bar} />
          <span>Show on the bar under the terminal</span>
        </label>

        {@render look(draft, 'macro')}

        <label class="field">
          <span>Folders</span>
          <input bind:value={draft.groups} spellcheck="false" placeholder="e.g. prod, lab" />
        </label>
        <label class="field">
          <span>Hosts</span>
          <input bind:value={draft.hosts} spellcheck="false" placeholder="e.g. prod-db-*, web-1" />
        </label>
        <label class="field">
          <span>Runs in</span>
          <select bind:value={draft.place} aria-label="Runs in">
            <option value="">Every terminal</option>
            <option value="remote">ssh sessions only</option>
            <option value="local">Local shells only</option>
          </select>
        </label>
        <p class="hint">
          Where it applies: {whereText(splitList(draft.groups), splitList(draft.hosts), draft.place)}. A host's own <code>macros</code> setting can
          add it too, but never where it does not run.
        </p>
      </div>

      <h3 class="steps-title">Steps</h3>
      <ol class="steps">
        {#each draft.steps as s, i (i)}
          <li>
            <div class="step">
              <select bind:value={s.kind} aria-label="Step {i + 1}">
                <option value="send">Send</option>
                <option value="wait">Wait for</option>
                <option value="sleep">Pause</option>
              </select>
              {#if s.kind === 'send'}
                <input class="grow mono" bind:value={s.text} spellcheck="false" aria-label="Text to send" placeholder={'e.g. sudo -i\\r'} />
              {:else if s.kind === 'wait'}
                <input class="grow mono" bind:value={s.pattern} spellcheck="false" aria-label="Pattern to wait for" placeholder="e.g. postgres=#" />
                <label class="unit">at most <input type="number" min="1" max="600" bind:value={s.timeout} aria-label="Timeout in seconds" /> s</label>
              {:else}
                <label class="unit grow"><input type="number" min="0" max="60" step="0.1" bind:value={s.seconds} aria-label="Seconds" /> seconds</label>
              {/if}
              <button type="button" class="tk-icon-btn tk-small" aria-label="Move up" title="Move up" disabled={i === 0} onclick={() => moveStep(i, -1)}>
                <Icon name="moveUp" size={12} />
              </button>
              <button
                type="button"
                class="tk-icon-btn tk-small"
                aria-label="Move down"
                title="Move down"
                disabled={i === draft.steps.length - 1}
                onclick={() => moveStep(i, 1)}
              >
                <Icon name="moveDown" size={12} />
              </button>
              <button type="button" class="tk-icon-btn tk-small" aria-label="Remove the step" title="Remove" onclick={() => draft?.steps.splice(i, 1)}>
                <Icon name="close" size={12} />
              </button>
            </div>
            {#if problems.steps[i]}<p class="problem">{problems.steps[i]}</p>{/if}
          </li>
        {/each}
      </ol>
      {#if problems.none}<p class="problem">{problems.none}</p>{/if}
      <button type="button" class="tk-btn add" onclick={() => draft?.steps.push(newStep())}>Add step</button>
      <p class="hint">
        In Send, <code>\r</code> is Enter, <code>\t</code> Tab, <code>\x03</code> Ctrl+C; <code>{'{{host}}'}</code>, <code>{'{{user}}'}</code>,
        <code>{'{{date}}'}</code>, <code>{'{{clipboard}}'}</code>, <code>{'{{secret:name}}'}</code> (from the keychain, asked the first time in each terminal)
        and <code>{'{{ask:Label}}'}</code> (asked when it runs; <code>{'{{ask:Label:`default`}}'}</code> uses the default if you type nothing). Wait for takes a regular expression on the output.
      </p>

      <div class="foot">
        <button type="button" class="tk-btn" onclick={() => draft && startNew(draft)}>Duplicate</button>
        {#if selected?.kind === 'macro'}
          <button type="button" class="tk-btn" disabled={dirty} title={dirty ? 'Save first: Export copies the saved file' : ''} onclick={exportFile}>Export…</button>
          <button type="button" class="tk-btn tk-danger" onclick={remove}>Delete</button>
          <span class="file">macros/{selected.file}.toml</span>
        {/if}
      </div>
    {:else if query && queryWrong}
      <div class="head">
        <h2>{query.name.trim() || 'New query'}{#if dirty}<span class="dot" title="Not saved">{' •'}</span>{/if}</h2>
        <div class="head-actions">
          <button type="button" class="tk-btn" disabled={!dirty} onclick={revert}>Revert</button>
          <button type="button" class="tk-btn tk-primary" disabled={!canSaveQuery} onclick={saveQuery}>Save</button>
        </div>
      </div>
      {#if currentQuery?.problem}<p class="problem">{currentQuery.problem}</p>{/if}

      <div class="form">
        <label class="field">
          <span>Name</span>
          <input bind:value={query.name} spellcheck="false" placeholder="e.g. Orders of a day" />
        </label>
        {#if dirty && queryWrong.name}<p class="problem">{queryWrong.name}</p>{/if}
        <label class="field">
          <span>Description</span>
          <input bind:value={query.description} spellcheck="true" maxlength="200" placeholder="One line, shown in the Library" />
        </label>
        <label class="field top">
          <span>SQL</span>
          <textarea class="mono" rows="9" bind:value={query.sql} spellcheck="false" autocapitalize="off" placeholder={'select * from orders where day = {{ask:Day:`2027-01-01`}}'}></textarea>
        </label>
        {#if dirty && queryWrong.sql}<p class="problem">{queryWrong.sql}</p>{/if}
        <p class="note-small"><code>{'{{ask:Label}}'}</code> asks for a value when it runs; <code>{'{{ask:Label:`default`}}'}</code> uses the default if you type nothing.</p>

        <div class="field">
          <span>Keys</span>
          <KeysField bind:value={query.keys} bind:recording {os} refuse={(e, k) => queryKeysTaken(e, os) || whyNotKeys(k)} onrefused={(why) => (keysNote = why)} />
        </div>
        {#if queryWrong.keys}<p class="problem">{queryWrong.keys}</p>{/if}
        <label class="field">
          <span>Short word</span>
          <input class="mono word" bind:value={query.word} spellcheck="false" autocapitalize="off" aria-label="Short word" />
        </label>
        {#if queryWrong.word}<p class="problem">{queryWrong.word}</p>
        {:else}<p class="note-small">Typed in the editor, it is offered to be replaced by the query.</p>{/if}
        <label class="field check">
          <input type="checkbox" bind:checked={query.run} />
          <span>Run when chosen</span>
        </label>
        <p class="note-small">A click in the Library, its shortcut and its button on the bar then run it at once, read-only, instead of loading it.</p>
        <label class="field check">
          <input type="checkbox" bind:checked={query.bar} />
          <span>Show on the bar under the results</span>
        </label>

        {@render look(query, 'query')}

        <label class="field">
          <span>Databases</span>
          <select bind:value={query.engine} aria-label="Kind of database">
            <option value="">Every kind</option>
            {#each Object.entries(ENGINES) as [id, name] (id)}<option value={id}>{name} only</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>Folders</span>
          <input bind:value={query.groups} spellcheck="false" placeholder="e.g. prod, lab" />
        </label>
        <label class="field">
          <span>Hosts</span>
          <input bind:value={query.hosts} spellcheck="false" placeholder="e.g. shop-*, reports" />
        </label>
        <p class="hint">Where it applies: {whereOf(fromQueryDraft(query))}. It runs reading only, and never from a macro or a trigger.</p>
      </div>

      <div class="foot">
        <button type="button" class="tk-btn" onclick={() => query && startNewQuery(query)}>Duplicate</button>
        {#if selected?.kind === 'query'}
          <button type="button" class="tk-btn" disabled={dirty} title={dirty ? 'Save first: Export copies the saved file' : ''} onclick={exportFile}>Export…</button>
          <button type="button" class="tk-btn tk-danger" onclick={remove}>Delete</button>
          <span class="file">queries/{selected.file}.sql</span>
        {/if}
      </div>
    {:else if selected?.kind === 'query' && currentQuery}
      <div class="head"><h2>{currentQuery.file}.sql</h2></div>
      <p class="problem">This file was not read: {currentQuery.problem}</p>
      <p class="hint">Fix it in a text editor (Kairo reads it again when it changes), or delete it.</p>
      <div class="foot">
        <button type="button" class="tk-btn tk-danger" onclick={remove}>Delete</button>
        <span class="file">queries/{currentQuery.file}.sql</span>
      </div>
    {:else if selected?.kind === 'macro' && current}
      <div class="head"><h2>{current.file}.toml</h2></div>
      <p class="problem">This file was not read: {current.problem}</p>
      <p class="hint">Fix it in a text editor (Kairo reads it again when it changes), or delete it.</p>
      <div class="foot">
        <button type="button" class="tk-btn tk-danger" onclick={remove}>Delete</button>
        <span class="file">macros/{current.file}.toml</span>
      </div>
    {:else}
      <div class="tk-empty blank">
        <Icon name="macros" size={32} />
        <p>
          {files.length
            ? 'Pick a macro or a query to edit it, or make a new one.'
            : 'No macros yet. Starter macros has common commands ready to add (Docker, git, systemd, …); New macro makes one; Import… reads a macro, a query (.sql) or an old macros.toml.'}
        </p>
        {#if !files.length}<button type="button" class="tk-btn" onclick={pickStarter}>Show starter macros</button>{/if}
      </div>
    {/if}
  </section>
</div>

<style>
  .macros {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: 18px;
    height: 100%;
    min-height: 0;
    font-size: 12px;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-height: 0;
    overflow-y: auto;
    padding-right: 4px;
    border-right: 1px solid var(--border-divider);
  }
  /* Two to make, and Import… as wide as both. */
  .list-actions {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-bottom: 8px;
  }
  .list-actions > :last-child {
    grid-column: 1 / -1;
  }
  h3.tk-side-heading {
    margin: 6px 0 2px;
  }
  .row {
    border: 0;
    background: none;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .row-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row-keys {
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .row.tk-selected .row-keys {
    color: inherit;
  }
  .row-bar {
    display: inline-flex;
    opacity: 0.6;
  }
  .row.broken .row-name {
    color: var(--danger);
  }
  .list-hint {
    margin: 2px 8px;
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .edit {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .head h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    color: var(--text-tertiary);
    font-weight: 400;
  }
  .head-actions,
  .foot {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field {
    display: grid;
    grid-template-columns: 80px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
  }
  .field > span {
    color: var(--text-secondary);
  }
  .field.look,
  .field.top {
    align-items: start;
  }
  .field.check {
    grid-template-columns: auto 1fr;
    margin-left: 90px;
    gap: 6px;
  }
  input:not([type='checkbox']) {
    box-sizing: border-box;
    height: 22px;
    min-width: 0;
    padding: 0 8px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font: inherit;
    font-size: 12px;
  }
  input[type='number'] {
    width: 64px;
  }
  /* WebKit's own placeholder is nearly as bright as a value (the Mac look): the tertiary text. */
  input::placeholder,
  textarea::placeholder {
    color: var(--text-tertiary);
    opacity: 1;
  }
  input.mono,
  textarea {
    font-family: var(--font-mono);
  }
  textarea {
    box-sizing: border-box;
    min-width: 0;
    padding: 6px 8px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    font-size: 12px;
    line-height: 1.5;
    resize: vertical;
  }
  input.word {
    width: 160px;
  }
  .steps-title {
    margin: 10px 0 0;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .step {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .step select {
    flex: none;
    width: 92px;
  }
  .field select {
    justify-self: start;
    min-width: 180px;
  }
  .grow {
    flex: 1;
  }
  .unit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-secondary);
    white-space: nowrap;
  }
  .add {
    align-self: flex-start;
  }
  .aliases {
    display: grid;
    grid-template-columns: 90px minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr) 22px;
    gap: 6px;
    align-items: center;
  }
  .col {
    color: var(--text-secondary);
    font-size: 11px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .problem {
    margin: 0;
    color: var(--danger);
    font-size: 11px;
  }
  .form .problem,
  .note-small {
    margin-left: 90px;
  }
  .note-small {
    margin-top: 0;
    margin-bottom: 0;
    color: var(--text-secondary);
    font-size: 11px;
  }
  .note {
    margin: 0;
    color: var(--text-secondary);
  }
  .hint {
    margin: 0;
    color: var(--text-tertiary);
    font-size: 11px;
    line-height: 1.5;
  }
  /* Starter macros (SKEIN-35): a checklist, grouped by where they run. */
  .starter-row {
    margin-top: 4px;
  }
  .starter-title {
    margin: 6px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  .starter {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .starter label {
    display: grid;
    grid-template-columns: auto 140px minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    min-height: 22px;
  }
  .starter-name {
    color: var(--text-primary);
  }
  .starter-send {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-secondary);
  }
  .starter label.present .starter-name,
  .starter label.present .starter-send {
    color: var(--text-tertiary);
  }
  .starter-added {
    font-size: 11px;
    color: var(--text-tertiary);
  }
  .foot {
    margin-top: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--border-divider);
  }
  .file {
    margin-left: auto;
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  .blank {
    flex: 1;
  }
  .blank p {
    max-width: 340px;
    margin: 0;
  }
</style>
