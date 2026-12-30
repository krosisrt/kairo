<script lang="ts">
  import { isMac } from '$lib/shortcuts';
  import { onMount }    from 'svelte';
  import { Settings2, Highlighter, Info, FolderCog, Wrench, Palette, SquareTerminal, Library, Server, KeyRound, Keyboard, Tag, CircleQuestionMark } from '$lib/icons';
  import { fadeMotion, SettingsShell } from '@krosis/theme-kit/svelte';
  import type { ComponentProps } from 'svelte';
  import { loadSettings, saveSettings, type AppSettings } from '$lib/settings';
  import {
    getConfig, setAppTheme, setAllowedExtensions, setCheckUpdates, setIndexExtensionless, setShowHidden, SETTINGS_CHANGED,
    SHOW_HIDDEN_CHANGED, onSettingsShow, showGuide, errorMessage,
    type AppConfig, type SettingsPlace,
  } from '$lib/tauri';
  import { SETTINGS_TOPICS } from '$lib/guide/settingsTopics';
  import { followKeys } from '$lib/customKeys.svelte';
  import { PALETTE } from '$lib/palette';
  import { applyTheme } from '$lib/theme';
  import { customSchemes, loadCustomSchemes } from '$lib/customSchemes.svelte';
  import AppearanceSection from './AppearanceSection.svelte';
  import GeneralSection    from './GeneralSection.svelte';
  import FilesSection      from './FilesSection.svelte';
  import HighlightsSection from './HighlightsSection.svelte';
  import LabelsSection     from './LabelsSection.svelte';
  import AboutSection      from './AboutSection.svelte';
  import ToolsSection      from './ToolsSection.svelte';

  // What matters most is higher (owner, 2026-12-28): the whole app's pages, then the documents', then the
  // hosts' and databases'; About pinned at the bottom.
  type Entry = ComponentProps<typeof SettingsShell>['sections'][number];
  // theme-kit's own type for an icon.
  const icon = (c: unknown) => c as Entry['icon'];
  const SECTIONS: Entry[] = [
    { id: 'general',     label: 'General',      icon: icon(Settings2)   },
    { id: 'appearance',  label: 'Appearance',   icon: icon(Palette)     },
    { id: 'shortcuts',   label: 'Shortcuts',    icon: icon(Keyboard)    },
    { id: 'files',       label: 'Files',        icon: icon(FolderCog),      group: 'Documents' },
    { id: 'labels',      label: 'Labels',       icon: icon(Tag),            group: 'Documents' },
    { id: 'highlights',  label: 'Highlighting', icon: icon(Highlighter),    group: 'Documents' },
    { id: 'tools',       label: 'Tools',        icon: icon(Wrench),         group: 'Documents' },
    { id: 'connections', label: 'Connections',  icon: icon(Server),         group: 'Hosts and databases' },
    { id: 'terminal',    label: 'Terminal',     icon: icon(SquareTerminal), group: 'Hosts and databases' },
    { id: 'macros',      label: 'Library',      icon: icon(Library),        group: 'Hosts and databases' },
    { id: 'secrets',     label: 'Secrets',      icon: icon(KeyRound),       group: 'Hosts and databases' },
  ];
  /** The pages of SessionsPage. */
  const SESSIONS = ['terminal', 'connections', 'macros', 'secrets'];
  const ABOUT: Entry = { id: 'about', label: 'About', icon: icon(Info) };

  /** Linux: no system frame, so the header has the close button (OCU-65). */

  /** Where the window was asked to open (`open_settings_window`). */
  let place = $state<SettingsPlace | null>((window as { __SETTINGS_SHOW__?: SettingsPlace }).__SETTINGS_SHOW__ ?? null);
  // svelte-ignore state_referenced_locally
  let activeSection = $state(place?.section ?? 'general');
  /** The key to show in Shortcuts, asked for by another page; none once the page is another. */
  let showKey = $state<string | null>(null);
  $effect(() => { if (activeSection !== 'shortcuts') showKey = null; });
  /** Open reference modal inside the Highlights tab (see HighlightsSection). */
  let hlReference = $state<null | 'palette' | 'languages'>(null);
  // Loaded up front (not only in onMount) so the first paint and the native
  // material below start from the real settings, not the defaults.
  let draft = $state<AppSettings>(loadSettings());

  // Live-preview the interface in this window (theme, accent, text strength,
  // opacity); re-running tears down the previous OS listener.
  $effect(() => applyTheme({
    theme: draft.theme,
    accentColor: draft.accentColor,
    textStrength: draft.textStrength,
    windowOpacity: draft.windowOpacity,
    notesColors: draft.notesColors,
    notesFont: draft.notesFont,
    codeFont: draft.codeFont,
    customSchemes: customSchemes.byId,
  }));

  // The native side follows the theme being picked (app-wide: the window
  // frame, menus, pop-ups and the material).
  $effect(() => {
    setAppTheme(draft.theme).catch(() => {});
  });

  // The page paints the surfaces at the opacity; the native frosted layer
  // behind must come and go with 100 %, or going back below it leaves the
  // window see-through. (The main window sets it for every window.)
  $effect(() => {
    const matte = draft.windowOpacity >= 100;
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('apply_window_vibrancy', { label: 'settings', matte }))
      .catch(() => {});
  });

  // Backend (config.toml) draft — indexed extensions and update checks live here, not localStorage.
  let cfgDraft   = $state<AppConfig | null>(null);
  let cfgInitial: AppConfig | null = null;

  onMount(async () => {
    draft = loadSettings();
    void loadCustomSchemes();
    void followKeys();
    getConfig().then(c => { cfgDraft = c; cfgInitial = c; }).catch(() => {});
    // View › Show Hidden Files, flipped while this window is open.
    await onSettingsShow((p) => { place = p; activeSection = p.section; });
    const { listen } = await import('@tauri-apps/api/event');
    await listen<boolean>(SHOW_HIDDEN_CHANGED, (e) => {
      if (cfgInitial) cfgInitial = { ...cfgInitial, show_hidden: e.payload };
      if (cfgDraft) cfgDraft.show_hidden = e.payload;
    });
  });

  // ── Changes apply as they are made ───────────────────────────────────────
  // No Apply/Cancel: every tab behaves like Files always has (the
  // macOS convention). A short debounce coalesces typing and slider drags.
  let savedVisible = $state(false);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  function flashSaved() {
    savedVisible = true;
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (savedVisible = false), 1600);
  }

  /** What was last written, so re-reading the same settings saves nothing. */
  let lastSaved = JSON.stringify(draft);
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const snapshot = JSON.stringify(draft);   // reads, and so tracks, every field
    if (snapshot === lastSaved) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      lastSaved = snapshot;
      // The sidebar's pins change in the document windows while this one may be open; it never
      // edits them, so it keeps what is stored rather than its own copy from when it opened.
      saveSettings({ ...JSON.parse(snapshot), pinnedPaths: loadSettings().pinnedPaths });
      // Tell the main window to re-read them (see SETTINGS_CHANGED in lib/tauri).
      const { emit } = await import('@tauri-apps/api/event');
      await emit(SETTINGS_CHANGED).catch(() => {});
      flashSaved();
    }, 250);
  });

  // Indexed file types live in config.toml, and each change rebuilds the
  // index: a longer pause batches adding several extensions in a row. The
  // update checks (General › Updates) are kept there too.
  let cfgTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const c = cfgDraft;
    if (!c) return;
    const exts = [...c.allowed_extensions];
    const extless = c.index_extensionless;
    const hidden = c.show_hidden;
    const checkUpdates = c.check_updates;
    clearTimeout(cfgTimer);
    cfgTimer = setTimeout(async () => {
      const base = cfgInitial;
      if (!base) return;
      const extsChanged =
        exts.length !== base.allowed_extensions.length ||
        exts.some((e, i) => e !== base.allowed_extensions[i]);
      if (
        !extsChanged && extless === base.index_extensionless && hidden === base.show_hidden &&
        checkUpdates === base.check_updates
      ) return;
      try {
        if (extsChanged) await setAllowedExtensions(exts);
        if (extless !== base.index_extensionless) await setIndexExtensionless(extless);
        if (hidden !== base.show_hidden) await setShowHidden(hidden);
        if (checkUpdates !== base.check_updates) await setCheckUpdates(checkUpdates);
        cfgInitial = {
          ...base, allowed_extensions: exts, index_extensionless: extless, show_hidden: hidden, check_updates: checkUpdates,
        };
        flashSaved();
      } catch (e) {
        console.error('Failed to apply the config.toml settings:', e);
      }
    }, 800);
  });

  async function closeWindow() {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    getCurrentWindow().close();
  }

  /** Help: the guide about the page shown, in the document window. */
  let helpFailed = $state('');
  $effect(() => { void activeSection; helpFailed = ''; });
  async function help() {
    helpFailed = '';
    try { await showGuide(SETTINGS_TOPICS[activeSection] ?? 'guide.index'); } catch (e) { helpFailed = `The guide did not open: ${errorMessage(e)}`; }
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'F1' && !e.defaultPrevented && !e.repeat) { e.preventDefault(); void help(); return; }
    if (e.key === 'Escape') {
      if (pickerCallback) { closePicker(); return; }
      if (hlReference) { hlReference = null; return; }
      if (e.defaultPrevented) return;
      // A question of a section: Escape is its Cancel, as a click beside it is.
      const asked = document.querySelector<HTMLElement>('.tk-backdrop');
      if (asked) { e.preventDefault(); asked.click(); return; }
      closeWindow();
    }
  }

  // ── Colour picker — owned at root, renders above all scroll overflow ─────
  // Kept in sync with .picker-popover: 22px swatches, 6px gaps, 12px padding,
  // 1px border each side. Rows derive from the palette so adding colours can't
  // leave these stale (they drive the off-screen clamping below).
  const PICKER_COLS = 8;
  const PICKER_ROWS = Math.ceil(PALETTE.length / PICKER_COLS);
  const POPOVER_W = PICKER_COLS * 22 + (PICKER_COLS - 1) * 6 + 12 * 2 + 2;
  const POPOVER_H = PICKER_ROWS * 22 + (PICKER_ROWS - 1) * 6 + 12 * 2 + 2;

  let pickerCallback = $state<((hex: string) => void) | null>(null);
  let pickerStyle    = $state('');
  /** Colour of the swatch that opened the picker, so it can be marked. */
  let pickerCurrent  = $state('');

  function handlePickRequest(onpick: (hex: string) => void, anchor: DOMRect, current = '') {
    pickerCallback = onpick;
    pickerCurrent = current;
    const winH = window.innerHeight;
    const winW = window.innerWidth;
    let top  = anchor.bottom + 6;
    let left = anchor.left - POPOVER_W / 2 + anchor.width / 2;
    if (top + POPOVER_H > winH - 8) top = anchor.top - POPOVER_H - 6;
    top  = Math.max(8, Math.min(top,  winH - POPOVER_H - 8));
    left = Math.max(8, Math.min(left, winW - POPOVER_W - 8));
    pickerStyle = `top:${top}px; left:${left}px`;
  }

  function applyPick(hex: string) { pickerCallback?.(hex); closePicker(); }
  function closePicker() { pickerCallback = null; pickerStyle = ''; pickerCurrent = ''; }

  function handleRootClick(e: MouseEvent) {
    if (pickerCallback && !(e.target as HTMLElement).closest('.picker-popover, .color-swatch'))
      closePicker();
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="win" onclick={handleRootClick}>

  <SettingsShell sections={SECTIONS} pinned={ABOUT} bind:selected={activeSection} saved={savedVisible} label="Settings sections" onclose={isMac ? undefined : closeWindow}>
    {#snippet panel(id)}
      {#if id === 'appearance'}
        <AppearanceSection bind:draft />
      {:else if id === 'general'}
        <GeneralSection bind:draft bind:config={cfgDraft} />
      {:else if id === 'files'}
        <FilesSection bind:draft={cfgDraft} {place} />
      {:else if id === 'highlights'}
        <HighlightsSection bind:draft bind:reference={hlReference} onpickrequest={handlePickRequest} onshortcut={(key) => { showKey = key; activeSection = 'shortcuts'; }} />
      {:else if id === 'labels'}
        <LabelsSection bind:draft onsaved={flashSaved} />
      {:else if id === 'tools'}
        <ToolsSection bind:draft />
      {:else if id === 'shortcuts'}
        {#await import('./ShortcutsSection.svelte') then { default: ShortcutsSection }}
          <ShortcutsSection onsaved={flashSaved} show={showKey} />
        {/await}
      {:else if SESSIONS.includes(id)}
        {#await import('./SessionsPage.svelte') then { default: SessionsPage }}
          <SessionsPage page={id} settings={draft} onsaved={flashSaved} />
        {/await}
      {:else}
        <AboutSection onshortcuts={() => (activeSection = 'shortcuts')} />
      {/if}
    {/snippet}
  </SettingsShell>
  <div class="help">
    {#if helpFailed}<span role="alert">{helpFailed}</span>{/if}
    <button type="button" class="tk-icon-btn tk-small" onclick={() => void help()} title="Help" aria-label="Help"><CircleQuestionMark size={14} /></button>
  </div>

  <!-- ── Colour picker popover ──────────────────────────── -->
  {#if pickerCallback}
    <div class="picker-popover" style={pickerStyle} transition:fadeMotion>
      {#each PALETTE as c}
        <button
          class="palette-dot"
          class:selected={c.hex.toLowerCase() === pickerCurrent.toLowerCase()}
          style="background:{c.hex}"
          title={c.name}
          aria-current={c.hex.toLowerCase() === pickerCurrent.toLowerCase()}
          onclick={() => applyPick(c.hex)}
        ></button>
      {/each}
    </div>
  {/if}

</div>

<style>
  :global(body) {
    margin: 0;
    padding: 0;
    overflow: hidden;
    font-family: var(--font-system);
    /* The ground is app.css's --bg-base; each region of the shell paints one
       surface over it (theme-kit DESIGN §4b), never two. */
    color: var(--text-primary);
  }

  .win {
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    position: relative;
  }

  /* The shell's page area: Kairo's sections bring their own padding and
     scrolling, so the shell's are taken off. */
  .win :global(.tk-shell > main) {
    display: flex;
    flex-direction: column;
    padding: 0;
    overflow: hidden;
  }

  /* In the shell's bar, at its right end; "Saved" stands beside it. */
  .help {
    position: absolute;
    top: 0;
    right: 8px;
    height: 30px;
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: var(--text-secondary);
  }
  .win :global(.tk-shell > .tk-saved) { right: 40px; }

  /* ── Colour picker popover ──────────────────────────── */
  /* A floating menu is always solid: the family's raised surface. */
  .picker-popover {
    --picker-bg: var(--bg-raised);
    position: fixed;
    z-index: 9000;
    display: grid;
    grid-template-columns: repeat(8, 22px);
    gap: 6px;
    padding: 12px;
    background: var(--picker-bg);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-popover);
  }


  .palette-dot {
    width: 22px;
    height: 22px;
    border-radius: 5px;
    box-shadow:
      inset 0 1px 0 rgba(255,255,255,0.3),
      0 0 0 1px rgba(0,0,0,0.28);
    border: none;
    cursor: pointer;
    padding: 0;
    transition: transform var(--motion-fast) var(--ease-standard),
      box-shadow var(--motion-fast) var(--ease-standard);
  }
  .palette-dot:hover {
    transform: scale(1.25);
    box-shadow:
      inset 0 1px 0 rgba(255,255,255,0.35),
      0 0 0 2px rgba(0,0,0,0.4);
    z-index: 1;
    position: relative;
  }

  /* Currently applied colour — ringed, with a gap in the popover's own colour
     so the ring reads clearly against any swatch. */
  .palette-dot.selected {
    position: relative;
    z-index: 2;
    box-shadow:
      inset 0 1px 0 rgba(255,255,255,0.3),
      0 0 0 2px var(--picker-bg),
      0 0 0 4px var(--accent, #007aff);
  }
  .palette-dot.selected:hover {
    box-shadow:
      inset 0 1px 0 rgba(255,255,255,0.35),
      0 0 0 2px var(--picker-bg),
      0 0 0 4px var(--accent, #007aff);
  }
</style>
