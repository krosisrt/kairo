<script lang="ts">
  /**
   * The values of a saved query about to run directly (SKEIN-68, PROPOSAL.md §10): every one at
   * once, with the last ones used in the tab. Enter runs, Esc leaves and nothing has happened.
   */
  import { fadeMotion } from '@krosis/theme-kit/svelte';
  import { onMount } from 'svelte';

  type Given = { text: string; none: boolean };
  let {
    name,
    database,
    labels,
    fallbacks,
    last,
    onanswer,
  }: {
    name: string;
    database: string;
    labels: string[];
    /** The value of a field that is left empty, shown in it in grey. */
    fallbacks: Record<string, string>;
    last: Record<string, Given>;
    onanswer: (values: Record<string, Given> | null) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let values = $state<Given[]>(labels.map((l) => ({ text: last[l]?.text ?? '', none: last[l]?.none ?? false })));
  let form: HTMLFormElement;
  const fields = () => [...form.querySelectorAll<HTMLInputElement>('input')];
  onMount(() => {
    fields()[0]?.focus();
    fields()[0]?.select();
  });

  function run() {
    const empty = values.findIndex((v, i) => !v.none && !v.text && !fallbacks[labels[i]]);
    if (empty >= 0) return fields()[empty]?.focus();
    onanswer(Object.fromEntries(labels.map((l, i) => [l, { ...values[i] }])));
  }
</script>

<svelte:window
  onkeydowncapture={(e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    onanswer(null);
  }}
/>

<div class="back tk-backdrop" in:fadeMotion={{ speed: 'slow' }} out:fadeMotion>
  <form
    class="box tk-dialog-box"
    role="dialog"
    aria-modal="true"
    aria-labelledby="values-title"
    bind:this={form}
    onsubmit={(e) => {
      e.preventDefault();
      run();
    }}
  >
    <h2 id="values-title">Run “{name}” on {database}</h2>
    <p>Runs read-only: it cannot change data.</p>
    <div class="grid">
      {#each labels as l, i (l)}
        <label for="value-{i}">{l}</label>
        <span class="value">
          <input id="value-{i}" value={values[i].none ? '' : values[i].text} placeholder={values[i].none ? 'NULL' : fallbacks[l]} oninput={(e) => (values[i] = { text: e.currentTarget.value, none: false })} />
          <button type="button" class="tk-btn" class:tk-on={values[i].none} aria-pressed={values[i].none} aria-label="{l}: no value (NULL)" onclick={() => (values[i].none = !values[i].none)}>NULL</button>
        </span>
      {/each}
    </div>
    <div class="tk-dialog-actions">
      <button class="tk-btn tk-dialog" type="button" onclick={() => onanswer(null)}>Cancel</button>
      <button type="submit" class="tk-btn tk-dialog tk-primary">Run</button>
    </div>
  </form>
</div>

<style>
  .back {
    z-index: 1000;
  }
  .box.tk-dialog-box {
    width: min(440px, calc(100% - 32px));
  }
  h2,
  p {
    overflow-wrap: anywhere;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(80px, max-content) 1fr;
    gap: 8px 10px;
    align-items: center;
    max-height: 50vh;
    margin: 8px 0 12px;
    overflow-y: auto;
  }
  label {
    max-width: 160px;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
  .value {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 28px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    background: var(--bg-sidebar);
    color: var(--text-primary);
    font: inherit;
    font-family: var(--font-mono);
    font-size: 12px;
  }
</style>
