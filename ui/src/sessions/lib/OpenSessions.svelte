<script lang="ts">
  /**
   * What is open now, under Pinned (owner, 2026-12-29): this window's terminals, files of hosts and databases, in their
   * tabs' order. A click goes to the tab, where a host's row opens another; × closes it, asking as the tab does. There
   * only while something is open. Folded or open is remembered, as Pinned.
   */
  import { fadeMotion, heightMotion } from '@krosis/theme-kit/svelte';
  import { onMount } from 'svelte';
  import { closeTab } from '$lib/docActions';
  import { layout } from '$lib/layout.svelte';
  import { openTabMenu } from '$lib/tabMenu';
  import { sessions } from './bridge.svelte';
  import Icon from './Icon.svelte';
  import { sessionIcon } from './sessionIcon';
  import { addFoldPart, foldEntries, type MenuItem } from './sidebarFold';
  import { isOpen, stateWords, type Tab, tabs } from './tabs.svelte';

  let { onheadingmenu }: {
    /** The heading's menu: its Expand and Collapse, the sidebar's added by the list. */
    onheadingmenu?: (e: MouseEvent, own: MenuItem[]) => void;
  } = $props();

  const open = $derived(layout.sessionTabs.map((t) => tabs.byId(t.id)).filter((t): t is Tab => !!t && isOpen(t)));

  const SHUT = 'kairo.openSessionsCollapsed';
  let shut = $state(readShut());
  function readShut(): boolean {
    try {
      return localStorage.getItem(SHUT) === '1';
    } catch {
      return false;
    }
  }
  function setShut(v: boolean) {
    shut = v;
    try {
      localStorage.setItem(SHUT, v ? '1' : '0');
    } catch {
      /* not kept: fine */
    }
  }
  onMount(() =>
    addFoldPart('open', {
      canExpand: () => shut && open.length > 0,
      canCollapse: () => false,
      expandAll: () => setShut(false),
      collapseAll: () => {},
    }),
  );

  function go(t: Tab) {
    tabs.focusTab(t.key);
    sessions.focus();
  }
  function menu(e: MouseEvent, t: Tab) {
    e.preventDefault();
    const pane = tabs.paneOf(t.key);
    if (pane) void openTabMenu(pane, t.id, { x: e.clientX, y: e.clientY });
  }
  function close(t: Tab) {
    const pane = tabs.paneOf(t.key);
    if (pane) void closeTab(pane, t.id);
  }
</script>

{#if open.length}
  <section class="open-sessions" aria-label="Open sessions">
    <button
      class="tk-side-heading"
      onclick={() => setShut(!shut)}
      oncontextmenu={(e) => onheadingmenu?.(e, foldEntries({ expand: shut, collapse: !shut }, () => setShut(false), () => setShut(true)))}
      aria-expanded={!shut}
    >
      <span class="tk-chev" class:tk-open={!shut}>›</span>
      <span class="gname">Open sessions</span>
      {#if shut}<span class="tk-badge" transition:fadeMotion>{open.length}</span>{/if}
    </button>
    {#if !shut}
      <div class="group-hosts" transition:heightMotion>
        {#each open as t (t.key)}
          {@const Kind = sessionIcon(t.kind)}
          {@const ended = stateWords(t)}
          <div class="tk-side-row row" class:tk-selected={tabs.current?.key === t.key} title={[t.target ?? '', ended].filter(Boolean).join('\n')} oncontextmenu={(e) => menu(e, t)} role="listitem">
            <button class="main" onclick={() => go(t)} aria-label="Go to {t.title}" aria-current={tabs.current?.key === t.key}>
              <span class="icon" class:database={t.kind === 'database'} style:color={tabs.current?.key === t.key ? null : t.color}><Kind size={13} /></span>
              <span class="name" class:ended={!!ended}>{t.title}</span>
            </button>
            <button class="close" onclick={() => close(t)} aria-label="Close {t.title}" title="Close"><Icon name="close" size={12} /></button>
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .gname,
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* As a host's: more than the sidebar's own indent for a row (theme-kit's .tk-side-list). */
  .open-sessions .tk-side-row.row {
    position: relative;
    padding: 0;
  }
  .main {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 100%;
    padding: 0 8px 0 18px; /* as a host's row */
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .icon {
    display: inline-flex;
    flex: none;
    color: var(--tab-terminal);
  }
  .icon.database {
    color: var(--tab-database);
  }
  .tk-selected .icon {
    color: inherit;
  }
  .name {
    flex: 1;
  }
  .name.ended {
    font-style: italic;
    opacity: 0.6;
  }
  .close {
    position: absolute;
    right: 2px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: var(--radius-sm, 4px);
    background: transparent;
    color: inherit;
    opacity: 0.7;
    visibility: hidden;
  }
  .row:hover .main {
    padding-right: 24px;
  }
  .row:hover .close,
  .close:focus-visible {
    visibility: visible;
  }
  .close:hover {
    background: var(--bg-item-hover);
    opacity: 1;
  }
</style>
