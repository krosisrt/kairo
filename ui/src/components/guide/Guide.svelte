<script lang="ts">
  /**
   * The guide's tab (lib/guide): its pages on the left with a search, the page, what is on it on the
   * right. The page goes through the sanitizer and the sealed frame as every document does.
   */
  import { onMount, tick } from 'svelte';
  import { ChevronLeft, ChevronRight, PanelLeft } from '$lib/icons';
  import Outline from '../Outline.svelte';
  import Sealed from '$lib/sealed/Sealed.svelte';
  import { guide } from '$lib/guide/pages';
  import { guideState } from '$lib/guide/store.svelte';
  import { anchor, dress, find, follow, here, textFor } from '$lib/guide/view';
  import { loadExtras, renderPieces, sanitizeHtml } from '$lib/render';
  import { OS } from '$lib/shortcuts';
  import type { AppSettings } from '$lib/settings';
  import { iconNode, iconSet, loadIcons } from '$sessions/lucide.svelte';

  let { settings }: { settings: AppSettings } = $props();

  const at = $derived(guideState.at);
  const section = $derived(at.topic ? guide.topics.get(at.topic) : undefined);
  /** A topic nobody has written yet: the first page instead. */
  const missing = $derived(!!at.topic && !section && !at.page);
  const page = $derived(guide.pages.find((p) => p.path === (at.page ?? section?.page)) ?? guide.pages[0]);

  /** Counts what came later: the colours of code blocks. */
  let extras = $state(0);
  void loadIcons();
  $effect(() => { void loadExtras(page.text)?.then(() => extras++); });
  const html = $derived.by(() => {
    void extras;
    void iconSet.icons;
    return sanitizeHtml(dress(renderPieces(textFor(page, OS)).pieces.join(''), guide, OS, iconNode));
  });

  let el = $state<HTMLElement>();
  let activeId = $state<string | null>(null);
  const outline = $derived(page.sections.filter((s) => s.level > 1 && here(s, OS)).map((s) => ({ id: anchor(s.topic), level: s.level, text: s.title })));
  const heading = (id: string) => el?.querySelector<HTMLElement>(`[id="${CSS.escape(id)}"]`);

  // To the place asked for: once the page is in, and when the same one is asked for again.
  let placed: unknown = null;
  $effect(() => {
    const to = at;
    const view = el;
    void html;
    if (!view) return;
    void tick().then(() => {
      if (to === placed) return;
      placed = to;
      const target = to.top === undefined && to.topic ? heading(anchor(to.topic)) : null;
      // The first heading: the page from its very top.
      if (target && target.tagName !== 'H1') target.scrollIntoView({ block: 'start' });
      else view.scrollTo(0, to.top ?? 0);
      seen();
    });
  });

  function seen() {
    if (!el) return;
    guideState.top = el.scrollTop;
    const top = el.getBoundingClientRect().top;
    let now: string | null = null;
    for (const o of outline) {
      const h = heading(o.id);
      if (h && h.getBoundingClientRect().top - top <= 24) now = o.id;
    }
    activeId = now;
  }
  $effect(() => {
    const view = el;
    if (!view) return;
    let raf = 0;
    const onScroll = () => { raf ||= requestAnimationFrame(() => { raf = 0; seen(); }); };
    view.addEventListener('scroll', onScroll, { passive: true });
    return () => { view.removeEventListener('scroll', onScroll); cancelAnimationFrame(raf); };
  });
  // Another tab in front, and back again: where it was.
  onMount(() => () => { guideState.at = { ...guideState.at, top: guideState.top }; });

  function onclick(e: MouseEvent) {
    const a = (e.composedPath()[0] as Element | null)?.closest?.('a');
    if (!a) return;
    e.preventDefault();
    const to = follow(guide, page.path, a.getAttribute('href') ?? '');
    if (to) guideState.go(to);
  }

  // ── The pages and the search ──
  /** On a narrow tab the pages are away until the button brings them. */
  let open = $state<boolean | null>(null);
  let query = $state('');
  const hits = $derived(find(guide, query, OS).slice(0, 40));
  const groups = $derived([
    { title: '', pages: guide.pages.filter((p) => !p.path.startsWith('appendices/')) },
    { title: 'To look things up', pages: guide.pages.filter((p) => p.path.startsWith('appendices/')) },
  ]);

  function go(to: { page?: string; topic?: string }) {
    guideState.go(to);
    if (open) open = null;
  }
  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && hits[0]) go({ topic: hits[0].section.topic });
    else if (e.key === 'Escape' && query) { query = ''; e.stopPropagation(); }
  }
</script>

<div class="guide" class:shown={open === true} class:hidden={open === false} data-page={page.path} data-topic={at.topic}>
  <div class="bar">
    <button class="tk-icon-btn" title="Pages" aria-label="Pages" onclick={(e) => {
      const aside = (e.currentTarget as HTMLElement).closest('.guide')?.querySelector<HTMLElement>('.pages');
      open = !aside?.offsetWidth;
    }}><PanelLeft size={15} /></button>
    <button class="tk-icon-btn" title="Back" aria-label="Back" disabled={!guideState.back.length} onclick={() => guideState.goBack()}><ChevronLeft size={16} /></button>
    <button class="tk-icon-btn" title="Forward" aria-label="Forward" disabled={!guideState.forward.length} onclick={() => guideState.goForward()}><ChevronRight size={16} /></button>
    <span class="name">{page.title}</span>
  </div>
  <div class="body">
    <nav class="pages" aria-label="Pages of the guide">
      <input class="search" type="search" placeholder="Search the guide" aria-label="Search the guide" bind:value={query} onkeydown={onSearchKey} spellcheck="false" />
      <div class="list">
        {#if query.trim()}
          {#each hits as h (h.section.topic)}
            <button class="hit" onclick={() => go({ topic: h.section.topic })}>
              <b>{h.section.title}</b>
              {#if h.section.level > 1}<span class="where">{h.page.title}</span>{/if}
              {#if h.around}<span class="around">{h.around}</span>{/if}
            </button>
          {:else}
            <p class="none">Nothing in the guide has all these words.</p>
          {/each}
        {:else}
          {#each groups as g (g.title)}
            {#if g.title}<h3>{g.title}</h3>{/if}
            {#each g.pages as p (p.path)}
              <button class="page" class:on={p === page} aria-current={p === page ? 'page' : undefined} title={p.description} onclick={() => go({ page: p.path })}>{p.title}</button>
            {/each}
          {/each}
        {/if}
      </div>
      <p class="reviewed">Reviewed for Kairo {page.reviewed.version}</p>
    </nav>
    <div class="text">
      {#if missing}<p class="missing">The guide has no page about this yet. Here is what it has.</p>{/if}
      <Sealed label="Kairo Guide" cls="md-view selectable guide-view" style="font-size: {settings.fontSize}px" {html} bind:el {onclick} />
    </div>
    <div class="rail">
      <Outline items={outline} {activeId} label="On this page" emptyText="One part only"
        onSelect={(id) => heading(id)?.scrollIntoView({ block: 'start', behavior: 'smooth' })} />
    </div>
  </div>
</div>

<style>
  .guide { display: flex; flex-direction: column; flex: 1; min-width: 0; min-height: 0; container-type: inline-size; color: var(--text-primary); background: var(--bg-panel); font-size: var(--font-size-sm); }
  .bar { display: flex; align-items: center; gap: 4px; height: 26px; padding: 0 8px; border-bottom: 1px solid var(--border-divider); background: linear-gradient(var(--bg-bar), var(--bg-bar)), var(--bg-panel); }
  .name { margin-left: 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .body { display: flex; flex: 1; min-height: 0; position: relative; }

  .pages { display: flex; flex-direction: column; width: 210px; flex-shrink: 0; min-height: 0; border-right: 1px solid var(--border-divider); background: var(--bg-panel); }
  .search { margin: 8px; padding: 4px 8px; min-width: 0; border-radius: 6px; border: 1px solid var(--border-subtle); background: var(--bg-code); color: var(--text-primary); font: inherit; outline: none; }
  .search:focus { border-color: var(--accent); }
  .list { flex: 1; min-height: 0; overflow-y: auto; padding: 0 6px 8px; }
  .list h3 { margin: 12px 8px 4px; font-size: var(--font-size-xs); font-weight: 600; color: var(--text-secondary); }
  .page, .hit { display: block; width: 100%; padding: 4px 8px; border: none; border-radius: 6px; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .page { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .page:hover, .hit:hover, .page.on { background: var(--bg-item-hover); }
  .page.on { font-weight: 600; }
  .hit { padding: 6px 8px; }
  .hit b, .hit span { display: block; }
  .where, .around { font-size: var(--font-size-xs); color: var(--text-secondary); }
  .around { margin-top: 2px; overflow-wrap: anywhere; }
  .none { margin: 8px; color: var(--text-secondary); }
  .reviewed { margin: 0; padding: 7px 14px; border-top: 1px solid var(--border-divider); font-size: var(--font-size-xs); color: var(--text-secondary); }

  .text { display: flex; flex-direction: column; flex: 1; min-width: 0; }
  .missing { margin: 0; padding: 8px 16px; border-bottom: 1px solid var(--border-divider); background: var(--bg-item-hover); }
  .rail { display: flex; }

  /* The page looks as the notes do (MainPanel's content area). */
  :global(:root[data-notes-surface="own"]) .text { background: var(--content-bg); }
  :global(:root[data-notes-bg="scheme"]) .text {
    --text-primary: var(--content-fg);
    --text-secondary: var(--content-fg-2);
    --bg-code: var(--content-code-bg);
    --border-subtle: var(--content-line);
    --border-divider: var(--content-line-2);
    color-scheme: var(--content-color-scheme);
  }

  /* Beside other work the tab is narrow: the page first. */
  @container (max-width: 860px) { .rail { display: none; } }
  @container (max-width: 620px) {
    .guide:not(.shown) .pages { display: none; }
    .pages { position: absolute; inset: 0 auto 0 0; width: min(260px, 85%); z-index: 2; box-shadow: 4px 0 16px rgba(0, 0, 0, 0.25); }
  }
  .guide.hidden .pages { display: none; }
</style>
