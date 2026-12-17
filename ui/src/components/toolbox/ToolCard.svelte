<script lang="ts">
  /**
   * An Inspect card: what a value is, row by row (a click copies a row), with
   * buttons to replace the value by another form of it. Other readings of the
   * same value show as chips beside the title.
   */
  import type { Card, CardAction, Fact } from '$lib/tools/types';

  interface Props {
    card: Card;
    /** Other inspectors that also recognised the value. */
    others?: Card[];
    readOnly: boolean;
    onSwitch?: (card: Card) => void;
    onAction?: (action: CardAction) => void;
    onOpenDoc?: () => void;
    onCopy: (text: string, what: string) => void;
  }

  let { card, others = [], readOnly, onSwitch, onAction, onOpenDoc, onCopy }: Props = $props();

  let copied = $state<string | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;

  function copyFact(f: Fact, key: string) {
    if (f.copy === false) return;
    onCopy(f.copy ?? f.value, f.label);
    copied = key;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(() => (copied = null), 1200);
  }
</script>

<div class="card">
  <div class="head">
    <span class="title">{card.title}</span>
    {#each card.badges as b (b.text)}
      <span class="chip {b.tone ?? ''}">{b.text}</span>
    {/each}
  </div>
  {#if others.length}
    <div class="others">
      <span class="also">Also:</span>
      {#each others as o (o.id)}
        <button class="other" onclick={() => onSwitch?.(o)}>{o.title}</button>
      {/each}
    </div>
  {/if}

  {#each card.sections as s, si (si)}
    {#if s.title}<div class="sect">{s.title}</div>{/if}
    <div class="facts">
      {#each s.facts as f, fi (fi)}
        {@const key = `${si}:${fi}`}
        <button
          class="fact"
          class:static={f.copy === false}
          disabled={f.copy === false}
          title={f.copy === false ? undefined : `Copy ${f.label}`}
          onclick={() => copyFact(f, key)}
        >
          <span class="k">{f.label}</span>
          <span class="v {f.tone ?? ''}">
            {#if f.swatch}<span class="swatch" style="background: {f.swatch}"></span>{/if}
            <span class="val">{f.value}</span>
            {#if f.note}<span class="note">· {f.note}</span>{/if}
          </span>
          <span class="cp">{copied === key ? 'Copied' : f.copy === false ? '' : '⧉'}</span>
        </button>
      {/each}
    </div>
  {/each}

  {#if card.warning || card.actions?.length || card.doc}
    <div class="foot">
      {#if card.warning}<span class="chip warn">{card.warning}</span>{/if}
      <span class="spacer"></span>
      {#each card.actions ?? [] as a, i (a.label)}
        <button
          class="btn"
          class:primary={i === 0 && !readOnly}
          title={readOnly ? `Copy: ${a.text}` : `Replace with: ${a.text}`}
          onclick={() => onAction?.(a)}
        >{readOnly ? a.label.replace(/^Replace with/, 'Copy') : a.label}</button>
      {/each}
      {#if card.doc}
        <button class="btn" class:primary={!card.actions?.length} onclick={() => onOpenDoc?.()}>Open in New Tab</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .card { display: flex; flex-direction: column; }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 9px 12px 7px;
    border-bottom: 1px solid var(--border-divider);
  }
  .title { font-weight: 600; font-size: var(--font-size-md); margin-right: 2px; }
  .chip {
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--bg-item-hover);
    color: var(--text-secondary);
    white-space: nowrap;
  }
  .chip.ok { background: rgba(52, 199, 89, 0.16); color: var(--green); }
  .chip.warn { background: rgba(255, 149, 0, 0.16); color: var(--orange); }
  .chip.bad { background: rgba(255, 59, 48, 0.15); color: var(--red); }
  .others {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: center;
    padding: 6px 12px 0;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
  }
  .other {
    border: 1px solid var(--border-subtle);
    background: none;
    color: var(--text-primary);
    border-radius: 4px;
    padding: 1px 6px;
    font: inherit;
    cursor: pointer;
  }
  .other:hover { border-color: var(--accent); }
  .sect {
    padding: 8px 12px 0;
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-secondary);
  }
  .facts { display: flex; flex-direction: column; padding: 4px 0; }
  .fact {
    display: grid;
    grid-template-columns: 104px minmax(0, 1fr) 46px;
    align-items: baseline;
    gap: 8px;
    padding: 3px 12px;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .fact:hover:not(.static) { background: var(--bg-item-hover); }
  .fact.static { cursor: default; }
  .fact:disabled { color: inherit; }
  .k { color: var(--text-secondary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .v { font-family: var(--font-mono); font-size: var(--font-size-xs); word-break: break-all; min-width: 0; }
  .v.ok { color: var(--green); }
  .v.warn { color: var(--orange); }
  .v.bad { color: var(--red); }
  .note { color: var(--text-secondary); font-family: var(--font-system); margin-left: 4px; word-break: normal; }
  .swatch {
    display: inline-block;
    width: 11px;
    height: 11px;
    margin-right: 6px;
    border-radius: 3px;
    vertical-align: -1px;
    box-shadow: 0 0 0 1px var(--border-subtle);
  }
  .cp { text-align: right; color: var(--text-secondary); font-size: 11px; }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 8px 10px;
    border-top: 1px solid var(--border-divider);
  }
  .spacer { flex: 1; }
  .btn {
    padding: 4px 9px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-item-hover);
    color: var(--text-primary);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;
    white-space: nowrap;
  }
  .btn:hover { border-color: var(--accent); }
  .btn.primary { background: var(--accent); border-color: transparent; color: var(--text-selected); }
  .btn:focus-visible, .fact:focus-visible, .other:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
</style>
