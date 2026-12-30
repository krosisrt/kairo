<script lang="ts">
  import { label as keyLabel } from '$lib/shortcuts';
  import { X } from '$lib/icons';
  import Checkbox from './Checkbox.svelte';
  import RuleRow from './RuleRow.svelte';
  import { presetFor, type AppSettings, type HighlightRule } from '$lib/settings';
  import { SYNTAX_TOKENS } from '$lib/syntaxTheme';
  import { EXT_TO_LANG } from '$lib/langDetect';


  // Extensions grouped by the language they map to, for the Languages modal.
  const LANGUAGES = Object.entries(EXT_TO_LANG)
    .reduce((acc: Record<string, string[]>, [ext, lang]) => {
      (acc[lang] ??= []).push(ext);
      return acc;
    }, {});
  const LANGUAGE_ROWS = Object.entries(LANGUAGES).sort(([a], [b]) => a.localeCompare(b));

  interface Props {
    draft: AppSettings;
    // Parent owns the popover; call this to request a color pick.
    onpickrequest: (onpick: (hex: string) => void, anchor: DOMRect, current: string) => void;
    /** Which reference modal is open. Bound so the parent's Escape handler can
        close it instead of closing the whole settings window. */
    reference?: null | 'palette' | 'languages';
    /** Shows this key in Shortcuts, to change it. */
    onshortcut: (id: string) => void;
  }
  let { draft = $bindable(), onpickrequest, reference = $bindable(null), onshortcut }: Props = $props();

  // ── helpers ─────────────────────────────────────────────
  /** Rules added in this session open ready to fill in. */
  let added = $state(new Set<string>());
  function makeRule(): HighlightRule {
    const rule = { id: crypto.randomUUID(), name: '', regex: '', sample: '', color: '#FF3B30', enabled: true };
    added = new Set([...added, rule.id]);
    return rule;
  }

  function addGlobal() {
    draft.globalHighlights = [...draft.globalHighlights, makeRule()];
  }
  function removeGlobal(idx: number) {
    const { id } = draft.globalHighlights[idx];
    if (presetFor(id)) draft.removedHighlights = [...draft.removedHighlights, id];
    draft.globalHighlights = draft.globalHighlights.filter((_, i) => i !== idx);
  }

  /** The built-in rules that were removed, as they came. */
  function restoreGlobals() {
    const back = draft.removedHighlights.flatMap((id) => presetFor(id) ?? []);
    draft.globalHighlights = [...draft.globalHighlights, ...back.map((r) => ({ ...r }))];
    draft.removedHighlights = [];
  }

  function addExtGroup() {
    draft.extensionHighlights = [
      ...draft.extensionHighlights,
      { extension: '', rules: [makeRule()] },
    ];
  }
  function removeExtGroup(idx: number) {
    draft.extensionHighlights = draft.extensionHighlights.filter((_, i) => i !== idx);
  }
  function addExtRule(gIdx: number) {
    draft.extensionHighlights[gIdx].rules = [
      ...draft.extensionHighlights[gIdx].rules,
      makeRule(),
    ];
  }
  function removeExtRule(gIdx: number, rIdx: number) {
    draft.extensionHighlights[gIdx].rules =
      draft.extensionHighlights[gIdx].rules.filter((_, i) => i !== rIdx);
  }

  function requestGlobalPick(rIdx: number, btn: HTMLElement) {
    onpickrequest((hex) => {
      draft.globalHighlights[rIdx].color = hex;
    }, btn.getBoundingClientRect(), draft.globalHighlights[rIdx].color);
  }

  function requestExtPick(gIdx: number, rIdx: number, btn: HTMLElement) {
    onpickrequest((hex) => {
      draft.extensionHighlights[gIdx].rules[rIdx].color = hex;
    }, btn.getBoundingClientRect(), draft.extensionHighlights[gIdx].rules[rIdx].color);
  }
</script>

<div class="tab-content">

  <!-- ── Built-in toggles ────────────────────────────────────── -->
  <section>
    <h3 class="section-title">Built-in</h3>
    <div class="toggle-row">
      <label class="toggle-item">
        <Checkbox bind:checked={draft.syntaxHighlight} label="Syntax highlighting" />
        <span>Syntax highlight</span>
      </label>
      <label class="toggle-item">
        <Checkbox bind:checked={draft.rainbowCsv} label="Rainbow CSV" />
        <span>Rainbow CSV</span>
      </label>
      <label class="toggle-item">
        <Checkbox bind:checked={draft.indentRainbow} label="Indent rainbow" />
        <span>Indent rainbow</span>
      </label>
      <label class="toggle-item">
        <Checkbox bind:checked={draft.onTheFlyHighlight} label="On-the-fly highlight" />
        <span>On-the-fly highlight ({keyLabel('pinHighlight') || 'no key'})</span>
      </label>
      <button class="ref-btn" onclick={() => onshortcut('pinHighlight')} aria-label="Change the key of On-the-fly highlight">Change Key…</button>
    </div>
    <div class="ref-row">
      <button class="ref-btn" onclick={() => (reference = 'palette')}>Syntax colors…</button>
      <button class="ref-btn" onclick={() => (reference = 'languages')}>Recognized formats…</button>
    </div>
  </section>

  <!-- ── Global highlights ───────────────────────────────── -->
  <section>
    <h3 class="section-title">Global highlights</h3>
    <div class="toggle-row">
      <label class="toggle-item">
        <Checkbox bind:checked={draft.rulesInTables} label="Also in tables" />
        <span>Also in tables</span>
      </label>
      <label class="toggle-item">
        <Checkbox bind:checked={draft.rulesInPreview} label="Also in rendered Markdown" />
        <span>Also in rendered Markdown</span>
      </label>
    </div>
    <div class="rule-list">
      {#each draft.globalHighlights as rule, rIdx (rule.id)}
        <RuleRow bind:rule={draft.globalHighlights[rIdx]} startOpen={added.has(rule.id)}
                 onpick={(btn) => requestGlobalPick(rIdx, btn)} ondelete={() => removeGlobal(rIdx)} />
      {/each}
      <button class="add-btn" onclick={addGlobal}>+ Add rule</button>
      {#if draft.removedHighlights.length}
        <button class="add-btn" onclick={restoreGlobals}>+ Bring back the built-in rules you removed</button>
      {/if}
    </div>
  </section>

  <!-- ── Per extension ───────────────────────────────────── -->
  <section>
    <h3 class="section-title">Per extension</h3>
    <div class="ext-list">
      {#each draft.extensionHighlights as group, gIdx (gIdx)}
        <div class="ext-group">
          <div class="ext-header">
            <span class="ext-dot">.</span>
            <input type="text"
              class="ext-input"
              placeholder="ext"
              bind:value={draft.extensionHighlights[gIdx].extension}
              spellcheck="false"
            />
            <button class="rule-delete" title="Remove group" onclick={() => removeExtGroup(gIdx)}><X size={12} /></button>
          </div>
          <div class="rule-list rule-list--nested">
            {#each group.rules as rule, rIdx (rule.id)}
              <RuleRow bind:rule={draft.extensionHighlights[gIdx].rules[rIdx]} startOpen={added.has(rule.id)}
                       onpick={(btn) => requestExtPick(gIdx, rIdx, btn)} ondelete={() => removeExtRule(gIdx, rIdx)} />
            {/each}
            <button class="add-btn add-btn--sm" onclick={() => addExtRule(gIdx)}>+ Add rule</button>
          </div>
        </div>
      {/each}
      <button class="add-btn" onclick={addExtGroup}>+ Add extension group</button>
    </div>
  </section>

</div>

<!-- ── Reference modals — read-only views of the built-in palettes ────────── -->
{#if reference}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="tk-backdrop" onclick={(e) => { if (e.target === e.currentTarget) reference = null; }}>
    <div class="tk-dialog-box ref-modal" role="dialog" aria-modal="true" aria-label={reference === 'palette' ? 'Syntax colors' : 'Recognized formats'}>
      <div class="ref-header">
        <h2>{reference === 'palette' ? 'Syntax colors' : 'Recognized formats'}</h2>
        <button class="tk-icon-btn tk-small" title="Close" aria-label="Close" onclick={() => (reference = null)}><X size={13} /></button>
      </div>

      {#if reference === 'palette'}
        <p class="ref-note">
          Kairo classic, the palette Kairo ships, with its light and dark values. The samples
          show the colours in use now: Appearance › Colours can take them from the notes’ scheme.
        </p>
        <div class="tok-list">
          <div class="tok-row tok-head">
            <span>Sample</span><span>Token</span><span>Light</span><span>Dark</span>
          </div>
          {#each SYNTAX_TOKENS as tok}
            <div class="tok-row">
              <span
                class="tok-sample"
                style="color: var(--{tok.varName});
                       font-style: {tok.italic ? 'italic' : 'normal'};
                       font-weight: {tok.bold ? '600' : '400'};
                       text-decoration: {tok.underline ? 'underline' : 'none'}"
              >{tok.sample}</span>
              <span class="tok-label">{tok.label}</span>
              <span class="tok-hex"><i class="tok-chip" style="background: {tok.light}"></i>{tok.light}</span>
              <span class="tok-hex"><i class="tok-chip" style="background: {tok.dark}"></i>{tok.dark}</span>
            </div>
          {/each}
        </div>
      {:else}
        <p class="ref-note">
          Files with these extensions are highlighted automatically. Anything else —
          <code>.conf</code>, <code>.cfg</code>, <code>.txt</code>, no extension at all —
          is sniffed from its contents, so a config file holding YAML or TOML still gets
          colored.
        </p>
        <div class="tok-list">
          {#each LANGUAGE_ROWS as [lang, exts]}
            <div class="lang-row">
              <span class="lang-name">{lang}</span>
              <span class="lang-exts">{exts.map((e) => '.' + e).join('  ')}</span>
            </div>
          {/each}
        </div>
      {/if}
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
    position: relative;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .section-title {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-secondary);
    margin: 0;
    padding-bottom: 4px;
    border-bottom: 1px solid var(--border-divider);
  }

  /* toggles */
  .toggle-row {
    display: flex;
    gap: 24px;
  }
  .toggle-item {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--font-size-sm);
    color: var(--text-primary);
    cursor: pointer;
    user-select: none;
  }

  /* reference buttons + modals */
  .ref-row {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
  .ref-btn {
    padding: 3px 9px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-sidebar);
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    font-family: var(--font-system);
    cursor: pointer;
  }
  .ref-btn:hover { border-color: var(--accent); color: var(--text-primary); }

  /* The family's dialog (theme-kit .tk-backdrop, .tk-dialog-box), wider for a palette table. */
  .ref-modal {
    width: min(560px, calc(100vw - 48px));
    display: flex;
    flex-direction: column;
    gap: 8px;
  }


  .ref-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .ref-header h2 { margin: 0; }
  .ref-note {
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    line-height: 1.5;
  }
  .ref-note code {
    font-family: var(--font-mono);
    background: var(--bg-code);
    padding: 0 3px;
    border-radius: 3px;
  }

  .tok-list {
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    min-height: 0;
  }
  .tok-row, .lang-row {
    display: grid;
    align-items: center;
    gap: 10px;
    padding: 4px 2px;
    border-bottom: 1px solid var(--border-divider);
    font-size: var(--font-size-xs);
  }
  .tok-row  { grid-template-columns: 110px 1fr 92px 92px; }
  .lang-row { grid-template-columns: 110px 1fr; }
  .tok-row:last-child, .lang-row:last-child { border-bottom: none; }

  /* Deliberately not sticky: the surface is only ~10% opaque, so a pinned header
     would have rows smearing through it. The list is short enough not to need it. */
  .tok-head {
    color: var(--text-secondary);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    font-size: 11px;
  }

  .tok-sample {
    font-family: var(--font-mono);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tok-label { color: var(--text-primary); }
  .tok-hex {
    display: flex;
    align-items: center;
    gap: 5px;
    font-family: var(--font-mono);
    color: var(--text-secondary);
  }
  .tok-chip {
    width: 10px;
    height: 10px;
    border-radius: 2px;
    border: 1px solid var(--border-subtle);
    flex-shrink: 0;
  }

  .lang-name { color: var(--text-primary); font-weight: 600; }
  .lang-exts { font-family: var(--font-mono); color: var(--text-secondary); }

  /* rule list */
  .rule-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .rule-list--nested {
    margin-top: 5px;
    padding-left: 12px;
  }

  .rule-delete {
    width: 20px;
    height: 20px;
    flex-shrink: 0;
    border: none;
    background: none;
    cursor: pointer;
    color: var(--text-secondary);
    font-size: 11px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0;
  }
  .rule-delete:hover { background: var(--bg-item-hover); color: #FF6B6B; }

  .add-btn {
    align-self: flex-start;
    margin-top: 2px;
    border: none;
    background: none;
    cursor: pointer;
    color: var(--accent-line);
    font-size: var(--font-size-xs);
    padding: 3px 2px;
    border-radius: var(--radius-sm);
  }
  .add-btn:hover { opacity: 0.75; }
  .add-btn--sm   { font-size: 11px; }

  /* ext group */
  .ext-list { display: flex; flex-direction: column; gap: 14px; }

  .ext-group {
    background: var(--bg-item-hover);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 10px 12px;
  }

  .ext-header {
    display: flex;
    align-items: center;
    gap: 3px;
    margin-bottom: 4px;
  }
  .ext-dot {
    font-size: var(--font-size-md);
    color: var(--text-secondary);
    font-weight: 600;
    flex-shrink: 0;
  }
  .ext-input {
    width: 80px;
    padding: 3px 6px;
    font-size: var(--font-size-sm);
    font-family: var(--font-mono);
    background: var(--bg-panel);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    outline: none;
    font-weight: 600;
  }
  .ext-input:focus { border-color: var(--accent); }
</style>
