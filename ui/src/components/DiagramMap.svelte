<script lang="ts">
  import { prefixSvgIds } from '$lib/svgIds';
  import Sealed from '$lib/sealed/Sealed.svelte';
  /**
   * Thumbnail navigator for a diagram preview — the diagram's counterpart to the
   * source view's Minimap. Draws the whole SVG scaled into the rail with the
   * current viewport outlined, so a zoomed-in diagram can be panned by clicking
   * or dragging where you want to go.
   */
  interface Props {
    /** Diagram markup, already rendered by the engine. */
    svg: string;
    /** The scrolling container the thumbnail navigates. */
    scrollEl: HTMLElement | undefined;
    /** Current zoom — not read directly, but changes must re-sync the viewport. */
    zoom: number;
    /** The sanitizer for the re-serialized copy (passed in so DOMPurify stays lazy). */
    sanitize: (svg: string) => string;
  }
  let { svg, scrollEl, zoom, sanitize }: Props = $props();

  // The preview shows the same SVG: this copy needs ids of its own. Re-parsing
  // and re-serializing sanitized markup can change it, so it is sanitized again.
  const thumbSvg = $derived(sanitize(prefixSvgIds(svg, 'dmap-')));

  /** Its frame does not grow with what it holds: the drawing's own shape gives the height. */
  const shape = $derived.by(() => {
    const open = svg.match(/<svg\b[^>]*>/i)?.[0] ?? '';
    const box = open.match(/viewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)/i)
      ?? open.match(/\swidth="([\d.]+)(?:px)?"[^>]*\sheight="([\d.]+)(?:px)?"/i);
    return box && Number(box[1]) > 0 && Number(box[2]) > 0 ? `${box[1]} / ${box[2]}` : '1';
  });

  let thumbEl = $state<HTMLDivElement | undefined>();
  /** Viewport rectangle in thumbnail-percentage coordinates. */
  let vp = $state({ top: 0, left: 0, w: 100, h: 100 });
  /** Hidden when the whole diagram already fits — there is nothing to navigate. */
  let scrollable = $state(false);

  function sync() {
    const el = scrollEl;
    if (!el) return;
    const sw = el.scrollWidth || 1;
    const sh = el.scrollHeight || 1;
    scrollable = sw > el.clientWidth + 1 || sh > el.clientHeight + 1;
    vp = {
      left: (el.scrollLeft / sw) * 100,
      top: (el.scrollTop / sh) * 100,
      w: Math.min(100, (el.clientWidth / sw) * 100),
      h: Math.min(100, (el.clientHeight / sh) * 100),
    };
  }

  $effect(() => {
    const el = scrollEl;
    if (!el) return;
    // Re-sync when the diagram or its zoom changes, not just on scroll: both
    // change the scroll extent under a stationary scrollTop.
    void svg;
    void zoom;
    sync();
    el.addEventListener('scroll', sync, { passive: true });
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => { el.removeEventListener('scroll', sync); ro.disconnect(); };
  });

  /** Centre the viewport on the point of the thumbnail under the cursor. */
  function seek(clientX: number, clientY: number) {
    const el = scrollEl;
    const box = thumbEl;
    if (!el || !box) return;
    const r = box.getBoundingClientRect();
    if (!r.width || !r.height) return;
    const fx = Math.max(0, Math.min(1, (clientX - r.left) / r.width));
    const fy = Math.max(0, Math.min(1, (clientY - r.top) / r.height));
    el.scrollTo({
      left: fx * el.scrollWidth - el.clientWidth / 2,
      top:  fy * el.scrollHeight - el.clientHeight / 2,
    });
  }

  function onPointerDown(e: PointerEvent) {
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    seek(e.clientX, e.clientY);
  }

  function onPointerMove(e: PointerEvent) {
    // Buttons still held → this is a drag-pan.
    if (e.buttons & 1) seek(e.clientX, e.clientY);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dmap-rail" aria-label="Diagram navigator">
  <!-- Links in the thumbnail must not navigate: it's a map, not the diagram. -->
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="dmap-thumb"
    bind:this={thumbEl}
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onclick={(e) => e.preventDefault()}
  >
    <div class="thumb-frame" style="aspect-ratio: {shape}"><Sealed label="Diagram map" cls="dmap-inner" html={thumbSvg} /></div>
    {#if scrollable}
      <div
        class="dmap-viewport"
        style="left:{vp.left}%; top:{vp.top}%; width:{vp.w}%; height:{vp.h}%"
      ></div>
    {/if}
  </div>
</div>

<style>
  .dmap-rail {
    width: 120px;
    flex-shrink: 0;
    align-self: stretch;
    overflow: hidden;
    padding: 8px;
    background: rgba(10, 10, 14, 0.30);
    border-left: 1px solid rgba(255, 255, 255, 0.05);
  }
  :global(:root[data-theme='light']) .dmap-rail {
    background: rgba(220, 220, 228, 0.35);
    border-left: 1px solid rgba(0, 0, 0, 0.07);
  }

  /* The same card as the main view's: white for a light diagram, dark for a dark one. */
  .dmap-thumb {
    position: relative;
    background: var(--diagram-card, #ffffff);
    border-radius: 3px;
    padding: 3px;
    cursor: crosshair;
    touch-action: none;
  }
  /* No pointer in the drawing: it is a map, and pressing it pans. */
  .thumb-frame { display: flex; width: 100%; pointer-events: none; }

  .dmap-viewport {
    position: absolute;
    border: 1px solid var(--accent, #007aff);
    background: color-mix(in srgb, var(--accent, #007aff) 14%, transparent);
    pointer-events: none;
  }
</style>
