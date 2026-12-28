<script lang="ts">
  /**
   * How tables point to each other (OCU-94): around one table, or a whole schema, from the
   * database's foreign keys, from column to column. Drawn by the app's diagram engine ($lib/drawing) and shown in a sealed
   * frame, as every diagram is: the names are the database's, not the app's. Nothing is read or
   * drawn while the view is hidden.
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import { DIAGRAM_CARD, cardStyle, lookFor, type DiagramLooks } from '$lib/diagramLooks';
  import { diagramPng } from '$lib/diagramPng';
  import { notesAppearance } from '$lib/diagramTheme.svelte';
  import { drawDiagram } from '$lib/drawing';
  import '$lib/sealed/document.css';
  import Sealed from '$lib/sealed/Sealed.svelte';
  import { errorMessage, saveBytesAs, saveFileAs } from '$lib/tauri';
  import { isView, type DbObject } from './browse';
  import { asDbError, errorText } from './databases';
  import Icon from './Icon.svelte';
  import { diagramText, drawnSize, relatedName, relationsFile, relationsNote, relationsText, tableAt, type Relations } from './relations';

  let {
    object,
    schema,
    shown,
    ask,
    busy,
    connected,
    looks,
    onpick,
    onwords,
    drawn = $bindable(false),
  }: {
    /** The table chosen in the list. */
    object: DbObject | null;
    /** The schema drawn when it is the whole of one; null: not known yet. */
    schema: string | null;
    shown: boolean;
    ask: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
    /** A statement is running, or its change waits: this waits for its end. */
    busy: boolean;
    connected: boolean;
    looks: DiagramLooks;
    onpick: (o: DbObject) => void;
    /** What is shown, for the status bar. */
    onwords: (words: string | null) => void;
    /** There is a diagram to export. */
    drawn?: boolean;
  } = $props();

  let whole = $state(false);
  let all = $state(false);
  const around = $derived(!whole && object ? object : null);

  /** A table was chosen in the list: what is around it, as with a click in the drawing. */
  export function showAround() {
    whole = false;
  }

  // ----- Reading -----

  let relations = $state.raw<Relations | null>(null);
  /** What `relations` is of. */
  let of = $state.raw<{ schema: string; name: string | null } | null>(null);
  let trouble = $state('');
  let reading = $state(false);
  let turn = 0;
  let again = $state(0);
  /** Neither has foreign keys of its own to draw. */
  const none = $derived(
    !around ? '' : isView(around.kind) ? `${around.name} is a view: it has no foreign keys.` : around.partition ? `${around.name} is a partition: its relations are those of the table it belongs to.` : '',
  );
  let last = '';
  $effect(() => {
    const at = around ? { schema: around.schema, name: around.name } : schema ? { schema, name: null } : null;
    const want = JSON.stringify([at, again]);
    if (!shown || busy || !connected || !at || none || want === last) return;
    last = want;
    untrack(() => void read(at, want));
  });
  async function read(at: { schema: string; name: string | null }, want: string) {
    const mine = ++turn;
    [reading, trouble] = [true, ''];
    try {
      const r = await ask<Relations>('db_relations', at);
      if (mine === turn) [relations, of] = [r, at];
    } catch (e) {
      if (mine !== turn) return;
      const error = asDbError(e);
      // Read once there is a connection again.
      if (error.kind === 'ended' && last === want) last = '';
      [relations, of, trouble] = [null, null, errorText(error)];
    } finally {
      if (mine === turn) reading = false;
    }
  }
  /** Read again, when next shown. */
  export function refresh() {
    again++;
  }

  // ----- Drawing -----

  const theme = $derived(notesAppearance.value);
  const text = $derived(relations?.tables.length && of && !none ? diagramText(relations, of.schema, all, DIAGRAM_CARD[theme].card) : '');
  const tooMuch = $derived(text === null);
  const title = $derived(!of ? '' : of.name === null ? `Relations of ${of.schema}` : `Relations around ${of.name}`);
  const look = $derived(lookFor(looks, 'plantuml', theme));
  /** The drawing with what it is of: it stays until the next one is drawn. */
  let picture = $state.raw<{ svg: string; note: string; relations: Relations; title: string } | null>(null);
  let wrong = $state('');
  let drawnFor = '';
  $effect(() => {
    const key = JSON.stringify([text, theme, look, again]);
    if (!shown || !text || !relations || key === drawnFor) return;
    const [source, how, r, name, note] = [text, { theme, look }, relations, title, diagramText(relations, of?.schema ?? '', all) ?? ''];
    const stop = new AbortController();
    void (async () => {
      try {
        const [made, { sanitizeSvg }] = await Promise.all([drawDiagram('plantuml', source, { ...how, signal: stop.signal }), import('$lib/sanitize')]);
        if (stop.signal.aborted) return;
        [picture, wrong, drawnFor] = [{ svg: sanitizeSvg(made), note, relations: r, title: name }, '', key];
      } catch (e) {
        if (!stop.signal.aborted) [picture, wrong] = [null, errorMessage(e)];
      }
    })();
    return () => stop.abort();
  });
  const visible = $derived(text ? (picture?.svg ?? '') : '');
  $effect(() => { drawn = !!visible; });

  // ----- Its size -----

  const EDGE = 16;
  let box = $state({ w: 0, h: 0 });
  let view: HTMLElement | undefined = $state();
  /** Null: as it fits, but no smaller than can be read. */
  let scale = $state<number | null>(null);
  const size = $derived(drawnSize(visible));
  const fits = $derived(size && box.w ? Math.min(1, (box.w - 2 * EDGE) / size.w, (box.h - 2 * EDGE) / size.h) : 1);
  const now = $derived(scale ?? Math.max(fits, 0.5));
  $effect(() => {
    void of;
    scale = null;
  });
  async function zoom(to: number | null) {
    const v = view;
    const mid = v && [(v.scrollLeft + v.clientWidth / 2) / v.scrollWidth, (v.scrollTop + v.clientHeight / 2) / v.scrollHeight];
    scale = to === null ? null : Math.min(3, Math.max(0.1, to));
    await tick();
    if (v && mid) v.scrollTo(mid[0] * v.scrollWidth - v.clientWidth / 2, mid[1] * v.scrollHeight - v.clientHeight / 2);
  }
  function wheel(e: WheelEvent) {
    if (!e.metaKey && !e.ctrlKey) return;
    e.preventDefault();
    void zoom(now * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
  }
  function pick(e: MouseEvent) {
    if (e.button) return;
    const name = (e.target as Element).closest?.('[data-qualified-name]')?.getAttribute('data-qualified-name');
    const t = picture?.relations.tables[tableAt(name) ?? -1];
    if (!t || (around?.name === t.name && around.schema === t.schema)) return;
    whole = false;
    onpick({ schema: t.schema, name: t.name, kind: t.kind, partition: false, rows: null });
  }

  // ----- Words, and files -----

  const said = $derived(relations?.tables.length && !none ? relationsText(relations) : null);
  $effect(() => {
    if (shown) onwords(said?.short ?? null);
  });
  onDestroy(() => {
    turn++;
    drawn = false;
    onwords(null);
  });

  /** Writes the diagram as it is shown, and says where; null: no file was chosen. */
  export async function save(format: 'md' | 'png' | 'svg'): Promise<string | null> {
    if (!visible || !picture) return null;
    const { title, relations, note } = picture;
    const file = relationsFile(title, format);
    const done =
      format === 'md' ? await saveFileAs(file, relationsNote(title, relations, note))
      : format === 'svg' ? await saveFileAs(file, visible)
      : await saveBytesAs(file, await diagramPng('plantuml', '', visible, { theme, look, background: DIAGRAM_CARD[theme].card }));
    return done?.path ?? null;
  }
</script>

<section class="relations" aria-label="Relations">
  <div class="tools" role="toolbar" aria-label="Relations">
    <span class="joined" role="group" aria-label="Which tables">
      <button class="tk-btn" class:tk-on={!!around} aria-pressed={!!around} disabled={!object} title={object ? `${object.name}, the tables it points to and those that point to it` : 'Choose a table in the list first'} onclick={() => (whole = false)}><span class="cut">Around {object?.name ?? 'a table'}</span></button>
      <button class="tk-btn" class:tk-on={!around} aria-pressed={!around} disabled={!schema} title="Every table with a relation" onclick={() => (whole = true)}><span class="cut">Schema {schema ?? ''}</span></button>
    </span>
    <span class="joined" role="group" aria-label="Which columns">
      <button class="tk-btn" class:tk-on={!all} aria-pressed={!all} title="The columns of the primary and foreign keys" onclick={() => (all = false)}>Keys only</button>
      <button class="tk-btn" class:tk-on={all} aria-pressed={all} onclick={() => (all = true)}>All columns</button>
    </span>
    <span class="space"></span>
    {#if said}<span class="quiet" title={said.long || null}>{said.short}</span>{/if}
    <span class="sizes">
      <button class="tk-icon-btn tk-small" aria-label="Smaller" title="Smaller" disabled={!visible} onclick={() => void zoom(now / 1.25)}><Icon name="zoomOut" size={12} /></button>
      <button class="tk-icon-btn tk-small" aria-label="Fit the view" title="Fit the view" disabled={!visible} onclick={() => void zoom(fits)}><Icon name="fit" size={12} /></button>
      <button class="tk-icon-btn tk-small" aria-label="Larger" title="Larger" disabled={!visible} onclick={() => void zoom(now * 1.25)}><Icon name="zoomIn" size={12} /></button>
    </span>
  </div>
  {#if none}
    <div class="tk-empty fill"><p>{none}</p></div>
  {:else if tooMuch}
    <div class="tk-empty fill"><p>There are too many foreign keys here to draw{around ? '' : ': choose a table to see what is around it'}.</p></div>
  {:else if trouble || (wrong && text)}
    <div class="tk-empty fill" role="alert">
      <p class="wrong tk-sel">{trouble || `The diagram could not be drawn: ${wrong}`}</p>
      <button class="tk-btn" disabled={!connected || busy} onclick={() => ((wrong = ''), refresh())}>Try Again</button>
    </div>
  {:else if relations && !relations.tables.length && !reading}
    <div class="tk-empty fill">
      <p>
        {#if of?.name}{of.name} has no foreign keys, and no other table points to it.{:else}No table of {of?.schema} points to another.{/if}<br />
        <span class="quiet">Relations come from the database’s foreign keys; this one declares none here.</span>
      </p>
    </div>
  {:else if visible && size}
    {#if said?.long && !around}<p class="note">{said.long}</p>{/if}
    <div class="drawing" bind:clientWidth={box.w} bind:clientHeight={box.h}>
      <Sealed
        label={title}
        cls="relations-view"
        style="{cardStyle(theme)}; --drawn: {Math.round(size.w * now)}px"
        html={`<div class="relations-svg">${visible}</div>`}
        bind:el={view}
        onwheel={wheel}
        onclick={pick}
      />
    </div>
  {:else}
    <div class="tk-empty fill" role="status"><p class="quiet">{busy ? 'Waiting for the editor’s statement.' : !connected ? 'There is no connection.' : reading ? 'Reading the foreign keys…' : 'Drawing…'}</p></div>
  {/if}
</section>

<style>
  .relations {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg-code);
  }
  /* A bar (STYLE.md, Bars). In a narrow pane it takes a second line: no button is cut off. */
  .tools {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    box-sizing: border-box;
    min-height: var(--bar-height);
    padding: 1px 4px 1px 6px;
    border-bottom: 1px solid var(--border-divider);
    white-space: nowrap;
    background: var(--bg-bar);
  }
  .joined,
  .sizes {
    display: inline-flex;
    flex: none;
    max-width: 100%;
  }
  .joined .tk-btn:not(:first-child) {
    margin-left: -1px;
    border-start-start-radius: 0;
    border-end-start-radius: 0;
  }
  .joined .tk-btn:not(:last-child) {
    border-start-end-radius: 0;
    border-end-end-radius: 0;
  }
  .cut {
    display: block;
    max-width: 180px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .space {
    flex: 1;
  }
  .quiet {
    color: var(--text-tertiary);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }
  .note {
    margin: 0;
    padding: 4px 10px;
    color: var(--text-secondary);
    font-size: 11px;
  }
  .drawing {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
  }
  .fill {
    flex: 1;
  }
  .wrong {
    color: var(--danger);
    overflow-wrap: anywhere;
  }
  .tk-sel {
    user-select: text;
    -webkit-user-select: text;
  }
</style>
