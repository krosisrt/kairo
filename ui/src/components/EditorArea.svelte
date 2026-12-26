<script lang="ts">
  /**
   * The editor area: the family's split view (theme-kit SplitView, TK9) over Kairo's panes. The
   * view lays the tree out flat (no pane remounts when it changes), draws the dividers, the "+N"
   * strips of a narrow window, drop targets and the drag's ghost; Kairo says what drops do
   * (lib/paneDrop.ts), and a tab let go outside the window goes to another window or a new one.
   */
  import { SplitView, type DragSource } from '@krosis/theme-kit/svelte';
  import type { Hit, Rect } from '@krosis/theme-kit';
  import Pane from './Pane.svelte';
  import { layout, MIN_FOLD } from '$lib/layout.svelte';
  import { sessions } from '$sessions/bridge.svelte';
  import { checkFileDrop, checkTabDrop, dropFile, dropTab } from '$lib/paneDrop';
  import { dropTabOutsideWindow } from '$lib/docActions';
  import { dialog } from '$lib/dialog.svelte';
  import type { AppSettings } from '$lib/settings';

  interface Props {
    query: string;
    settings: AppSettings;
    /** Where each pane is, for the sessions' layer under this (App). */
    placed: Map<string, Rect>;
  }
  let { query, settings, placed = $bindable() }: Props = $props();

  let w = $state(0);
  let h = $state(0);
  // The room a new pane needs is checked against the view's size.
  $effect(() => { layout.area = { w, h }; });

  /** A file from the sidebar: from its tree ('file') or its Pinned section ('pin'). A folder
   *  ('folder', or a pinned one: data.dir) is no document: the panes don't take it. */
  const isFile = (s: DragSource) =>
    (s.kind === 'file' || s.kind === 'pin') && !(s.data as { dir?: boolean } | undefined)?.dir;

  function check(source: DragSource, hit: Hit) {
    if (isFile(source)) return checkFileDrop(hit);
    if (source.kind === 'host') return sessions.ui?.checkHostDrop(source, hit) ?? null;
    if (source.kind !== 'tab' || !source.paneId) return null;
    return checkTabDrop(source.id, source.paneId, hit);
  }

  function drop(source: DragSource, hit: Hit) {
    if (isFile(source)) dropFile(source.id, hit);
    else if (source.kind === 'host') sessions.ui?.dropHost(source, hit);
    else if (source.kind === 'tab' && source.paneId) {
      dropTab(source.id, source.paneId, hit);
      sessions.focus();
    }
  }

  /** Let go outside the window: into the Kairo window there, or a new one at that point. */
  function dropOutside(source: DragSource, e: PointerEvent) {
    // A file from the sidebar let go outside the window: nothing (only tabs go to other windows).
    if (source.kind !== 'tab' || !source.paneId) return;
    dropTabOutsideWindow(source.paneId, source.id, e.clientX, e.clientY, { autoSave: settings.autoSaveOnBlur })
      .catch((err) => dialog.alert('Could not move the tab to another window.', String(err)));
  }
</script>

<div class="editor-area" class:over-sessions={!!sessions.ui} bind:clientWidth={w} bind:clientHeight={h}>
  <SplitView
    tree={layout.m.tree}
    focus={layout.m.focus}
    minFold={MIN_FOLD}
    bind:placed
    onfocus={(id) => { layout.setActivePane(id); sessions.focus(); }}
    onratio={(path, ratio) => layout.setRatio(path, ratio)}
    oneven={(path) => layout.evenOut(path)}
    {check}
    ondrop={drop}
    ondropoutside={dropOutside}
    drop={layout.fileDrop}
  >
    {#snippet pane(id)}
      <Pane paneId={id} {query} {settings} active={id === layout.m.focus} />
    {/snippet}
  </SplitView>
</div>

<style>
  .editor-area {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .editor-area > :global(.tk-splitview) {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  /* The split view lies over the terminals: the pointer goes through it where a pane shows a
     session, and only its tab row, the dividers and the +N strips take it there. */
  .over-sessions,
  .over-sessions > :global(.tk-splitview) {
    pointer-events: none;
  }
  .over-sessions :global(.tk-pane:not(:has(.session-hole))),
  .over-sessions :global(.tk-tabrow),
  .over-sessions :global(.tk-split-divider),
  .over-sessions :global(.tk-fold-strip) {
    pointer-events: auto;
  }
</style>
