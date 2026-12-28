<script lang="ts">
  /**
   * What takes the space in the index, largest first, each with a button that
   * leaves it out: how the next `.next-*` is found.
   */
  import { onMount } from 'svelte';
  import { Segmented } from '@krosis/theme-kit/svelte';
  import { exclusionPreview, indexUsage, indexUsageFolder, onIndexUpdated } from '$lib/tauri';
  import {
    countOf, crumbs, formatBytes, formatShare, rowPattern, topOf, usageLevel,
    type IndexUsage, type UsageRow, type UsageView,
  } from '$lib/indexUsage';

  interface Props {
    /** The indexed folders' paths. */
    roots: string[];
    /** Leave this pattern out of the index. */
    onexclude: (pattern: string) => Promise<void>;
    /** Show this folder's content (from the sidebar's menu). */
    folder?: string | null;
    /** Whether the first answer is in. */
    loaded?: boolean;
  }
  let { roots, onexclude, folder = null, loaded = $bindable(false) }: Props = $props();

  let usage = $state<IndexUsage | null>(null);
  let view = $state<UsageView>('heavy');
  let parent = $state<string | null>(null);
  let inside = $state<UsageRow[]>([]);
  let error = $state('');

  $effect(() => {
    if (folder) { view = 'folders'; parent = folder; }
  });

  let asked = 0;
  async function load() {
    const mine = ++asked;
    const [u, rows] = await Promise.all([indexUsage(), indexUsageFolder(parent)]).catch((e) => {
      error = String(e);
      return [null, [] as UsageRow[]] as const;
    });
    if (mine !== asked) return;
    loaded = true;
    if (!u) return;
    error = '';
    usage = u;
    inside = rows;
  }

  $effect(() => {
    void parent;
    void load();
  });

  onMount(() => {
    const un = onIndexUpdated(() => void load());
    // While the index is converted there is no event to wait for.
    const timer = setInterval(() => { if (usage?.pending) void load(); }, 3000);
    return () => { un.then((f) => f()).catch(() => {}); clearInterval(timer); };
  });

  const rows = $derived(!usage ? [] : view === 'folders' ? inside : usage[view]);
  const widest = $derived(Math.max(1, ...rows.map((r) => r.bytes)));
  const way = $derived(crumbs(parent, roots));

  /** A folder's name, and where it is. */
  function label(row: UsageRow): { name: string; where: string } {
    if (view === 'names') return { name: row.key, where: `in ${countOf(row.folders, 'folder')}` };
    if (view === 'types') return { name: row.key ? `.${row.key}` : 'no extension', where: '' };
    const at = row.key.lastIndexOf('/');
    const top = view === 'heavy' ? topOf(row.key, roots) : null;
    const from = top ? top.lastIndexOf('/') + 1 : at + 1;
    return { name: row.key.slice(at + 1), where: row.key.slice(from, at) };
  }

  // ── Leaving a row out: asked first, with what goes ───────────────────────
  let asking = $state<{ pattern: string; row: UsageRow } | null>(null);
  let working = $state(false);

  async function ask(pattern: string) {
    try { asking = { pattern, row: await exclusionPreview(pattern) }; }
    catch (e) { error = String(e); }
  }

  async function exclude() {
    if (!asking) return;
    working = true;
    try { await onexclude(asking.pattern); }
    finally { working = false; asking = null; }
  }
</script>

<div class="usage">
  {#if error}<p class="error">{error}</p>{/if}
  {#if !usage}
    <p class="note">Measuring…</p>
  {:else if usage.pending}
    <p class="note">The index is being compressed. The sizes show here when that is done.</p>
  {:else}
    <div class="head">
      <Segmented
        label="Show"
        value={view}
        options={[
          { value: 'heavy', label: 'Largest folders' },
          { value: 'folders', label: 'All folders' },
          { value: 'names', label: 'Repeated names' },
          { value: 'types', label: 'File types' },
        ]}
        onchange={(v: UsageView) => (view = v)}
      />
      <span class="total">{formatBytes(usage.bytes)} · {countOf(usage.files, 'file')}</span>
    </div>

    {#if view === 'folders' && way.length}
      <div class="way">
        <button class="crumb" onclick={() => (parent = null)}>Indexed folders</button>
        {#each way as step, i (step.path)}
          <span aria-hidden="true">›</span>
          <button class="crumb" disabled={i === way.length - 1} onclick={() => (parent = step.path)}>{step.label}</button>
        {/each}
      </div>
    {/if}

    <ul class="rows" class:empty={!rows.length}>
      {#each rows as row (row.key)}
        {@const text = label(row)}
        {@const pattern = rowPattern(view, row, roots)}
        {@const opens = (view === 'folders' || view === 'heavy') && row.folders > 0}
        <li class="row">
          <svelte:element
            this={opens ? 'button' : 'div'}
            role={opens ? 'button' : undefined}
            class="what"
            class:opens
            title={opens ? `Show what is in ${row.key}` : row.key}
            onclick={opens ? () => { view = 'folders'; parent = row.key; } : undefined}
          >
            <span class="names">
              <span class="name">{text.name}</span>
              <span class="where">{text.where}</span>
            </span>
            <span class="track">
              <span class="bar {usageLevel(row.bytes, usage.bytes)}" style="width: {(row.bytes / widest) * 100}%"></span>
            </span>
          </svelte:element>
          <span class="size">
            {formatBytes(row.bytes)}
            <span class="sub">{formatShare(row.bytes, usage.bytes)} · {countOf(row.files, 'file')}</span>
          </span>
          <button
            class="tk-btn"
            class:none={!pattern}
            disabled={!pattern}
            title={pattern ? `Leave ${pattern} out of the index` : undefined}
            onclick={() => pattern && void ask(pattern)}
          >Exclude</button>
        </li>
      {:else}
        <li class="note">{view === 'folders' && parent ? 'No folders in here.' : 'Nothing to show.'}</li>
      {/each}
    </ul>
    <p class="note">
      <span class="key low"></span>under 5% of the index
      <span class="key mid"></span>5–10%
      <span class="key high"></span>10% and more
    </p>
  {/if}
</div>

{#if asking}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="tk-backdrop" onclick={(e) => { if (e.target === e.currentTarget) asking = null; }}>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-label="Exclude from the index?">
      <h2>Exclude from the index?</h2>
      <p class="pattern"><code>{asking.pattern}</code></p>
      <p class="note">
        Takes {countOf(asking.row.files, 'file')} ({formatBytes(asking.row.bytes)}) out of the index, the
        sidebar and the search. Nothing on disk is touched. To undo it, remove the pattern under Excluded from the index.
      </p>
      <div class="tk-dialog-actions">
        <button class="tk-btn tk-dialog" onclick={() => (asking = null)}>Cancel</button>
        <button class="tk-btn tk-dialog tk-primary" disabled={working} onclick={exclude}>Exclude</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .usage { display: flex; flex-direction: column; gap: 8px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .total { font-size: var(--font-size-xs); color: var(--text-secondary); white-space: nowrap; }

  .way { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; font-size: var(--font-size-xs); color: var(--text-secondary); }
  .crumb { padding: 0; border: none; background: none; font: inherit; color: inherit; cursor: pointer; }
  .crumb:hover:enabled { text-decoration: underline; }
  .crumb:disabled { color: var(--text-primary); cursor: default; }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 2px;
    /* One height for every view, so nothing below moves when it is changed. */
    height: 300px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  /* Nothing to list: no hole for it. */
  .rows.empty { height: auto; }
  .row { display: flex; align-items: center; gap: 12px; padding: 4px 2px; }

  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    text-align: left;
    color: var(--text-primary);
  }
  .opens { cursor: pointer; }
  .opens:hover .name { text-decoration: underline; }
  .names { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
  .name { flex-shrink: 0; max-width: 70%; font-size: var(--font-size-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .where { min-width: 0; font-size: var(--font-size-xs); color: var(--text-secondary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .track { display: block; height: 6px; border-radius: 3px; background: var(--border-divider); overflow: hidden; }
  .bar { display: block; height: 100%; min-width: 3px; border-radius: 3px; }
  .low { background: var(--green); }
  .mid { background: var(--orange); }
  .high { background: var(--red); }

  .size { flex-shrink: 0; width: 120px; text-align: right; font-size: var(--font-size-sm); font-variant-numeric: tabular-nums; }
  .sub { display: block; font-size: var(--font-size-xs); color: var(--text-secondary); }
  .none { visibility: hidden; }

  .note { margin: 0; font-size: var(--font-size-xs); line-height: 1.5; color: var(--text-secondary); }
  .key { display: inline-block; width: 8px; height: 8px; margin: 0 5px 0 10px; border-radius: 50%; }
  .key:first-child { margin-left: 0; }
  .error { margin: 0; font-size: var(--font-size-xs); color: var(--red); }
  .pattern { margin: 0; }
  .pattern code { font-family: var(--font-mono, monospace); font-size: var(--font-size-xs); word-break: break-all; }
</style>
