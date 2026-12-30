<script lang="ts">
  import { X, FolderPlus } from '$lib/icons';
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import { revealInFinder, type FileEntry, type FolderEntry, type SearchResult } from '$lib/tauri';
  import { REVEAL } from '$lib/shortcuts';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import { addFoldPart, allEntries, closeUnder, foldEntries, withAll } from '$lib/sidebarFold';
  import type { AppSettings } from '$lib/settings';
  import { DEFAULT_SETTINGS } from '$lib/settings';
  import FileNode from './FileNode.svelte';
  import { drag } from '@krosis/theme-kit/svelte';

  interface Props {
    folders: FolderEntry[];
    allFiles: FileEntry[];
    resultMap: Map<string, SearchResult[]>;
    /** True whenever a search query is active — independent of how many hits it got. */
    searchActive: boolean;
    /** What the files are narrowed to (the labels chosen), empty for all: only folders with a file left are
     *  listed then, and open. They fold as they were when it ends. */
    narrowed?: string;
    /** Drawn over the folders and scrolled with them: the Recent section. */
    top?: Snippet;
    /** The Pinned section, first of all. It scrolls too, but comes back to the top of the view
     *  while something that can be pinned is dragged, or there would be nowhere to drop it. */
    pins?: Snippet;
    selectedPath: string | null;
    settings?: AppSettings;
    /** Expand the tree to this file and scroll it into view (new `seq` = again). */
    /** `folder`: the path is a folder, which opens too. */
    reveal?: { path: string; seq: number; folder?: boolean } | null;
    onSelect: (path: string, line?: number | null) => void;
    onRemoveFolder: (path: string) => void;
    onCtxRename:    (path: string, isDir: boolean) => void;
    onCtxCopy:      (path: string) => void;
    onCtxDuplicate: (path: string) => void;
    onCtxDelete:    (path: string, isDir: boolean) => void;
    /** Files whose name matches the search, pinned above the results. */
    named?: { path: string; marks: [number, number][] }[];
    /** The pinned group's heading ("Named “fetch_all.py”"). */
    namedTitle?: string;
    /** Folders whose name matches the search, above everything else. */
    namedFolders?: { path: string; marks: [number, number][]; dir: string }[];
    /** Leave the search and show this folder, open, in the tree. */
    onShowFolder?: (path: string) => void;
    /** Scan the indexed folders now. */
    onRefresh?: () => void;
    /** Show what takes the space in the index in a folder. */
    onUsage?: (folder?: string) => void;
    /** Marks the matching part of each file name while searching. */
    nameMarker?: ((name: string) => [number, number][]) | null;
    /** The folder of a path, relative to its indexed folder. */
    relativeDir?: (path: string) => string;
    /** The files in the sidebar's Pinned section, for their menu's Pin / Unpin. */
    pinned?: string[];
    onPin?: (path: string, pin: boolean) => void;
  }

  let {
    folders,
    allFiles,
    resultMap,
    searchActive,
    narrowed = '',
    top,
    pins,
    selectedPath,
    settings = DEFAULT_SETTINGS,
    reveal = null,
    onSelect,
    onRemoveFolder,
    onCtxRename,
    onCtxCopy,
    onCtxDuplicate,
    onCtxDelete,
    named = [],
    namedTitle = 'Named',
    namedFolders = [],
    onShowFolder,
    onRefresh,
    onUsage,
    nameMarker = null,
    relativeDir = () => '',
    pinned = [],
    onPin,
  }: Props = $props();

  const pinnedSet = $derived(new Set(pinned));

  // Driven by whether a query is active, NOT by the hit count — otherwise a
  // search with zero matches would fall back to listing every indexed file.
  const isSearchMode = $derived(searchActive);

  // ---------------------------------------------------------------------------
  // Tree model
  // ---------------------------------------------------------------------------
  interface TreeNode {
    name: string;
    path: string;
    isDir: boolean;
    children: TreeNode[];
    file?: FileEntry;
    matches?: SearchResult[];
    /** Roots, while searching: how many files under them match. */
    matchCount?: number;
    /** Hidden (its name or a folder above it starts with a dot): drawn dimmed. */
    hidden?: boolean;
  }

  // Sorting thousands of names: one collator, not localeCompare each time.
  // Numeric, as in Finder: file2 before file10.
  const collator = new Intl.Collator(undefined, { numeric: true });

  /** The trees of every indexed folder, in one pass over the files. */
  function buildTrees(): TreeNode[] {
    const roots: TreeNode[] = folders.map((f) => ({ name: f.name, path: f.path, isDir: true, children: [], matchCount: 0 }));
    const nodes = roots.map((r) => new Map<string, TreeNode>([[r.path, r]]));

    for (const file of allFiles) {
      // In search mode, only files with a match.
      const matches = resultMap.get(file.path);
      if (isSearchMode && !matches) continue;
      for (let ri = 0; ri < roots.length; ri++) {
        const root = roots[ri];
        if (!file.path.startsWith(root.path + '/')) continue;
        const map = nodes[ri];
        const parts = file.path.slice(root.path.length + 1).split('/');
        let cur = root.path;
        let parent = root;
        for (let i = 0; i < parts.length; i++) {
          const isLast = i === parts.length - 1;
          const next = cur + '/' + parts[i];
          let node = map.get(next);
          if (!node) {
            const hidden = parent.hidden || parts[i].startsWith('.');
            node = { name: parts[i], path: next, isDir: !isLast, children: [], hidden, ...(isLast ? { file, matches } : {}) };
            map.set(next, node);
            parent.children.push(node);
          }
          parent = node;
          cur = next;
        }
        if (matches) root.matchCount!++;
      }
    }
    for (const r of roots) sortChildren(r);
    return narrowed ? roots.filter((r) => r.children.length) : roots;
  }

  function sortChildren(node: TreeNode) {
    node.children.sort((a, b) => {
      // Dirs always appear before files regardless of sort field
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      // Dirs sort by name only
      if (a.isDir) return collator.compare(a.name, b.name);

      let cmp = 0;
      switch (settings.treeSort) {
        case 'size':
          cmp = (a.file?.size ?? 0) - (b.file?.size ?? 0);
          break;
        case 'type': {
          const dotA = a.name.lastIndexOf('.');
          const dotB = b.name.lastIndexOf('.');
          const extA = dotA > 0 ? a.name.slice(dotA + 1).toLowerCase() : '';
          const extB = dotB > 0 ? b.name.slice(dotB + 1).toLowerCase() : '';
          cmp = collator.compare(extA, extB);
          break;
        }
        case 'modified':
          cmp = (a.file?.mtime ?? 0) - (b.file?.mtime ?? 0);
          break;
        default: // 'name'
          break;
      }
      // Name as tiebreaker (always ascending)
      if (cmp === 0) cmp = collator.compare(a.name, b.name);
      return settings.treeSortDir === 'desc' ? -cmp : cmp;
    });
    for (const c of node.children) if (c.isDir) sortChildren(c);
  }

  const trees = $derived(buildTrees());

  // Expanded state: roots are open by default; track per-path manually.
  // Use untrack() when reading `expanded` inside effects that also write it,
  // to avoid creating a reactive dependency cycle.
  let expanded = $state(new Set<string>());
  let seenRoots = new Set<string>();

  $effect(() => {
    const newPaths: string[] = [];
    for (const f of folders) {
      if (!seenRoots.has(f.path)) {
        seenRoots.add(f.path);
        newPaths.push(f.path);
      }
    }
    if (newPaths.length > 0) {
      // untrack: read current `expanded` without making it a dependency
      expanded = new Set([...untrack(() => expanded), ...newPaths]);
    }
  });

  // Narrowed to labels: every folder left is open, so that the files are seen at once.
  let foldedAs: Set<string> | null = null;
  $effect(() => {
    const on = narrowed !== '';
    untrack(() => {
      if (on) {
        foldedAs ??= expanded;
        expanded = new Set([...foldedAs, ...trees.flatMap((r) => dirsOf(r))]);
      } else if (foldedAs) {
        expanded = foldedAs;
        foldedAs = null;
      }
    });
  });

  // Reveal in Sidebar: open every folder down to the file, then scroll to it.
  // It's a peek: when it ends (`reveal` goes back to null — the app does that
  // when another document becomes active) the folders it opened close again,
  // unless the tree was used meanwhile, which keeps them (see `adopt`).
  let scrollerEl = $state<HTMLDivElement | undefined>();
  let openedByReveal = new Set<string>();

  $effect(() => {
    const r = reveal;
    untrack(() => {
      if (openedByReveal.size) {
        const s = new Set(expanded);
        for (const dir of openedByReveal) s.delete(dir);
        expanded = s;
        openedByReveal = new Set();
      }
      if (!r) return;
      // The innermost indexed folder holding it (a folder may be one itself).
      const root = folders
        .filter((f) => r.path.startsWith(f.path + '/') || (r.folder && r.path === f.path))
        .sort((a, b) => b.path.length - a.path.length)[0];
      if (!root) return;
      const s = new Set(expanded);
      const first = r.folder ? r.path : r.path.slice(0, r.path.lastIndexOf('/'));
      for (let dir = first; dir.length >= root.path.length; dir = dir.slice(0, dir.lastIndexOf('/'))) {
        if (!s.has(dir)) {
          s.add(dir);
          openedByReveal.add(dir);
        }
        if (dir === root.path) break;
      }
      expanded = s;
    });
    if (r) {
      tick().then(() => {
        // The row may not be drawn yet (only those in view are): scroll to where it is.
        const i = rows.findIndex((row) => (row.kind === 'node' || row.kind === 'root') && row.node.path === r.path);
        if (i >= 0 && scrollerEl) {
          scrollerEl.scrollTop = Math.max(0, topHeight + offsets[i] - (viewHeight - ROW_HEIGHT.node) / 2);
        }
      });
    }
  });

  /** Using the tree during a peek keeps the folders the reveal opened. */
  function adopt() {
    openedByReveal = new Set();
  }

  function selectFromTree(path: string, line?: number | null) {
    adopt();
    onSelect(path, line);
  }

  function toggle(path: string) {
    adopt();
    const s = new Set(expanded);
    s.has(path) ? s.delete(path) : s.add(path);
    expanded = s;
  }

  // ---------------------------------------------------------------------------
  // Folding from the menu (OCU-47, $lib/sidebarFold): "Expand" / "Collapse" a folder or an
  // indexed folder with everything in it; "Expand All" / "Collapse All" the tree, its indexed
  // folders included (owner, 2026-12-23; they stayed open before).
  // ---------------------------------------------------------------------------
  /** A folder and every folder in it, as paths. */
  function dirsOf(n: TreeNode, out: string[] = []): string[] {
    if (!n.isDir) return out;
    out.push(n.path);
    for (const c of n.children) if (c.isDir) dirsOf(c, out);
    return out;
  }

  function findDir(path: string): TreeNode | null {
    for (const root of trees) {
      if (root.path !== path && !path.startsWith(root.path + '/')) continue;
      let n: TreeNode | undefined = root;
      while (n && n.path !== path) n = n.children.find((c) => c.isDir && (path === c.path || path.startsWith(c.path + '/')));
      if (n) return n;
    }
    return null;
  }

  function foldMenu(path: string): MenuEntry[] {
    const n = findDir(path);
    const dirs = n ? dirsOf(n) : [];
    return foldEntries(
      { expand: dirs.some((d) => !expanded.has(d)), collapse: expanded.has(path) },
      () => {
        adopt();
        expanded = new Set([...expanded, ...dirs]);
      },
      () => {
        adopt();
        expanded = new Set(closeUnder(expanded, path));
      },
    );
  }

  onMount(() => {
    const allDirs = () => trees.flatMap((r) => dirsOf(r));
    return addFoldPart('tree', {
      canExpand: () => allDirs().some((d) => !expanded.has(d)),
      canCollapse: () => allDirs().some((d) => expanded.has(d)),
      expandAll: () => {
        adopt();
        expanded = new Set([...expanded, ...allDirs()]);
      },
      collapseAll: () => {
        adopt();
        expanded = new Set();
      },
    });
  });

  /** An indexed folder's menu: its Expand / Collapse, Finder and its path, Pin. */
  function rootMenu(e: MouseEvent, path: string) {
    e.preventDefault();
    e.stopPropagation();
    const pinnedNow = pinnedSet.has(path);
    void showContextMenu(
      withAll([
        ...foldMenu(path),
        'separator',
        { label: REVEAL, action: () => void revealInFinder(path).catch((err) => console.error(err)) },
        { label: 'Copy Path', action: () => onCtxCopy(path) },
        ...(onUsage ? [{ label: 'Index Usage…', action: () => onUsage(path) }] : []),
        ...(onPin ? [{ label: pinnedNow ? 'Unpin' : 'Pin', action: () => onPin(path, !pinnedNow) }] : []),
        ...(onRefresh ? ['separator' as const, { label: 'Refresh Index', action: onRefresh }] : []),
      ]),
      { x: e.clientX, y: e.clientY },
    );
  }

  /** The space under the list, a group heading or a search snippet: the whole tree's entries. */
  function spaceMenu(e: MouseEvent) {
    if (folders.length === 0) return;
    e.preventDefault();
    const entries = onRefresh ? withAll([{ label: 'Refresh Index', action: onRefresh }]) : allEntries();
    void showContextMenu(entries, { x: e.clientX, y: e.clientY });
  }

  // ---------------------------------------------------------------------------
  // Rows: the open part of the trees, flat — and only those in view are drawn,
  // so a folder of 10,000 files opens as fast as one of ten.
  // ---------------------------------------------------------------------------
  type Row =
    | { kind: 'section'; key: string; label: string; count: number }
    | { kind: 'named'; key: string; node: TreeNode; marks: [number, number][]; dir: string }
    | { kind: 'folder'; key: string; node: TreeNode; marks: [number, number][]; dir: string }
    | { kind: 'root'; key: string; node: TreeNode }
    | { kind: 'node'; key: string; node: TreeNode; depth: number }
    | { kind: 'hit'; key: string; node: TreeNode; hit: SearchResult; depth: number };

  /** Pixel heights, as fixed by the rows' CSS (FileNode's and `.folder-header` below). */
  /** The family's heights (theme-kit STYLE.md, Sidebar): every row 22 px, a snippet its own 17 px line. */
  const ROW_HEIGHT = { section: 22, named: 22, folder: 22, root: 22, node: 22, hit: 17 } as const;
  /** Over the first section, and between two (.tk-side-sections, for a list drawn row by row). */
  const PAD_TOP = 6;
  const SECTION_GAP = 8;
  /** A heading with a section before it has the space in its own height. */
  const spaced = (row: Row) => (row.kind === 'root' || row.kind === 'section') && row !== rows[0];

  const fileByPath = $derived(new Map(allFiles.map((f) => [f.path, f])));
  /** Rows drawn beyond each edge of the view, for smooth scrolling. */
  const OVERSCAN = 15;

  const rows = $derived.by(() => {
    const out: Row[] = [];
    if (isSearchMode && namedFolders.length) {
      out.push({ kind: 'section', key: 'folders:', label: 'Folders', count: namedFolders.length });
      for (const f of namedFolders) {
        const node: TreeNode = { name: f.path.slice(f.path.lastIndexOf('/') + 1), path: f.path, isDir: true, children: [] };
        out.push({ kind: 'folder', key: `folder:${f.path}`, node, marks: f.marks, dir: f.dir });
      }
    }
    // A search: files whose own name matches come first, so a file looked
    // for by name isn't lost among the many that only mention it.
    const pinned = isSearchMode ? named : [];
    if (pinned.length) {
      out.push({ kind: 'section', key: 'named:', label: namedTitle, count: pinned.length });
      for (const n of pinned) {
        const name = n.path.slice(n.path.lastIndexOf('/') + 1);
        const node: TreeNode = { name, path: n.path, isDir: false, children: [], file: fileByPath.get(n.path), hidden: n.path.slice(n.path.lastIndexOf('/') + 1).startsWith('.') || relativeDir(n.path).split('/').some((d) => d.startsWith('.')) };
        out.push({ kind: 'named', key: `named:${n.path}`, node, marks: n.marks, dir: relativeDir(n.path) });
      }
      out.push({ kind: 'section', key: 'mention:', label: 'Mention it', count: resultMap.size });
    }
    trees.forEach((root, ri) => {
      // Indexed folders can nest, so a path can show twice: keys are per root.
      const visit = (n: TreeNode, depth: number) => {
        for (const c of n.children) {
          out.push({ kind: 'node', key: `${ri}:${c.path}`, node: c, depth });
          if (c.isDir) {
            if (expanded.has(c.path)) visit(c, depth + 1);
          } else if (isSearchMode && c.matches) {
            c.matches.forEach((hit, i) => {
              if (hit.snippet) out.push({ kind: 'hit', key: `${ri}:${c.path}#${i}`, node: c, hit, depth });
            });
          }
        }
      };
      out.push({ kind: 'root', key: `${ri}:`, node: root });
      if (expanded.has(root.path)) visit(root, 1);
    });
    return out;
  });

  /** Where each row starts; the last entry is the total height. */
  const offsets = $derived.by(() => {
    const o = new Float64Array(rows.length + 1);
    for (let i = 0; i < rows.length; i++) o[i + 1] = o[i] + ROW_HEIGHT[rows[i].kind] + (spaced(rows[i]) ? SECTION_GAP : 0);
    return o;
  });

  let scrollTop = $state(0);
  let viewHeight = $state(600);
  /** The heights of what is over the rows (`pins`, `top`), in the same scroller. */
  let pinsHeight = $state(0);
  let recentHeight = $state(0);
  const topHeight = $derived(PAD_TOP + pinsHeight + recentHeight);
  /** A file or folder is dragged with Pinned scrolled (at least partly) out of view, or with
   *  nothing pinned yet. Pinned is then drawn over the top of the view, and its place in the list
   *  keeps the height it had: no row moves under the pointer. */
  const pinsHeld = $derived(
    !isSearchMode &&
      !!onPin &&
      (drag.source?.kind === 'file' || drag.source?.kind === 'folder') &&
      (scrollTop > 0 || pinned.length === 0),
  );
  let pinsBox = $state<HTMLDivElement | undefined>();
  // Partly in view when it is lifted: it goes on showing the part that was in view.
  $effect(() => {
    if (!pinsHeld || !pinsBox) return;
    const at = untrack(() => scrollTop);
    pinsBox.scrollTop = at < untrack(() => pinsHeight) ? at : 0;
  });

  // It grows and shrinks (a new recent file): the rows in view stay where they are.
  let lastTop = 0;
  $effect(() => {
    const by = topHeight - lastTop;
    if (scrollerEl && by && untrack(() => scrollTop) > lastTop) scrollerEl.scrollTop += by;
    lastTop = topHeight;
  });

  /** The row at height `y`. */
  function rowAt(y: number): number {
    let lo = 0, hi = rows.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (offsets[mid] <= y) lo = mid; else hi = mid - 1;
    }
    return Math.max(0, lo);
  }

  const firstRow = $derived(Math.max(0, rowAt(scrollTop - topHeight) - OVERSCAN));
  const lastRow = $derived(Math.min(rows.length, rowAt(scrollTop - topHeight + viewHeight) + OVERSCAN + 1));
  const shown = $derived(rows.slice(firstRow, lastRow));

  // Auto-expand folders that have matching files in search mode.
  // IMPORTANT: must NOT read `expanded` here — reading + writing the same
  // $state inside an $effect creates a reactive cycle that Svelte 5 detects
  // and silences, making the entire component unresponsive.
  $effect(() => {
    if (!isSearchMode) return;

    // Build the expanded set from scratch using only `resultMap` and `folders`.
    const s = new Set<string>();
    for (const f of folders) s.add(f.path);   // keep root folders open
    for (const [path] of resultMap) {
      const segments = path.split('/');
      for (let i = 2; i <= segments.length - 1; i++) {
        s.add(segments.slice(0, i).join('/'));
      }
    }
    expanded = s;
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="tree-scroller tk-scroll tk-side-list"
  bind:this={scrollerEl}
  bind:clientHeight={viewHeight}
  onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  oncontextmenu={spaceMenu}
>
  <!-- Beside `top`, not in it: a sticky box stays inside its parent, here the whole list. -->
  <div class="pins" class:held={pinsHeld} style:height={pinsHeld ? `${pinsHeight}px` : null} bind:clientHeight={pinsHeight}>
    <div class="pins-box" bind:this={pinsBox} style:max-height={pinsHeld ? `${Math.round(viewHeight * 0.4)}px` : null}>{@render pins?.()}</div>
  </div>
  <div class="top" bind:clientHeight={recentHeight}>{@render top?.()}</div>
  {#if folders.length === 0}
    <div class="empty-state tk-empty">
      <FolderPlus size={32} strokeWidth={1.5} />
      <p>No indexed folders.</p>
      <p>Click <strong>+</strong> below, then <strong>Add Folder…</strong>, to get started.</p>
    </div>
  {:else}
    <div class="tree-canvas" style="height: {offsets[rows.length]}px" role="tree">
      <div class="tree-window" style="transform: translateY({offsets[firstRow]}px)">
        {#each shown as row (row.key)}
          {#if row.kind === 'section'}
            <div class="tree-section tk-side-heading" class:spaced={spaced(row)} role="presentation">
              <span class="truncate">{row.label}</span>
              <span class="tk-badge">{row.count}</span>
            </div>
          {:else if row.kind === 'named'}
            <FileNode
              node={row.node}
              depth={1}
              expanded={false}
              selected={selectedPath === row.node.path}
              nameMarks={row.marks}
              dirHint={row.dir}
              onSelect={selectFromTree}
              {toggle}
              {onCtxRename}
              {onCtxCopy}
              {onCtxDuplicate}
              {onCtxDelete}
              pinned={pinnedSet.has(row.node.path)}
              {onPin}
            />
          {:else if row.kind === 'folder'}
            <FileNode
              node={row.node}
              depth={1}
              expanded={false}
              selected={false}
              nameMarks={row.marks}
              dirHint={row.dir}
              onSelect={selectFromTree}
              toggle={(path) => onShowFolder?.(path)}
              {onCtxRename}
              {onCtxCopy}
              {onCtxDuplicate}
              {onCtxDelete}
              pinned={pinnedSet.has(row.node.path)}
              {onPin}
            />
          {:else if row.kind === 'root'}
            <!-- Root folder header -->
            <div class="folder-header" class:spaced={spaced(row)} role="group">
              <button
                class="folder-row root-folder tk-side-heading"
                onclick={() => toggle(row.node.path)}
                oncontextmenu={(e) => rootMenu(e, row.node.path)}
                aria-expanded={expanded.has(row.node.path)}
              >
                <span class="tk-chev" class:tk-open={expanded.has(row.node.path)}>›</span>
                <span class="folder-name truncate">{row.node.path}</span>
                {#if isSearchMode}
                  <span class="tk-badge">{row.node.matchCount}</span>
                {/if}
              </button>

              <!-- Remove button, visible on hover via CSS -->
              <button
                class="remove-btn"
                onclick={(e) => { e.stopPropagation(); onRemoveFolder(row.node.path); }}
                title="Remove folder from index"
                aria-label="Remove {row.node.name}"
              ><X size={12} /></button>
            </div>
          {:else}
            <FileNode
              node={row.node}
              depth={row.depth}
              expanded={expanded.has(row.node.path)}
              selected={selectedPath === row.node.path}
              hit={row.kind === 'hit' ? row.hit : undefined}
              nameMarks={isSearchMode && nameMarker && !row.node.isDir && row.kind === 'node' ? nameMarker(row.node.name) : undefined}
              onSelect={selectFromTree}
              {toggle}
              {onCtxRename}
              {onCtxCopy}
              {onCtxDuplicate}
              {onCtxDelete}
              pinned={pinnedSet.has(row.node.path)}
              {onPin}
              {foldMenu}
              {onUsage}
            />
          {/if}
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .tree-scroller {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    overflow-anchor: none; /* kept in place by the script (topHeight), not twice */
    padding: 6px 0 16px; /* PAD_TOP */
  }

  .pins-box, .top { display: flow-root; } /* a section's bottom margin counts in the height */
  .pins.held {
    position: sticky;
    top: 0;
    z-index: 3;
  }
  /* Over the rows, on a solid ground: they pass under it. */
  .pins.held .pins-box {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    overflow-y: auto; /* a long list of pins leaves room for the rows under it */
    background: var(--bg-raised);
    box-shadow: var(--shadow-popover);
  }

  /* "Named …" / "Mention it": the two groups of a search. */
  /* The family's sidebar heading (theme-kit .tk-side-heading: 22 px, 11 px semibold capitals). */
  .tree-section.tk-side-heading { justify-content: space-between; padding-left: 22px; }
  /* ROW_HEIGHT and SECTION_GAP. */
  .tree-section.spaced, .folder-header.spaced { height: 30px; padding-top: 8px; }

  /* The family's empty state (theme-kit .tk-empty), in the sidebar's space. */
  .empty-state { height: 100%; padding: 0 16px; }

  .tree-canvas { position: relative; }
  .tree-window { will-change: transform; }

  .folder-header {
    display: flex;
    align-items: center;
    position: relative;
    height: 22px; /* ROW_HEIGHT.root */
    box-sizing: border-box;
  }
  .folder-header:hover .remove-btn, .remove-btn:focus-visible { opacity: 1; }
  /* It takes no room until it shows: a count ends where the other lists' do. */
  .folder-header:hover .folder-row { padding-right: 24px; }

  /* A root folder is a .tk-side-heading; only the button's own reset is here. */
  .folder-row {
    flex: 1;
    background: none;
    border: none;
    font-family: var(--font-system);
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }
  .folder-row:hover { color: var(--text-primary); }


  .folder-name {
    flex: 1;
    min-width: 0;
  }

  .remove-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    position: absolute;
    right: 2px;
    bottom: 2px;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
    line-height: 1;
    cursor: pointer;
    opacity: 0;
    transition: opacity var(--motion-fast) var(--ease-standard),
      background var(--motion-fast) var(--ease-standard);
    padding: 0;
  }
  .remove-btn:hover { background: var(--bg-item-hover); color: var(--red); opacity: 1 !important; }

</style>
