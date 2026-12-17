<script lang="ts">
  import { Plus } from 'lucide-svelte';
  import { onMount } from 'svelte';
  import {
    pickDirectory,
    getFolders, indexFolder, removeFolder, setFolderOrder, onIndexUpdated,
    onIndexProgress, setConfigValue,
    type AppConfig, type FolderEntry, type IndexProgress,
  } from '$lib/tauri';

  /* Common build/dependency directories — offered as one-click presets rather
     than shipped as defaults, so an existing index is never silently narrowed. */
  const SUGGESTED_IGNORES = [
    'node_modules', 'target', '.git', 'dist', 'build', '.next',
    'venv', '.venv', '__pycache__', '.cache', 'vendor', 'Pods',
  ];

  let progress = $state<IndexProgress | null>(null);
  import Checkbox from './Checkbox.svelte';

  // ── Indexed paths ────────────────────────────────────────────────────────
  // These operations hit the index directly and take effect immediately,
  // like every other setting in this window.
  let folders = $state<FolderEntry[]>([]);
  let pathError = $state('');
  let busy = $state(false);

  async function reloadFolders() {
    try { folders = await getFolders(); } catch (e) { pathError = String(e); }
  }

  onMount(() => {
    reloadFolders();
    // The backend emits index_updated after add/remove/reorder and after any
    // background scan, so the list stays right even if the main window acts.
    const un = onIndexUpdated(reloadFolders);
    const unp = onIndexProgress((p) => {
      progress = p.done >= p.total ? null : p;
    });
    return () => {
      un.then((f) => f()).catch(() => {});
      unp.then((f) => f()).catch(() => {});
    };
  });

  // ── Ignore patterns ──────────────────────────────────────────────────────
  let newIgnore = $state('');

  async function persistIgnores(list: string[]) {
    if (!draft) return;
    draft.ignore_patterns = list;
    try { draft = await setConfigValue('ignore_patterns', list.join('\n')); }
    catch (e) { pathError = String(e); }
  }

  function addIgnore(raw: string) {
    if (!draft) return;
    const parts = raw.split(/[\s,]+/).map((s) => s.trim()).filter(Boolean);
    if (!parts.length) return;
    const set = new Set(draft.ignore_patterns);
    for (const p of parts) set.add(p);
    persistIgnores([...set]);
    newIgnore = '';
  }

  function removeIgnore(pattern: string) {
    if (!draft) return;
    persistIgnores(draft.ignore_patterns.filter((p) => p !== pattern));
  }

  const unusedSuggestions = $derived(
    SUGGESTED_IGNORES.filter((s) => !(draft?.ignore_patterns ?? []).includes(s))
  );

  async function addPath() {
    const chosen = await pickDirectory('Add folder to index').catch((e) => { pathError = String(e); return null; });
    if (!chosen) return;
    if (folders.some((f) => f.path === chosen)) { pathError = 'That folder is already indexed.'; return; }
    pathError = '';
    busy = true;
    try { await indexFolder(chosen); await reloadFolders(); }
    catch (e) { pathError = String(e); }
    finally { busy = false; }
  }

  /** Repoint a folder: drop the old index, index the new location. */
  async function editPath(folder: FolderEntry) {
    const chosen = await pickDirectory('Choose replacement folder', folder.path)
      .catch((e) => { pathError = String(e); return null; });
    if (!chosen || chosen === folder.path) return;
    if (folders.some((f) => f.path === chosen)) { pathError = 'That folder is already indexed.'; return; }
    pathError = '';
    busy = true;
    try {
      const order = folders.map((f) => (f.path === folder.path ? chosen : f.path));
      await removeFolder(folder.path);
      await indexFolder(chosen);
      // Re-assert the old position so a repoint doesn't send the row to the end.
      await setFolderOrder(order);
      await reloadFolders();
    } catch (e) { pathError = String(e); }
    finally { busy = false; }
  }

  /** Path awaiting delete confirmation, or null. */
  let confirmDelete = $state<FolderEntry | null>(null);

  async function deletePath(folder: FolderEntry) {
    confirmDelete = null;
    pathError = '';
    busy = true;
    try { await removeFolder(folder.path); await reloadFolders(); }
    catch (e) { pathError = String(e); }
    finally { busy = false; }
  }

  // ── Drag to reorder ──────────────────────────────────────────────────────
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);

  function onDragStart(i: number, e: DragEvent) {
    dragFrom = i;
    e.dataTransfer?.setData('text/plain', String(i));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }

  function onDragOver(i: number, e: DragEvent) {
    if (dragFrom === null) return;
    e.preventDefault();           // required, or the drop never fires
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    dragOver = i;
  }

  async function onDrop(i: number, e: DragEvent) {
    e.preventDefault();
    const from = dragFrom;
    dragFrom = null;
    dragOver = null;
    if (from === null || from === i) return;
    const next = [...folders];
    const [moved] = next.splice(from, 1);
    next.splice(i, 0, moved);
    folders = next;               // optimistic — the list is already correct
    try { await setFolderOrder(next.map((f) => f.path)); }
    catch (e2) { pathError = String(e2); await reloadFolders(); }
  }

  function onDragEnd() { dragFrom = null; dragOver = null; }

  interface Props {
    /** Config draft, loaded from `get_config`; null until it arrives. */
    draft: AppConfig | null;
  }
  let { draft = $bindable() }: Props = $props();

  let newExt = $state('');

  // Normalise a raw entry the way the backend does: strip leading dot, lowercase, trim.
  function normalise(raw: string): string {
    return raw.trim().replace(/^\.+/, '').toLowerCase();
  }

  function addExt() {
    if (!draft) return;
    // Allow comma/space separated bulk entry.
    const parts = newExt.split(/[\s,]+/).map(normalise).filter(Boolean);
    if (parts.length === 0) { newExt = ''; return; }
    const set = new Set(draft.allowed_extensions);
    for (const p of parts) set.add(p);
    draft.allowed_extensions = [...set];
    newExt = '';
  }

  function removeExt(ext: string) {
    if (!draft) return;
    draft.allowed_extensions = draft.allowed_extensions.filter(e => e !== ext);
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      addExt();
    } else if (e.key === 'Backspace' && newExt === '' && draft && draft.allowed_extensions.length) {
      // Backspace on empty input removes the last chip (common tag-input affordance).
      draft.allowed_extensions = draft.allowed_extensions.slice(0, -1);
    }
  }
</script>

<div class="tab-content">
  <section>
    <h3 class="section-title">Indexed file types</h3>
    <div class="section-body">
      <p class="hint">
        Only files with these extensions are indexed, searched, and shown in the tree.
        Changing this list rebuilds the index.
      </p>

      {#if draft}
        <div class="chips">
          {#each draft.allowed_extensions as ext (ext)}
            <span class="chip">
              <span class="chip-label">.{ext}</span>
              <button class="chip-x" title="Remove" onclick={() => removeExt(ext)}>&times;</button>
            </span>
          {/each}
          {#if draft.allowed_extensions.length === 0}
            <span class="empty-note">No extensions — nothing will be indexed.</span>
          {/if}
        </div>

        <div class="add-row">
          <input
            type="text"
            class="text-input"
            placeholder="Add extension (e.g. rs, toml) — Enter to add"
            bind:value={newExt}
            onkeydown={onKeydown}
          />
          <button class="add-btn" onclick={addExt}>Add</button>
        </div>

        <div class="setting-row toggle-row">
          <span class="setting-label wide">Index files with no extension</span>
          <Checkbox bind:checked={draft.index_extensionless} label="Index files with no extension" />
        </div>
        <p class="hint sub">
          Includes files like <code>Makefile</code>, <code>Dockerfile</code>, <code>LICENSE</code>.
        </p>

        <div class="setting-row toggle-row">
          <span class="setting-label wide">Show hidden files</span>
          <Checkbox bind:checked={draft.show_hidden} label="Show hidden files" />
        </div>
        <p class="hint sub">
          Files and folders whose name starts with a dot, like <code>.github</code> or
          <code>.gitignore</code>, shown dimmed. <code>.env</code> files are shown even where
          <code>.gitignore</code> lists them, but like private keys they are listed by name only:
          their contents are never stored in the index or searched. Also View › Show Hidden Files (⌘⇧.).
        </p>
      {:else}
        <p class="hint">Loading…</p>
      {/if}
    </div>
  </section>

  <!-- ── Indexed paths ─────────────────────────────────────── -->
  <section>
    <h3 class="section-title">Indexed paths</h3>
    <div class="section-body">
      <p class="hint">
        Folders scanned for content. Drag to reorder — the sidebar follows immediately.
      </p>

      {#if pathError}
        <p class="path-error">{pathError}</p>
      {/if}

      <div class="path-list" class:busy>
        {#each folders as folder, i (folder.path)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="path-row"
            class:dragging={dragFrom === i}
            class:drop-target={dragOver === i && dragFrom !== i}
            draggable="true"
            ondragstart={(e) => onDragStart(i, e)}
            ondragover={(e) => onDragOver(i, e)}
            ondrop={(e) => onDrop(i, e)}
            ondragend={onDragEnd}
          >
            <span class="path-grip" aria-hidden="true">⋮⋮</span>
            <span class="path-text" title={folder.path}>
              <span class="path-name">{folder.name}</span>
              <span class="path-full">{folder.path}</span>
            </span>
            <button class="tk-btn" title="Change folder" onclick={() => editPath(folder)}>Edit</button>
            <button class="tk-btn" title="Stop indexing this folder" onclick={() => (confirmDelete = folder)}>Remove</button>
          </div>
        {/each}
        {#if folders.length === 0}
          <span class="empty-note">No folders indexed yet.</span>
        {/if}
      </div>

      <div class="add-row">
        <button class="add-btn" onclick={addPath} disabled={busy}>+ Add folder…</button>
      </div>

      {#if progress}
        <div class="progress">
          <!-- theme-kit's progress bar (0.8.5, OCU-51): a sheen while it runs, the empty track
               breathing until the first file is done. -->
          <div class="progress-bar tk-progress" class:tk-waiting={!progress.done}>
            <div class="tk-progress-fill" style="width: {progress.total ? (progress.done / progress.total) * 100 : 0}%"></div>
          </div>
          <span class="progress-text">
            Indexing {progress.done.toLocaleString()} / {progress.total.toLocaleString()}
          </span>
        </div>
      {/if}
    </div>
  </section>

  <!-- ── Ignore patterns ───────────────────────────────────── -->
  <section>
    <h3 class="section-title">Ignored during indexing</h3>
    <div class="section-body">
      <p class="hint">
        Directories and globs skipped while scanning, on top of any
        <code>.gitignore</code> already in the folder. Excluding build output keeps
        scans fast and stops the file watcher re-indexing on every build.
      </p>

      {#if draft}
        <div class="chips">
          {#each draft.ignore_patterns as pattern (pattern)}
            <span class="chip">
              <span class="chip-label">{pattern}</span>
              <button class="chip-x" title="Remove" onclick={() => removeIgnore(pattern)}>&times;</button>
            </span>
          {/each}
          {#if draft.ignore_patterns.length === 0}
            <span class="hint">Nothing ignored — everything under each path is scanned.</span>
          {/if}
        </div>

        {#if unusedSuggestions.length}
          <div class="suggest-row">
            <span class="suggest-label">Common:</span>
            {#each unusedSuggestions as s (s)}
              <button class="chip chip--add" title="Ignore {s}" onclick={() => addIgnore(s)}>
                <span class="chip-plus"><Plus size={11} /></span>
                <span class="chip-label">{s}</span>
              </button>
            {/each}
          </div>
        {/if}

        <div class="add-row">
          <input
            type="text"
            class="text-input"
            placeholder="Add pattern (e.g. node_modules, *.bak) — Enter to add"
            bind:value={newIgnore}
            onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addIgnore(newIgnore); } }}
          />
          <button class="add-btn" onclick={() => addIgnore(newIgnore)}>Add</button>
        </div>
      {/if}
    </div>
  </section>
</div>

{#if confirmDelete}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="tk-backdrop" onclick={(e) => { if (e.target === e.currentTarget) confirmDelete = null; }}>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-label="Stop indexing this folder?">
      <h2>Stop indexing this folder?</h2>
      <p class="confirm-body">
        <code>{confirmDelete.path}</code>
      </p>
      <p class="confirm-note">
        Its entries are removed from the index and it disappears from the sidebar.
        Nothing on disk is touched. Re-adding it means a full rescan.
      </p>
      <div class="tk-dialog-actions">
        <button class="tk-btn tk-dialog" onclick={() => (confirmDelete = null)}>Cancel</button>
        <button class="tk-btn tk-dialog tk-danger" onclick={() => deletePath(confirmDelete!)}>Remove</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .tab-content {
    padding: 14px 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    overflow-y: auto;
    flex: 1;
  }

  section { display: flex; flex-direction: column; }

  .section-title {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
    margin: 0 0 6px 0;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--border-divider);
  }

  .section-body { display: flex; flex-direction: column; gap: 10px; }

  .hint {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    line-height: 1.6;
  }
  .hint.sub { margin-top: -2px; }
  .hint code {
    font-family: var(--font-mono, monospace);
    font-size: 0.9em;
    background: var(--bg-code);
    border: 1px solid var(--border-divider);
    border-radius: 3px;
    padding: 0 3px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    min-height: 26px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 8px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    font-size: var(--font-size-sm);
    color: var(--text-primary);
    transition: border-color var(--motion-fast) var(--ease-standard);
  }
  /* Same accent edge the suggestions pick up on hover, so every chip in the
     page reacts the same way to the pointer. */
  .chip:hover { border-color: var(--accent); }
  .chip-label { font-family: var(--font-mono, monospace); font-size: 0.92em; }
  .chip-x {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    border: none;
    border-radius: 50%;
    background: none;
    color: var(--text-secondary);
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
    padding: 0;
  }
  .chip-x:hover { background: var(--bg-item-hover); color: var(--text-primary); }

  /* Same chip, not yet applied: dashed and unfilled so "click to add" reads
     differently from the solid chips that are already in effect. Mirrors the
     base padding so both sit at identical height with the affordance swapped
     from the trailing ✕ to a leading +. */
  .chip--add {
    padding: 2px 8px 2px 4px;
    background: none;
    border-style: dashed;
    color: var(--text-secondary);
    font-family: var(--font-system);
    cursor: pointer;
  }
  .chip--add:hover {
    background: var(--bg-sidebar);
    border-style: solid;
    border-color: var(--accent);
    color: var(--text-primary);
  }
  .chip-plus {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: 16px;
    font-size: 13px;
    line-height: 1;
  }

  .empty-note {
    font-size: var(--font-size-xs);
    color: #ff9500;
  }

  .add-row { display: flex; gap: 6px; }

  .text-input {
    flex: 1;
    min-width: 0;
    padding: 4px 8px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    outline: none;
  }
  .text-input:focus { border-color: var(--accent); }

  .add-btn {
    flex-shrink: 0;
    padding: 4px 12px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    cursor: pointer;
  }
  .add-btn:hover { border-color: var(--accent); }
  .add-btn:disabled { opacity: 0.5; cursor: default; }

  /* ── Indexed paths ─────────────────────────────────────── */
  .path-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .path-list.busy { opacity: 0.6; pointer-events: none; }

  .path-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    cursor: grab;
  }
  .path-row.dragging { opacity: 0.4; }
  /* Border rather than a gap-inserting placeholder: the row heights are fixed,
     so a coloured edge reads as "lands here" without the list jumping. */
  .path-row.drop-target { border-color: var(--accent); box-shadow: inset 0 0 0 1px var(--accent); }

  .path-grip {
    color: var(--text-secondary);
    font-size: 11px;
    letter-spacing: -2px;
    user-select: none;
    flex-shrink: 0;
  }

  .path-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .path-name {
    font-size: var(--font-size-sm);
    color: var(--text-primary);
  }
  .path-full {
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }


  /* The confirmation is the family's dialog (theme-kit .tk-backdrop, .tk-dialog-box). */
  .confirm-body { margin: 0; }
  .confirm-body code {
    font-family: var(--font-mono, monospace);
    font-size: var(--font-size-xs);
    color: var(--text-primary);
    word-break: break-all;
  }
  .confirm-note {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    line-height: 1.5;
  }

  .suggest-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;               /* matches .chips */
  }
  .suggest-label {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    margin-right: 2px;
  }

  .progress { display: flex; align-items: center; gap: 8px; }
  .progress-bar { flex: 1; }
  .progress-text {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .path-error {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--red);
  }

  .toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 4px;
  }
  .setting-label {
    font-size: var(--font-size-sm);
    color: var(--text-primary);
  }
  .setting-label.wide { flex: 1; }
</style>
