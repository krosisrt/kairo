<script lang="ts">
  import { X } from 'lucide-svelte';
  /**
   * One highlight rule in Settings › Highlights: its name and its sample line,
   * coloured the way the rule colours it. The pattern is shown only while
   * editing, with the sample as a live test line.
   */
  import Checkbox from './Checkbox.svelte';
  import type { HighlightRule } from '$lib/settings';
  import { previewSample } from '$lib/highlightRules';

  interface Props {
    rule: HighlightRule;
    onpick: (anchor: HTMLElement) => void;
    ondelete: () => void;
    /** A rule just added starts open, ready to fill in. */
    startOpen?: boolean;
  }
  let { rule = $bindable(), onpick, ondelete, startOpen = false }: Props = $props();

  let open = $state(startOpen);
  const preview = $derived(previewSample(rule.regex, rule.sample ?? ''));
  /** The rule's colour at low alpha, behind matched text. */
  const tint = $derived(`${rule.color}2e`);
</script>

<div class="rule" class:open>
  <div class="rule-row">
    <Checkbox bind:checked={rule.enabled} title="Enable rule" size={14} />
    <button class="rule-main" onclick={() => (open = !open)} aria-expanded={open}
            title={open ? 'Close editor' : 'Edit rule'}>
      <span class="rule-name" class:untitled={!rule.name}>{rule.name || 'Untitled rule'}</span>
      {#if rule.sample}
        <span class="rule-sample">{#each preview.segments as seg}{#if seg.hit}<span class="hit" style="color: {rule.color}; background: {tint}">{seg.text}</span>{:else}{seg.text}{/if}{/each}</span>
      {:else}
        <span class="rule-sample pattern">{rule.regex || 'No pattern yet'}</span>
      {/if}
    </button>
    <button class="color-swatch" style="background: {rule.color}" title="Pick color"
            aria-label="Pick color" onclick={(e) => onpick(e.currentTarget)}></button>
    <button class="rule-delete" title="Remove rule" aria-label="Remove rule" onclick={ondelete}><X size={12} /></button>
  </div>

  {#if open}
    <div class="rule-editor">
      <label>
        <span>Name</span>
        <input type="text" bind:value={rule.name} placeholder="What it marks, e.g. Request id" />
      </label>
      <label>
        <span>Pattern</span>
        <input type="text" class="mono" bind:value={rule.regex} placeholder="Regular expression, e.g. \breq-\d+\b"
               spellcheck="false" />
      </label>
      <label>
        <span>Test line</span>
        <input type="text" class="mono" bind:value={rule.sample} placeholder="Paste a line it should colour"
               spellcheck="false" />
      </label>
      <div class="rule-status" class:bad={!!preview.error}>
        {#if preview.error}
          Pattern doesn't compile: {preview.error}
        {:else if !rule.regex}
          Type a pattern to see what it colours.
        {:else if !rule.sample}
          Add a test line to check the pattern.
        {:else}
          {preview.count} {preview.count === 1 ? 'match' : 'matches'} in the test line · case-insensitive
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .rule {
    border-radius: var(--radius-sm);
  }
  .rule.open {
    background: var(--bg-sidebar);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .rule-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 4px;
  }
  .rule-main {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: baseline;
    gap: 10px;
    padding: 3px 4px;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  .rule-main:hover { background: var(--bg-item-hover); }
  .rule-name {
    flex: 0 0 150px;
    font-size: var(--font-size-sm);
    font-weight: 500;
    color: var(--text-primary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rule-name.untitled { color: var(--text-secondary); font-style: italic; font-weight: 400; }
  .rule-sample {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: calc(var(--font-size-sm) - 0.5px);
    color: var(--text-secondary);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .rule-sample.pattern { opacity: 0.8; }
  .hit { border-radius: 2px; padding: 0 1px; }

  .rule-editor {
    display: grid;
    grid-template-columns: 76px minmax(0, 1fr);
    gap: 6px 10px;
    padding: 4px 12px 10px 30px;
  }
  .rule-editor label { display: contents; }
  .rule-editor label > span {
    align-self: center;
    font-size: var(--font-size-sm);
    color: var(--text-secondary);
  }
  .rule-editor input {
    min-width: 0;
    padding: 4px 8px;
    font-size: var(--font-size-sm);
    background: var(--bg-panel);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    color: var(--text-primary);
    outline: none;
  }
  .rule-editor input.mono { font-family: var(--font-mono); }
  .rule-editor input:focus { border-color: var(--accent); }
  .rule-status {
    grid-column: 2;
    font-size: calc(var(--font-size-sm) - 1px);
    color: var(--text-secondary);
  }
  .rule-status.bad { color: var(--red); }

  .color-swatch {
    width: 20px;
    height: 20px;
    border-radius: 4px;
    border: 1.5px solid rgba(255,255,255,0.18);
    outline: 1px solid rgba(0,0,0,0.15);
    cursor: pointer;
    flex-shrink: 0;
    padding: 0;
    transition: transform var(--motion-fast) var(--ease-standard);
  }
  .color-swatch:hover { transform: scale(1.15); }
  .rule-delete {
    width: 20px;
    height: 20px;
    flex-shrink: 0;
    border: none;
    background: none;
    color: var(--text-secondary);
    cursor: pointer;
    border-radius: 4px;
  }
  .rule-delete:hover { background: var(--bg-item-hover); color: #FF6B6B; }
</style>
