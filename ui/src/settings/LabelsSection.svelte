<script lang="ts">
  /**
   * Settings › Labels (docs/labels/PLAN.md): how much of a label's colour is shown; the labels, to add, rename,
   * colour, put in order and delete; and the labelled files that are not at their place any more. The labels are
   * not settings: each change is made at once in Kairo's labels.db, and every window hears of it.
   */
  import { onMount, tick } from 'svelte';
  import { listInsertionIndex, MORE_COLOURS } from '@krosis/theme-kit';
  import { ColourSwatch } from '@krosis/theme-kit/svelte';
  import { GripVertical, X } from '$lib/icons';
  import { LABEL_SHOWS, TINTS, nextColour, type FileLabels, type Label, type Tint } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import type { AppSettings } from '$lib/settings';
  import {
    errorMessage, labelCreate, labelDelete, labelFileFind, labelFileForget, labelOrder, labelsMissing, labelUpdate, onIndexChanged, onIndexUpdated,
  } from '$lib/tauri';

  let { draft = $bindable(), onsaved }: { draft: AppSettings; onsaved: () => void } = $props();

  let error = $state('');
  async function change(what: () => Promise<unknown>): Promise<boolean> {
    error = '';
    try {
      await what();
      onsaved();
      return true;
    } catch (e) {
      error = errorMessage(e);
      return false;
    }
  }

  onMount(() => {
    const stops = [labels.follow(), onIndexUpdated(() => void look()), onIndexChanged(() => void look())];
    return () => stops.forEach((s) => void s.then((f) => f()).catch(() => {}));
  });

  // ── Files that are not there ─────────────────────────────────────────────
  let missing = $state.raw<FileLabels[]>([]);
  let asked = 0;
  async function look() {
    const mine = ++asked;
    const found = await labelsMissing().catch(() => []);
    if (mine === asked) missing = found;
  }
  $effect(() => { void labels.files; void look(); });

  // ── The list ─────────────────────────────────────────────────────────────
  let newName = $state('');
  async function add() {
    if (!newName.trim()) return;
    if (await change(() => labelCreate(newName, nextColour(labels.list), 'light'))) newName = '';
  }

  /** A new name is written on Enter or on leaving the field; one that is refused goes back. */
  async function rename(l: Label, field: HTMLInputElement) {
    if (field.value === l.name) return;
    if (!field.value.trim() || !(await change(() => labelUpdate(l.id, { name: field.value })))) field.value = l.name;
  }

  let deleting = $state<Label | null>(null);
  const filesOf = (l: Label) => labels.counts.get(l.id) ?? 0;
  const inWords = (n: number) => (n === 1 ? '1 file' : `${n.toLocaleString()} files`);

  // Dragged by its handle, or moved with the arrow keys on it.
  let listEl = $state<HTMLElement | null>(null);
  let dragged = $state<number | null>(null);
  let dropAt = $state<number | null>(null);
  const boxes = () => [...(listEl?.querySelectorAll('[data-row]') ?? [])].map((el) => el.getBoundingClientRect());

  async function moveTo(id: number, at: number) {
    const ids = labels.list.map((l) => l.id);
    const from = ids.indexOf(id);
    const to = from < at ? at - 1 : at;
    if (from === -1 || to === from || to < 0 || to >= ids.length) return;
    ids.splice(to, 0, ...ids.splice(from, 1));
    await change(() => labelOrder(ids));
  }
  function lift(e: PointerEvent & { currentTarget: HTMLElement }, id: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.focus();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragged = id;
  }
  function drop() {
    if (dragged !== null && dropAt !== null) void moveTo(dragged, dropAt);
    dragged = dropAt = null;
  }
  async function step(e: KeyboardEvent & { currentTarget: HTMLElement }, id: number, i: number) {
    const by = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 2 : 0;
    if (!by) return;
    e.preventDefault();
    const handle = e.currentTarget;
    await moveTo(id, i + by);
    await tick();
    handle.focus();
  }
</script>

<div class="tab-content">
  <section>
    <h3 class="section-title">Colour</h3>
    <div class="shows" role="radiogroup" aria-label="How much colour">
      {#each LABEL_SHOWS as s (s.value)}
        <label><input type="radio" name="label-colour" value={s.value} bind:group={draft.labelColour} /> {s.label}</label>
      {/each}
    </div>
    <p class="note">A file with several labels takes the colour of the highest one in the list. The tint is on its page only.</p>
  </section>

  <section>
    <h3 class="section-title">Labels</h3>
    {#if error || labels.error}<p class="error" role="alert">{error || labels.error}</p>{/if}
    <div class="list" bind:this={listEl}>
      {#each labels.list as l, i (l.id)}
        {#if dropAt === i && dragged !== null}<div class="tk-side-dropline"></div>{/if}
        <div class="row" data-row class:lifted={dragged === l.id}>
          <button
            class="handle"
            title="Drag to change the order, or press ↑ and ↓"
            aria-label="Move {l.name}"
            onpointerdown={(e) => lift(e, l.id)}
            onpointermove={(e) => { if (dragged !== null) dropAt = listInsertionIndex(e.clientY, boxes()); }}
            onpointerup={drop}
            onpointercancel={() => (dragged = dropAt = null)}
            onkeydown={(e) => void step(e, l.id, i)}
          ><GripVertical size={13} /></button>
          <input
            class="name"
            type="text"
            value={l.name}
            maxlength="60"
            spellcheck="false"
            aria-label="Name"
            onblur={(e) => void rename(l, e.currentTarget)}
            onkeydown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); if (e.key === 'Escape' && e.currentTarget.value !== l.name) { e.preventDefault(); e.currentTarget.value = l.name; } }}
          />
          <ColourSwatch label="Colour of {l.name}" value={l.colour} more={MORE_COLOURS} onchange={(v) => { if (v) void change(() => labelUpdate(l.id, { colour: v })); }} />
          <select value={l.tint} aria-label="Tint of {l.name}" onchange={(e) => void change(() => labelUpdate(l.id, { tint: e.currentTarget.value as Tint }))}>
            {#each TINTS as t (t.value)}<option value={t.value}>{t.label}</option>{/each}
          </select>
          <span class="count">{inWords(filesOf(l))}</span>
          <button class="tk-icon-btn tk-small" title="Delete the label" aria-label="Delete {l.name}" onclick={() => (deleting = l)}><X size={12} /></button>
        </div>
      {/each}
      {#if dropAt === labels.list.length && dragged !== null}<div class="tk-side-dropline"></div>{/if}
    </div>
    {#if !labels.list.length && !labels.error}
      <p class="note">No labels yet. Add one here, or from a file's menu: Labels, then New Label….</p>
    {/if}
    <form class="add" onsubmit={(e) => { e.preventDefault(); void add(); }}>
      <input type="text" class="name" bind:value={newName} maxlength="60" placeholder="New label" spellcheck="false" aria-label="New label" />
      <button class="tk-btn" disabled={!newName.trim()}>Add</button>
    </form>
  </section>

  {#if missing.length}
    <section>
      <h3 class="section-title">Files not found</h3>
      <p class="note">These files have labels and are not at their place. Their labels wait: a file that comes back there has them again.</p>
      <div class="list missing">
        {#each missing as f (f.path)}
          <div class="row">
            <span class="path" title={f.path}><bdi>{f.path}</bdi></span>
            <span class="count">{f.labels.map((id) => labels.list.find((l) => l.id === id)?.name).filter(Boolean).join(', ')}</span>
            <button class="tk-btn" title="Say where the file is now" onclick={() => void change(() => labelFileFind(f.path))}>Find…</button>
            <button class="tk-btn" title="Drop its labels" onclick={() => void change(() => labelFileForget(f.path))}>Forget</button>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

{#if deleting}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="tk-backdrop" onclick={(e) => { if (e.target === e.currentTarget) deleting = null; }}>
    <div class="tk-dialog-box" role="dialog" aria-modal="true" aria-label="Delete the label?">
      <h2>Delete the label “{deleting.name}”?</h2>
      <p>{filesOf(deleting) ? `${inWords(filesOf(deleting))} will no longer have it. The files are not touched.` : 'No file has it.'}</p>
      <div class="tk-dialog-actions">
        <button class="tk-btn tk-dialog" onclick={() => (deleting = null)}>Cancel</button>
        <button class="tk-btn tk-dialog tk-danger" onclick={() => { const id = deleting!.id; deleting = null; void change(() => labelDelete(id)); }}>Delete</button>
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
  section { display: flex; flex-direction: column; gap: 6px; }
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
  .shows { display: flex; flex-wrap: wrap; gap: 6px 24px; font-size: var(--font-size-sm); }
  .shows label { display: flex; align-items: center; gap: 6px; cursor: pointer; }
  .shows input { margin: 0; accent-color: var(--accent); }
  .note { margin: 0; font-size: var(--font-size-xs); line-height: 1.5; color: var(--text-secondary); }
  .error { margin: 0; font-size: var(--font-size-sm); color: var(--red); }

  .list { display: flex; flex-direction: column; gap: 4px; }
  .row {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) 150px 120px 76px 22px;
    align-items: center;
    gap: 8px;
    min-height: 26px;
  }
  .row.lifted { opacity: 0.5; }
  .missing .row { grid-template-columns: minmax(0, 1fr) minmax(0, max-content) auto auto; }
  .handle {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: none;
    color: var(--text-secondary);
    cursor: grab;
    touch-action: none;
  }
  .name, select {
    box-sizing: border-box;
    min-width: 0;
    width: 100%;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--bg-panel);
    color: var(--text-primary);
    font-family: var(--font-system);
    font-size: var(--font-size-sm);
    outline: none;
  }
  .name:focus, select:focus { border-color: var(--accent); }
  .count {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    font-variant-numeric: tabular-nums;
  }
  /* The end of a path says most: the start gives way. */
  .path {
    direction: rtl;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--font-size-sm);
  }
  .add { display: flex; gap: 8px; margin-top: 4px; padding-left: 24px; }
  .add .name { max-width: 240px; }
</style>
