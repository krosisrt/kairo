<script lang="ts">
  import { keysOf, withKey } from '$lib/shortcuts';
  import { onMount, untrack } from 'svelte';
  import { FilePlus, Plus } from '$lib/icons';
  import { showContextMenu } from '$lib/contextMenu';
  import type { FileEntry, FolderEntry, SearchResult } from '$lib/tauri';
  import type { AppSettings } from '$lib/settings';
  import { DEFAULT_SETTINGS } from '$lib/settings';
  import FileTree from './FileTree.svelte';
  import PinnedSection from './PinnedSection.svelte';
  import RecentSection from './RecentSection.svelte';
  import LabelsSection from './LabelsSection.svelte';
  import { labels } from '$lib/labels.svelte';
  import { pinAt, unpin } from '$lib/pins';
  import ReferencesPanel from './ReferencesPanel.svelte';
  import FindView from './FindView.svelte';
  import { findView } from '$lib/findView.svelte';
  import { sessions } from '$sessions/bridge.svelte';
  import { layoutMotion } from '$sessions/motion.svelte';
  import type { CompareSource } from '$lib/compare';
  import type { Place, ReferencesView } from '$lib/codeNav.svelte';

  let appVersion = $state('…');
  let appBuild   = $state('…');

  onMount(async () => {
    const { invoke } = await import('@tauri-apps/api/core');
    const info = await invoke<{ version: string; build: string }>('get_app_version').catch(() => null);
    if (info) { appVersion = info.version; appBuild = info.build; }
  });

  interface Props {
    query: string;
    folders: FolderEntry[];
    allFiles: FileEntry[];
    resultMap: Map<string, SearchResult[]>;
    selectedPath: string | null;
    isIndexing: boolean;
    statusText: string;
    settings?: AppSettings;
    visible?: boolean;
    /** Narrow window: lie over the editor instead of taking a column. */
    overlay?: boolean;
    /** Expand the tree to this file and scroll it into view (new `seq` = again). */
    reveal?: { path: string; seq: number; folder?: boolean } | null;
    /** Folders are being dragged over the window: what dropping them does. */
    dropLabel?: string | null;
    onSelect: (path: string, line?: number | null) => void;
    /** More files matched than are listed. */
    searchTruncated?: boolean;
    /** Large files the search did not read whole. */
    searchUnread?: number;
    /** Files whose name matches the search, pinned above the results. */
    named?: { path: string; marks: [number, number][] }[];
    /** Folders whose name matches the search, above everything else. */
    namedFolders?: { path: string; marks: [number, number][]; dir: string }[];
    /** Leave the search and show this folder, open, in the tree. */
    onShowFolder?: (path: string) => void;
    /** Scan the indexed folders now. */
    onRefresh?: () => void;
    onNewDocument?: () => void;
    onAddFolder?: () => void;
    /** Show what takes the space in the index, or in a folder of it. */
    onUsage?: (folder?: string) => void;
    /** Marks the matching part of each file name while searching. */
    nameMarker?: ((name: string) => [number, number][]) | null;
    /** The search is on file names only (the Name toggle). */
    namesOnly?: boolean;
    /** Why the query can't run (an invalid regex). */
    searchError?: string | null;
    onRemoveFolder: (path: string) => void;
    onCtxRename:    (path: string, isDir: boolean) => void;
    onCtxCopy:      (path: string) => void;
    onCtxDuplicate: (path: string) => void;
    onCtxDelete:    (path: string, isDir: boolean) => void;
    /** Where a name is used: shown in place of the files while set. */
    references?: ReferencesView | null;
    onOpenPlace?: (place: Place) => void;
    onCloseReferences?: () => void;
    /** Open a file (a Find All report). */
    onOpenFile?: (path: string) => void;
    /** Show two texts side by side (Replace All's preview of a file). */
    onCompare?: (a: CompareSource, b: CompareSource) => void;
    /** The Pinned section's files (TK11), and its new list after a pin, unpin or move. */
    pinned?: string[];
    onPins?: (list: string[]) => void;
  }

  let {
    query,
    folders,
    allFiles,
    resultMap,
    visible = true,
    overlay = false,
    reveal = null,
    dropLabel = null,
    searchTruncated = false,
    searchUnread = 0,
    searchError = null,
    named = [],
    namedFolders = [],
    onShowFolder,
    onRefresh,
    onUsage,
    onNewDocument,
    onAddFolder,
    nameMarker = null,
    namesOnly = false,
    selectedPath,
    isIndexing,
    statusText,
    settings = DEFAULT_SETTINGS,
    onSelect,
    onRemoveFolder,
    onCtxRename,
    onCtxCopy,
    onCtxDuplicate,
    onCtxDelete,
    references = null,
    onOpenPlace,
    onCloseReferences,
    onOpenFile,
    onCompare,
    pinned = [],
    onPins,
  }: Props = $props();

  const finding = $derived(findView.view === 'find');
  const hosting = $derived(findView.view === 'hosts');
  /** The host list is made when first shown, and stays. */
  let hostsSeen = $state(false);
  $effect.pre(() => { if (hosting) hostsSeen = true; });

  /**
   * The footer line: indexing progress while it runs; otherwise a message for a
   * few seconds after it arrives (errors, "Index updated."), then the index's size.
   */
  let messageFresh = $state(false);
  $effect(() => {
    if (!statusText) { messageFresh = false; return; }
    messageFresh = true;
    const t = setTimeout(() => (messageFresh = false), 6000);
    return () => clearTimeout(t);
  });
  const footerText = $derived.by(() => {
    if (isIndexing) return statusText || 'Indexing…';
    if (messageFresh) return statusText;
    const n = allFiles.length;
    return `${n.toLocaleString()} ${n === 1 ? 'file' : 'files'} · watching`;
  });

  function showAdd(e: MouseEvent & { currentTarget: HTMLElement }) {
    const r = e.currentTarget.getBoundingClientRect();
    void showContextMenu([
      { label: 'Add Folder…', enabled: !isIndexing, action: () => onAddFolder?.() },
      'separator',
      { label: 'Refresh Index', accelerator: keysOf('refresh'), enabled: folders.length > 0 && !isIndexing, action: () => onRefresh?.() },
      { label: 'Index Usage…', enabled: folders.length > 0, action: () => onUsage?.() },
    ], { x: r.left, y: r.bottom });
  }

  const isSearchMode = $derived(query.trim() !== '');
  /** What the tree lists: with labels chosen, only the files that have them (a search shows its own). */
  const treeFiles = $derived(labels.shown && !isSearchMode ? allFiles.filter((f) => labels.shown!.has(f.path)) : allFiles);
  const resultCount = $derived(resultMap.size);

  /** A path's folder, relative to the indexed folder holding it. */
  function relativeDir(path: string): string {
    const root = folders.map((f) => f.path).filter((r) => path.startsWith(r + '/')).sort((a, b) => b.length - a.length)[0];
    const rel = root ? path.slice(root.length + 1) : path;
    return rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
  }

  // ---------------------------------------------------------------------------
  // Resizable width — bounds driven by settings
  // ---------------------------------------------------------------------------
  let sidebarWidth = $state(untrack(() => settings.sidebarDefaultWidth));
  let dragging = $state(false);

  // When default changes from outside, update current width if it's still the old default
  $effect(() => {
    sidebarWidth = Math.min(
      settings.sidebarMaxWidth,
      Math.max(settings.sidebarMinWidth, sidebarWidth)
    );
  });

  function onHandleMousedown(e: MouseEvent) {
    e.preventDefault();
    dragging = true;
    layoutMotion.moving++; // terminals measure once, at the end
    const startX     = e.clientX;
    const startWidth = sidebarWidth;

    function onMousemove(ev: MouseEvent) {
      const next = Math.min(
        settings.sidebarMaxWidth,
        Math.max(settings.sidebarMinWidth, startWidth + ev.clientX - startX)
      );
      sidebarWidth = next;
    }
    function onMouseup() {
      dragging = false;
      layoutMotion.moving = Math.max(0, layoutMotion.moving - 1);
      window.removeEventListener('mousemove', onMousemove);
      window.removeEventListener('mouseup',   onMouseup);
    }
    window.addEventListener('mousemove', onMousemove);
    window.addEventListener('mouseup',   onMouseup);
  }
</script>

<aside
  class="sidebar tk-sidebar tk-slide-x"
  class:dragging
  class:tk-shut={!visible}
  class:overlay
  class:drop-target={!!dropLabel}
  inert={!visible}
  style="width: {sidebarWidth}px; --sidebar-w: {Math.min(360, Math.max(180, sidebarWidth))}px"
>
  {#if dropLabel}
    <div class="drop-label" aria-live="polite">{dropLabel}</div>
  {/if}
  <div class="views" role="tablist" aria-label="Sidebar">
    <button class="view" class:on={hosting} role="tab" aria-selected={hosting}
      onclick={() => (findView.view = 'hosts')} title="Hosts and tunnels">Hosts</button>
    <button class="view" class:on={!finding && !hosting} role="tab" aria-selected={!finding && !hosting}
      onclick={() => (findView.view = 'index')} title="The indexed folders">Files</button>
    <button class="view" class:on={finding} role="tab" aria-selected={finding}
      onclick={() => findView.open()} title={withKey('Find and replace in files', 'findInFiles')}>Find</button>
  </div>

  {#if references}
    <ReferencesPanel
      view={references}
      roots={folders.map((f) => f.path)}
      onOpen={(p) => onOpenPlace?.(p)}
      onClose={() => onCloseReferences?.()}
    />
  {:else if finding || hosting}
    <!-- (their views below) -->
  {:else if isSearchMode && searchError}
    <div class="no-results">{searchError}</div>
  {:else if isSearchMode && resultCount === 0 && named.length === 0 && namedFolders.length === 0}
    <div class="no-results">{namesOnly ? 'No file or folder is named like' : 'No matches for'} "{query}"</div>
  {:else if isSearchMode}
    <div class="result-summary">
      {#if namesOnly}
        {resultCount} file{resultCount !== 1 ? 's' : ''} named so
      {:else if named.length}
        {named.length} named so · {resultCount} mention it{searchTruncated ? ' (the first ones)' : ''}
      {:else if searchTruncated}
        The first {resultCount} matching files — refine the search for the rest
      {:else}
        {resultCount} matching file{resultCount !== 1 ? 's' : ''}
      {/if}
    </div>
  {/if}

  {#if isSearchMode && searchUnread && !searchError}
    <div class="result-summary">{searchUnread} large file{searchUnread === 1 ? ' was' : 's were'} not searched, or only in part: Find in Files looks in each of them</div>
  {/if}

  <!-- The views stay mounted under the references, so each keeps its place. -->
  {#if hostsSeen}
    <div class="tree-slot" class:hidden={!!references || !hosting}>
      {@render sessions.ui?.hosts()}
    </div>
  {/if}
  <div class="tree-slot" class:hidden={!!references || !finding}>
    <FindView
      roots={folders.map((f) => f.path)}
      onOpenPlace={(p) => onOpenPlace?.(p)}
      onOpenFile={(p) => onOpenFile?.(p)}
      onCompare={(a, b) => onCompare?.(a, b)}
    />
  </div>
  <div class="tree-slot" class:hidden={!!references || finding || hosting}>
  <!-- Pinned files (TK11): the list's first section, not while searching (the tree shows results
       then). It scrolls with the rest (owner, 2026-12-23; OCU-64). -->
  {#snippet pinnedSection()}
    {#if !isSearchMode && onPins}
      <PinnedSection
        pins={pinned}
        files={allFiles}
        roots={folders.map((f) => f.path)}
        {selectedPath}
        {relativeDir}
        onOpen={(p) => onSelect(p)}
        onPins={(list) => onPins?.(list)}
        onCopyPath={onCtxCopy}
      />
    {/if}
  {/snippet}
  <!-- The newest files (OCU-62), when turned on in the settings: under Pinned, it
       scrolls with the folders (owner, 2026-12-23). -->
  {#snippet recentSection()}
    {#if !isSearchMode}<LabelsSection files={allFiles} />{/if}
    {#if !isSearchMode && settings.showRecent}
      <RecentSection
        files={allFiles}
        count={settings.recentCount}
        folders={settings.recentFolders}
        includeRepos={settings.recentRepos}
        pins={pinned}
        {selectedPath}
        onOpen={(p) => onSelect(p)}
        onPins={(list) => onPins?.(list)}
        onCopyPath={onCtxCopy}
      />
    {/if}
  {/snippet}
  <FileTree
    pins={pinnedSection}
    top={recentSection}
    {folders}
    allFiles={treeFiles}
    narrowed={isSearchMode ? '' : labels.filter.join(' ')}
    {resultMap}
    searchActive={isSearchMode}
    {named}
    {namedFolders}
    {onShowFolder}
    {onRefresh}
    {onUsage}
    namedTitle={`Named “${query.trim()}”`}
    {nameMarker}
    {relativeDir}
    {selectedPath}
    {settings}
    {reveal}
    {onSelect}
    {onRemoveFolder}
    {onCtxRename}
    {onCtxCopy}
    {onCtxDuplicate}
    {onCtxDelete}
    {pinned}
    onPin={onPins ? (path, pin) => onPins(pin ? pinAt(pinned, path) : unpin(pinned, path)) : undefined}
  />
  </div>

  <!-- Status footer -->
  <!-- What the index is doing, in words; the version is in its tooltip and in About. -->
  <div class="sidebar-footer tk-side-footer" class:hidden={hosting && !references} title="Kairo v{appVersion} ({appBuild})">
    <div class="tk-status-dot status-dot" class:spinning={isIndexing} aria-hidden="true"></div>
    <span class="status-label" role="status">{footerText}</span>
    <!-- The usual new thing, then what else adds to the list, as in the hosts' footer. -->
    {#if !finding}
      <button class="tk-icon-btn tk-small" onclick={onNewDocument} title={withKey('New document', 'newDocument')} aria-label="New document"><FilePlus size={13} /></button>
      <button class="tk-icon-btn tk-small" onclick={showAdd} title="Add Folder…, Refresh Index, Index Usage" aria-label="Add folder, Refresh, Index usage" aria-haspopup="menu"><Plus size={13} /></button>
    {/if}
  </div>
  <!-- Resize handle -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="tk-sidebar-handle" class:tk-dragging={dragging} onmousedown={onHandleMousedown} ondblclick={() => sidebarWidth = settings.sidebarDefaultWidth} role="separator" aria-label="Resize sidebar"></div>
</aside>

<style>
  .sidebar {
    /* The family's sidebar (theme-kit .tk-sidebar: the sidebar surface, a divider on the right). */
    flex-shrink: 0;
    overflow: hidden;
    min-width: 180px;
    max-width: 360px;
    /* It slides shut with the family's .tk-slide-x / .tk-shut (theme-kit controls.css,
       STYLE.md "Motion"): width, min-width and opacity over --motion-base. Shut, it is inert. */
  }
  /* While it slides, the content keeps the sidebar's width and is clipped, not squeezed, as
     Skein's host list does. --sidebar-w is the width within .sidebar's 180-360 px; 1 px is
     the border. */
  .views, .tree-slot, .sidebar-footer, .no-results, .result-summary, .sidebar > :global(.refs) {
    min-width: calc(var(--sidebar-w) - 1px);
  }
  .sidebar.dragging { user-select: none; }

  /* Folders dragged over the window: dropping adds them (or shows them). */
  .sidebar.drop-target::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: 20;
    background: color-mix(in srgb, var(--accent, #007aff) 12%, transparent);
    border: 2px dashed var(--accent, #007aff);
    pointer-events: none;
  }
  .drop-label {
    position: absolute;
    left: 12px;
    right: 12px;
    top: 50%;
    transform: translateY(-50%);
    z-index: 21;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--accent, #007aff);
    color: #fff;
    font-size: var(--font-size-sm, 13px);
    font-weight: 500;
    text-align: center;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
  }
  .sidebar.overlay {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    z-index: 20;
    box-shadow: var(--shadow-panel);
  }

  /* Icon action bar */
  /* (moved to title bar) */

  .tree-slot {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .tree-slot.hidden { display: none; }

  /* Hosts | Files | Find */
  .views {
    display: flex;
    gap: 2px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--border-divider);
    flex-shrink: 0;
  }
  .view {
    padding: 2px 9px;
    border: none;
    border-radius: 5px;
    background: none;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
  }
  .view:hover { color: var(--text-primary); }
  .view.on {
    color: var(--text-primary);
    background: var(--bg-item-hover);
    box-shadow: inset 0 0 0 1px var(--border-subtle);
  }

  .no-results {
    padding: 8px 10px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    font-style: italic;
  }

  .result-summary {
    padding: 2px 10px 6px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }

  /* Status footer */
  /* The family's footer (theme-kit .tk-side-footer, .tk-status-dot); the dot's colour is Kairo's. */
  .sidebar-footer { flex-shrink: 0; }
  /* The host list has its own. */
  .sidebar-footer.hidden { display: none; }

  .status-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status-dot {
    color: var(--green);
    transition: color var(--motion-fast) var(--ease-standard);
  }
  .status-dot.spinning {
    color: var(--orange);
    animation: pulse 1s ease-in-out infinite;
  }
  /* The pulse says work is going on; under "Reduce motion" the orange says it alone. */
  @media (prefers-reduced-motion: reduce) {
    .status-dot.spinning { animation: none; }
  }

  @keyframes pulse {
    0%, 100% { opacity: 1; }
    50%       { opacity: 0.3; }
  }

</style>
