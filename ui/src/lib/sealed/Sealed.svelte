<script lang="ts">
  /**
   * A document's view, inside a sealed frame: the one place where markup from a document is shown
   * ($lib/sealed/frame says how it is sealed). `el` is the element in the frame that the app works on
   * (scrolling, find marks, the outline); it has the class and style given, and holds `html`, or a
   * document's `pieces` (./pieceView), or what the caller puts there (a deck's shadow root).
   */
  import { onMount, untrack, type Snippet } from 'svelte';
  import { PieceView } from './pieceView';
  import { FRAME_PAGE, FRAME_SANDBOX, furnish, keepsBrowserMenu, shieldFromDrags } from './frame';

  interface Props {
    /** The view's classes: the rules for them are in document.css, not in a component. */
    cls: string;
    style?: string;
    html?: string;
    pieces?: string[];
    /** Pieces were put in; `whole`: all of them are. */
    onshown?: (whole: boolean) => void;
    /** What a screen reader calls the frame. */
    label: string;
    el?: HTMLElement;
    onwheel?: (e: WheelEvent) => void;
    onclick?: (e: MouseEvent) => void;
    /** A right-click; the browser's own menu shows if nothing is done about it, where it is of use. */
    oncontextmenu?: (e: MouseEvent) => void;
    /** Over the frame, in the app's page. */
    children?: Snippet;
  }
  let { cls, style = '', html, pieces, onshown, label, el = $bindable(), onwheel, onclick, oncontextmenu, children }: Props = $props();

  let frame: HTMLIFrameElement;
  let view = $state.raw<HTMLElement | undefined>();

  onMount(() => {
    let off = () => {};
    // Every load: a frame moved in the page starts again, empty.
    const loaded = () => {
      off();
      const f = furnish(frame);
      off = f.off;
      f.view.addEventListener('wheel', (e) => onwheel?.(e), { passive: false });
      f.view.addEventListener('click', (e) => onclick?.(e));
      f.view.addEventListener('auxclick', (e) => onclick?.(e));
      f.view.addEventListener('contextmenu', (e) => {
        oncontextmenu?.(e);
        if (!keepsBrowserMenu(e)) e.preventDefault();
      });
      view = f.view;
      el = f.view;
    };
    frame.addEventListener('load', loaded);
    frame.srcdoc = FRAME_PAGE;
    const unshield = shieldFromDrags(frame);
    return () => { off(); unshield(); el = undefined; };
  });

  $effect(() => { if (view) view.className = cls; });
  $effect(() => { if (view) view.style.cssText = style; });
  $effect(() => { if (view && html !== undefined) view.innerHTML = html; });

  const inPieces = $derived(pieces !== undefined);
  let shown = $state.raw<PieceView | null>(null);
  $effect(() => {
    if (!view || !inPieces) return;
    const v = new PieceView(view, (whole) => onshown?.(whole));
    shown = v;
    return () => { v.stop(); shown = null; };
  });
  $effect(() => {
    const now = pieces;
    const v = shown;
    // What `onshown` reads is the caller's: this must not run again for it.
    if (now) untrack(() => v?.set(now));
  });
</script>

<div class="sealed">
  <iframe bind:this={frame} sandbox={FRAME_SANDBOX} title={label}></iframe>
  {@render children?.()}
</div>

<style>
  .sealed { flex: 1; min-width: 0; min-height: 0; position: relative; }
  iframe { position: absolute; inset: 0; width: 100%; height: 100%; border: 0; background: none; }
</style>
