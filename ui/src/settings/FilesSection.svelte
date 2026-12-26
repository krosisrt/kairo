<script lang="ts">
  import { label as keyLabel } from '$lib/shortcuts';
  import { Plus, Regex } from '$lib/icons';
  import { onMount } from 'svelte';
  import {
    pickDirectory,
    getFolders, indexFolder, removeFolder, setFolderOrder, onIndexUpdated,
    onIndexProgress, setIgnorePatterns, exclusionPreview,
    type AppConfig, type FolderEntry, type IndexProgress, type SettingsPlace,
  } from '$lib/tauri';

  /* Common build/dependency directories — offered as one-click presets rather
     than shipped as defaults, so an existing index is never silently narrowed. */
  const SUGGESTED_IGNORES = [
    'node_modules', 'target', '.git', 'dist', 'build', '.next',
    'venv', '.venv', '__pycache__', '.cache', 'vendor', 'Pods',
  ];

  let progress = $state<IndexProgress | null>(null);
  import Checkbox from './Checkbox.svelte';
  import IndexUsage from './IndexUsage.svelte';
  import { countOf, formatBytes } from '$lib/indexUsage';

  // ── Indexed paths ────────────────────────────────────────────────────────
  // These operations hit the index directly and take effect immediately,
  // like every other setting in this window.
  let folders = $state<FolderEntry[]>([]);
  let foldersLoaded = $state(false);
  let pathError = $state('');
  let busy = $state(false);

  async function reloadFolders() {
    try { folders = await getFolders(); } catch (e) { pathError = String(e); }
    foldersLoaded = true;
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

  // ── Left out of the index ────────────────────────────────────────────────
  const REGEX = 're:';
  let newIgnore = $state('');
  let newIsRegex = $state(false);
  let ignoreError = $state('');
  /** What the pattern being typed would take out. */
  let preview = $state('');

  async function persistIgnores(list: string[]) {
    if (!draft) return;
    try {
      // The rest of the draft may hold a change not saved yet (file types).
      draft.ignore_patterns = (await setIgnorePatterns(list)).ignore_patterns;
      ignoreError = '';
    } catch (e) {
      ignoreError = String(e);
      throw e;
    }
  }

  /** What is typed, as patterns: a regular expression may hold spaces and commas. */
  function typed(raw: string): string[] {
    const text = raw.trim();
    if (!text) return [];
    if (newIsRegex) return [REGEX + text];
    return text.startsWith(REGEX) ? [text] : text.split(/[\s,]+/).filter(Boolean);
  }

  function addIgnore(patterns: string[]): Promise<void> {
    if (!draft || !patterns.length) return Promise.resolve();
    return persistIgnores([...new Set([...draft.ignore_patterns, ...patterns])]);
  }

  async function addTyped() {
    try { await addIgnore(typed(newIgnore)); newIgnore = ''; } catch { /* shown below the field */ }
  }

  function removeIgnore(pattern: string) {
    if (!draft) return;
    persistIgnores(draft.ignore_patterns.filter((p) => p !== pattern)).catch(() => {});
  }

  $effect(() => {
    const patterns = typed(newIgnore);
    preview = '';
    ignoreError = '';
    if (!patterns.length) return;
    let stale = false;
    const timer = setTimeout(async () => {
      try {
        const all = await Promise.all(patterns.map(exclusionPreview));
        if (stale) return;
        const files = all.reduce((n, r) => n + r.files, 0);
        const bytes = all.reduce((n, r) => n + r.bytes, 0);
        preview = files
          ? `Takes ${countOf(files, 'file')} (${formatBytes(bytes)}) out of the index.`
          : 'Nothing in the index matches.';
      } catch (e) {
        if (!stale) ignoreError = String(e);
      }
    }, 250);
    return () => { stale = true; clearTimeout(timer); };
  });

  // Asked to open at Index usage: from the sidebar's footer or a folder's menu.
  // Once what is above it and its own rows are there, or it scrolls short of it.
  let usageSection = $state<HTMLElement>();
  let usageLoaded = $state(false);
  $effect(() => {
    if (place?.usage && draft && foldersLoaded && usageLoaded && usageSection) usageSection.scrollIntoView({ block: 'start' });
  });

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
    /** Where the window was asked to open. */
    place?: SettingsPlace | null;
  }
  let { draft = $bindable(), place = null }: Props = $props();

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
          <code>.gitignore</code>, shown dimmed. <code>.env</code> files,
          like private keys, are listed by name only:
          their contents are never stored in the index or searched. Also View › Show Hidden Files ({keyLabel('showHidden')}).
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

  <!-- ── What takes the space ──────────────────────────────── -->
  <section bind:this={usageSection}>
    <h3 class="section-title">Index usage</h3>
    <div class="section-body">
      <p class="hint">What takes the space in the index. Exclude what you never search: build output, test results, copies.</p>
      <IndexUsage
        roots={folders.map((f) => f.path)}
        folder={place?.folder}
        bind:loaded={usageLoaded}
        onexclude={(pattern) => addIgnore([pattern]).catch(() => {})}
      />
    </div>
  </section>

  <!-- ── Left out ──────────────────────────────────────────── -->
  <section>
    <h3 class="section-title">Excluded from the index</h3>
    <div class="section-body">
      <p class="hint">
        Folders and files left out, by name or pattern: <code>node_modules</code>, <code>.next-*</code>,
        <code>*.bak</code>. With <code>.*</code> on, a regular expression matched anywhere in the path inside
        the indexed folder: <code>^logs/2025-\d\d/</code>. A <code>.gitignore</code> has no say.
      </p>

      {#if draft}
        <div class="chips">
          {#each draft.ignore_patterns as pattern (pattern)}
            <span class="chip">
              {#if pattern.startsWith(REGEX)}
                <span class="chip-kind" title="Regular expression">.*</span>
                <span class="chip-label">{pattern.slice(REGEX.length)}</span>
              {:else}
                <span class="chip-label">{pattern}</span>
              {/if}
              <button class="chip-x" title="Remove" onclick={() => removeIgnore(pattern)}>&times;</button>
            </span>
          {/each}
          {#if draft.ignore_patterns.length === 0}
            <span class="hint">Nothing excluded.</span>
          {/if}
        </div>

        {#if unusedSuggestions.length}
          <div class="suggest-row">
            <span class="suggest-label">Common:</span>
            {#each unusedSuggestions as s (s)}
              <button class="chip chip--add" title="Exclude {s}" onclick={() => void addIgnore([s]).catch(() => {})}>
                <span class="chip-plus"><Plus size={11} /></span>
                <span class="chip-label">{s}</span>
              </button>
            {/each}
          </div>
        {/if}

        <div class="add-row">
          <button
            class="tk-icon-btn"
            class:tk-on={newIsRegex}
            aria-pressed={newIsRegex}
            aria-label="Regular expression"
            title="Regular expression"
            onclick={() => (newIsRegex = !newIsRegex)}
          ><Regex size={14} /></button>
          <input
            type="text"
            class="text-input"
            class:mono={newIsRegex}
            spellcheck="false"
            autocapitalize="off"
            autocomplete="off"
            placeholder={newIsRegex ? 'Add regular expression (e.g. \\.next-[a-z0-9]+/)' : 'Add pattern (e.g. node_modules, *.bak)'}
            bind:value={newIgnore}
            onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void addTyped(); } }}
          />
          <button class="add-btn" disabled={!newIgnore.trim() || !!ignoreError} onclick={addTyped}>Add</button>
        </div>
        {#if ignoreError}
          <p class="path-error">{ignoreError}</p>
        {:else}
          <!-- Always there: it is the page's last line, and would show below the fold. -->
          <p class="hint status" role="status">{preview}</p>
        {/if}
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
  .hint.status { min-height: 1.6em; }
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
  .chip-kind { font-family: var(--font-mono, monospace); font-size: 0.85em; color: var(--accent-line); }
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

  .text-input.mono { font-family: var(--font-mono, monospace); }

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
