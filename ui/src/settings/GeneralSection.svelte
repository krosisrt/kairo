<script lang="ts">
  import { isMac } from '$lib/shortcuts';
  import { pickDirectory, recentFiles, shellCommand, updateSystem, type AppConfig } from '$lib/tauri';
  import { RECENT_COUNTS } from '$lib/recent';
  import { AUTO_SAVE_MINUTES, SIDEBAR_WIDTH, type AppSettings } from '$lib/settings';
  import { TAB_WIDTH_MAX, tabPresetsTyped } from '$lib/tabWidth.svelte';
  import Checkbox from './Checkbox.svelte';

  const PRESET_TEMPLATES = [
    'note_{YYYY}{MM}{DD}',
    'nts_{YYYY}{MM}{DD}_{HH}{mm}{ss}',
    '{YYYY}-{MM}-{DD}_{HH}{mm}',
    'note_{DD}{MMM}{YYYY}',
    'note_{ts}',
  ] as const;

  interface Props {
    draft: AppSettings;
    /** config.toml's settings (Updates), once read. */
    config: AppConfig | null;
  }
  let { draft = $bindable(), config = $bindable() }: Props = $props();

  // Kairo updates itself on the Mac only (the releases are built for Apple silicon), so only there
  // is there something to turn off. On Linux the system does it (OCU-66): said, when it does.
  let system = $state<Awaited<ReturnType<typeof updateSystem>> | null>(null);
  if (!isMac) updateSystem().then((s) => { system = s; }).catch(() => {});

  // The `kairo` command: the Linux package brings it, a Mac app has to write it.
  let command = $state<Awaited<ReturnType<typeof shellCommand>> | null>(null);
  let commandError = $state('');
  let commandBusy = $state(false);
  if (isMac) shellCommand('status').then((s) => { command = s; }).catch((e) => { commandError = String(e); });
  async function setCommand(what: 'install' | 'remove') {
    commandBusy = true;
    commandError = '';
    try { command = await shellCommand(what); } catch (e) { commandError = String(e); }
    commandBusy = false;
  }

  // The select shows the current template if it's a preset, otherwise 'custom'
  const selectValue = $derived(
    (PRESET_TEMPLATES as readonly string[]).includes(draft.newDocNameTemplate)
      ? draft.newDocNameTemplate
      : 'custom'
  );

  function onSelectChange(e: Event) {
    const v = (e.target as HTMLSelectElement).value;
    if (v !== 'custom') draft.newDocNameTemplate = v;
    else draft.newDocNameTemplate = '';   // clear so text input takes focus
  }
  async function browseFolder() {
    // Picking it in the dialog is also what lets the app create documents there.
    const selected = await pickDirectory('Choose default folder', draft.newDocPath || undefined).catch(() => null);
    if (selected) draft.newDocPath = selected;
  }

  /** A width typed outside what the sidebar can have goes to the nearest it can, and the three stay in order. */
  function widths() {
    const within = (n: number | null, min: number, max: number) => Math.min(max, Math.max(min, n ?? min));
    draft.sidebarMinWidth = within(draft.sidebarMinWidth, SIDEBAR_WIDTH.min, SIDEBAR_WIDTH.max);
    draft.sidebarMaxWidth = within(draft.sidebarMaxWidth, draft.sidebarMinWidth, SIDEBAR_WIDTH.max);
    draft.sidebarDefaultWidth = within(draft.sidebarDefaultWidth, draft.sidebarMinWidth, draft.sidebarMaxWidth);
  }

  // ── Recent (OCU-62) ───────────────────────────────────────────────────────
  /** Its folders that hold no indexed file: said under the list. */
  let notIndexed = $state<string[]>([]);
  $effect(() => {
    const folders = [...draft.recentFolders];
    if (!draft.showRecent || !folders.length) { notIndexed = []; return; }
    let stale = false;
    recentFiles(folders, true, 1).then((r) => { if (!stale) notIndexed = r.empty; }).catch(() => {});
    return () => { stale = true; };
  });

  async function addRecentFolder() {
    const chosen = await pickDirectory('Choose a folder for Recent').catch(() => null);
    if (chosen && !draft.recentFolders.includes(chosen)) draft.recentFolders = [...draft.recentFolders, chosen];
  }
</script>

<div class="tab-content">
  <!-- ── Content view ───────────────────────────────────── -->
  <section>
    <h3 class="section-title">Text and saving</h3>
    <div class="section-body">

      <div class="setting-row">
        <span class="setting-label">Font size</span>
        <div class="input-row">
          <input type="number" class="num-input" min="10" max="24" step="1" bind:value={draft.fontSize} />
          <span class="unit">px</span>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Line height</span>
        <div class="input-row">
          <input type="number" class="num-input" min="1.0" max="2.5" step="0.1" bind:value={draft.lineHeight} />
          <span class="unit"></span>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Tab size</span>
        <div class="input-row">
          <input type="number" class="num-input" min="1" max="8" step="1" bind:value={draft.tabSize} />
          <span class="unit">sp</span>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Tab widths to choose from</span>
        <input
          type="text"
          class="num-input widths"
          aria-label="Tab widths to choose from"
          title="In the document toolbar. Numbers from 1 to {TAB_WIDTH_MAX}; empty for the usual ones"
          value={draft.tabPresets.join(', ')}
          onchange={(e) => { draft.tabPresets = tabPresetsTyped(e.currentTarget.value); e.currentTarget.value = draft.tabPresets.join(', '); }}
        />
      </div>

      <div class="setting-row">
        <span class="setting-label">Code folding</span>
        <Checkbox bind:checked={draft.codeFolding} label="Code folding" />
      </div>

      <div class="setting-row">
        <span class="setting-label">Auto-save on focus loss</span>
        <Checkbox bind:checked={draft.autoSaveOnBlur} label="Auto-save on focus loss" />
      </div>

      <div class="setting-row">
        <span class="setting-label">Auto-save every</span>
        <select class="select-input" aria-label="Auto-save every" bind:value={draft.autoSaveMinutes}>
          {#each AUTO_SAVE_MINUTES as n (n)}<option value={n}>{n === 0 ? 'Never' : n === 1 ? '1 minute' : `${n} minutes`}</option>{/each}
        </select>
      </div>

    </div>
  </section>

  <!-- ── New document ───────────────────────────────────── -->
  <section>
    <h3 class="section-title">New document</h3>
    <div class="section-body">

      <div class="setting-row span-full">
        <span class="setting-label">Default path</span>
        <div class="path-wrap">
          <input
            type="text"
            class="text-input"
            placeholder="First indexed folder"
            bind:value={draft.newDocPath}
          />
          <button class="browse-btn" onclick={browseFolder} title="Browse">&#8230;</button>
        </div>
      </div>

      <div class="setting-row span-full">
        <span class="setting-label">Name template</span>
        <div class="template-wrap">
          <div class="template-line" class:custom={selectValue === 'custom'}>
            <select class="select-input" value={selectValue} onchange={onSelectChange}>
              <option value={'note_{YYYY}{MM}{DD}'}>note_&#123;YYYY&#125;&#123;MM&#125;&#123;DD&#125; — e.g. note_20260310.txt</option>
              <option value={'nts_{YYYY}{MM}{DD}_{HH}{mm}{ss}'}>nts_&#123;YYYY&#125;&#123;MM&#125;&#123;DD&#125;_&#123;HH&#125;&#123;mm&#125;&#123;ss&#125; — e.g. nts_20260310_143201.txt</option>
              <option value={'{YYYY}-{MM}-{DD}_{HH}{mm}'}>&#123;YYYY&#125;-&#123;MM&#125;-&#123;DD&#125;_&#123;HH&#125;&#123;mm&#125; — e.g. 2026-03-10_1432.txt</option>
              <option value={'note_{DD}{MMM}{YYYY}'}>note_&#123;DD&#125;&#123;MMM&#125;&#123;YYYY&#125; — e.g. note_10MAR2026.txt</option>
              <option value={'note_{ts}'}>note_&#123;ts&#125; — e.g. note_1741636800000.txt</option>
              <option value="custom">Custom…</option>
            </select>
            {#if selectValue === 'custom'}
              <input
                type="text"
                class="text-input"
                placeholder={'e.g. log_{YYYY}{MM}{DD}_{HH}{mm}{ss}'}
                bind:value={draft.newDocNameTemplate}
              />
            {/if}
          </div>
          {#if selectValue === 'custom'}
            <p class="token-hint">
              <code>&#123;YYYY&#125;</code> <code>&#123;MM&#125;</code> <code>&#123;DD&#125;</code> date &nbsp;·&nbsp;
              <code>&#123;MMM&#125;</code> month as JAN, FEB &nbsp;·&nbsp;
              <code>&#123;HH&#125;</code> <code>&#123;mm&#125;</code> <code>&#123;ss&#125;</code> time &nbsp;·&nbsp;
              <code>&#123;ms&#125;</code> µs (6 digits) &nbsp;·&nbsp;
              <code>&#123;ts&#125;</code> epoch ms
            </p>
          {/if}
        </div>
      </div>

    </div>
  </section>

  <!-- ── Sidebar ─────────────────────────────────────────── -->
  <section>
    <h3 class="section-title">Sidebar</h3>
    <div class="section-body">

      <div class="setting-row">
        <span class="setting-label">Sort by</span>
        <div class="input-row">
          <select class="select-input" bind:value={draft.treeSort}>
            <option value="name">Name</option>
            <option value="type">Type (extension)</option>
            <option value="size">Size</option>
            <option value="modified">Date modified</option>
          </select>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Order</span>
        <div class="input-row">
          <select class="select-input" bind:value={draft.treeSortDir}>
            <option value="asc">↑ Ascending</option>
            <option value="desc">↓ Descending</option>
          </select>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Default width</span>
        <div class="input-row">
          <input type="number"
            class="num-input"
            min={draft.sidebarMinWidth} max={draft.sidebarMaxWidth} step="1"
            bind:value={draft.sidebarDefaultWidth}
            onchange={widths}
          />
          <span class="unit">px</span>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Min width</span>
        <div class="input-row">
          <input type="number"
            class="num-input"
            min={SIDEBAR_WIDTH.min} max={SIDEBAR_WIDTH.max} step="1"
            bind:value={draft.sidebarMinWidth}
            onchange={widths}
          />
          <span class="unit">px</span>
        </div>
      </div>

      <div class="setting-row">
        <span class="setting-label">Max width</span>
        <div class="input-row">
          <input type="number"
            class="num-input"
            min={SIDEBAR_WIDTH.min} max={SIDEBAR_WIDTH.max} step="1"
            bind:value={draft.sidebarMaxWidth}
            onchange={widths}
          />
          <span class="unit">px</span>
        </div>
      </div>

    </div>
  </section>

  <!-- ── Recent (OCU-62) ────────────────────────────────── -->
  <section>
    <h3 class="section-title">Recent files</h3>
    <div class="section-body">

      <div class="setting-row">
        <span class="setting-label">Show in the sidebar</span>
        <Checkbox bind:checked={draft.showRecent} label="Show recent files in the sidebar" />
      </div>

      {#if draft.showRecent}
        <div class="setting-row">
          <span class="setting-label">Files listed</span>
          <div class="input-row">
            <select class="select-input" bind:value={draft.recentCount}>
              {#each RECENT_COUNTS as n (n)}<option value={n}>{n}</option>{/each}
            </select>
          </div>
        </div>

        <div class="setting-row">
          <span class="setting-label">Include git repositories</span>
          <Checkbox bind:checked={draft.recentRepos} label="Include files in git repositories" />
        </div>

        <div class="setting-row span-full">
          <span class="setting-label">Folders</span>
          <div class="template-wrap">
            <div class="folder-chips">
              {#each draft.recentFolders as folder (folder)}
                <span class="folder-chip" title={folder}>
                  <span class="folder-path">{folder}</span>
                  <button
                    class="folder-x"
                    title="Remove"
                    aria-label="Remove {folder}"
                    onclick={() => (draft.recentFolders = draft.recentFolders.filter((f) => f !== folder))}
                  >&times;</button>
                </span>
              {/each}
              <button class="browse-btn" onclick={addRecentFolder}>Add folder…</button>
            </div>
            <p class="token-hint">
              {#if notIndexed.length}
                Nothing indexed in {notIndexed.join(', ')}: add it in Files.
              {:else}
                The newest files by creation date, of the indexed types.
              {/if}
            </p>
          </div>
        </div>
      {/if}

    </div>
  </section>

  <!-- ── Toolbar ────────────────────────────────────────── -->
  <section>
    <h3 class="section-title">Toolbar</h3>
    <div class="section-body">

      <div class="setting-row">
        <span class="setting-label">Toolbar position</span>
        <div class="input-row">
          <select class="select-input" bind:value={draft.toolbarPosition}>
            <option value="top">Top</option>
            <option value="bottom">Bottom</option>
          </select>
        </div>
      </div>

      <div class="setting-cell">
        <div class="setting-row">
          <span class="setting-label">Collapse toolbar at</span>
          <div class="input-row">
            <input type="number"
              class="num-input"
              min="5" max="100" step="5"
              bind:value={draft.toolbarCollapseThreshold}
            />
            <span class="unit">%</span>
          </div>
        </div>
        <p class="token-hint">
          Share of the header the toolbar may take before it folds into <strong>⋯</strong>.
        </p>
      </div>

    </div>
  </section>

  <!-- ── Updates (OCU-56) ───────────────────────────────── -->
  {#if config && isMac}
    <section>
      <h3 class="section-title">Updates</h3>
      <div class="section-body">

        <div class="setting-cell">
          <div class="setting-row">
            <span class="setting-label">Check for updates automatically</span>
            <Checkbox bind:checked={config.check_updates} label="Check for updates automatically" />
          </div>
          <p class="token-hint">
            Kairo looks for a new version when it starts and once a day, and asks before installing it.
          </p>
        </div>

      </div>
    </section>
  {:else if system?.managed}
    <section>
      <h3 class="section-title">Updates</h3>
      <div class="section-body">
        <div class="setting-cell">
          <p class="token-hint">{system.update ? `Kairo ${system.update.version} is ready: it installs within a few minutes of closing Kairo.` : 'New versions install by themselves, while Kairo is closed. The title bar says when one is waiting.'}</p>
        </div>
      </div>
    </section>
  {/if}

  <!-- ── Command line ───────────────────────────────────── -->
  {#if command}
    <section>
      <h3 class="section-title">Command line</h3>
      <div class="section-body">
        <div class="setting-row span-full">
          <span class="setting-label">The kairo command</span>
          <div class="template-wrap">
            <div class="folder-chips">
              {#if command.state === 'none'}
                <button class="browse-btn" disabled={commandBusy} onclick={() => setCommand('install')}>Install</button>
              {:else if command.state !== 'other'}
                {#if command.state === 'old'}<button class="browse-btn" disabled={commandBusy} onclick={() => setCommand('install')}>Install again</button>{/if}
                <button class="browse-btn" disabled={commandBusy} onclick={() => setCommand('remove')}>Remove</button>
              {/if}
            </div>
            <p class="token-hint">
              {#if commandError}
                {commandError}
              {:else if command.state === 'other'}
                {command.path} belongs to another program: Kairo leaves it as it is.
              {:else if command.state === 'old'}
                {command.path} belongs to another copy or version of Kairo. Install it again, and it opens this one.
              {:else if command.state === 'installed'}
                {command.path} is there: <code>kairo --help</code> in a terminal says what it does.
              {:else}
                Opens files and runs commands in Kairo from a terminal. It is written to {command.path}; macOS may ask for an administrator's password.
              {/if}
            </p>
          </div>
        </div>
      </div>
    </section>
  {/if}
</div>

<style>
  .tab-content {
    padding: 14px 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    overflow-y: auto;
    flex: 1;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 0;
  }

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

  /* Two columns, as every page of settings. Each setting occupies one track;
     only the path and name-template rows (.span-full) take the whole width.
     Cells align to the top of their grid row: a setting with a caption under it
     makes the row taller, and its neighbours without one must stay level with
     its control, not drift to the row's middle. */
  .section-body {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-flow: row dense;
    gap: 10px 24px;
    align-items: start;
  }

  /* min-height = a select/number input, so a checkbox row lines up with them. */
  .setting-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-width: 0;
    min-height: 22px;
  }
  /* Full-width rows reuse the section's tracks: the label takes the first one
     and the control starts on the second track's edge, under the labels of
     that column, whatever the label's length. */
  .setting-row.span-full {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: subgrid;
    column-gap: normal;   /* the section's 24px gutters, not the row's 10px */
    align-items: start;
  }
  .setting-row.span-full > .setting-label {
    grid-column: 1;
    display: flex;
    align-items: center;
    min-height: 22px;
  }
  .setting-row.span-full > :not(.setting-label) { grid-column: 2 / -1; }

  /* Wraps rather than truncating — labels vary a lot in length and the track
     width depends on the window, so an ellipsis would hide real words. */
  .setting-label {
    font-size: var(--font-size-sm);
    color: var(--text-primary);
    min-width: 0;
    line-height: 1.3;
  }

  .input-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 0 auto;
    justify-content: flex-end;
  }

  /* Every control is one fixed height. Left to the engine, a <select> came out
     ~21px in macOS WebKit but 36px in WebKitGTK, so rows with a menu stood
     taller than rows with a field and their labels no longer lined up. */
  .num-input, .text-input, .select-input, .browse-btn { height: 22px; }

  .num-input {
    width: 52px;
    padding: 3px 6px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    text-align: right;
    outline: none;
  }
  .widths { width: 104px; }
  .num-input:focus { border-color: var(--accent); }

  /* hide number input spinners */
  .num-input::-webkit-inner-spin-button,
  .num-input::-webkit-outer-spin-button { -webkit-appearance: none; }
  .num-input { -moz-appearance: textfield; appearance: textfield; }

  .unit {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    width: 18px;
  }


  .text-input {
    flex: 1;
    min-width: 0;
    padding: 3px 7px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    outline: none;
  }
  .text-input:focus { border-color: var(--accent); }

  .select-input {
    flex: 1;
    min-width: 88px;
    padding: 3px 6px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
    outline: none;
    cursor: pointer;
  }
  .select-input:focus { border-color: var(--accent); }

  .path-wrap {
    display: flex;
    flex-direction: row;
    gap: 4px;
    flex: 1;
    min-width: 0;
  }

  .browse-btn {
    flex-shrink: 0;
    padding: 3px 9px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    font-size: var(--font-size-sm);
    cursor: pointer;
    line-height: 1;
  }
  .browse-btn:hover { border-color: var(--accent); color: var(--text-primary); }

  .template-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  /* Custom… puts its text field beside the menu, not under it; the menu then
     only has to show "Custom…". */
  .template-line {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .template-line.custom > .select-input { flex: 0 0 104px; }

  /* Recent's folders. */
  .folder-chips { display: flex; flex-wrap: wrap; gap: 6px; min-width: 0; }
  .folder-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    max-width: 100%;
    height: 22px;
    box-sizing: border-box;
    padding: 0 4px 0 8px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: 12px;
    color: var(--text-primary);
    font-size: var(--font-size-sm);
  }
  .folder-path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .folder-x {
    flex-shrink: 0;
    width: 16px;
    height: 16px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: none;
    color: var(--text-secondary);
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
  }
  .folder-x:hover { background: var(--bg-item-hover); color: var(--text-primary); }

  /* A control and the caption that explains it, kept together in one grid
     cell — a caption spanning the row read as if it belonged to the row's
     first control. */
  .setting-cell {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .token-hint {
    margin: 0;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    line-height: 1.6;
  }

  .token-hint code {
    font-family: var(--font-mono, monospace);
    font-size: 0.9em;
    background: var(--bg-code);
    border: 1px solid var(--border-divider);
    border-radius: 3px;
    padding: 0 3px;
  }
</style>
