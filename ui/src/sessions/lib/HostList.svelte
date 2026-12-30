<script lang="ts">
  /** The sidebar's Hosts view (Sidebar.svelte has its width and its slide): the hosts of ~/.ssh/config
   *  and Skein's own in their groups, Pinned, the tunnels, and a footer. */
  import { onMount } from 'svelte';
  import { databaseText, groupHosts, hosts, isDatabase, NO_FOLDER, isMissing, kindIcon, kindTag, needsReview, runsHere, runsText, stateText, viaText, type Host } from './hosts.svelte';
  import LucideIcon from './LucideIcon.svelte';
  import { withKey } from '$lib/shortcuts';
  import Icon from './Icon.svelte';
  import { addDropZone, beginDrag, drag, fadeMotion, heightMotion } from '@krosis/theme-kit/svelte';
  import { listInsertionIndex } from '@krosis/theme-kit';
  import OpenSessions from './OpenSessions.svelte';
  import TunnelList from './TunnelList.svelte';
  import { tunnels, type TunnelInfo } from './tunnels.svelte';
  import type { OpenHere } from './tabs.svelte';
  import { addFoldPart, foldEntries, withAll, type MenuItem } from './sidebarFold';

  let {
    mod = '⌘',
    sessions = 0,
    openCounts,
    onconnect,
    oninfo,
    onlocal,
    onadd,
    onreview,
    ondrag,
    onmenu,
    ontunnelmenu,
    onaddtunnel,
    onsidemenu,
    onwarnings,
    warningsOpen = false,
    foldermenu,
    onmove,
    onfoldermove,
  }: {
    /** The shortcut key's name: ⌘ on macOS, Ctrl+ elsewhere. */
    mod?: string;
    /** Open sessions (panes), for the footer's status line. */
    sessions?: number;
    /** What is open of each host, by its alias. */
    openCounts: Record<string, OpenHere>;
    onconnect: (host: Host) => void;
    oninfo: (host: Host) => void;
    onlocal: () => void;
    /** The footer's +: its menu (New SSH Host…, Quick Connect…, Sync…), under the button
     *  (SKEIN-40: always shown, writing on or off). */
    onadd: (x: number, y: number) => void;
    /** The banner's Review…: the sync's review sheet (SKEIN-40). */
    onreview?: () => void;
    /** A press on a host (null: Local shell): it may become a drag (SKEIN-9). */
    ondrag: (e: PointerEvent, host: Host | null) => void;
    /** A host's right-click menu (Connect, Pin / Unpin, Details), at a point in the window. */
    onmenu?: (host: Host, x: number, y: number) => void;
    /** A tunnel's menu (SKEIN-23), and New tunnel… in the Tunnels section. */
    ontunnelmenu: (t: TunnelInfo, x: number, y: number) => void;
    onaddtunnel: () => void;
    /** A menu of the sidebar's own (a heading, the space under the list: SKEIN-36), its
     *  entries ready, at a point in the window. */
    onsidemenu?: (items: MenuItem[], x: number, y: number) => void;
    /** The footer's warning icon: opens or closes the popover, its lower left corner there. */
    onwarnings?: (x: number, y: number) => void;
    warningsOpen?: boolean;
    /** A folder's own entries (New Host Here…, Rename…, Delete…: SKEIN-62); null: the space
     *  under the list. */
    foldermenu?: (folder: string | null) => MenuItem[];
    /** A host dropped on a folder (null: "Hosts"). */
    onmove?: (host: Host, folder: string | null) => void;
    /** A folder dropped before the one at `index` of the folders (their number: last). */
    onfoldermove?: (folder: string, index: number) => void;
  } = $props();

  // ---------------------------------------------------------------------------
  // Pinned (theme-kit TK11, owner 2026-12-13): shortcuts at the top, each host staying in its
  // group too; hidden when empty, shown while a host is dragged so it can be dropped there.
  // ---------------------------------------------------------------------------
  const pinned = $derived(hosts.list.pinned);
  let pinnedEl = $state<HTMLElement | null>(null);
  /** A host is being dragged (theme-kit's drag): Pinned takes it. */
  const pinDrag = $derived(drag.source?.kind === 'host' && !!drag.source.data);
  /** The pointer is over Pinned with a host (theme-kit's drop zone, below). */
  const pinOver = $derived(pinDrag && !!pinnedEl && drag.zone?.el === pinnedEl);
  // Folded to its heading (owner, 2026-12-13; as Kairo's, oculus 83a2395): remembered on this
  // machine, a convenience as the groups' folding is. Folded, a host dropped on it goes last.
  const PINNED_SHUT = 'skein.pinnedCollapsed';
  let pinnedShut = $state(readPinnedShut());
  function readPinnedShut(): boolean {
    try {
      return localStorage.getItem(PINNED_SHUT) === '1';
    } catch {
      return false;
    }
  }
  function setPinnedShut(shut: boolean) {
    pinnedShut = shut;
    try {
      localStorage.setItem(PINNED_SHUT, pinnedShut ? '1' : '0');
    } catch {
      /* not kept */
    }
  }
  const togglePinned = () => setPinnedShut(!pinnedShut);
  /** Where a host dropped in Pinned at `y` goes. */
  function indexAt(y: number): number {
    if (pinnedShut) return pinned.length;
    const rows = [...(pinnedEl?.querySelectorAll<HTMLElement>('[data-pinned]') ?? [])].map((el) => el.getBoundingClientRect());
    return listInsertionIndex(y, rows);
  }
  const dropAt = $derived(pinOver ? indexAt(drag.y) : -1);
  // Pinned takes a dragged host through theme-kit's one drag (rc.5, addDropZone): dropped
  // there, it is pinned at that place, or moved there when already pinned.
  $effect(() => {
    const el = pinnedEl;
    if (!el) return;
    return addDropZone({
      el,
      check: (s) => (s.kind === 'host' && s.data ? { ok: true } : null),
      drop: (s, _x, y) => hosts.pin((s.data as Host).alias, indexAt(y)),
    });
  });

  /** A right press would select the word under the pointer in WebKit (the Mac look: "-" of lab-03). */
  function noWordSelect(e: MouseEvent) {
    if (e.button === 2 || (e.button === 0 && e.ctrlKey)) e.preventDefault();
  }

  function menu(e: MouseEvent, h: Host) {
    if (!onmenu) return;
    e.preventDefault();
    onmenu(h, e.clientX, e.clientY);
  }

  const groups = $derived.by(() => {
    const g = groupHosts(hosts.list.hosts, hosts.list.folders);
    // "Hosts" takes a host out of its folder: there to drop on while one is dragged.
    if (pinDrag && (drag.source?.data as Host).group !== null && !g.some((x) => x.name === NO_FOLDER)) g.unshift({ name: NO_FOLDER, hosts: [] });
    return g;
  });

  // ---------------------------------------------------------------------------
  // A host dragged onto a folder, anywhere over its heading or rows, moves there (SKEIN-62;
  // STYLE.md "Dropping on a group"). Pinned and the terminals take it as before.
  // ---------------------------------------------------------------------------
  let scrollEl = $state<HTMLElement | null>(null);
  function folderZone(el: HTMLElement, name: string) {
    const off = addDropZone({
      el,
      check: (s, _x, y) => {
        const h = s.kind === 'host' ? (s.data as Host | null) : null;
        const r = scrollEl?.getBoundingClientRect();
        // A part scrolled out of sight takes nothing.
        if (!h?.id || !r || y < r.top || y >= r.bottom) return null;
        return (h.group ?? NO_FOLDER) === name ? null : { ok: true };
      },
      drop: (s) => onmove?.(s.data as Host, name === NO_FOLDER ? null : name),
    });
    return { destroy: off };
  }
  // ---------------------------------------------------------------------------
  // A folder dragged by its heading goes between the others (OCU-102). "Hosts" stays first.
  // ---------------------------------------------------------------------------
  const folderDrag = $derived(drag.source?.kind === 'folder');
  /** The folders' own sections, in the list's order. */
  const folderEls = () => [...(scrollEl?.querySelectorAll<HTMLElement>('[data-folder]') ?? [])].filter((el) => el.dataset.folder !== NO_FOLDER);
  const folderIndexAt = (y: number) => listInsertionIndex(y, folderEls().map((el) => el.getBoundingClientRect()));
  /** The folder the dragged one goes before; '' after the last; null: it stays where it is. */
  const folderBefore = $derived.by(() => {
    if (!folderDrag || drag.zone?.el !== scrollEl) return null;
    const names = folderEls().map((el) => el.dataset.folder);
    const [at, from] = [folderIndexAt(drag.y), names.indexOf(drag.source!.id)];
    return at === from || at === from + 1 ? null : (names[at] ?? '');
  });
  const lastFolder = $derived(groups.at(-1)?.name);
  $effect(() => {
    const el = scrollEl;
    if (!el) return;
    return addDropZone({
      el,
      check: (s) => (s.kind === 'folder' ? { ok: true } : null),
      drop: (s, _x, y) => onfoldermove?.(s.id, folderIndexAt(y)),
    });
  });
  const dropFolder = $derived(pinDrag ? (drag.zone?.el.dataset.folder ?? null) : null);
  // Near the list's top or bottom edge, a dragged host or folder scrolls it.
  $effect(() => {
    if (!pinDrag && !folderDrag) return;
    let frame = requestAnimationFrame(function step() {
      const r = scrollEl?.getBoundingClientRect();
      if (scrollEl && r && drag.x >= r.left && drag.x < r.right) {
        if (drag.y >= r.top && drag.y < r.top + 28) scrollEl.scrollTop -= 6;
        else if (drag.y < r.bottom && drag.y >= r.bottom - 28) scrollEl.scrollTop += 6;
      }
      frame = requestAnimationFrame(step);
    });
    return () => cancelAnimationFrame(frame);
  });
  const hostCount = $derived(hosts.list.hosts.length);
  const reviewCount = $derived(hosts.list.review?.length ?? 0);

  // Collapsed groups, remembered across restarts (owner, 2026-11-20). Kept in the browser's
  // storage: a per-window convenience, not a setting.
  // The user's choice per group (true: collapsed); a group without one follows the config's
  // `#: group collapsed` (DESIGN §4a). The first format, a list of collapsed names, is still read.
  const COLLAPSED = 'skein.collapsedGroups';
  let choices = $state<Record<string, boolean>>(readCollapsed());
  function readCollapsed(): Record<string, boolean> {
    try {
      const v = JSON.parse(localStorage.getItem(COLLAPSED) ?? '{}');
      if (Array.isArray(v)) return Object.fromEntries(v.filter((x) => typeof x === 'string').map((x) => [x, true]));
      if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).filter(([, b]) => typeof b === 'boolean')) as Record<string, boolean>;
      return {};
    } catch {
      return {};
    }
  }
  const meta = (name: string) => hosts.folder(name);
  const isCollapsed = (name: string) => choices[name] ?? meta(name)?.collapsed ?? false;
  /** Folds (`shut`) or opens the groups `names`, remembered as a click on each would be. */
  function setShut(names: string[], shut: boolean) {
    choices = { ...choices, ...Object.fromEntries(names.map((n) => [n, shut])) };
    try {
      localStorage.setItem(COLLAPSED, JSON.stringify(choices));
    } catch {
      /* not kept */
    }
  }
  const toggle = (name: string) => setShut([name], !isCollapsed(name));
  /** A folder renamed: folded or open as it was. */
  export function folderRenamed(from: string, to: string) {
    if (choices[from] !== undefined) setShut([to], choices[from]);
  }

  // Folding from the menus (SKEIN-36, ./sidebarFold): the groups open and shut with Expand All
  // and Collapse All; Pinned opens with Expand All and stays as it is with Collapse All.
  onMount(() => {
    const offGroups = addFoldPart('groups', {
      canExpand: () => groups.some((g) => isCollapsed(g.name)),
      canCollapse: () => groups.some((g) => !isCollapsed(g.name)),
      expandAll: () => setShut(groups.map((g) => g.name), false),
      collapseAll: () => setShut(groups.map((g) => g.name), true),
    });
    const offPinned = addFoldPart('pinned', {
      canExpand: () => pinned.length > 0 && pinnedShut,
      canCollapse: () => false,
      expandAll: () => setPinnedShut(false),
      collapseAll: () => {},
    });
    return () => {
      offGroups();
      offPinned();
    };
  });

  /** A heading's menu (its own Expand and Collapse first), or the space under the list's. */
  function sideMenu(e: MouseEvent, own: MenuItem[]) {
    if (!onsidemenu) return;
    e.preventDefault();
    e.stopPropagation();
    onsidemenu(withAll(own), e.clientX, e.clientY);
  }

  function subtitle(h: Host): string {
    // A local shell profile or a command (SKEIN-46): what it runs.
    if (runsHere(h.kind)) return runsText(h.kind, h.params);
    // A database (SKEIN-68): its address, as its ssh host sees it, or its file.
    if (isDatabase(h.kind) && h.params) {
      const { via } = h.params as { via?: string | null };
      return [databaseText(h.kind, h.params), via ? `via ${via}` : ''].filter(Boolean).join(' · ');
    }
    const target = h.hostName ?? h.aliases[0] ?? '';
    // The route from ssh -G when known (patterns and Match count, nested jump hosts: SKEIN-26);
    // the host's own ProxyJump line until then.
    return [h.user ? `${h.user}@${target}` : target, viaText(hosts.routes[h.alias], h.proxyJump)].filter(Boolean).join(' · ');
  }
</script>

<!-- What is open of a host, counted: green while connected, amber when one dropped. -->
{#snippet openCount(o: OpenHere | undefined)}
  {#if o}<span class="tk-badge" class:up={o.look === 'up'} class:dropped={o.look === 'dropped'} title={o.words}>{o.count}</span>{/if}
{/snippet}

<nav class="hosts" aria-label="Hosts">
  <!-- The sync's questions (SKEIN-40): a host gone from the config, a block edited outside
       Skein, a name taken. Nothing changes until the review sheet's choices. -->
  {#if reviewCount}
    <div class="tk-banner tk-warn review-banner" role="status">
      <LucideIcon name="triangle-alert" size={13} />
      <span class="tk-banner-text">~/.ssh/config changed: {reviewCount} to review</span>
      <button class="tk-btn" onclick={() => onreview?.()}>Review…</button>
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="scroll tk-scroll tk-side-list tk-side-sections" bind:this={scrollEl} oncontextmenu={(e) => !e.defaultPrevented && sideMenu(e, foldermenu?.(null) ?? [])}>
    {#if hosts.loaded && hosts.list.hosts.length === 0}
      <p class="empty">No hosts yet. Add one with + below; its Quick Connect takes an alias or user@host:port.</p>
    {/if}
    {#if hosts.list.storeError}
      <p class="warning">The connection store could not be opened ({hosts.list.storeError}): the list is ~/.ssh/config's alone.</p>
    {/if}
    {#if pinned.length || pinDrag}
      <section class="tk-side-pinned" class:tk-drop-here={pinOver && (!pinned.length || pinnedShut)} bind:this={pinnedEl} aria-label="Pinned hosts">
        <button
          class="tk-side-heading"
          onclick={togglePinned}
          oncontextmenu={(e) =>
            sideMenu(e, foldEntries({ expand: pinnedShut && pinned.length > 0, collapse: !pinnedShut }, () => setPinnedShut(false), () => setPinnedShut(true)))}
          aria-expanded={!pinnedShut}
        >
          <span class="tk-chev" class:tk-open={!pinnedShut}>›</span>
          <span class="gname">Pinned</span>
          {#if pinnedShut && pinned.length}<span class="tk-badge" transition:fadeMotion>{pinned.length}</span>{/if}
        </button>
        {#if !pinned.length}<p class="tk-side-pinned-hint">Drop a host here to pin it</p>{/if}
        {#if !pinnedShut && pinned.length}
        <div class="group-hosts" transition:heightMotion>
        {#each pinned as alias, i (alias)}
          {@const h = hosts.find(alias)}
          {#if dropAt === i}<div class="tk-side-dropline"></div>{/if}
          {#if h}
            <div class="tk-side-row host" class:tk-missing={isMissing(h)} data-pinned title={[subtitle(h), stateText(h)].filter(Boolean).join('\n')} oncontextmenu={(e) => menu(e, h)} onmousedown={noWordSelect} role="listitem">
              <button class="host-main" onpointerdown={(e) => ondrag(e, h)} onclick={() => onconnect(h)} aria-label="Connect to {h.alias}">
                {#if h.icon || kindIcon(h.kind)}
                  <span class="icon"><LucideIcon name={h.icon ?? kindIcon(h.kind)} size={13} color={h.iconColor ?? h.tabColor ?? 'currentColor'} /></span>
                {:else}
                  <span class="dot" style:background={h.tabColor ?? 'var(--text-tertiary)'}></span>
                {/if}
                <span class="name" style:color={h.textColor || null}>{h.title ?? h.alias}</span>
                {#if needsReview(h)}<span class="review-mark" aria-label={stateText(h)}><LucideIcon name="triangle-alert" size={11} /></span>{/if}
                {#if tunnels.runningHosts.has(h.alias)}<span class="tunnel-mark" title="Tunnels running"><Icon name="tunnel" size={11} /></span>{/if}
                {@render openCount(openCounts[h.alias])}
              </button>
              <button class="info" onclick={() => hosts.unpin(alias)} aria-label="Unpin {alias}" title="Unpin"><Icon name="close" size={12} /></button>
            </div>
          {:else}
            <!-- Not a host any more (removed from Skein too): shown dimmed, never dropped silently. -->
            <div class="tk-side-row host gone tk-missing" data-pinned title="{alias} is no longer a host" role="listitem">
              <span class="dot"></span>
              <span class="name">{alias}</span>
              <button class="info" onclick={() => hosts.unpin(alias)} aria-label="Unpin {alias}" title="Unpin"><Icon name="close" size={12} /></button>
            </div>
          {/if}
        {/each}
        {#if dropAt === pinned.length}<div class="tk-side-dropline"></div>{/if}
        </div>
        {/if}
      </section>
    {/if}
    <OpenSessions onheadingmenu={sideMenu} />
    <TunnelList onmenu={ontunnelmenu} onadd={onaddtunnel} onheadingmenu={sideMenu} />
    {#each groups as g (g.name)}
      {@const shut = isCollapsed(g.name)}
      {@const gm = meta(g.name)}
      <section class="tk-side-group" class:tk-drop-here={dropFolder === g.name} class:moving={folderDrag && drag.source?.id === g.name} data-folder={g.name} use:folderZone={g.name}>
        {#if folderBefore === g.name}<div class="tk-side-dropline between"></div>{:else if folderBefore === '' && g.name === lastFolder}<div class="tk-side-dropline between after"></div>{/if}
        <button
          class="tk-side-heading"
          onpointerdown={(e) => g.name !== NO_FOLDER && beginDrag(e, { kind: 'folder', id: g.name, label: g.name, colour: gm?.color ?? null })}
          onclick={() => toggle(g.name)}
          oncontextmenu={(e) =>
            sideMenu(e, [...foldEntries({ expand: shut, collapse: !shut }, () => setShut([g.name], false), () => setShut([g.name], true)), ...(foldermenu?.(g.name) ?? [])])}
          aria-expanded={!shut}
          title={g.name}
        >
          <span class="tk-chev" class:tk-open={!shut}>›</span>
          {#if gm?.icon || gm?.color}<span class="tk-side-icon"><LucideIcon name={gm.icon ?? 'folder'} size={13} color={gm.color ?? 'currentColor'} /></span>{/if}
          <span class="gname">{g.name}</span>
          {#if shut}<span class="tk-badge" transition:fadeMotion>{g.hosts.length}</span>{/if}
        </button>
        {#if !shut}
        <div class="group-hosts" transition:heightMotion>
        {#each g.hosts as h (h.alias)}
          <div class="tk-side-row host" class:tk-missing={isMissing(h)} title={[h.title ? `${h.alias} · ${subtitle(h)}` : subtitle(h), stateText(h), ...h.notes].filter(Boolean).join('\n')} oncontextmenu={(e) => menu(e, h)} onmousedown={noWordSelect} role="listitem">
            <button class="host-main" onpointerdown={(e) => ondrag(e, h)} onclick={() => onconnect(h)} aria-label="Connect to {h.alias}">
              {#if h.icon || kindIcon(h.kind)}
                <span class="icon"><LucideIcon name={h.icon ?? kindIcon(h.kind)} size={13} color={h.iconColor ?? h.tabColor ?? 'currentColor'} /></span>
              {:else}
                <span class="dot" style:background={h.tabColor ?? 'var(--text-tertiary)'}></span>
              {/if}
              <span class="name" style:color={h.textColor || null}>{h.title ?? h.alias}</span>
              {#if needsReview(h)}<span class="review-mark" aria-label={stateText(h)}><LucideIcon name="triangle-alert" size={11} /></span>{/if}
              {#if kindTag(h.kind, h.params)}<span class="kind-tag" class:plain={kindTag(h.kind, h.params) === 'FTP'} title={kindTag(h.kind, h.params) === 'FTP' ? 'FTP: unencrypted, kept in Kairo' : `${kindTag(h.kind, h.params)}: kept in Kairo`}>{kindTag(h.kind, h.params)}</span>
              {/if}
              {#if tunnels.runningHosts.has(h.alias)}<span class="tunnel-mark" title="Tunnels running"><Icon name="tunnel" size={11} /></span>{/if}
              {@render openCount(openCounts[h.alias])}
            </button>
            <button class="info" onclick={() => oninfo(h)} aria-label="Settings and details for {h.alias}" title="Details and settings"
              ><Icon name="info" size={13} /></button
            >
          </div>
        {:else}
          <p class="no-hosts">No hosts: drag one here</p>
        {/each}
        </div>
        {/if}
      </section>
    {/each}

    {#if hosts.list.patterns.length > 0}
      <section>
        <h3 class="tk-side-heading">Patterns (apply via ssh -G)</h3>
        {#each hosts.list.patterns as p (p.file + p.line)}
          <div class="tk-side-row pattern" title="{p.file}:{p.line}">Host {p.patterns.join(' ')}</div>
        {/each}
      </section>
    {/if}
    {#if hosts.list.matches.length > 0}
      <section>
        <h3 class="tk-side-heading">Match blocks (not read by Kairo)</h3>
        {#each hosts.list.matches as m (m.file + m.line)}
          <div class="tk-side-row pattern" title="{m.file}:{m.line}">Match {m.criteria}</div>
        {/each}
      </section>
    {/if}
  </div>
  <!-- One status line (STYLE.md, Sidebar): the hosts and the sessions, then two small actions. -->
  <div class="tk-side-footer footer">
    <!-- The dot, or with something Skein could not read, the icon that says what (Warnings.svelte). -->
    {#if hosts.list.warnings.length}
      {@const said = hosts.list.warnings.length === 1 ? '1 warning' : `${hosts.list.warnings.length} warnings`}
      <button
        class="tk-icon-btn tk-small warnings-btn"
        onclick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          onwarnings?.(r.left, r.top - 6);
        }}
        aria-haspopup="dialog"
        aria-expanded={warningsOpen}
        aria-label={said}
        title={said}><Icon name="alert" size={13} /></button
      >
    {:else}
      <span class="tk-status-dot"></span>
    {/if}
    <span class="status">{hostCount} {hostCount === 1 ? 'host' : 'hosts'} · {sessions} {sessions === 1 ? 'session' : 'sessions'}</span>
    <button
      class="tk-icon-btn tk-small"
      onpointerdown={(e) => ondrag(e, null)}
      onclick={onlocal}
      aria-label="Local shell"
      title={withKey('Local shell', 'newTerminal')}><Icon name="terminal" size={13} /></button
    >
    <button
      class="tk-icon-btn tk-small"
      onclick={(e) => {
        const r = e.currentTarget.getBoundingClientRect();
        onadd(r.left, r.bottom);
      }}
      aria-label="New host, Quick connect, Sync"
      title="New SSH Host…, Quick Connect…, Sync, Session Logs"><Icon name="plus" size={13} /></button
    >
  </div>
</nav>

<style>
  /* theme-kit draws the sidebar, its headings, rows, counts and footer (.tk-sidebar,
     .tk-side-heading, .tk-side-row, .tk-badge, .tk-side-footer; STYLE.md, Sidebar). */
  .hosts {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    /* As the sidebar's other views: it slides out, not squeezed. */
    min-width: calc(var(--sidebar-w) - 1px);
  }
  .footer {
    flex-shrink: 0;
  }
  .tk-badge.up {
    background: var(--open-up);
    color: var(--on-open);
  }
  .tk-badge.dropped {
    background: var(--open-dropped);
    color: var(--on-open);
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
  }
  section {
    display: flex;
    flex-direction: column;
  }
  /* Where a dragged folder goes: in the gap between two, so that nothing moves under the pointer. */
  .tk-side-group {
    position: relative;
  }
  .tk-side-group.moving {
    opacity: 0.5;
  }
  .tk-side-dropline.between {
    position: absolute;
    top: -5px;
    right: 0;
    left: 0;
    margin: 0 4px;
  }
  .tk-side-dropline.between.after {
    top: auto;
    bottom: -5px;
  }
  h3.tk-side-heading {
    margin: 0;
    padding-left: 22px;
  }
  /* A heading that folds (a group, Pinned) is theme-kit's button.tk-side-heading (rc.6): its
     reset, its hover and its folded count. */
  .gname {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .host-main {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 8px 0 18px; /* the row's own, so that all of it can be clicked */
    background: transparent;
    border: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .icon {
    display: inline-flex;
    flex: none;
    width: 13px;
    color: var(--text-tertiary);
  }
  .dot {
    flex: none;
    width: 7px;
    height: 7px;
    margin: 0 3px;
    border-radius: 50%;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* A host waiting in the review sheet (SKEIN-40): amber, as the banner's icon. */
  .review-mark {
    flex: none;
    display: grid;
    place-items: center;
    color: #ff9500;
  }
  /* A kind that is not ssh (SKEIN-46, PLAN.md: SHELL, CMD, MOSH): a small tag after the name. */
  /* Plain FTP sends the password and files unencrypted (SKEIN-41): its tag says so in colour. */
  .kind-tag.plain {
    border-color: color-mix(in srgb, var(--danger) 55%, transparent);
    color: var(--danger);
  }
  .kind-tag {
    flex: none;
    padding: 0 4px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm, 4px);
    color: var(--text-tertiary);
    font-size: 9px;
    line-height: 13px;
    letter-spacing: 0.04em;
  }
  /* Dimmed as Pinned's missing rows (theme-kit .tk-side-pinned .tk-missing), in the groups too. */
  .tk-side-row.tk-missing {
    opacity: 0.5;
  }
  /* A host with a tunnel running (SKEIN-23): a small ⇄ after its name, the accent's colour. */
  .tunnel-mark {
    flex: none;
    display: grid;
    place-items: center;
    color: var(--accent-line);
  }
  /* The details button: Lucide's info at 13 px, shown while the row is hovered. */
  .info {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    position: absolute;
    right: 2px;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: var(--radius-sm, 4px);
    background: transparent;
    color: var(--text-tertiary);
    visibility: hidden;
  }
  /* It takes no room until it shows: a count ends where the other lists' do. */
  .host:hover .host-main {
    padding-right: 24px;
  }
  .host:hover .info,
  .info:focus-visible {
    visibility: visible;
  }
  .info:hover {
    background: var(--bg-item-hover);
    color: var(--text-primary);
  }
  .scroll .tk-side-row.host {
    position: relative;
    padding: 0;
  }
  .scroll .tk-side-row.host.gone {
    padding: 0 24px 0 18px;
  }
  .pattern {
    color: var(--text-tertiary);
    font-family: var(--font-mono);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .no-hosts {
    margin: 0 4px;
    padding: 3px 8px 3px 37px; /* under the hosts' names */
    color: var(--text-tertiary);
    font-size: 11px;
  }
  .empty,
  .warning {
    margin: 0;
    padding: 2px 10px;
    font-size: 12px;
    color: var(--text-secondary);
  }
  .warning {
    color: var(--group-staging);
    overflow-wrap: anywhere;
  }
  .status {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Green: everything was read cleanly. With warnings, the amber icon is in its place. */
  .tk-status-dot {
    color: #34c759;
  }
  /* Where the dot was; the footer's own padding and gap leave room for its 22 px. */
  .warnings-btn {
    margin: 0 -4px 0 -6px;
    color: var(--group-staging);
  }
</style>
