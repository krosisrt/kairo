<script lang="ts">
  /**
   * A panel floating over the editor, anchored under a place in the text (or
   * over it when there's no room below). Esc or a click elsewhere closes it.
   */
  import { onMount, tick, type Snippet } from 'svelte';
  import { fadeMotion } from '@krosis/theme-kit/svelte';

  interface Props {
    /** The anchor, in client coordinates. */
    anchor: { left: number; top: number; bottom: number };
    width?: number;
    onClose: () => void;
    children: Snippet;
    /** Focus the first field inside when it opens. */
    autofocus?: boolean;
  }

  let { anchor, width = 360, onClose, children, autofocus = false }: Props = $props();

  let el = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0, above: false });

  function place() {
    if (!el) return;
    const h = el.offsetHeight;
    const w = Math.min(width, window.innerWidth - 16);
    const left = Math.max(8, Math.min(anchor.left - 24, window.innerWidth - w - 8));
    const below = anchor.bottom + 6;
    const above = below + h > window.innerHeight - 8 && anchor.top - h - 6 > 8;
    pos = { left, top: above ? anchor.top - h - 6 : Math.min(below, Math.max(8, window.innerHeight - h - 8)), above };
  }

  $effect(() => {
    void anchor;
    tick().then(place);
  });

  onMount(() => {
    const onDown = (e: MouseEvent) => {
      if (el && !el.contains(e.target as Node)) onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    const ro = new ResizeObserver(place);
    if (el) ro.observe(el);
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('resize', place);
    if (autofocus) tick().then(() => el?.querySelector<HTMLElement>('input, textarea, button')?.focus());
    return () => {
      ro.disconnect();
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('resize', place);
    };
  });
</script>

<div
  class="tool-popover tk-popover"
  class:above={pos.above}
  bind:this={el}
  style="left: {pos.left}px; top: {pos.top}px; width: min({width}px, calc(100vw - 16px));"
  role="dialog"
  transition:fadeMotion|global
>
  {@render children()}
</div>

<style>
  .tool-popover {
    position: fixed;
    z-index: 40;
    max-height: min(560px, calc(100vh - 16px));
    overflow: auto;
    /* The family's popover (theme-kit .tk-popover). */
  }
</style>
