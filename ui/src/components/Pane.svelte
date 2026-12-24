<script lang="ts">
  /**
   * One pane of the split view: the family's tab row (theme-kit TabRow, TK9) and the document
   * under it. The tab row does the row's behaviour (pinned group, scrolling, the overflow list,
   * drags); this draws the inside of Kairo's tabs and does what its callbacks ask.
   */
  import { Eye, Pin, Table2 } from 'lucide-svelte';
  import { isTableFile } from '$lib/table/csv';
  import { TabRow } from '@krosis/theme-kit/svelte';
  import RegexChecker from './regex/RegexChecker.svelte';
  import { isRegexChecker } from '$lib/regexcheck/store.svelte';
  import MainPanel from './MainPanel.svelte';
  import { layout, type Tab } from '$lib/layout.svelte';
  import { fileKinds, kindIcon, kindClass } from '$lib/fileKind.svelte';
  import { documents } from '$lib/documents.svelte';
  import { closeTab } from '$lib/docActions';
  import { openTabMenu } from '$lib/tabMenu';
  import { showContextMenu } from '$lib/contextMenu';
  import type { AppSettings } from '$lib/settings';

  interface Props {
    paneId: string;
    query: string;
    settings: AppSettings;
    /** True when this is the focused pane (gates window-level shortcuts). */
    active: boolean;
  }
  let { paneId, query, settings, active }: Props = $props();

  const pane = $derived(layout.paneById(paneId));
  const tabs = $derived(pane?.tabs ?? []);
  const activeId = $derived(pane?.activeTabId ?? null);
  const activeTab = $derived(tabs.find((t) => t.id === activeId) ?? null);
  const activePath = $derived(activeTab?.path ?? null);

  function fileName(path: string): string {
    return path.split('/').pop() ?? path;
  }

  /** Name and extension apart, so a squeezed tab cuts the name but keeps ".md". */
  function nameParts(path: string): { stem: string; ext: string } {
    const name = fileName(path);
    const dot = name.lastIndexOf('.');
    return dot > 0 ? { stem: name.slice(0, dot), ext: name.slice(dot) } : { stem: name, ext: '' };
  }

  /** Parent folder, dimmed in the overflow list, to tell same-named files apart. */
  function parentDir(path: string): string {
    const parts = path.split('/');
    parts.pop();
    return parts.pop() ?? '';
  }

  function title(t: Tab): string {
    if (t.path.startsWith('untitled:')) return `${fileName(t.path)} · untitled, not saved yet`;
    if (isRegexChecker(t.path)) return 'Regex Checker';
    return t.path;
  }

  /** An empty pane beside others can be closed (its ×, ⌘W, its bar's menu). */
  const closable = $derived(tabs.length === 0 && layout.paneCount > 1);

  function paneMenu(at: { x: number; y: number }) {
    void showContextMenu([
      { label: 'Close Pane', accelerator: 'CmdOrCtrl+W', action: () => layout.closePane(paneId) },
    ], at);
  }
</script>

{#snippet previewIcon(t: Tab, size: number)}
  {#if isTableFile(t.path)}<Table2 {size} />{:else}<Eye {size} />{/if}
{/snippet}

{#snippet tabInside(t: Tab)}
  {@const kind = fileKinds.of(t.path)}
  {@const Icon = kindIcon(kind)}
  {#if t.pinned}
    <!-- Like a browser's pinned tab: the icon only, in the colour of the file's row in the
         sidebar; close or unpin it from its menu. -->
    <span class="pin-icon {kindClass(kind)}">
      {#if t.mode === 'preview'}{@render previewIcon(t, 13)}{:else}<Icon size={13} />{/if}
    </span>
    {#if (t.mode === 'source' || isTableFile(t.path)) && documents.isDirty(t.path)}
      <span class="tk-tab-dot" aria-label="Unsaved changes"></span>
    {/if}
  {:else}
    {#if t.mode === 'preview'}
      <span class="preview-badge" title={isTableFile(t.path) ? 'Table' : 'Live preview'}>{@render previewIcon(t, 11)}</span>
    {/if}
    {#if (t.mode === 'source' || isTableFile(t.path)) && documents.isDirty(t.path)}
      <span class="dirty-dot" aria-label="Unsaved changes"></span>
    {/if}
    {@const parts = nameParts(t.path)}
    <span class="tab-name"><span class="tab-stem">{parts.stem}</span><span class="tab-ext">{parts.ext}</span></span>
  {/if}
{/snippet}

{#snippet listRow(t: Tab)}
  <span class="list-badge">
    {#if t.mode === 'preview' && !(isTableFile(t.path) && documents.isDirty(t.path))}{@render previewIcon(t, 11)}{:else if documents.isDirty(t.path)}<span class="dirty-dot" aria-label="Unsaved changes"></span>{:else if t.pinned}<Pin size={10} />{/if}
  </span>
  <span class="list-name">{fileName(t.path)}</span>
  <span class="tk-tabrow-list-detail">{parentDir(t.path)}</span>
{/snippet}

<TabRow
  {paneId}
  {tabs}
  {activeId}
  tab={tabInside}
  {listRow}
  label={(t) => fileName(t.path)}
  {title}
  onselect={(t) => layout.selectTab(paneId, t.id)}
  onclose={(t) => void closeTab(paneId, t.id, { autoSave: settings.autoSaveOnBlur })}
  oncontextmenu={(t, at) => void openTabMenu(paneId, t.id, at)}
  onclosepane={closable ? () => layout.closePane(paneId) : undefined}
  onpanemenu={closable ? paneMenu : undefined}
/>

<div class="tk-pane-body pane-body">
  {#if isRegexChecker(activePath)}
    <RegexChecker path={activePath!} {settings} />
  {:else}
    <MainPanel
      filePath={activePath}
      tabId={activeTab?.id ?? null}
      {query}
      {settings}
      {active}
      forcePreview={activeTab?.mode === 'preview'}
      onSaveAs={(newPath) => { if (activeId) layout.setTabPath(paneId, activeId, newPath); }}
      onOpenPreview={() => { if (activePath) layout.openPreview(activePath); }}
    />
  {/if}
</div>

<style>
  .pane-body {
    display: flex;
    overflow: hidden;
  }

  /* The inside of a tab: Kairo's marks and name (the box, text and close button are theme-kit's
     .tk-tabrow .tk-tab). The name gives up its stem before its extension. */
  .tab-name {
    display: flex;
    min-width: 0;
    flex: 1 1 auto;
  }
  .tab-stem {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tab-ext { flex-shrink: 0; }

  .dirty-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent, #007aff);
    flex-shrink: 0;
  }

  /* A rendered live preview rather than the source. */
  .preview-badge {
    display: flex;
    align-items: center;
    color: var(--accent-line, #007aff);
    flex-shrink: 0;
  }

  /* Pinned: the file kind's colour (.kind-* in app.css), dimmed at rest. */
  .pin-icon {
    display: flex;
    align-items: center;
    opacity: 0.7;
  }
  :global(.tk-tab:hover) .pin-icon,
  :global(.tk-tab.tk-active) .pin-icon { opacity: 1; }

  /* A row of the overflow list. */
  .list-badge {
    display: flex;
    align-items: center;
    width: 12px;
    flex-shrink: 0;
    color: var(--accent-line, #007aff);
  }
  .list-name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
