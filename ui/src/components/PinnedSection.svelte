<script lang="ts">
  /**
   * The sidebar's Pinned section (TK11, theme-kit docs/tk9/SPEC.md; owner, 2026-12-13):
   * shortcuts to files and folders at the top of the sidebar, the same as Skein's pinned hosts.
   * A pinned item stays in its folder below too. Pin and unpin from an item's menu, or drag it
   * from the tree into this section; drag a pinned row to change the order. A pinned folder
   * expands in place, as in the tree (owner: folders too). Hidden when empty, except while
   * something is dragged (to show where it would go). A pin whose file or folder is gone stays,
   * dimmed, until unpinned. The look is theme-kit's (.tk-side-pinned, .tk-side-row,
   * .tk-side-dropline).
   */
  import { onMount, untrack } from 'svelte';
  import { Folder, FolderOpen } from '$lib/icons';
  import { listInsertionIndex, type Box } from '@krosis/theme-kit';
  import { addDropZone, beginDrag, drag, type DragSource } from '@krosis/theme-kit/svelte';
  import { kindIcon, kindClass } from '$lib/fileKind.svelte';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import { openWithDefaultApp, revealInFinder, type FileEntry } from '$lib/tauri';
  import { REVEAL } from '$lib/shortcuts';
  import { labelsEntry } from '$lib/labelMenus';
  import { labelWords } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import LabelDots from './LabelDots.svelte';
  import { childrenOf, pinAt, pinKind, sharedNames, unpin } from '$lib/pins';
  import { addFoldPart, closeUnder, foldEntries, foldersUnder, withAll } from '$lib/sidebarFold';

  interface Props {
    pins: string[];
    /** The indexed files, to know a pin's kind and whether it still exists. */
    files: FileEntry[];
    /** The indexed folders (a pinned one exists even with no file in it). */
    roots: string[];
    selectedPath: string | null;
    /** A path's folder, relative to its indexed folder. */
    relativeDir: (path: string) => string;
    onOpen: (path: string) => void;
    onPins: (list: string[]) => void;
    onCopyPath: (path: string) => void;
  }
  let { pins, files, roots, selectedPath, relativeDir, onOpen, onPins, onCopyPath }: Props = $props();

  const byPath = $derived(new Map(files.map((f) => [f.path, f])));
  const paths = $derived(new Set(files.map((f) => f.path)));
  const kinds = $derived(new Map(pins.map((p) => [p, pinKind(p, paths, roots)])));
  const shared = $derived(sharedNames(pins));

  /** The section folded to its heading (owner, 2026-12-13): remembered on this machine, as a
   *  viewer's convenience (not a setting). */
  const COLLAPSED_KEY = 'kairo-pinned-collapsed';
  let collapsed = $state((() => { try { return localStorage.getItem(COLLAPSED_KEY) === '1'; } catch { return false; } })());
  function setCollapsed(shut: boolean) {
    collapsed = shut;
    try { localStorage.setItem(COLLAPSED_KEY, collapsed ? '1' : '0'); } catch { /* storage unavailable */ }
  }
  const toggleCollapsed = () => setCollapsed(!collapsed);

  /** Pinned folders (and folders in them) shown open; this window's own, not saved. */
  let open = $state<string[]>([]);
  const toggle = (path: string) => { open = open.includes(path) ? open.filter((p) => p !== path) : [...open, path]; };

  // Folding from the menu (OCU-47, $lib/sidebarFold): "Expand" / "Collapse" a pinned folder or
  // the section with everything in it; "Expand All" opens the section and its folders,
  // "Collapse All" closes its folders and leaves the section as it is.
  const openUnder = (dirs: string[]) => { open = [...new Set([...open, ...dirs])]; };
  /** Every folder in the pinned folders, them included. */
  const pinnedDirs = () => pins.filter((p) => kinds.get(p) === 'folder').flatMap((p) => foldersUnder(p, paths));

  function folderFold(path: string) {
    const dirs = foldersUnder(path, paths);
    return foldEntries(
      { expand: dirs.some((d) => !open.includes(d)), collapse: open.includes(path) },
      () => openUnder(dirs),
      () => { open = closeUnder(open, path); },
    );
  }

  function headingMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    const dirs = pinnedDirs();
    const entries = foldEntries(
      { expand: pins.length > 0 && (collapsed || dirs.some((d) => !open.includes(d))), collapse: !collapsed },
      () => { setCollapsed(false); openUnder(dirs); },
      () => { setCollapsed(true); open = []; },
    );
    void showContextMenu(withAll(entries), { x: e.clientX, y: e.clientY });
  }

  onMount(() =>
    addFoldPart('pinned', {
      canExpand: () => pins.length > 0 && (collapsed || pinnedDirs().some((d) => !open.includes(d))),
      canCollapse: () => open.length > 0,
      expandAll: () => { setCollapsed(false); openUnder(pinnedDirs()); },
      collapseAll: () => { open = []; },
    }),
  );

  /** Dragged things this section takes: files and folders from the tree, and its own rows. */
  const takes = (s: DragSource | null) => s?.kind === 'file' || s?.kind === 'folder' || s?.kind === 'pin';
  const dragging = $derived(takes(drag.source));
  const shown = $derived(pins.length > 0 || drag.source?.kind === 'file' || drag.source?.kind === 'folder');

  let section = $state<HTMLElement | null>(null);
  /** Where a drop would land (an index in `pins`), while the pointer is over this section. */
  let dropAt = $state<number | null>(null);
  const over = $derived(!!section && drag.zone?.el === section);
  $effect(() => { if (!over) dropAt = null; });

  /** The boxes of the pinned rows themselves (not the entries of open folders). */
  function rowBoxes(): Box[] {
    return [...(section?.querySelectorAll<HTMLElement>('[data-pin]') ?? [])].map((el) => {
      const r = el.getBoundingClientRect();
      return { left: r.left, top: r.top, width: r.width, height: r.height };
    });
  }

  /** Where the pointer was when the drag began. */
  let from: { x: number; y: number } | null = null;
  $effect(() => { from = drag.source ? untrack(() => ({ x: drag.x, y: drag.y })) : null; });

  /** Whether the section takes a drop here: only where it can be seen (its list clips it), and a
   *  file or folder only a row's height or more from where it was picked up, since the section may
   *  have come up right under the pointer and a slip while clicking must not pin. */
  function takesAt(source: DragSource, x: number, y: number): boolean {
    if (!takes(source) || !section?.contains(document.elementFromPoint(x, y))) return false;
    return source.kind === 'pin' || (!!from && Math.hypot(x - from.x, y - from.y) >= 22);
  }

  /** Folded, the rows are not there to aim between: a drop goes to the end. */
  const indexAt = (y: number) => (collapsed ? pins.length : listInsertionIndex(y, rowBoxes()));

  // The section takes drops while it is shown; theme-kit's drag asks it on every move.
  $effect(() => {
    const el = section;
    if (!el) return;
    return addDropZone({
      el,
      check: (source, x, y) => {
        if (!takesAt(source, x, y)) return null;
        dropAt = indexAt(y);
        return { ok: true };
      },
      drop: (source, _x, y) => {
        if (!takes(source)) return;
        onPins(pinAt(pins, source.id, indexAt(y)));
        dropAt = null;
      },
    });
  });

  const name = (p: string) => p.slice(p.lastIndexOf('/') + 1);

  /** A pinned row drags as 'pin' (to reorder, or a file onto a pane); an entry of an open folder
   *  as what it is ('file' or 'folder'), to be pinned itself. `data.dir`: not a document. */
  function press(e: PointerEvent, path: string, kind: 'pin' | 'file' | 'folder', isDir: boolean) {
    if (e.button !== 0) return;
    e.preventDefault(); // no text selection from the press
    beginDrag(e, { kind, id: path, label: name(path), data: { dir: isDir } });
  }

  function menu(e: MouseEvent, path: string, isDir: boolean, missing: boolean) {
    e.preventDefault();
    e.stopPropagation();
    const quiet = (op: Promise<void>) => void op.catch((err) => console.error(err));
    const pinned = pins.includes(path);
    const pinItem: MenuEntry = pinned
      ? { label: 'Unpin', action: () => onPins(unpin(pins, path)) }
      : { label: 'Pin', action: () => onPins(pinAt(pins, path)) };
    const entries: MenuEntry[] = missing
      ? [pinItem]
      : isDir
        ? [
            ...folderFold(path),
            'separator',
            { label: REVEAL, action: () => quiet(revealInFinder(path)) },
            'separator',
            { label: 'Copy Path', action: () => onCopyPath(path) },
            'separator',
            pinItem,
          ]
        : [
            { label: 'Open', action: () => onOpen(path) },
            { label: 'Open with Default App', action: () => quiet(openWithDefaultApp(path)) },
            { label: REVEAL, action: () => quiet(revealInFinder(path)) },
            'separator',
            { label: 'Copy Path', action: () => onCopyPath(path) },
            'separator',
            ...labelsEntry(path),
            pinItem,
          ];
    void showContextMenu(withAll(entries), { x: e.clientX, y: e.clientY });
  }
</script>

<!-- The list scrolled under a still pointer: the line follows. -->
<svelte:document onscrollcapture={() => { if (over) dropAt = indexAt(drag.y); }} />

<!-- One row: a pin (depth 0) or an entry of an open folder (deeper), and an open folder's own
     entries under it. -->
{#snippet row(path: string, isDir: boolean, depth: number, missing: boolean, detail: string | null)}
  {@const isOpen = isDir && open.includes(path)}
  {@const f = byPath.get(path)}
  {@const Icon = isDir ? (isOpen ? FolderOpen : Folder) : kindIcon(f?.file_kind)}
  <button
    class="tk-side-row pin-row"
    class:tk-missing={missing}
    class:tk-selected={!isDir && path === selectedPath}
    data-pin={depth === 0 ? path : undefined}
    style:--tk-depth={depth}
    style:background-image={!isDir && path !== selectedPath ? labels.row(path) : null}
    title={missing ? `${path}: no longer there. Unpin it from its menu.` : [path, labelWords(labels.of(path))].filter(Boolean).join('\n')}
    aria-expanded={isDir ? isOpen : undefined}
    onpointerdown={(e) => press(e, path, depth === 0 ? 'pin' : isDir ? 'folder' : 'file', isDir)}
    onclick={() => { if (missing) return; if (isDir) toggle(path); else onOpen(path); }}
    oncontextmenu={(e) => menu(e, path, isDir, missing)}
  >
    {#if isDir}<span class="tk-chev" class:tk-open={isOpen}>›</span>{/if}
    <span class="pin-icon {isDir ? 'dir-icon' : kindClass(f?.file_kind)}"><Icon size={13} /></span>
    <span class="pin-name">{name(path)}</span>
    {#if detail}<span class="tk-side-detail">{detail}</span>{/if}
    {#if !isDir}<LabelDots {path} />{/if}
  </button>
  {#if isOpen}
    {#each childrenOf(path, paths) as entry (entry.path)}
      {@render row(entry.path, entry.isDir, depth + 1, false, null)}
    {/each}
  {/if}
{/snippet}

{#if shown}
  <section
    class="pinned tk-side-pinned"
    class:tk-drop-here={over && drag.source?.kind !== 'pin'}
    bind:this={section}
    aria-label="Pinned"
  >
    <button
      class="pinned-heading tk-side-heading"
      aria-expanded={!collapsed}
      title={collapsed ? 'Show the pinned items' : 'Fold the pinned items away'}
      onclick={toggleCollapsed}
      oncontextmenu={headingMenu}
    >
      <span class="tk-chev" class:tk-open={!collapsed}>›</span>
      <span>Pinned</span>
      {#if collapsed && pins.length}<span class="tk-badge">{pins.length}</span>{/if}
    </button>
    {#if !pins.length}
      <div class="tk-side-pinned-hint">Drop a file or folder here to pin it</div>
    {/if}
    {#if !collapsed}
      {#each pins as path, i (path)}
        {#if over && dragging && dropAt === i}<div class="tk-side-dropline"></div>{/if}
        {@const kind = kinds.get(path) ?? 'missing'}
        {@render row(path, kind === 'folder', 0, kind === 'missing', shared.has(path) ? relativeDir(path) : null)}
      {/each}
      {#if over && dragging && dropAt === pins.length && pins.length}<div class="tk-side-dropline"></div>{/if}
    {/if}
  </section>
{/if}

<style>
  /* The heading folds the section: a button, reset by theme-kit (button.tk-side-heading, 0.7.0). */
  .pinned { margin-bottom: 8px; }
  .pin-row {
    /* A button, reset as the tree's rows are (FileNode .tree-row); its look is theme-kit's
       .tk-side-row, whose hover and selected backgrounds outrank this reset. It fills its row. */
    border: none;
    background: none;
    font-family: var(--font-system);
    text-align: left;
    cursor: pointer;
    width: -webkit-fill-available;
    gap: 6px;
  }
  .pin-icon { display: flex; align-items: center; flex-shrink: 0; }
  .dir-icon { color: var(--text-secondary); }
  .pin-name {
    flex-shrink: 0;
    max-width: 70%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
