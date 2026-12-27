/**
 * Marp slide decks → HTML + CSS. Loaded with the first deck shown (see
 * $lib/marpDetect for how a deck is recognised).
 *
 * Marp renders each slide as `<svg data-marpit-svg><foreignObject><section>`,
 * which the sanitizer already lets through (Mermaid needs the same), and returns
 * the theme and the deck's own <style> rules as a separate CSS string. That CSS
 * is applied only inside the deck's shadow root (MainPanel), never to the app.
 *
 * ```mermaid / ```plantuml fences become the same placeholders as in plain
 * markdown ($lib/mdDiagrams), so one renderer fills both.
 */
import { Marp } from '@marp-team/marp-core';
import { polyfills } from '@marp-team/marpit-svg-polyfill';
import type { DiagramBlock } from './mdDiagrams';

export interface MarpRender {
  /** One `<svg data-marpit-svg>` per slide, inside `<div class="marpit">`. Not yet sanitized. */
  html: string;
  /** Theme + the deck's own styles, scoped by Marp to `div.marpit`. */
  css: string;
  /** Diagram fences, in placeholder order. */
  blocks: DiagramBlock[];
  /** Speaker notes per slide (the deck's HTML comments). */
  notes: string[][];
}

const DIAGRAM_LANGS = new Set(['mermaid', 'plantuml', 'puml']);

let marp: Marp | null = null;
/** Diagram fences met by the render in progress (rendering is synchronous). */
let collecting: DiagramBlock[] = [];

function instance(): Marp {
  if (marp) return marp;
  const m = new Marp({
    // No <script> in the output; the sanitizer would drop it anyway.
    script: false,
    // Emoji as text: Twemoji would fetch images from a CDN the CSP blocks.
    emoji: { shortcode: true, unicode: false },
    // MathJax draws SVG; KaTeX needs web fonts the CSP won't load.
    math: 'mathjax',
  });
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const md = m.markdown as any;
  const fence = md.renderer.rules.fence;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  md.renderer.rules.fence = (tokens: any[], idx: number, opts: unknown, env: unknown, self: any) => {
    const token = tokens[idx];
    const lang = String(token.info ?? '').trim().split(/\s+/)[0]?.toLowerCase() ?? '';
    if (DIAGRAM_LANGS.has(lang)) {
      const i = collecting.length;
      collecting.push({ lang: lang === 'mermaid' ? 'mermaid' : 'plantuml', code: token.content });
      return `<div class="md-diagram" data-diagram="${i}"></div>`;
    }
    return fence ? fence(tokens, idx, opts, env, self) : self.renderToken(tokens, idx, opts);
  };
  marp = m;
  return m;
}

const esc = (s: string) =>
  s.replace(/[<>&]/g, (c) => (c === '<' ? '&lt;' : c === '>' ? '&gt;' : '&amp;'));

export function renderMarp(source: string): MarpRender {
  collecting = [];
  try {
    const { html, css, comments } = instance().render(source);
    return { html: html as string, css, blocks: collecting, notes: comments };
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    return { html: `<div class="md-diagram-error">Marp error: ${esc(msg)}</div>`, css: '', blocks: [], notes: [] };
  } finally {
    collecting = [];
  }
}

/** Re-applies the WebKit slide fix; see `fixSlides`. */
export interface SlideFix {
  /** After the slides' markup changed. */
  refresh(): void;
  stop(): void;
}

/**
 * WebKit (the macOS webview) draws a scaled <foreignObject> at its unscaled
 * size; Marp's polyfill corrects each slide with a transform. Its `observe()`
 * recomputes every animation frame for as long as the deck is open — a forced
 * layout 60 times a second. The correction depends only on each slide's size,
 * so this applies it once per render and on resize instead. A no-op in engines
 * that draw foreignObject correctly (the polyfill detects that itself).
 */
export function fixSlides(root: ShadowRoot): SlideFix {
  let fixes: Array<(o: { target: ParentNode }) => void> = [];
  const ready = Promise.resolve(polyfills()).then((list) => { fixes = list; });
  let raf = 0;
  let stopped = false;
  const apply = () => { if (!stopped) for (const f of fixes) f({ target: root }); };
  const refresh = () => {
    if (raf || stopped) return;
    raf = requestAnimationFrame(() => { raf = 0; void ready.then(apply); });
  };
  const ro = new ResizeObserver(refresh);
  ro.observe(root.host);
  refresh();
  return {
    refresh,
    stop() {
      stopped = true;
      ro.disconnect();
      cancelAnimationFrame(raf);
    },
  };
}

/** Each slide's speaker notes under it, as the text they are. */
export function showNotes(root: ParentNode, notes: string[][]): void {
  root.querySelectorAll('.marpit > svg[data-marpit-svg]').forEach((slide, i) => {
    const text = (notes[i] ?? []).map((n) => n.trim()).filter(Boolean).join('\n\n');
    if (!text) return;
    const el = slide.ownerDocument.createElement('aside');
    el.className = 'slide-notes';
    el.setAttribute('aria-label', `Speaker notes of slide ${i + 1}`);
    el.textContent = text;
    slide.after(el);
  });
}

/** Never let the deck's CSS close the <style> it is written into. */
export const cssForStyleTag = (css: string) => css.replace(/<\/style/gi, '<\\/style');

/** Styles for the deck's shadow root, around Marp's own CSS. */
export const MARP_FRAME_CSS = `
:host { display: block; }
.marpit { display: flex; flex-direction: column; gap: 24px; padding: 4px 0 32px; }
.marpit > svg[data-marpit-svg] {
  display: block; width: 100%; height: auto;
  border-radius: 4px;
  box-shadow: 0 1px 4px rgba(0,0,0,.25), 0 0 0 1px rgba(127,127,127,.25);
}
.slide-notes {
  margin: -16px 0 8px; padding: 8px 12px; border-left: 3px solid rgba(127,127,127,.45);
  white-space: pre-wrap; font: .9em/1.5 system-ui, sans-serif; color: inherit; opacity: .8;
}
.md-diagram { display: flex; justify-content: center; }
.md-diagram svg { max-width: 100%; height: auto; display: block; }
.md-diagram-pending { opacity: .6; font-style: italic; }
.md-diagram-error { color: #d33; white-space: pre-wrap; font-family: ui-monospace, monospace; font-size: 13px; }
.find-hit { background: #ffcc00; color: #1c1c1e; border-radius: 2px; padding: 0 1px; }
.find-hit.current { background: #ff9500; box-shadow: 0 0 0 1px rgba(0,0,0,.35); }
`;

/** The same, for a deck exported as a standalone HTML page. */
export const MARP_PAGE_CSS = MARP_FRAME_CSS.replace(
  ':host { display: block; }',
  'body { margin: 0 auto; max-width: 1100px; padding: 24px; background: #e6e6ea; }\n'
  + '@media (prefers-color-scheme: dark) { body { background: #1c1c1f; } }',
);
