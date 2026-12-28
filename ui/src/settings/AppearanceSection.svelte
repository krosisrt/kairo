<script lang="ts">
  /**
   * Settings › Appearance (theme-kit DESIGN §4a), as in Skein (its AppearancePanel is the
   * model). The owner's order (2026-12-13): adjust first, save the look last.
   *
   *   Interface  appearance, window opacity, text strength, accent (TK4a); the notes' opacity
   *              beside the window's (one place for opacity)
   *   Colours    the notes' scheme (with Your schemes beside the pickers), background and code
   *              colours; diagrams (OCU-31); adjustments
   *   Palette    the scheme's colours 0–15, and 16–255 on request
   *   Fonts      the notes' text font and size, the code font
   *   Themes     the whole look in one file: save, import, apply, export (TK12, ThemesTab)
   *
   * Skein has a sixth, Window (its split and tint settings); Kairo has nothing left for it.
   *
   * Everything is a key of the settings (`notesColors`, `notesFont`,
   * `codeFont` and the interface's): changing the draft saves and repaints,
   * so the main window is the preview.
   */
  import { onMount } from 'svelte';
  import ThemesTab from './ThemesTab.svelte';
  import { settingsWithTheme, themeFromSettings } from '$lib/themes';
  import {
    DEFAULT_DIAGRAM_LOOKS, MERMAID_LOOKS, PLANTUML_LOOKS, type DiagramLooks,
  } from '$lib/diagramLooks';
  import {
    AnsiGrid,
    ColourField,
    FontPicker,
    FontSample,
    InterfaceTab,
    Palette256,
    Range,
    SchemeSelect,
    Segmented,
    SettingRow,
    Tabs,
    TextPicks,
    YourSchemes,
  } from '@krosis/theme-kit/svelte';
  import {
    type AnsiName,
    type InstalledFont,
    type Overrides,
    type Scheme,
    type Theme,
    BUILTIN_SCHEMES,
    OPACITY_STEP,
    TEXT_RAMP,
    activeSlot,
    clampStrength,
    contentOpacity,
    formatScheme,
    hasOverrides,
    importSchemes,
    opacityAvailable,
    placeThemeSchemes,
    resolveInterface,
    schemeId,
    shownScheme,
    textPicks,
    uniqueSchemeId,
    windowOpacity,
  } from '@krosis/theme-kit';
  import type { ComponentProps } from 'svelte';
  import type { AppSettings } from '$lib/settings';
  import { customSchemes, loadCustomSchemes } from '$lib/customSchemes.svelte';
  import { type NotesSlot, defaultNotesColors, isClassic, notesBackground, resolveNotes } from '$lib/notesTheme';
  import { withBundled } from '$lib/bundledFonts';
  import { SCHEMES_CHANGED, fontsList, schemeDelete, schemeExport, schemePickFile, schemeSave } from '$lib/tauri';
  import { hasMaterial, prefersDark } from '$lib/theme';

  interface Props {
    draft: AppSettings;
  }
  let { draft = $bindable() }: Props = $props();

  // Diagram themes (OCU-31): one per engine for light and for dark.
  const LOOK_ROWS = [
    { key: 'mermaid', label: 'Mermaid', looks: MERMAID_LOOKS, fields: { light: 'mermaidLight', dark: 'mermaidDark' } },
    { key: 'plantuml', label: 'PlantUML', looks: PLANTUML_LOOKS, fields: { light: 'plantumlLight', dark: 'plantumlDark' } },
  ] as const;
  const LOOK_SIDES = ['light', 'dark'] as const;
  function setLook(field: keyof DiagramLooks, id: string) {
    draft.diagramLooks = { ...(draft.diagramLooks ?? DEFAULT_DIAGRAM_LOOKS), [field]: id };
  }

  const TABS = [
    { id: 'interface', label: 'Interface' },
    { id: 'fonts', label: 'Fonts' },
    { id: 'colours', label: 'Colours' },
    { id: 'palette', label: 'Palette' },
    { id: 'themes', label: 'Themes' },
  ];
  let tab = $state('interface');
  let cell = $state<number | null>(null);
  let show256 = $state(false);
  /** The installed fonts, and the ones shipped with Kairo (always there to choose). */
  let installed = $state<InstalledFont[]>(withBundled([]));
  const os = hasMaterial ? 'macos' : 'linux';

  // The opacity sliders only mean something while the theme shown is the OS's.
  let osDark = $state(prefersDark());
  onMount(() => {
    void fontsList().then((f) => (installed = withBundled(f))).catch(() => {});
    void loadCustomSchemes();
    const mq = window.matchMedia('(prefers-color-scheme: dark)');
    const onChange = (e: MediaQueryListEvent) => (osDark = e.matches);
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  });

  // ----- Interface -----

  type Change = Parameters<NonNullable<ComponentProps<typeof InterfaceTab>['onchange']>>[0];
  function change(c: Change) {
    if (c.mode !== undefined) draft.theme = c.mode;
    if (c.opacity !== undefined) draft.windowOpacity = c.opacity;
    if (c.strength !== undefined) draft.textStrength = c.strength;
    if (c.accent !== undefined) draft.accentColor = c.accent;
  }

  // ----- The notes' colours -----

  const colours = $derived(draft.notesColors);
  const shown = $derived(resolveInterface(draft.theme, osDark));
  const context = $derived({
    osDark,
    opacity: draft.windowOpacity,
    strength: draft.textStrength,
    material: hasMaterial,
  });
  const slot = $derived<NotesSlot>(activeSlot(colours, shown));
  const scheme = $derived(resolveNotes(colours, shown, draft.textStrength, draft.accentColor, customSchemes.byId));
  const overrides = $derived<Overrides>(colours[slot].overrides ?? {});
  /** The solid colour the notes are drawn on: what contrast is measured against. */
  const ground = $derived(notesBackground(colours, scheme, shown));
  const onWindow = $derived(colours.background === 'window');
  const SLOT_LABEL = { dark: 'dark interface', light: 'light interface', fixed: 'every interface' };

  /** Kairo classic's five text steps are the interface's text strengths. */
  const picks = $derived(
    isClassic(scheme.id) ? TEXT_RAMP[scheme.appearance].map((s) => s.primary) : textPicks(scheme.scheme, ground),
  );

  function emptyOverrides(o: Overrides): boolean {
    return Object.values(o).every((v) => v === undefined || (typeof v === 'object' && Object.keys(v).length === 0));
  }

  function update(fn: (o: Overrides) => void) {
    const o: Overrides = JSON.parse(JSON.stringify(overrides));
    fn(o);
    if (o.ansi && !Object.keys(o.ansi).length) delete o.ansi;
    if (o.palette && !Object.keys(o.palette).length) delete o.palette;
    const name = colours[slot].scheme;
    draft.notesColors[slot] = emptyOverrides(o) ? { scheme: name } : { scheme: name, overrides: o };
  }

  type Named = 'background' | 'foreground' | 'cursor' | 'selection';
  function setColour(name: Named, hex: string | undefined) {
    update((o) => {
      if (hex === undefined) delete o[name];
      else o[name] = hex;
    });
  }
  function setAnsi(name: AnsiName, hex: string) {
    update((o) => (o.ansi = { ...o.ansi, [name]: hex }));
  }
  function resetAnsi() {
    update((o) => delete o.ansi);
  }
  function setCell(n: number, hex: string | undefined) {
    update((o) => {
      const p = { ...o.palette };
      if (hex === undefined) delete p[n];
      else p[n] = hex;
      o.palette = p;
    });
  }
  /** Another scheme for a slot clears that slot's changes (theme-kit DESIGN §4). */
  function setScheme(which: NotesSlot, id: string) {
    draft.notesColors[which] = { scheme: id };
  }

  // ----- Your schemes (theme-kit T4, TK5, TK13; OCU-36): the shared YourSchemes control does the
  // buttons and the notes; these do the files and say what happened, as Skein's. -----

  /** The user's own schemes, for the pickers. */
  const customList = $derived(
    Object.values(customSchemes.byId).map(({ id, name, appearance }) => ({ id, name, appearance })),
  );
  const isCustom = $derived(Object.hasOwn(customSchemes.byId, colours[slot].scheme));

  /** Names a new file may not take: built-ins, and every file already in the folder. */
  function takenIds(): string[] {
    return [...Object.keys(BUILTIN_SCHEMES), ...Object.keys(customSchemes.byId), ...Object.keys(customSchemes.problems)];
  }

  /** The folder changed: read it again here, and tell the main window. */
  async function schemesChanged() {
    await loadCustomSchemes();
    const { emit } = await import('@tauri-apps/api/event');
    await emit(SCHEMES_CHANGED).catch(() => {});
  }

  // ----- Themes (theme-kit TK12, OCU-38): the whole look in one file, as Skein's -----

  /** The look as it is now, as a theme (Save current look…). */
  function currentTheme(id: string, name: string): Theme {
    return themeFromSettings(draft, customSchemes.byId, id, name);
  }

  /** Apply: the theme's schemes among the user's own, then every setting it holds, at once. */
  async function applyTheme(theme: Theme) {
    const placed = placeThemeSchemes(theme, customSchemes.byId);
    for (const s of placed.save) await schemeSave(s.id, formatScheme(s));
    if (placed.save.length) await schemesChanged();
    Object.assign(draft, settingsWithTheme(draft, theme, placed.colours));
  }

  /** Put a scheme to use: for every interface when one scheme is set, else for the one it pairs with. */
  function use(s: Scheme): NotesSlot {
    const which: NotesSlot = colours.follow === 'fixed' ? 'fixed' : s.appearance;
    setScheme(which, s.id);
    return which;
  }

  /** Import…: the Open panel (Rust's, 2 MB at most); theme-kit reads the formats. */
  async function importScheme(): Promise<string | null> {
    const file = await schemePickFile();
    if (!file) return null;
    const found = importSchemes(file.text, file.name);
    if (!found.length) throw new Error('no colour scheme in that file');
    const taken = takenIds();
    const saved: Scheme[] = [];
    for (const r of found) {
      const id = uniqueSchemeId(r.scheme.id, taken);
      taken.push(id);
      const s: Scheme = { ...r.scheme, id };
      await schemeSave(id, formatScheme(s));
      saved.push(s);
    }
    await schemesChanged();
    const first = saved[0];
    if (saved.length === 1 && first) return `Imported “${first.name}”. It is now in use (${SLOT_LABEL[use(first)]}).`;
    return `Imported ${saved.length} schemes: choose one in Colours.`;
  }

  /** Save as scheme: the colours shown, with the changes made here, as a scheme of the user's own.
   *  The text is the scheme's or the one chosen: Kairo classic's follows the text strength until
   *  it is changed (theme-kit `shownScheme`). */
  async function saveScheme(name: string): Promise<string> {
    const id = uniqueSchemeId(schemeId(name), takenIds());
    await schemeSave(id, formatScheme(shownScheme(scheme, overrides, id, name)));
    await schemesChanged();
    setScheme(slot, id);
    return `Saved “${name}”. It is now in use (${SLOT_LABEL[slot]}).`;
  }

  /**
   * Export… (OCU-36, as Skein's): the colours shown, as Save as would keep them, to a file the user
   * picks. With changes made here, the file is named "<scheme> (changed)", so it never passes for
   * the scheme itself.
   */
  async function exportScheme(): Promise<string | null> {
    const name = hasOverrides(overrides) ? `${scheme.name} (changed)` : scheme.name;
    const s = shownScheme(scheme, overrides, schemeId(name), name);
    return (await schemeExport(s.id, formatScheme(s))) ? `Exported “${name}”.` : null;
  }

  async function deleteScheme(): Promise<string> {
    const id = colours[slot].scheme;
    const name = scheme.name;
    await schemeDelete(id);
    // Every slot that used it goes back to the default for that slot.
    const d = defaultNotesColors();
    for (const which of ['light', 'dark', 'fixed'] as const) {
      if (colours[which].scheme === id) draft.notesColors[which] = d[which];
    }
    await schemesChanged();
    return `Deleted “${name}”.`;
  }

  // ----- Window: the notes' opacity (theme-kit T10) -----

  /** Whether the material can show now: macOS, and the interface in the OS's own mode. */
  const seeThrough = $derived(opacityAvailable(shown, context));
  const followsWindow = $derived(typeof colours.opacity !== 'number');
  const notesOpacity = $derived(contentOpacity(colours.opacity, shown, context));

  function setFollowsWindow(follows: boolean) {
    draft.notesColors.opacity = follows ? 'window' : windowOpacity(shown, context);
  }

  function setFontSize(value: string) {
    const n = Math.round(Number(value));
    if (n >= 10 && n <= 24) draft.fontSize = n;
  }
</script>

<div class="page">
  <Tabs tabs={TABS} bind:selected={tab} label="Appearance">
    {#snippet panel(id)}
      {#if id === 'themes'}
        <ThemesTab current={currentTheme} onapply={applyTheme} custom={customSchemes.byId} />
      {:else if id === 'interface'}
        <InterfaceTab
          mode={draft.theme}
          opacity={draft.windowOpacity}
          strength={clampStrength(draft.textStrength)}
          accent={draft.accentColor}
          {osDark}
          material={hasMaterial}
          onchange={change}
        />
        <div class="cols">
          <!-- One place for opacity (owner, 2026-12-13): the notes' under the window's. -->
          <div class="rows">
            <SettingRow label="Notes as opaque as the window" for="notes-follow">
              <input
                id="notes-follow"
                type="checkbox"
                checked={followsWindow}
                disabled={!seeThrough}
                onchange={(e) => setFollowsWindow(e.currentTarget.checked)}
              />
            </SettingRow>
            <SettingRow
              label="Notes opacity"
              for="notes-opacity"
              hint={!hasMaterial
                ? 'This system has no window transparency.'
                : !seeThrough
                  ? 'Opaque while the appearance differs from the system.'
                  : 'How much of the desktop shows through the editor and the preview.'}
            >
              <Range
                id="notes-opacity"
                label="Notes opacity"
                step={OPACITY_STEP}
                value={notesOpacity}
                disabled={!seeThrough || followsWindow}
                format={(v) => `${v} %`}
                onchange={(v) => (draft.notesColors.opacity = v)}
              />
            </SettingRow>
          </div>
          <p class="hint">
            System follows the computer’s own light or dark. The accent marks the active pane, toolbar buttons, drop targets and
            selection rings. The notes follow the interface too, unless Colours sets one scheme for every interface.
          </p>
        </div>
      {:else if id === 'colours'}
        <div class="cols">
          <section>
            <h3 class="tk-settings-h">Scheme</h3>
            <Segmented
              label="Notes colours"
              value={colours.follow}
              options={[
                { value: 'interface', label: 'Follow the interface' },
                { value: 'fixed', label: 'One scheme' },
              ]}
              onchange={(f: 'interface' | 'fixed') => (draft.notesColors.follow = f)}
            />
            {#if colours.follow === 'interface'}
              <label class="field" for="scheme-dark">With a dark interface</label>
              <SchemeSelect id="scheme-dark" value={colours.dark.scheme} custom={customList} appearance="dark" onchange={(s) => setScheme('dark', s)} />
              <label class="field" for="scheme-light">With a light interface</label>
              <SchemeSelect id="scheme-light" value={colours.light.scheme} custom={customList} appearance="light" onchange={(s) => setScheme('light', s)} />
            {:else}
              <label class="field" for="scheme-fixed">Scheme</label>
              <SchemeSelect id="scheme-fixed" value={colours.fixed.scheme} custom={customList} onchange={(s) => setScheme('fixed', s)} />
            {/if}
            {#if scheme.missing}
              <p class="warn">“{colours[slot].scheme}” is not found; the notes show {scheme.name}.</p>
            {/if}

            <!-- Beside the scheme pickers (owner, 2026-12-13), theme-kit's control as in Skein (TK13). -->
            <YourSchemes
              scheme={scheme.name}
              canDelete={isCustom}
              problems={customSchemes.problems}
              onimport={importScheme}
              onsave={saveScheme}
              onexport={exportScheme}
              ondelete={deleteScheme}
            />

            <h4>Background</h4>
            <Segmented
              label="Notes background"
              value={colours.background}
              options={[
                { value: 'window', label: 'The window’s' },
                { value: 'scheme', label: 'The scheme’s' },
              ]}
              onchange={(b: 'window' | 'scheme') => (draft.notesColors.background = b)}
            />
            <p class="hint">
              {#if onWindow}
                The editor and the preview sit on the window, as Kairo always has. A scheme made for
                the other appearance reads best on its own background.
              {:else}
                The editor and the preview paint the scheme’s background; the bars around them stay
                the interface’s.
              {/if}
            </p>

            <h4>Code colours</h4>
            <Segmented
              label="Code colours"
              value={colours.code}
              options={[
                { value: 'classic', label: 'Kairo classic' },
                { value: 'scheme', label: 'From the scheme' },
              ]}
              onchange={(c: 'classic' | 'scheme') => (draft.notesColors.code = c)}
            />
            <p class="hint">
              Kairo classic is the palette Kairo ships (Highlighting shows it). From the scheme
              builds keywords, strings and the rest from the scheme’s colours 0–15.
            </p>

            <h4>Diagrams</h4>
            <Segmented
              label="Diagrams"
              value={draft.diagramTheme ?? 'follow'}
              options={[
                { value: 'follow', label: 'Follow the notes' },
                { value: 'light', label: 'Light' },
                { value: 'dark', label: 'Dark' },
              ]}
              onchange={(d: 'follow' | 'light' | 'dark') => (draft.diagramTheme = d)}
            />
            <p class="hint">
              Mermaid and PlantUML diagrams, drawn light or dark. The sun or moon in a preview’s
              header changes one view until Kairo quits.
            </p>
            <div class="looks" role="group" aria-label="Diagram themes">
              <span></span><span class="looks-head">Light</span><span class="looks-head">Dark</span>
              {#each LOOK_ROWS as row (row.key)}
                <span class="looks-engine">{row.label}</span>
                {#each LOOK_SIDES as a (a)}
                  <select
                    class="select-input"
                    aria-label="{row.label} in {a}"
                    value={draft.diagramLooks?.[row.fields[a]] ?? DEFAULT_DIAGRAM_LOOKS[row.fields[a]]}
                    onchange={(e) => setLook(row.fields[a], (e.currentTarget as HTMLSelectElement).value)}
                  >
                    {#each row.looks[a] as l (l.id)}<option value={l.id}>{l.label}</option>{/each}
                  </select>
                {/each}
              {/each}
            </div>
            <p class="hint">A diagram that names its own theme keeps it.</p>
          </section>
          <section>
            <h3 class="tk-settings-h">Adjust <span class="sub">{scheme.name}, {SLOT_LABEL[slot]}</span></h3>
            <div class="colour-row">
              <label for="colour-background">Background</label>
              <ColourField
                id="colour-background"
                value={ground}
                disabled={onWindow}
                overridden={!onWindow && overrides.background !== undefined}
                onchange={(h) => setColour('background', h)}
                onreset={() => setColour('background', undefined)}
              />
            </div>
            {#if onWindow}<p class="hint">The window’s own surface: Interface sets it.</p>{/if}
            <div class="colour-row">
              <label for="colour-text">Text</label>
              <ColourField
                id="colour-text"
                value={scheme.foreground}
                against={ground}
                overridden={overrides.foreground !== undefined}
                onchange={(h) => setColour('foreground', h)}
                onreset={() => setColour('foreground', undefined)}
              />
            </div>
            <TextPicks {picks} background={ground} value={scheme.foreground} onchange={(h) => setColour('foreground', h)} />
            {#if scheme.textFromInterface}
              <p class="hint">Follows Interface › Text strength until you pick a colour here.</p>
            {/if}
            <div class="colour-row">
              <label for="colour-cursor">Cursor</label>
              <ColourField
                id="colour-cursor"
                value={scheme.cursor}
                against={ground}
                overridden={overrides.cursor !== undefined}
                onchange={(h) => setColour('cursor', h)}
                onreset={() => setColour('cursor', undefined)}
              />
            </div>
            <div class="colour-row">
              <label for="colour-selection">Selection</label>
              <ColourField
                id="colour-selection"
                value={scheme.selection}
                overridden={overrides.selection !== undefined}
                onchange={(h) => setColour('selection', h)}
                onreset={() => setColour('selection', undefined)}
              />
            </div>
            {#if scheme.selectionFromAccent}
              <p class="hint">A tint of the accent until you pick a colour here.</p>
            {/if}
            <h4>Minimum contrast</h4>
            <Segmented
              label="Minimum contrast"
              value={colours.minContrast}
              options={[
                { value: 1, label: 'Off' },
                { value: 3, label: '3:1' },
                { value: 4.5, label: '4.5:1' },
                { value: 7, label: '7:1' },
              ]}
              onchange={(m: number) => (draft.notesColors.minContrast = m)}
            />
            <p class="hint">Text and code colours too dim for the background are lightened or darkened to reach it.</p>
          </section>
        </div>
      {:else if id === 'palette'}
        <div class="cols">
          <section>
            <h3 class="tk-settings-h">Colours 0–15 <span class="sub">{scheme.name}</span></h3>
            <AnsiGrid colours={scheme.ansi} overridden={Object.keys(overrides.ansi ?? {}) as AnsiName[]} onchange={setAnsi} />
            {#if Object.keys(overrides.ansi ?? {}).length}
              <button type="button" class="link" onclick={resetAnsi}>Reset 0–15 to the scheme</button>
            {/if}
            <p class="hint">
              {#if colours.code === 'scheme'}
                The code colours are built from these.
              {:else}
                Code colours “From the scheme” (Colours) are built from these; Kairo classic does not use them.
              {/if}
            </p>

          </section>
          <section>
            <h3 class="tk-settings-h">Colours 16–255</h3>
            <Segmented
              label="Colours 16 to 255"
              value={colours.palette256 ?? 'standard'}
              options={[
                { value: 'standard', label: 'Standard' },
                { value: 'generated', label: 'From the scheme' },
              ]}
              onchange={(m: 'standard' | 'generated') => (draft.notesColors.palette256 = m)}
            />
            <p class="hint">
              Standard is xterm’s table. From the scheme blends the cube and greys from its colours.
              The notes draw nothing with these yet: they are kept with a theme you save. The terminals have their own,
              in Terminal › Palette.
            </p>
            {#if show256}
              <Palette256
                colours={scheme.palette}
                edited={scheme.edited}
                bind:selected={cell}
                onchange={(n, h) => setCell(n, h)}
                onreset={(n) => setCell(n, undefined)}
              />
            {:else}
              <button type="button" class="link" onclick={() => (show256 = true)}>Show colours 16–255</button>
            {/if}
          </section>
        </div>
      {:else if id === 'fonts'}
        <div class="cols">
          <section>
            <h3 class="tk-settings-h">Text font</h3>
            <FontPicker
              label="Text font"
              value={draft.notesFont}
              kind="text"
              {installed}
              platform={os}
              onchange={(f) => (draft.notesFont = f)}
            />
            <p class="hint">Rendered notes: the Markdown preview.</p>
            <label class="field" for="font-size">Size</label>
            <input
              id="font-size"
              class="size"
              type="number"
              min="10"
              max="24"
              value={draft.fontSize}
              onchange={(e) => setFontSize(e.currentTarget.value)}
            />
            <h4>Code font</h4>
            <FontPicker
              label="Code font"
              value={draft.codeFont}
              kind="mono"
              {installed}
              platform={os}
              onchange={(f) => (draft.codeFont = f)}
            />
            <p class="hint">
              The editor, code blocks and the compare view. Cascadia Code (with ligatures) and Cascadia
              Mono come with Kairo. The interface keeps the system font.
            </p>
          </section>
          <section>
            <h3 class="tk-settings-h">Sample</h3>
            <FontSample
              family={draft.notesFont}
              kind="text"
              size={draft.fontSize}
              background={ground}
              foreground={scheme.foreground}
              text="The quick brown fox jumps over the lazy dog. 0123456789"
            />
            <FontSample family={draft.codeFont} kind="mono" size={draft.fontSize} background={ground} foreground={scheme.foreground} />
          </section>
        </div>
      {/if}
    {/snippet}
  </Tabs>
</div>

<style>
  .page {
    flex: 1;
    min-height: 0;
    padding: 14px 20px 20px;
    overflow-y: auto;
    font-size: var(--font-size-md);
    /* theme-kit's components draw hex values and chips with these. */
    --tk-mono: var(--font-mono);
    --tk-text: var(--font-system);
  }
  /* The tab strip scrolls sideways only: its underline overlaps the rule by 1 px. */
  .page :global(.tk-tablist) {
    overflow-y: hidden;
  }
  /* As Skein's panel: two columns per tab. */
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 24px;
    font-size: 12px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  /* theme-kit's heading; the column's own gap is part of the room under it. */
  .cols h3 {
    margin-bottom: 2px;
  }
  .cols h3:not(:first-child) {
    margin-top: 14px;
  }
  h4 {
    margin: 12px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }
  .sub {
    font-weight: 400;
    color: var(--text-tertiary);
  }
  .colour-row {
    display: grid;
    grid-template-columns: 7em 1fr;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
  }
  .colour-row label,
  .field {
    color: var(--text-secondary);
  }
  .field {
    margin-top: 4px;
  }
  .looks {
    display: grid;
    grid-template-columns: auto 1fr 1fr;
    gap: 6px 8px;
    align-items: center;
    margin-top: 10px;
    max-width: 360px;
  }
  .looks-head { font-size: var(--font-size-xs); color: var(--text-secondary); }
  .looks-engine { font-size: var(--font-size-sm); }
  .select-input {
    height: 22px;
    min-width: 0;
    padding: 0 6px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font-size: var(--font-size-sm);
  }
  .hint {
    margin: 2px 0 0;
    font-size: 11px;
    line-height: 1.45;
    color: var(--text-tertiary);
  }
  .rows {
    display: grid;
    gap: 14px;
    align-content: start;
  }
  .warn {
    margin: 0;
    color: var(--orange);
  }
  .size {
    width: 72px;
    height: 22px;
    padding: 0 6px;
    background: var(--bg-sidebar);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    font: inherit;
  }
  .link {
    align-self: flex-start;
    padding: 0;
    background: none;
    border: 0;
    color: var(--text-secondary);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
