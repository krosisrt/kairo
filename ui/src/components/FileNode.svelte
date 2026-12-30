<script lang="ts">
  /**
   * One row of the file tree: a folder, a file, or one of a file's search hits.
   * FileTree lays the rows out (only those in view are drawn), so this draws a
   * single row and never its children.
   */
  import { Folder, FolderOpen } from '$lib/icons';
  import { kindIcon, kindClass } from '$lib/fileKind.svelte';
  import { showContextMenu, type MenuEntry } from '$lib/contextMenu';
  import { withAll } from '$lib/sidebarFold';
  import { beginDrag } from '@krosis/theme-kit/svelte';
  import { layout } from '$lib/layout.svelte';
  import { isWorkbook } from '$lib/preview';
  import { canPreviewFile } from '$lib/previewFile';
  import { openWithDefaultApp, revealInFinder, type SearchResult } from '$lib/tauri';
  import { REVEAL } from '$lib/shortcuts';
  import type { TreeNode } from '$lib/types';
  import { labelsEntry } from '$lib/labelMenus';
  import { labelWords } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import LabelDots from './LabelDots.svelte';

  interface Props {
    node: TreeNode;
    depth: number;
    expanded: boolean;
    selected: boolean;
    /** A search hit of `node` to show, instead of the node itself. */
    hit?: SearchResult;
    /** Parts of the name that match the search, drawn in the accent colour. */
    nameMarks?: [number, number][];
    /** The folder, shown after the name (rows of the pinned "Named" group). */
    dirHint?: string;
    /** Open a file — at a line, for a search hit. */
    onSelect: (path: string, line?: number | null) => void;
    toggle: (path: string) => void;
    onCtxRename:    (path: string, isDir: boolean) => void;
    onCtxCopy:      (path: string) => void;
    onCtxDuplicate: (path: string) => void;
    onCtxDelete:    (path: string, isDir: boolean) => void;
    /** The file is in the sidebar's Pinned section (TK11). */
    pinned?: boolean;
    /** Pin or unpin the file (its menu's Pin / Unpin). */
    onPin?: (path: string, pin: boolean) => void;
    /** A folder's "Expand" and "Collapse", at the top of its menu (OCU-47). */
    foldMenu?: (path: string) => MenuEntry[];
    /** Show what takes the space in the index in this folder. */
    onUsage?: (folder: string) => void;
  }

  let { node, depth, expanded, selected, hit, nameMarks, dirHint, onSelect, toggle,
        onCtxRename, onCtxCopy, onCtxDuplicate, onCtxDelete, pinned = false, onPin, foldMenu, onUsage }: Props = $props();

  /** A file or folder can be dragged into Pinned; a file onto a pane too (theme-kit's drag,
   *  TK9/TK11). */
  function press(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault(); // no text selection from the press
    beginDrag(e, { kind: node.isDir ? 'folder' : 'file', id: node.path, label: node.name, data: { dir: node.isDir } });
  }

  /** The grid of the sidebar (theme-kit .tk-side-list): 12 px a level, the first at its start. */
  const level = $derived(depth - 1);
  const FileIcon  = $derived(kindIcon(node.file?.file_kind));
  const DirIcon   = $derived(expanded ? FolderOpen : Folder);
  /** The path, and the names of its labels. */
  const tip = $derived([node.path, labelWords(labels.of(node.path))].filter(Boolean).join('\n'));
  const isEmpty   = $derived(!node.isDir && (node.file?.size ?? 1) === 0);

  // ── Context menu (native, like the tabs'); it ends with the sidebar's Expand All / Collapse
  //    All (OCU-47) ───────────────────────────────────────────────────────────────────────────
  async function openCtx(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    const p = node.path;
    const preview = !node.isDir && (await canPreviewFile(p));
    const quiet = (op: Promise<void>) => void op.catch((err) => console.error(err));
    const entries: MenuEntry[] = node.isDir
      ? [
          ...(foldMenu ? [...foldMenu(p), 'separator' as const] : []),
          { label: REVEAL, action: () => quiet(revealInFinder(p)) },
          { label: 'Copy Path', action: () => onCtxCopy(p) },
          ...(onUsage ? [{ label: 'Index Usage…', action: () => onUsage(p) }] : []),
          ...(onPin ? [{ label: pinned ? 'Unpin' : 'Pin', action: () => onPin(p, !pinned) }] : []),
          'separator',
          { label: 'Rename…', action: () => onCtxRename(p, true) },
          'separator',
          { label: 'Delete Folder…', action: () => onCtxDelete(p, true) },
        ]
      : [
          { label: 'Open', action: () => onSelect(p) },
          ...(preview ? [{ label: 'Open Preview', action: () => layout.openFile(p, 'preview') }] : []),
          { label: 'Open with Default App', action: () => quiet(openWithDefaultApp(p)) },
          { label: REVEAL, action: () => quiet(revealInFinder(p)) },
          ...(onPin ? [{ label: pinned ? 'Unpin' : 'Pin', action: () => onPin(p, !pinned) }] : []),
          'separator',
          { label: 'Copy Path', action: () => onCtxCopy(p) },
          'separator',
          ...labelsEntry(p),
          { label: 'Rename…', action: () => onCtxRename(p, false) },
          { label: 'Duplicate', action: () => onCtxDuplicate(p) },
          'separator',
          { label: 'Delete…', action: () => onCtxDelete(p, false) },
        ];
    void showContextMenu(withAll(entries), { x: e.clientX, y: e.clientY });
  }

  /** A text split into plain parts and hits, for marking the hits (as text, never HTML). */
  function snippetParts(text: string, marks: [number, number][] | undefined): { text: string; hit: boolean }[] {
    const parts: { text: string; hit: boolean }[] = [];
    let pos = 0;
    for (const [s, e] of marks ?? []) {
      if (s < pos || e <= s) continue;
      if (s > pos) parts.push({ text: text.slice(pos, s), hit: false });
      parts.push({ text: text.slice(s, e), hit: true });
      pos = e;
    }
    if (pos < text.length) parts.push({ text: text.slice(pos), hit: false });
    return parts;
  }
</script>

{#if hit}
  <button
    class="snippet-row"
    class:snippet-selected={selected}
    style="padding-left: {41 + level * 12}px"
    onclick={() => onSelect(node.path, hit.source === 'Fts' ? hit.line : null)}
    tabindex="-1"
  >
    {#if !isWorkbook(node.path)}
      <span class="snippet-source" class:fts={hit.source === 'Fts'}>
        {hit.source === 'Fts' ? (hit.line ?? '') : 'log'}
      </span>
    {/if}
    <span class="snippet-text truncate">
      {#each snippetParts(hit.snippet, hit.highlights) as part, k (k)}{#if part.hit}<mark class="snippet-hit">{part.text}</mark>{:else}{part.text}{/if}{/each}
    </span>
  </button>
{:else if node.isDir}
  <button
    class="tree-row dir-row tk-side-row"
    class:hidden-entry={node.hidden}
    style:--tk-depth={level}
    onpointerdown={press}
    onclick={() => toggle(node.path)}
    oncontextmenu={openCtx}
    title={node.path}
    aria-expanded={expanded}
  >
    <span class="tk-chev" class:tk-open={expanded}>›</span>
    <span class="dir-icon"><DirIcon size={13} /></span>
    <span class="node-name truncate">{#each snippetParts(node.name, nameMarks) as part, k (k)}{#if part.hit}<span class="name-hit">{part.text}</span>{:else}{part.text}{/if}{/each}</span>
    {#if dirHint}
      <span class="dir-hint truncate">{dirHint}</span>
    {/if}
  </button>
{:else}
  <button
    class="tree-row file-row tk-side-row"
    class:hidden-entry={node.hidden}
    data-path={node.path}
    class:selected
    class:tk-selected={selected}
    style:--tk-depth={level}
    onpointerdown={press}
    onclick={() => onSelect(node.path)}
    oncontextmenu={openCtx}
    style:background-image={selected ? null : labels.row(node.path)}
    title={tip}
    role="treeitem"
    aria-selected={selected}
  >
    <span class="file-icon {kindClass(node.file?.file_kind)}"><FileIcon size={13} /></span>
    <span class="node-name truncate" class:muted={isEmpty}>{#if nameMarks?.length}{#each snippetParts(node.name, nameMarks) as part, k (k)}{#if part.hit}<span class="name-hit">{part.text}</span>{:else}{part.text}{/if}{/each}{:else}{node.name}{/if}</span>
    {#if dirHint}
      <span class="dir-hint truncate">{dirHint}</span>
    {/if}
    {#if node.matches}
      <span class="match-count tk-badge">{node.matches.length}</span>
    {/if}
    <LabelDots path={node.path} />
  </button>
{/if}

<style>
  /* The family's sidebar row (theme-kit .tk-side-row: 22 px, 12 px, radius 4, 4 px in from the
     edges, the selected one the accent). FileTree positions rows by that height (ROW_HEIGHT).
     Only the button's own reset is here; the width comes from the list, never 100 %. */
  .tree-row {
    border: none;
    background: none;
    font-family: var(--font-system);
    cursor: pointer;
    text-align: left;
    min-width: 0;
  }
  .file-row.selected .match-count {
    background: rgba(255,255,255,0.25);
    color: #fff;
  }


  .dir-icon  { display: flex; align-items: center; flex-shrink: 0; color: var(--text-secondary); }
  .file-icon { display: flex; align-items: center; flex-shrink: 0; }

  .node-name { flex: 1; min-width: 0; }
  .tree-row:has(.dir-hint) .node-name { flex: 0 1 auto; }
  /* The part of a file name that matches the search. */
  .name-hit { color: var(--accent-line, #007aff); font-weight: 600; }
  .file-row.selected .name-hit { color: inherit; text-decoration: underline; text-underline-offset: 2px; }
  .dir-hint {
    flex: 1;
    min-width: 0;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
  }
  .file-row.selected .dir-hint { color: inherit; opacity: 0.8; }
  .node-name.muted { color: var(--text-secondary); opacity: 0.5; }

  .match-count { font-size: 10px; }

  /* Hidden files and folders (Show Hidden Files): there, but set apart. */
  .hidden-entry .node-name,
  .hidden-entry .file-icon,
  .hidden-entry .dir-icon { opacity: 0.6; }
  .hidden-entry.selected .node-name,
  .hidden-entry.selected .file-icon { opacity: 0.85; }

  /* ---------- snippets ---------- */
  .snippet-row {
    border: none;
    font-family: var(--font-system);
    background: none;
    text-align: left;
    color: inherit;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 5px;
    height: 17px;
    box-sizing: border-box;
    padding-top: 2px;
    padding-bottom: 2px;
    padding-right: 8px;
    cursor: pointer;
    min-width: 0;
  }
  .snippet-row:hover { background: var(--bg-item-hover); }
  .snippet-hit {
    background: rgba(255, 204, 0, 0.35);
    color: inherit;
    border-radius: 2px;
    padding: 0;
  }
  .snippet-row.snippet-selected {
    background: rgba(0, 122, 255, 0.08); /* fallback */
    background: color-mix(in srgb, var(--accent, #007aff) 8%, transparent);
  }

  .snippet-source {
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.3px;
    padding: 1px 4px;
    border-radius: 3px;
    background: var(--border-subtle);
    color: var(--text-secondary);
    flex-shrink: 0;
  }
  .snippet-source.fts { background: rgba(0, 122, 255, 0.12); color: var(--accent-line); }

  .snippet-text {
    font-size: var(--font-size-xs);
    color: var(--text-snippet);
    font-family: var(--font-mono);
    flex: 1;
    min-width: 0;
  }

</style>
