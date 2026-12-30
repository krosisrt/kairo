<script lang="ts">
  /**
   * The sidebar's Labels section (docs/labels/PLAN.md), under Pinned: each label with its number of files here.
   * A click narrows the tree to a label's files, again ends it; with ⌘ (Ctrl) several, and a file must have them
   * all. Hidden while there is no label. A label is changed from its menu.
   */
  import { onMount } from 'svelte';
  import { showContextMenu } from '$lib/contextMenu';
  import { countLabels } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import { labelEntries } from '$lib/labelMenus';
  import { isMac } from '$lib/shortcuts';
  import { addFoldPart, foldEntries, withAll } from '$lib/sidebarFold';
  import type { FileEntry } from '$lib/tauri';

  /** The indexed files: what the tree can show. */
  let { files }: { files: FileEntry[] } = $props();

  const counts = $derived(countLabels(labels.files, new Set(files.map((f) => f.path))));

  const COLLAPSED_KEY = 'kairo-labels-collapsed';
  let collapsed = $state((() => { try { return localStorage.getItem(COLLAPSED_KEY) === '1'; } catch { return false; } })());
  function setCollapsed(shut: boolean) {
    collapsed = shut;
    try { localStorage.setItem(COLLAPSED_KEY, shut ? '1' : '0'); } catch { /* storage unavailable */ }
  }

  onMount(() =>
    addFoldPart('labels', {
      canExpand: () => labels.list.length > 0 && collapsed,
      canCollapse: () => labels.list.length > 0 && !collapsed,
      expandAll: () => setCollapsed(false),
      collapseAll: () => setCollapsed(true),
    }),
  );

  function headingMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    void showContextMenu(
      withAll(foldEntries({ expand: collapsed, collapse: !collapsed }, () => setCollapsed(false), () => setCollapsed(true))),
      { x: e.clientX, y: e.clientY },
    );
  }

  const some = isMac ? '⌘' : 'Ctrl';
</script>

{#if labels.list.length}
  <section class="labels" aria-label="Labels">
    <button
      class="tk-side-heading"
      aria-expanded={!collapsed}
      title={collapsed ? 'Show the labels' : 'Fold the labels away'}
      onclick={() => setCollapsed(!collapsed)}
      oncontextmenu={headingMenu}
    >
      <span class="tk-chev" class:tk-open={!collapsed}>›</span>
      <span>Labels</span>
      {#if collapsed}<span class="tk-badge">{labels.list.length}</span>{/if}
    </button>
    {#each labels.list as l (l.id)}
      {@const on = labels.filter.includes(l.id)}
      <!-- Folded, those that narrow the tree stay: it must be seen why files are missing. -->
      {#if !collapsed || on}
        <button
          class="tk-side-row label-row"
          class:tk-selected={on}
          data-label={l.name}
          aria-pressed={on}
          title={on ? 'Show all files again' : `Show only the files labelled ${l.name} (${some}-click: with others)`}
          onclick={(e) => labels.toggleFilter(l.id, isMac ? e.metaKey : e.ctrlKey)}
          oncontextmenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            void showContextMenu(labelEntries(l), { x: e.clientX, y: e.clientY });
          }}
        >
          <span class="tk-side-icon"><span class="dot" style:background={l.colour}></span></span>
          <span class="name">{l.name}</span>
          <span class="tk-badge">{(counts.get(l.id) ?? 0).toLocaleString()}</span>
        </button>
      {/if}
    {/each}
  </section>
{/if}

<style>
  .labels { margin-bottom: 8px; }
  /* A button, reset as Pinned's rows are; its look is theme-kit's .tk-side-row. */
  .label-row {
    border: none;
    background: none;
    font-family: var(--font-system);
    text-align: left;
    cursor: pointer;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    box-shadow: 0 0 0 0.5px color-mix(in srgb, currentColor 35%, transparent);
  }
  .label-row.tk-selected .dot { box-shadow: 0 0 0 1px currentColor; }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .label-row.tk-selected .tk-badge { background: rgba(255, 255, 255, 0.25); color: inherit; }
</style>
