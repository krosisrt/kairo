<script lang="ts">
  import { keysOf } from '$lib/shortcuts';
  /**
   * One pane of the split view: the family's tab row (theme-kit TabRow, TK9) and the document
   * under it. The tab row does the row's behaviour (pinned group, scrolling, the overflow list,
   * drags); this draws the inside of Kairo's tabs and does what its callbacks ask.
   */
  import { Eye, Pin } from '$lib/icons';
  import SessionTab from '$sessions/SessionTab.svelte';
  import { sessions } from '$sessions/bridge.svelte';
  import { tabs as records } from '$sessions/tabs.svelte';
  import { editsInPreview, isWorkbook } from '$lib/preview';
  import { TabRow } from '@krosis/theme-kit/svelte';
  import RegexChecker from './regex/RegexChecker.svelte';
  import { isRegexChecker } from '$lib/regexcheck/store.svelte';
  import { isGuide } from '$lib/guide/store.svelte';
  import LabelDots from './LabelDots.svelte';
  import MainPanel from './MainPanel.svelte';
  import { layout, type Tab } from '$lib/layout.svelte';
  import { fileKinds, kindIcon } from '$lib/fileKind.svelte';
  import { documents } from '$lib/documents.svelte';
  import { labelWords } from '$lib/labels';
  import { labels } from '$lib/labels.svelte';
  import { closeTab } from '$lib/docActions';
  import { openTabMenu } from '$lib/tabMenu';
  import { openNewMenu } from '$lib/newMenu';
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

  const NEW_TAB = 'Open in a new tab';
  const pane = $derived(layout.paneById(paneId));
  const tabs = $derived(pane?.tabs ?? []);
  const activeId = $derived(pane?.activeTabId ?? null);
  const activeTab = $derived(tabs.find((t) => t.id === activeId) ?? null);
  const activePath = $derived(activeTab && !activeTab.session ? activeTab.path : null);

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

  /** What a tab is called: a session's name, a file's. */
  const label = (t: Tab) => t.session?.title ?? fileName(t.path);

  function title(t: Tab): string {
    if (t.session) return sessions.ui?.tooltip(t.id) ?? t.session.title;
    if (t.path.startsWith('untitled:')) return `${fileName(t.path)} · untitled, not saved yet`;
    if (isRegexChecker(t.path)) return 'Regex Checker';
    if (isGuide(t.path)) return 'Kairo Guide';
    return [t.path, labelWords(labels.of(t.path))].filter(Boolean).join('\n');
  }

  /** A rendered view of a file that opens as text (an Excel file opens as its table). */
  const isPreview = (t: Tab) => t.mode === 'preview' && !isWorkbook(t.path);
  /** An empty pane beside others can be closed (its ×, ⌘W, its bar's menu). */
  const closable = $derived(tabs.length === 0 && layout.paneCount > 1);

  let row = $state<HTMLElement | null>(null);
  /** The + after the last tab: a menu under it. */
  function newTab() {
    const r = row?.querySelector(`[aria-label="${NEW_TAB}"]`)?.getBoundingClientRect();
    if (r) void openNewMenu(paneId, { x: r.left, y: r.bottom + 2 });
  }

  function paneMenu(at: { x: number; y: number }) {
    void showContextMenu([
      { label: 'Close Pane', accelerator: keysOf('closeTab'), action: () => layout.closePane(paneId) },
    ], at);
  }
</script>

{#snippet tabInside(t: Tab)}
  {#if t.session}
    <SessionTab id={t.id} session={t.session} pinned={t.pinned} />
  {:else}{@render fileInside(t)}{/if}
{/snippet}

{#snippet fileInside(t: Tab)}
  {@const Icon = isPreview(t) ? Eye : kindIcon(fileKinds.of(t.path))}
  {@const dirty = (t.mode === 'source' || editsInPreview(t.path)) && documents.isDirty(t.path)}
  <!-- The file's icon in the sidebar, in the colour of documents (app.css); an eye for a preview.
       A pinned tab is the icon only, like a browser's: close or unpin it from its menu. -->
  <span class="kind" style:color={labels.look(t.path)?.colour ?? null} title={isPreview(t) && !t.pinned ? 'Live preview' : undefined}><Icon size={13} /></span>
  {#if t.pinned}
    {#if dirty}<span class="tk-tab-dot" aria-label="Unsaved changes"></span>{/if}
  {:else}
    {#if dirty}<span class="dirty-dot" aria-label="Unsaved changes"></span>{/if}
    {@const parts = nameParts(t.path)}
    <span class="tab-name"><span class="tab-stem">{parts.stem}</span><span class="tab-ext">{parts.ext}</span></span>
  {/if}
{/snippet}

{#snippet listRow(t: Tab)}
  <span class="list-badge">
    {#if isPreview(t) && !(editsInPreview(t.path) && documents.isDirty(t.path))}<Eye size={11} />{:else if documents.isDirty(t.path)}<span class="dirty-dot" aria-label="Unsaved changes"></span>{:else if t.pinned}<Pin size={10} />{/if}
  </span>
  <span class="list-name">{label(t)}</span>
  {#if !t.session}<LabelDots path={t.path} />{/if}
  <span class="tk-tabrow-list-detail">{t.session && !t.session.file ? (t.session.target ?? '') : parentDir(t.session?.file ?? t.path)}</span>
{/snippet}

<!-- A session's active tab joins its terminal: the host's own background, and text to read on it. -->
<div class="row" bind:this={row}>
<TabRow
  {paneId}
  {tabs}
  {activeId}
  tab={tabInside}
  {listRow}
  {label}
  {title}
  colour={(t) => (t.session ? records.byId(t.id)?.color : labels.look(t.path)?.colour) ?? null}
  background={(activeTab?.session && records.byId(activeTab.id)?.bg) || null}
  onselect={(t) => { layout.selectTab(paneId, t.id); sessions.focus(); }}
  onclose={(t) => void closeTab(paneId, t.id, { autoSave: settings.autoSaveOnBlur })}
  oncontextmenu={(t, at) => void openTabMenu(paneId, t.id, at)}
  onnew={newTab}
  newLabel={NEW_TAB}
  onclosepane={closable ? () => layout.closePane(paneId) : undefined}
  onpanemenu={closable ? paneMenu : undefined}
/>
</div>

<div class="tk-pane-body pane-body">
  {#if activeTab?.session}
    <!-- The sessions' layer shows through (docs/one-app/PLAN.md §2.1; EditorArea lets the pointer pass). -->
    <div class="session-hole"></div>
  {:else if isRegexChecker(activePath)}
    <RegexChecker path={activePath!} {settings} />
  {:else if isGuide(activePath)}
    <!-- A chunk of its own, with the pages in it. -->
    {#await import('./guide/Guide.svelte') then { default: Guide }}<Guide {settings} />{/await}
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
  .row {
    display: contents;
  }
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

  /* What the tab holds: a document. */
  .kind {
    display: flex;
    align-items: center;
    color: var(--tab-document);
    flex-shrink: 0;
  }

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
