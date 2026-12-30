<script lang="ts">
  /**
   * An Excel file (OCU-67), read-only: one of its sheets as a table (TableView), and the strip that
   * chooses it. Each sheet keeps its own sort, filters and widths, with the tab. Only the sheet
   * shown is in memory; it is read again when the file changes.
   */
  import { tick, untrack, type ComponentProps } from 'svelte';
  import TableView from './TableView.svelte';
  import { showContextMenu } from '$lib/contextMenu';
  import { firstView, type BookView, type SheetData } from '$lib/table/sheet';
  import { errorMessage, readSheet, type SheetInfo } from '$lib/tauri';

  type Inner = ComponentProps<typeof TableView>;
  interface Props extends Pick<Inner, 'matcher' | 'current' | 'onHits' | 'rules' | 'zoom' | 'history' | 'onSaveRows' | 'onFlash' | 'onWheel'> {
    path: string;
    /** Changes when the file was read again. */
    generation: number;
    sheets: SheetInfo[];
    /** How this tab showed the file last (read once), and where to keep it. */
    saved?: BookView;
    onBook: (book: BookView) => void;
    /** The table shown, for the toolbar. */
    table?: ReturnType<typeof TableView>;
  }
  let { path, generation, sheets, saved, onBook, table = $bindable(), onHits, ...rest }: Props = $props();

  let book = $state.raw<BookView>(untrack(() => $state.snapshot(saved) as BookView | undefined) ?? {});
  /** The sheet chosen, while the file still has it; else its first visible one. */
  const name = $derived((sheets.find((s) => s.name === book.sheet) ?? sheets.find((s) => !s.hidden) ?? sheets[0])?.name);
  const strip = $derived(sheets.filter((s) => !s.hidden || s.name === name));
  const hiddenCount = $derived(sheets.filter((s) => s.hidden).length);

  function keep(next: BookView) {
    book = next;
    onBook(next);
  }
  function choose(sheet: string) {
    if (sheet !== name) keep({ ...book, sheet });
  }
  let root = $state<HTMLElement>();
  /** Choose a sheet by hand: its table is a new one, so the keyboard moves to it, once it is there. */
  async function go(sheet: string) {
    root?.focus();
    choose(sheet);
    await tick();
    await reading;
    await tick();
    if (document.activeElement === root) table?.focus();
  }

  /** The sheet read last: it stays on screen while the same one is read again. */
  let read = $state.raw<{ name: string; data?: SheetData; error?: string } | null>(null);
  let reading: Promise<void> = Promise.resolve();
  $effect(() => {
    void generation;
    const want = name;
    if (want === undefined) return;
    let gone = false;
    if (untrack(() => read?.name) !== want) { read = null; onHits(0); }
    reading = readSheet(path, want).then(
      (data) => { if (!gone) read = { name: want, data }; },
      (e) => { if (!gone) { read = { name: want, error: errorMessage(e) }; onHits(0); } },
    );
    return () => { gone = true; };
  });

  /** Go to a row, by its number in Excel, as TableView's showLine; null when only the sheet is meant. */
  export async function showRow(sheet: string, row: number | null): Promise<boolean | number> {
    choose(sheet);
    await tick(); // the effect starts the reading
    await reading;
    await tick();
    return row === null || !table ? true : table.showLine(row);
  }

  function step(by: number) {
    const at = strip[strip.findIndex((s) => s.name === name) + by];
    if (at) void go(at.name);
  }
  // Ctrl and Page Up or Down, as in Excel; before the table takes the key for its rows.
  function onKeydown(e: KeyboardEvent) {
    if (!e.ctrlKey || e.metaKey || e.altKey || (e.key !== 'PageDown' && e.key !== 'PageUp')) return;
    e.preventDefault();
    e.stopPropagation();
    step(e.key === 'PageDown' ? 1 : -1);
  }
  function menu(at: { x: number; y: number }) {
    void showContextMenu(sheets.map((s) => ({
      label: s.hidden ? `${s.name} (hidden)` : s.name, checked: s.name === name, action: () => void go(s.name),
    })), at);
  }
  /** The strip is drawn again with each sheet: keep the chosen one in view. */
  const inView = (node: HTMLElement) => node.scrollIntoView({ block: 'nearest', inline: 'nearest' });
</script>

{#snippet sheetStrip()}
  {#if sheets.length > 1}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="strip" oncontextmenu={(e) => { e.preventDefault(); menu({ x: e.clientX, y: e.clientY }); }}>
      <div class="sheets" role="tablist" aria-label="Sheets">
        {#each strip as s (s.name)}
          {#if s.name === name}
            <button class="sheet on" class:hid={s.hidden} role="tab" aria-selected="true" use:inView>{s.name}</button>
          {:else}
            <button class="sheet" role="tab" aria-selected="false" onclick={() => void go(s.name)}>{s.name}</button>
          {/if}
        {/each}
      </div>
      {#if hiddenCount}
        <button class="more" title="Choose from all the sheets" onclick={(e) => {
          const b = e.currentTarget.getBoundingClientRect();
          menu({ x: b.left, y: b.bottom + 2 });
        }}>{hiddenCount} hidden</button>
      {/if}
    </div>
  {/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="workbook" bind:this={root} tabindex="-1" onkeydowncapture={onKeydown}>
  {#if read?.data && read.name === name}
    {@const data = read.data}
    {#key name}
      <TableView
        bind:this={table}
        text=""
        sheet={data}
        saved={book.views?.[name] ?? firstView(data)}
        onView={(v) => keep({ ...book, sheet: name, views: { ...book.views, [name]: v ?? {} } })}
        onGoToLine={() => {}}
        {onHits}
        {sheetStrip}
        {...rest}
      />
    {/key}
  {:else}
    <div class="none tk-empty">{sheets.length ? read?.error ?? 'Reading the sheet…' : 'This Excel file has no sheets with cells'}</div>
    {@render sheetStrip()}
  {/if}
</div>

<style>
  .workbook { display: flex; flex-direction: column; flex: 1; min-width: 0; min-height: 0; outline: none; }
  .none { flex: 1; }
  .strip {
    display: flex;
    align-items: center;
    flex-shrink: 0;
    height: var(--bar-height);
    box-sizing: border-box;
    border-top: 1px solid var(--border-divider);
    background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel);
    font-size: 12px;
  }
  .sheets { display: flex; align-items: center; gap: 2px; flex: 0 1 auto; min-width: 0; height: 100%; padding: 0 6px; overflow-x: auto; scrollbar-width: none; }
  .sheets::-webkit-scrollbar { display: none; }
  .sheet, .more {
    flex-shrink: 0;
    height: 20px;
    padding: 0 9px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-secondary);
    font: inherit;
    white-space: nowrap;
  }
  .sheet { max-width: 220px; overflow: hidden; text-overflow: ellipsis; }
  .sheet:hover, .more:hover { background: var(--bg-item-hover); color: var(--text-primary); }
  .sheet.on { background: var(--bg-item-active); color: var(--text-primary); font-weight: 600; }
  .sheet.hid { font-style: italic; }
  .more { font-size: 11px; }
</style>
