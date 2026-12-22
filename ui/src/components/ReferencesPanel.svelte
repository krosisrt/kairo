<script lang="ts">
  /**
   * The sidebar's references view: where a name is used, by file, with its
   * definitions marked. A row opens its file at the name; Esc or ✕ goes back
   * to the tree.
   */
  import { X } from 'lucide-svelte';
  import type { Place, ReferencesView } from '$lib/codeNav.svelte';
  import { openSettingsWindow, type Occurrence } from '$lib/tauri';

  interface Props {
    view: ReferencesView;
    /** The indexed folders, for showing paths relative to them. */
    roots: string[];
    onOpen: (place: Place) => void;
    onClose: () => void;
  }

  let { view, roots, onOpen, onClose }: Props = $props();

  let collapsed = $state(new Set<string>());
  // A new search starts with every file open.
  $effect(() => { void view.name; void view.from; collapsed = new Set(); });

  const files = $derived(view.result?.files ?? []);

  function where(path: string): { name: string; dir: string } {
    const root = roots.filter((r) => path.startsWith(r + '/')).sort((a, b) => b.length - a.length)[0];
    const rel = root ? path.slice(root.length + 1) : path;
    const i = rel.lastIndexOf('/');
    return { name: rel.slice(i + 1), dir: i > 0 ? rel.slice(0, i) : '' };
  }

  /** The line without its indent, split around the name. */
  function parts(o: Occurrence): [string, string, string] {
    const indent = o.lineText.length - o.lineText.trimStart().length;
    const cut = Math.min(indent, o.textCol);
    const t = o.lineText.slice(cut);
    const c = o.textCol - cut;
    return [t.slice(0, c), t.slice(c, c + o.len), t.slice(c + o.len)];
  }

  function toggle(path: string) {
    const next = new Set(collapsed);
    if (next.has(path)) next.delete(path); else next.add(path);
    collapsed = next;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="refs" onkeydown={(e) => { if (e.key === 'Escape') { e.preventDefault(); onClose(); } }}>
  <div class="refs-head">
    <span class="refs-title">References to <code>{view.name}</code></span>
    <button class="refs-close" onclick={onClose} title="Back to the files (Esc)"><X size={12} /></button>
  </div>
  <div class="refs-summary">
    {#if view.status === 'loading'}
      Searching…
    {:else if view.status === 'error'}
      {view.error}
    {:else if view.result}
      {view.result.total} in {files.length} file{files.length === 1 ? '' : 's'}{view.result.truncated ? ' — the first 2,000' : ''}
    {/if}
  </div>

  {#if view.status === 'done' && view.unindexed}
    <p class="refs-empty">
      {view.unindexed === 'files without an extension' ? 'Files without an extension' : `${view.unindexed} files`}
      aren't indexed, so only this file was searched. Add
      {view.unindexed.startsWith('.') ? view.unindexed.slice(1) : 'them'} under Settings › Paths & files to search them all.
      <button class="refs-link" onclick={() => void openSettingsWindow()}>Open Settings</button>
    </p>
  {:else if view.status === 'done' && files.length === 0}
    <p class="refs-empty">None found in the indexed files.</p>
  {/if}

  <div class="refs-list tk-scroll">
    {#each files as f (f.path)}
      {@const w = where(f.path)}
      {@const open = !collapsed.has(f.path)}
      <button class="refs-file" onclick={() => toggle(f.path)} title={f.path}>
        <span class="chevron" class:open>›</span>
        <span class="refs-name">{w.name}</span>
        <span class="refs-dir">{w.dir}</span>
        <span class="refs-count">{f.occurrences.length}</span>
      </button>
      {#if open}
        {#each f.occurrences as o, i (i)}
          {@const [before, name, after] = parts(o)}
          <button
            class="refs-row"
            onclick={() => onOpen({ path: f.path, line: o.line, col: o.col, len: o.len })}
            title="{w.name}:{o.line}"
          >
            <span class="refs-line">{o.line}</span>
            <span class="refs-text">{before}<mark>{name}</mark>{after}</span>
            {#if o.isDefinition}<span class="refs-def" title="Defined here">def</span>{/if}
          </button>
        {/each}
      {/if}
    {/each}
  </div>
</div>

<style>
  .refs {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .refs-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px 2px 12px;
  }
  .refs-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--font-size-sm);
    color: var(--text-primary);
  }
  .refs-title code { font-family: var(--font-mono); font-size: var(--font-size-xs); }
  .refs-close {
    display: flex;
    padding: 3px;
    border: none;
    border-radius: 4px;
    background: none;
    color: var(--text-secondary);
    cursor: pointer;
  }
  .refs-close:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .refs-summary {
    padding: 0 12px 6px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
  .refs-empty {
    margin: 0;
    padding: 4px 12px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    font-style: italic;
  }
  .refs-link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent-line);
    font: inherit;
    font-style: normal;
    cursor: pointer;
  }
  .refs-link:hover { text-decoration: underline; }
  .refs-list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .refs-file, .refs-row {
    display: flex;
    align-items: baseline;
    gap: 6px;
    width: 100%;
    border: none;
    background: none;
    color: var(--text-primary);
    font-family: var(--font-system);
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .refs-file {
    padding: 3px 8px 3px 10px;
    font-size: var(--font-size-sm);
  }
  .refs-row {
    padding: 2px 8px 2px 26px;
  }
  .refs-file:hover, .refs-row:hover { background: var(--bg-item-hover); }
  .chevron {
    font-size: 12px;
    line-height: 1;
    transition: transform var(--motion-fast) var(--ease-standard);
    color: var(--text-secondary);
    flex-shrink: 0;
  }
  .chevron.open { transform: rotate(90deg); }
  .refs-name { flex-shrink: 0; max-width: 60%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .refs-dir {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
  .refs-count { font-size: 10px; color: var(--text-secondary); flex-shrink: 0; }
  .refs-line {
    flex-shrink: 0;
    min-width: 24px;
    text-align: right;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
  .refs-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
    font-family: var(--font-mono);
    font-size: var(--font-size-xs);
    color: var(--text-snippet);
  }
  .refs-text mark {
    background: rgba(255, 204, 0, 0.35);
    color: inherit;
    border-radius: 2px;
  }
  .refs-def {
    flex-shrink: 0;
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.3px;
    padding: 1px 4px;
    border-radius: 3px;
    background: rgba(0, 122, 255, 0.12);
    color: var(--accent-line);
  }
</style>
