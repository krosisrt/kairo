<script lang="ts">
  import { untrack } from 'svelte';
  import { X } from '$lib/icons';
  import { diffTexts, type DiffResult, type DiffRow } from '$lib/tauri';
  import { DEFAULT_SETTINGS, type AppSettings } from '$lib/settings';
  import { documents } from '$lib/documents.svelte';
  import { sourceLabel, type CompareSource } from '$lib/compare';

  interface Props {
    /** Left side (shown as the old version). */
    a: CompareSource;
    /** Right side (shown as the new version). */
    b: CompareSource;
    settings?: AppSettings;
    onClose?: () => void;
  }
  let { a, b, settings = DEFAULT_SETTINGS, onClose }: Props = $props();

  let result = $state<DiffResult | null>(null);
  let error   = $state<string | null>(null);

  // Documents are compared as they are in the editor, so they must be loaded.
  $effect(() => {
    for (const s of [a, b]) if (s.kind !== 'text') untrack(() => documents.ensure(s.path));
  });

  function textOf(s: CompareSource): string | null {
    if (s.kind === 'text') return s.text;
    const d = documents.docs[s.path];
    if (!d || d.status !== 'ready') return null;
    return s.kind === 'saved' ? d.diskText : d.text;
  }
  const aText = $derived(textOf(a));
  const bText = $derived(textOf(b));

  // A new pair of sources starts from scratch…
  $effect(() => {
    void a; void b;
    result = null;
    error = null;
  });

  // …while edits to a compared buffer re-diff in place, debounced.
  $effect(() => {
    const x = aText, y = bText;
    if (x === null || y === null) return;
    let cancelled = false;
    const id = setTimeout(() => {
      diffTexts(x, y)
        .then(r => { if (!cancelled) { result = r; error = null; } })
        .catch(e => { if (!cancelled) error = String(e); });
    }, untrack(() => result) ? 250 : 0);
    return () => { cancelled = true; clearTimeout(id); };
  });

  const aTitle = $derived(a.kind === 'text' ? a.label : a.path);
  const bTitle = $derived(b.kind === 'text' ? b.label : b.path);

  const rows        = $derived(result?.rows ?? []);

  const rowH = $derived(Math.round(settings.fontSize * settings.lineHeight));


  // Intra-line diff via common prefix/suffix — cheap and visually clear.
  function inline(a: string, b: string) {
    let s = 0;
    const min = Math.min(a.length, b.length);
    while (s < min && a[s] === b[s]) s++;
    let ae = a.length, be = b.length;
    while (ae > s && be > s && a[ae - 1] === b[be - 1]) { ae--; be--; }
    return {
      aPre: a.slice(0, s), aMid: a.slice(s, ae), aPost: a.slice(ae),
      bPre: b.slice(0, s), bMid: b.slice(s, be), bPost: b.slice(be),
    };
  }

  function parts(row: DiffRow) {
    return row.tag === 'replace' ? inline(row.left ?? '', row.right ?? '') : null;
  }
</script>

<div class="diff-view">
  <div class="diff-header">
    <div class="titles">
      <span class="fname del-fg" title={aTitle}>{sourceLabel(a)}</span>
      <span class="arrow">↔</span>
      <span class="fname add-fg" title={bTitle}>{sourceLabel(b)}</span>
    </div>
    <div class="right">
      {#if result}
        <span class="stat add-fg">+{result.added.toLocaleString()}</span>
        <span class="stat del-fg">−{result.removed.toLocaleString()}</span>
      {/if}
      <button class="tk-icon-btn tk-small" onclick={() => onClose?.()} title="Close compare">
        <X size={14} />
      </button>
    </div>
  </div>

  {#if error}
    <div class="diff-msg">Could not diff files:<br />{error}</div>
  {:else if !result}
    <div class="diff-msg">Comparing…</div>
  {:else if !result.added && !result.removed}
    <div class="diff-msg">Files are identical.</div>
  {:else}
    <div class="diff-scroll" style="font-size:{settings.fontSize}px; line-height:{rowH}px; tab-size:{settings.tabSize}">
      <table class="diff-table">
        <colgroup>
          <col class="gutter" /><col class="content" />
          <col class="gutter" /><col class="content" />
        </colgroup>
        <tbody>
          {#each rows as row (row.left_no !== null ? 'l' + row.left_no : 'r' + row.right_no)}
            {#if row.tag === 'skip'}
              <tr class="row row-skip"><td class="skip" colspan="4">{row.left}</td></tr>
            {:else}
            {@const p = parts(row)}
            <tr class="row row-{row.tag}">
              <!-- left / old -->
              <td class="ln">{row.left_no ?? ''}</td>
              <td class="side left" class:filler={row.left === null}>
                {#if p}
                  {p.aPre}<mark class="del-mark">{p.aMid}</mark>{p.aPost}
                {:else if row.left !== null}
                  {row.left || ' '}
                {/if}
              </td>
              <!-- right / new -->
              <td class="ln">{row.right_no ?? ''}</td>
              <td class="side right" class:filler={row.right === null}>
                {#if p}
                  {p.bPre}<mark class="add-mark">{p.bMid}</mark>{p.bPost}
                {:else if row.right !== null}
                  {row.right || ' '}
                {/if}
              </td>
            </tr>
            {/if}
          {/each}
        </tbody>
      </table>
      {#if result.truncated}
        <div class="trunc">Only the first {rows.length.toLocaleString()} rows are shown; + and − count the whole texts.</div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .diff-view {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    background: var(--bg-panel);
    overflow: hidden;
  }

  .diff-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--bar-height, 26px);
    min-height: var(--bar-height, 26px);
    padding: 0 8px 0 14px;
    border-bottom: 1px solid var(--border-divider);
    flex-shrink: 0;
    background: var(--bg-bar);
  }
  .titles { display: flex; align-items: center; gap: 8px; min-width: 0; overflow: hidden; }
  .fname {
    font-size: var(--font-size-sm);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 40vw;
  }
  .arrow { color: var(--text-secondary); flex-shrink: 0; }
  .diff-header .right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .stat { font-size: var(--font-size-xs); font-family: var(--font-mono); }

  .add-fg { color: #2ea043; }
  .del-fg { color: #f85149; }

  .diff-msg {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-secondary);
    font-size: var(--font-size-md);
    text-align: center;
    padding: 24px;
  }

  .diff-scroll {
    flex: 1;
    overflow: auto;
    font-family: var(--content-code-font, var(--font-mono));
    background: rgba(0, 0, 0, 0.25);
  }

  .diff-table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    white-space: pre;
  }
  col.gutter  { width: 48px; }
  col.content { width: calc(50% - 48px); }

  .row { vertical-align: top; }

  .ln {
    text-align: right;
    padding: 0 8px;
    color: var(--text-secondary);
    font-size: var(--font-size-xs);
    user-select: none;
    background: rgba(0, 0, 0, 0.35);
    border-right: 1px solid var(--border-divider);
    width: 48px;
  }

  .side {
    padding: 0 10px;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-primary);
  }
  .side.right { border-left: 1px solid var(--border-divider); }

  /* Line-level tint */
  .row-delete  .left  { background: rgba(248, 81, 73, 0.15); }
  .row-replace .left  { background: rgba(248, 81, 73, 0.13); }
  .row-insert  .right { background: rgba(46, 160, 67, 0.15); }
  .row-replace .right { background: rgba(46, 160, 67, 0.13); }

  /* Empty counterpart cells */
  .filler { background: rgba(128, 128, 128, 0.06); }

  /* Intra-line change marks */
  .del-mark { background: rgba(248, 81, 73, 0.40); color: inherit; border-radius: 2px; }
  .add-mark { background: rgba(46, 160, 67, 0.40); color: inherit; border-radius: 2px; }

:global(:root[data-theme="light"]) .diff-scroll { background: rgba(0, 0, 0, 0.04); }
:global(:root[data-theme="light"]) .ln { background: rgba(0, 0, 0, 0.05); }
:global(:root[data-theme="light"]) .row-delete  .left, :global(:root[data-theme="light"]) .row-replace .left { background: rgba(248, 81, 73, 0.12); }
:global(:root[data-theme="light"]) .row-insert  .right, :global(:root[data-theme="light"]) .row-replace .right { background: rgba(46, 160, 67, 0.12); }


  .skip {
    padding: 4px 16px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    background: var(--bg-code);
  }
  .trunc {
    padding: 12px 16px;
    font-size: var(--font-size-xs);
    color: var(--text-secondary);
    border-top: 1px solid var(--border-divider);
    background: var(--bg-code);
  }
</style>
