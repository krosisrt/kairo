<script lang="ts">
  /**
   * The sidebar's Recent section (OCU-62, $lib/recent): the newest documents in the folders chosen
   * in the settings, the first section of the tree's list, scrolling and folding with its folders;
   * off until turned on. A row opens its file, and drags as a file from the tree does (onto a
   * pane, or into Pinned). The look is theme-kit's (.tk-side-heading, .tk-side-row).
   */
  import { onMount } from 'svelte';
  import { beginDrag } from '@krosis/theme-kit/svelte';
  import { kindIcon, kindClass } from '$lib/fileKind.svelte';
  import { showContextMenu } from '$lib/contextMenu';
  import { openWithDefaultApp, recentFiles, revealInFinder, type FileEntry, type RecentFile } from '$lib/tauri';
  import { REVEAL } from '$lib/shortcuts';
  import { labelsEntry } from '$lib/labelMenus';
  import { labelWords } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import LabelDots from './LabelDots.svelte';
  import { layout } from '$lib/layout.svelte';
  import { canPreviewFile } from '$lib/previewFile';
  import { pinAt, unpin } from '$lib/pins';
  import { ageOf, folderName } from '$lib/recent';
  import { addFoldPart, foldEntries, withAll } from '$lib/sidebarFold';

  interface Props {
    /** The indexed files: a change of them is when to look again. */
    files: FileEntry[];
    count: number;
    folders: string[];
    includeRepos: boolean;
    pins: string[];
    selectedPath: string | null;
    onOpen: (path: string) => void;
    onPins: (list: string[]) => void;
    onCopyPath: (path: string) => void;
  }
  let { files, count, folders, includeRepos, pins, selectedPath, onOpen, onPins, onCopyPath }: Props = $props();

  let list = $state.raw<RecentFile[]>([]);
  let loaded = $state(false);
  let now = $state(Date.now());

  /** The latest request: an older one that answers late is dropped. */
  let asked = 0;
  async function load() {
    const mine = ++asked;
    try {
      const r = await recentFiles(folders, includeRepos, count);
      if (mine !== asked) return;
      list = r.files;
      now = Date.now();
    } catch (e) {
      console.error('Recent files:', e);
    }
    if (mine === asked) loaded = true;
  }

  // The settings: at once.
  $effect(() => {
    void [folders, includeRepos, count];
    void load();
  });
  // The index: at most once a second. A growing log changes it all the time, so a pending look
  // is kept, not put off again.
  let pending: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void files;
    pending ??= setTimeout(() => { pending = undefined; void load(); }, 1000);
  });

  /** Folded to its heading: remembered on this machine, as Pinned's. */
  const COLLAPSED_KEY = 'kairo-recent-collapsed';
  let collapsed = $state((() => { try { return localStorage.getItem(COLLAPSED_KEY) === '1'; } catch { return false; } })());
  function setCollapsed(shut: boolean) {
    collapsed = shut;
    try { localStorage.setItem(COLLAPSED_KEY, shut ? '1' : '0'); } catch { /* storage unavailable */ }
  }

  onMount(() => {
    const tick = setInterval(() => { now = Date.now(); }, 60_000);
    const unfold = addFoldPart('recent', {
      canExpand: () => collapsed,
      canCollapse: () => !collapsed,
      expandAll: () => setCollapsed(false),
      collapseAll: () => setCollapsed(true),
    });
    return () => { clearInterval(tick); clearTimeout(pending); unfold(); };
  });

  const name = (p: string) => p.slice(p.lastIndexOf('/') + 1);

  function press(e: PointerEvent, path: string) {
    if (e.button !== 0) return;
    e.preventDefault(); // no text selection from the press
    beginDrag(e, { kind: 'file', id: path, label: name(path), data: { dir: false } });
  }

  function headingMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    const entries = foldEntries(
      { expand: collapsed, collapse: !collapsed }, () => setCollapsed(false), () => setCollapsed(true),
    );
    void showContextMenu(withAll(entries), { x: e.clientX, y: e.clientY });
  }

  async function menu(e: MouseEvent, path: string) {
    e.preventDefault();
    e.stopPropagation();
    const preview = await canPreviewFile(path);
    const quiet = (op: Promise<void>) => void op.catch((err) => console.error(err));
    void showContextMenu(withAll([
      { label: 'Open', action: () => onOpen(path) },
      ...(preview ? [{ label: 'Open Preview', action: () => layout.openFile(path, 'preview') }] : []),
      { label: 'Open with Default App', action: () => quiet(openWithDefaultApp(path)) },
      { label: REVEAL, action: () => quiet(revealInFinder(path)) },
      'separator',
      { label: 'Copy Path', action: () => onCopyPath(path) },
      'separator',
      ...labelsEntry(path),
      pins.includes(path)
        ? { label: 'Unpin', action: () => onPins(unpin(pins, path)) }
        : { label: 'Pin', action: () => onPins(pinAt(pins, path)) },
    ]), { x: e.clientX, y: e.clientY });
  }
</script>

<section class="recent" aria-label="Recent">
  <button
    class="recent-heading tk-side-heading"
    aria-expanded={!collapsed}
    title={collapsed ? 'Show the newest files' : 'Fold the newest files away'}
    onclick={() => setCollapsed(!collapsed)}
    oncontextmenu={headingMenu}
  >
    <span class="tk-chev" class:tk-open={!collapsed}>›</span>
    <span>Recent</span>
    {#if collapsed && list.length}<span class="tk-badge">{list.length}</span>{/if}
  </button>
  {#if !collapsed}
    {#each list as f (f.path)}
      {@const Icon = kindIcon(f.file_kind)}
      <button
        class="tk-side-row recent-row"
        class:tk-selected={f.path === selectedPath}
        style:background-image={f.path === selectedPath ? null : labels.row(f.path)}
        title={[f.path, `Created ${new Date(f.created).toLocaleString()}`, labelWords(labels.of(f.path))].filter(Boolean).join('\n')}
        onpointerdown={(e) => press(e, f.path)}
        onclick={() => onOpen(f.path)}
        oncontextmenu={(e) => menu(e, f.path)}
      >
        <span class="recent-icon {kindClass(f.file_kind)}"><Icon size={13} /></span>
        <span class="recent-name">{name(f.path)}</span>
        <span class="tk-side-detail recent-folder">{folderName(f.path)}</span>
        <LabelDots path={f.path} />
        <span class="tk-side-detail recent-age">{ageOf(f.created, now)}</span>
      </button>
    {/each}
    {#if loaded && !list.length}
      <div class="tk-side-pinned-hint">
        {folders.length ? `No ${includeRepos ? 'indexed files' : 'indexed files outside git repositories'} in ${folders.map(name).join(', ')}` : 'Choose its folders in Settings › General'}
      </div>
    {/if}
  {/if}
</section>

<style>
  .recent { margin-bottom: 8px; }
  /* A button, reset as Pinned's rows are; its look is theme-kit's .tk-side-row. */
  .recent-row {
    border: none;
    background: none;
    font-family: var(--font-system);
    text-align: left;
    cursor: pointer;
    width: -webkit-fill-available;
    gap: 6px;
  }
  .recent-icon { display: flex; align-items: center; flex-shrink: 0; }
  /* The name gives way last: the folder shrinks away first, the age never does. */
  .recent-name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .recent-folder { flex: 1 1000 0; }
  .recent-row .recent-age { flex: none; font-variant-numeric: tabular-nums; }
</style>
