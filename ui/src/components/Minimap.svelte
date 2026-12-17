<script lang="ts">
  /**
   * The rail beside the editor: a pixel row per line (per few lines, in a long
   * file), as long as the line, tinted where the search hits and the pinned
   * highlights are, with the visible part outlined. Taller than the rail, it
   * slides along as the editor scrolls.
   *
   * The rows are painted only when the text or the marks change — at most once
   * a frame, and after a pause in a big file, so typing doesn't repaint it on
   * every key. Scrolling only moves the strip and the outline.
   */
  import { onMount } from 'svelte';

  interface Props {
    text: string;
    pinnedHighlights: Map<string, number>;
    pinnedColors: string[];
    matchLineIndices: number[];
    /** Line holding the current search hit, or -1. */
    currentMatchLine: number;
    scrollEl: HTMLElement | undefined;
    onSeek: (ratio: number) => void;
  }

  let {
    text,
    pinnedHighlights,
    pinnedColors,
    matchLineIndices,
    currentMatchLine,
    scrollEl,
    onSeek,
  }: Props = $props();

  const W = 100;
  /** Tallest strip painted; a longer file folds several lines into a row. */
  const MAX_ROWS = 8192;
  /** From this size on, wait for a pause in typing before repainting. */
  const LARGE_TEXT = 256 * 1024;

  const CURRENT_HIT = 'rgba(255,204,0,1)';
  const HIT = 'rgba(255,204,0,0.55)';
  const PLAIN = 'rgba(160,160,175,0.20)';

  let canvas: HTMLCanvasElement | undefined = $state();
  let container: HTMLElement | undefined = $state();
  let viewH = $state(400);
  /** Rows painted (the strip's height in pixels). */
  let rows = $state(1);
  let scrollTop = $state(0);
  let scrollH = $state(0);
  let clientH = $state(0);

  const scrollable = $derived(scrollH > clientH);
  // Slide the strip so its end arrives with the editor's.
  const offset = $derived(
    rows <= viewH || !scrollable ? 0 : (scrollTop / (scrollH - clientH)) * (rows - viewH)
  );
  const vpTop = $derived(scrollable ? (scrollTop / scrollH) * rows : 0);
  const vpH = $derived(scrollable ? Math.max((clientH / scrollH) * rows, 4) : 0);

  function readScroll() {
    if (!scrollEl) return;
    scrollTop = scrollEl.scrollTop;
    scrollH = scrollEl.scrollHeight;
    clientH = scrollEl.clientHeight;
  }

  onMount(() => {
    const ro = new ResizeObserver(entries => {
      viewH = entries[0].contentRect.height;
      readScroll();
    });
    if (container) ro.observe(container);
    return () => ro.disconnect();
  });

  $effect(() => {
    if (!scrollEl) return;
    const el = scrollEl;
    readScroll();
    el.addEventListener('scroll', readScroll, { passive: true });
    return () => el.removeEventListener('scroll', readScroll);
  });

  function hexToRgba(hex: string, alpha: number): string {
    const h = hex.replace('#', '');
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  interface Marks {
    text: string;
    pins: Map<string, number>;
    colors: string[];
    hits: number[];
    current: number;
  }

  $effect(() => {
    const marks: Marks = {
      text,
      pins: pinnedHighlights,
      colors: pinnedColors,
      hits: matchLineIndices,
      current: currentMatchLine,
    };
    const c = canvas;
    if (!c) return;
    let frame = 0;
    const timer = setTimeout(
      () => { frame = requestAnimationFrame(() => paint(c, marks)); },
      text.length > LARGE_TEXT ? 200 : 0,
    );
    return () => { clearTimeout(timer); cancelAnimationFrame(frame); };
  });

  function paint(c: HTMLCanvasElement, m: Marks) {
    const lines = m.text.split('\n');
    const total = lines.length;
    const perRow = Math.max(1, Math.ceil(total / MAX_ROWS));
    const n = Math.max(1, Math.ceil(total / perRow));
    const hits = new Set(m.hits);
    const pins = [...m.pins].map(([t, ci]) => {
      const hex = m.colors[ci % m.colors.length];
      return { text: t.toLowerCase(), color: hex.startsWith('#') ? hexToRgba(hex, 0.85) : hex };
    });

    c.width = W;
    c.height = n; // also clears it
    const ctx = c.getContext('2d');
    if (!ctx) return;

    for (let r = 0; r < n; r++) {
      // A row stands for its longest line and its strongest mark:
      // the current hit, then any hit, then a pinned highlight.
      let len = 0;
      let color: string | null = null;
      let rank = 0;
      const end = Math.min(total, (r + 1) * perRow);
      for (let i = r * perRow; i < end; i++) {
        const line = lines[i];
        len = Math.max(len, line.trimEnd().length);
        if (i === m.current) {
          color = CURRENT_HIT;
          rank = 3;
        } else if (rank < 2 && hits.has(i)) {
          color = HIT;
          rank = 2;
        } else if (rank < 1 && pins.length) {
          const low = line.toLowerCase();
          const pin = pins.find(p => low.includes(p.text));
          if (pin) {
            color = pin.color;
            rank = 1;
          }
        }
      }
      const barW = W * Math.min(len / 120, 1) * 0.9;
      if (color) {
        ctx.fillStyle = color;
        ctx.fillRect(0, r, Math.max(barW, W * 0.12), 1);
      } else if (len > 0) {
        ctx.fillStyle = PLAIN;
        ctx.fillRect(0, r, barW, 1);
      }
    }
    rows = n;
    // The text changed, so the editor's height may have too.
    readScroll();
  }

  function handleClick(e: MouseEvent) {
    if (!container) return;
    const rect = container.getBoundingClientRect();
    const row = offset + (e.clientY - rect.top);
    onSeek(Math.max(0, Math.min(1, row / Math.max(rows, 1))));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="minimap-wrap" bind:this={container} onclick={handleClick}>
  <div class="strip" style="transform: translateY({-offset}px)">
    <canvas bind:this={canvas} style="height: {rows}px"></canvas>
    {#if vpH > 0}
      <div class="viewport" style="top: {vpTop}px; height: {vpH}px"></div>
    {/if}
  </div>
</div>

<style>
  .minimap-wrap {
    width: 100px;
    flex-shrink: 0;
    align-self: stretch;
    background: rgba(10, 10, 14, 0.30);
    border-left: 1px solid rgba(255, 255, 255, 0.05);
    overflow: hidden;
    cursor: pointer;
  }

  .strip {
    position: relative;
  }

  canvas {
    display: block;
    width: 100px;
  }

  .viewport {
    position: absolute;
    left: 0;
    right: 0;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.20);
    box-sizing: border-box;
    pointer-events: none;
  }

  :global(:root[data-theme="light"]) .minimap-wrap {
    background: rgba(220, 220, 228, 0.35);
    border-left: 1px solid rgba(0, 0, 0, 0.07);
  }

  :global(:root[data-theme="light"]) .viewport {
    background: rgba(0, 0, 0, 0.04);
    border-color: rgba(0, 0, 0, 0.18);
  }
</style>
