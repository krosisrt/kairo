<script module lang="ts">
  /** The theme selected, kept while the Settings window is open: a tab or section switch no
   *  longer loses it (theme-kit TK13). */
  const view = $state<{ selected: string | null }>({ selected: null });
</script>

<script lang="ts">
  /**
   * Settings › Appearance › Themes (theme-kit TK12, TK13; STYLE.md "The settings window"; OCU-38,
   * OCU-45): theme-kit's ThemeList, the built-in themes first, then the files of `themes/`. This
   * keeps the files (the Rust side's `theme_*` commands) and asks before Delete; applying is the
   * section's (`onapply`), which owns the settings a theme changes.
   */
  import { onMount } from 'svelte';
  import { formatTheme, readTheme, readThemes, themeId, type Scheme, type Theme, type ThemeEntry } from '@krosis/theme-kit';
  import { ThemeList } from '@krosis/theme-kit/svelte';
  import { themeDelete, themeExport, themePickFile, themeSave, themesList } from '$lib/tauri';

  let {
    current,
    onapply,
    custom,
  }: {
    /** The look as it is now, as a theme. */
    current: (id: string, name: string) => Theme;
    onapply: (theme: Theme) => Promise<void>;
    /** The user's own schemes, to name the ones a theme uses. */
    custom: Readonly<Record<string, Scheme>>;
  } = $props();

  let themes = $state<ThemeEntry[]>([]);
  let error = $state('');
  /** Delete's question, while it is asked. */
  let asking = $state<{ name: string; answer: (yes: boolean) => void } | null>(null);

  async function load() {
    try {
      themes = readThemes(await themesList());
      error = '';
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    void load();
  });

  async function save(id: string, name: string) {
    await themeSave(id, formatTheme(current(id, name)));
    await load();
  }

  /** Import…: the Open panel; a file that reads is kept as it was written. */
  async function importOne(taken: readonly string[]) {
    const file = await themePickFile();
    if (!file) return null;
    const stem = file.name.replace(/\.toml$/i, '');
    const { theme } = readTheme(file.text, stem);
    const id = themeId(theme.name || stem, taken);
    await themeSave(id, file.text);
    await load();
    return { id, name: theme.name };
  }

  function ask(name: string): Promise<boolean> {
    return new Promise((answer) => (asking = { name, answer }));
  }

  function answer(yes: boolean) {
    asking?.answer(yes);
    asking = null;
  }

  async function remove(id: string, name: string) {
    if (!(await ask(name))) return false;
    await themeDelete(id);
    await load();
    return true;
  }
</script>

{#if error}<p class="error">{error}</p>{/if}
<ThemeList
  {themes}
  bind:selected={view.selected}
  {custom}
  text="notes"
  intro="A theme is the whole look in one file: light or dark, the accent, the window, the notes’ colours and fonts. Save the look you have now as a theme of your own, or import one (from Skein too)."
  {onapply}
  onsave={save}
  onimport={importOne}
  onexport={themeExport}
  ondelete={remove}
/>

{#if asking}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="tk-backdrop" onclick={(e) => { if (e.target === e.currentTarget) answer(false); }}>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-label="Delete the theme?">
      <h2>Delete the theme “{asking.name}”?</h2>
      <p>Its file goes; the look you have now stays as it is.</p>
      <div class="tk-dialog-actions">
        <button class="tk-btn tk-dialog" onclick={() => answer(false)}>Cancel</button>
        <button class="tk-btn tk-dialog tk-danger" onclick={() => answer(true)}>Delete</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .error {
    margin: 14px 0 0;
    font-size: 12px;
    color: var(--danger);
  }
</style>
