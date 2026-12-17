<script lang="ts">
  /**
   * Generate a value at the cursor: password, passphrase, token, UUID or the
   * time now. Options are remembered per kind. In a read-only document,
   * Insert becomes Copy.
   */
  import { untrack } from 'svelte';
  import {
    NOW_FORMATS, now, passphrase, passphraseBits, password, passwordBits, strength, token, uuidV4, uuidV7,
  } from '$lib/tools/generate';
  import { loadGeneratorPrefs, saveGeneratorPrefs, type GeneratorTab } from '$lib/toolbox.svelte';
  import type { Ctx } from '$lib/tools/types';

  interface Props {
    initialTab?: GeneratorTab;
    ctx: () => Ctx;
    readOnly: boolean;
    onInsert: (text: string) => void;
    onCopy: (text: string, what: string) => void;
  }

  let { initialTab, ctx, readOnly, onInsert, onCopy }: Props = $props();

  const prefs = $state(loadGeneratorPrefs());
  // The tab it opens on is read once; switching tabs afterwards is the panel's own.
  const firstTab = untrack(() => initialTab);
  if (firstTab) prefs.tab = firstTab;
  // A .env or shell file: symbols that need no quoting there.
  const fileName = untrack(() => ctx().fileName);
  if (/(^|\/)\.env|\.(sh|bash|zsh|env)$/i.test(fileName)) prefs.password.shellSafe = true;

  let value = $state('');
  let error = $state<string | null>(null);

  const TABS: { id: GeneratorTab; label: string }[] = [
    { id: 'password', label: 'Password' },
    { id: 'passphrase', label: 'Passphrase' },
    { id: 'token', label: 'Token' },
    { id: 'uuid', label: 'UUID' },
    { id: 'now', label: 'Now' },
  ];

  function generate() {
    error = null;
    try {
      switch (prefs.tab) {
        case 'password': value = password(prefs.password); break;
        case 'passphrase': value = passphrase(prefs.passphrase); break;
        case 'token': value = token(prefs.token.bytes, prefs.token.format); break;
        case 'uuid': {
          const u = prefs.uuid.version === 7 ? uuidV7() : uuidV4();
          value = prefs.uuid.upper ? u.toUpperCase() : u;
          break;
        }
        case 'now': {
          const c = ctx();
          value = now(prefs.now.format, Date.now(), c.tz);
          break;
        }
      }
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
      value = '';
    }
  }

  // New value whenever an option changes; options are remembered.
  $effect(() => {
    const snapshot = JSON.stringify(prefs);
    untrack(() => {
      generate();
      saveGeneratorPrefs(JSON.parse(snapshot));
    });
  });

  const bits = $derived(
    prefs.tab === 'password' ? passwordBits(prefs.password)
      : prefs.tab === 'passphrase' ? passphraseBits(prefs.passphrase)
        : prefs.tab === 'token' ? prefs.token.bytes * 8 : 0,
  );
  const grade = $derived(strength(bits));

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && !(e.target instanceof HTMLInputElement && e.target.type === 'text')) {
      e.preventDefault();
      if (value) (readOnly ? onCopy(value, 'value') : onInsert(value));
    }
  }

  /** The filled part of a slider, for the family's drawn range (theme-kit controls.css). */
  const fill = (v: number, min: number, max: number) => `--range-fill: ${((v - min) / (max - min)) * 100}%`;
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="gen" onkeydown={onKey}>
  <div class="seg" role="tablist">
    {#each TABS as t (t.id)}
      <button role="tab" aria-selected={prefs.tab === t.id} class:on={prefs.tab === t.id} onclick={() => (prefs.tab = t.id)}>{t.label}</button>
    {/each}
  </div>

  <div class="out" class:err={!!error} title={value}>{error ?? value}</div>

  <div class="opts">
    {#if prefs.tab === 'password'}
      <label class="row">
        <span class="lab">Length</span>
        <input type="range" min="8" max="64" bind:value={prefs.password.length} style={fill(prefs.password.length, 8, 64)} />
        <span class="num">{prefs.password.length}</span>
      </label>
      <div class="checks">
        <label><input type="checkbox" bind:checked={prefs.password.upper} /> A–Z</label>
        <label><input type="checkbox" bind:checked={prefs.password.lower} /> a–z</label>
        <label><input type="checkbox" bind:checked={prefs.password.digits} /> 0–9</label>
        <label><input type="checkbox" bind:checked={prefs.password.symbols} /> !@#$</label>
        <label title="Leaves out I l 1 O 0 o | ` ' &quot;"><input type="checkbox" bind:checked={prefs.password.noLookalikes} /> No look-alikes</label>
        <label title="Only - _ . , : + = @ % ^ as symbols: no quoting needed in a shell or .env file"><input type="checkbox" bind:checked={prefs.password.shellSafe} /> Shell-safe</label>
      </div>
    {:else if prefs.tab === 'passphrase'}
      <label class="row">
        <span class="lab">Words</span>
        <input type="range" min="3" max="12" bind:value={prefs.passphrase.words} style={fill(prefs.passphrase.words, 3, 12)} />
        <span class="num">{prefs.passphrase.words}</span>
      </label>
      <div class="checks">
        <label>Separator
          <select bind:value={prefs.passphrase.separator}>
            <option value="-">-</option>
            <option value=" ">space</option>
            <option value=".">.</option>
            <option value="_">_</option>
            <option value="">none</option>
          </select>
        </label>
        <label><input type="checkbox" bind:checked={prefs.passphrase.capitalize} /> Capitalise</label>
        <label><input type="checkbox" bind:checked={prefs.passphrase.number} /> Add a digit</label>
      </div>
      <div class="fine">Words from the EFF long word list (7,776 words).</div>
    {:else if prefs.tab === 'token'}
      <label class="row">
        <span class="lab">Bytes</span>
        <input type="range" min="8" max="128" step="8" bind:value={prefs.token.bytes} style={fill(prefs.token.bytes, 8, 128)} />
        <span class="num">{prefs.token.bytes}</span>
      </label>
      <div class="checks">
        <label><input type="radio" value="hex" bind:group={prefs.token.format} /> Hex</label>
        <label><input type="radio" value="base64" bind:group={prefs.token.format} /> Base64</label>
        <label><input type="radio" value="base64url" bind:group={prefs.token.format} /> Base64url</label>
      </div>
    {:else if prefs.tab === 'uuid'}
      <div class="checks">
        <label title="Random"><input type="radio" value={4} bind:group={prefs.uuid.version} /> v4 (random)</label>
        <label title="Starts with the time: sorts by creation"><input type="radio" value={7} bind:group={prefs.uuid.version} /> v7 (time-ordered)</label>
        <label><input type="checkbox" bind:checked={prefs.uuid.upper} /> Uppercase</label>
      </div>
    {:else}
      <div class="checks col">
        {#each NOW_FORMATS as f (f.id)}
          <label><input type="radio" value={f.id} bind:group={prefs.now.format} /> {f.label}</label>
        {/each}
      </div>
    {/if}
  </div>

  {#if bits > 0}
    <div class="meter">
      <span class="bar"><span class="fill {grade.tone}" style="width: {Math.min(100, (bits / 160) * 100)}%"></span></span>
      <span>≈ {Math.round(bits)} bits · {grade.label}</span>
    </div>
  {/if}

  <div class="foot">
    <button class="btn" onclick={generate} title="Make another">↻ New</button>
    <button class="btn" onclick={() => value && onCopy(value, 'value')} disabled={!value}>Copy</button>
    {#if !readOnly}
      <button class="btn primary" onclick={() => value && onInsert(value)} disabled={!value}>Insert</button>
    {/if}
  </div>
</div>

<style>
  .gen { display: flex; flex-direction: column; padding-bottom: 2px; }
  .seg {
    display: flex;
    margin: 10px 12px 4px;
    padding: 2px;
    border-radius: 6px;
    background: var(--bg-item-hover);
  }
  .seg button {
    flex: 1;
    padding: 4px 0;
    border: none;
    border-radius: 5px;
    background: none;
    color: var(--text-secondary);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;
  }
  .seg button.on { background: var(--bg-panel); color: var(--text-primary); box-shadow: 0 1px 2px rgba(0, 0, 0, 0.25); }
  .out {
    margin: 8px 12px 4px;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg-code);
    font: 13px/1.35 var(--font-mono);
    word-break: break-all;
    user-select: all;
    min-height: 1.35em;
  }
  .out.err { color: var(--red); font-family: var(--font-system); font-size: var(--font-size-xs); user-select: text; }
  .opts { display: flex; flex-direction: column; gap: 4px; padding: 4px 12px; }
  .row { display: flex; align-items: center; gap: 10px; }
  .lab { width: 52px; color: var(--text-secondary); font-size: var(--font-size-xs); }
  .row input[type="range"] { flex: 1; }
  .num { width: 26px; text-align: right; font: var(--font-size-xs) var(--font-mono); font-variant-numeric: tabular-nums; }
  .checks { display: flex; flex-wrap: wrap; gap: 4px 12px; font-size: var(--font-size-xs); }
  .checks.col { flex-direction: column; }
  .checks label { display: inline-flex; align-items: center; gap: 4px; cursor: pointer; }
  .checks input { accent-color: var(--accent); margin: 0; }
  .checks select { margin-left: 4px; font-size: var(--font-size-xs); }
  .fine { color: var(--text-secondary); font-size: 11px; }
  .meter { display: flex; align-items: center; gap: 8px; padding: 2px 12px 6px; font-size: 11px; color: var(--text-secondary); }
  .bar { flex: 1; height: 4px; border-radius: 2px; background: var(--bg-item-hover); overflow: hidden; }
  .fill { display: block; height: 100%; background: var(--green); }
  .fill.warn { background: var(--orange); }
  .fill.bad { background: var(--red); }
  .foot { display: flex; gap: 6px; padding: 8px 10px; border-top: 1px solid var(--border-divider); justify-content: flex-end; }
  .btn {
    padding: 4px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    background: var(--bg-item-hover);
    color: var(--text-primary);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;
  }
  .btn:first-child { margin-right: auto; }
  .btn:disabled { opacity: 0.5; cursor: default; }
  .btn.primary { background: var(--accent); border-color: transparent; color: var(--text-selected); }
  .seg button:focus-visible, .btn:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
</style>
