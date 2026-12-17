/**
 * A diagram's SVG as PNG bytes, drawn through an <img> onto a canvas.
 *
 * A canvas that has drawn an SVG containing <foreignObject> is tainted in
 * WebKit (and Chromium): reading it back throws SecurityError. Mermaid draws
 * its labels as HTML in <foreignObject>, so a Mermaid diagram is rendered
 * again with SVG text labels for the PNG (renderMermaid's `htmlLabels`);
 * PlantUML already draws plain SVG text. An SVG shown as an image runs no
 * script and loads nothing from outside, so this needs no sanitizing.
 */
import { renderMermaid } from './mermaid';
import type { DiagramTheme } from './diagramTheme.svelte';

/** WebKit refuses canvases larger than this many pixels. */
const MAX_AREA = 16_777_216;

export interface PreparedSvg {
  markup: string;
  width: number;
  height: number;
}

/**
 * The SVG as a standalone image document: its own namespace declarations and
 * an explicit pixel size (Mermaid's root is `width="100%"`), from the viewBox,
 * else from its width/height.
 */
export function prepareSvg(svg: string): PreparedSvg {
  // Parsed as HTML so a namespace the sanitizer left off is put back by the serializer.
  const el = new DOMParser().parseFromString(svg, 'text/html').querySelector('svg');
  if (!el) throw new Error('There is no diagram to export');
  const vb = (el.getAttribute('viewBox') ?? '').trim().split(/[\s,]+/).map(Number);
  const [width, height] = vb.length === 4 && vb[2] > 0 && vb[3] > 0
    ? [vb[2], vb[3]]
    : [parseFloat(el.getAttribute('width') ?? ''), parseFloat(el.getAttribute('height') ?? '')];
  if (!(width > 0 && height > 0)) throw new Error('The diagram has no size to export at');
  el.setAttribute('width', String(width));
  el.setAttribute('height', String(height));
  return { markup: new XMLSerializer().serializeToString(el), width, height };
}

/** Canvas size for `scale`, shrunk to fit WebKit's canvas limit. */
export function canvasSize(width: number, height: number, scale: number): { w: number; h: number } {
  const s = Math.min(scale, Math.sqrt(MAX_AREA / (width * height)));
  return { w: Math.max(1, Math.floor(width * s)), h: Math.max(1, Math.floor(height * s)) };
}

/** Rasterise an SVG to PNG at `scale` (2 = Retina), on `background` (null: transparent). */
export async function svgToPng(
  svg: string,
  { scale = 2, background = '#ffffff' as string | null } = {},
): Promise<Uint8Array> {
  const { markup, width, height } = prepareSvg(svg);
  const { w, h } = canvasSize(width, height, scale);
  const url = URL.createObjectURL(new Blob([markup], { type: 'image/svg+xml' }));
  try {
    const img = new Image();
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error("The diagram couldn't be drawn as an image"));
      img.src = url;
    });
    const canvas = document.createElement('canvas');
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('No canvas to draw the diagram on');
    if (background) {
      ctx.fillStyle = background;
      ctx.fillRect(0, 0, w, h);
    }
    ctx.drawImage(img, 0, 0, w, h);
    const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
    if (!blob) throw new Error("The diagram couldn't be encoded as PNG");
    return new Uint8Array(await blob.arrayBuffer());
  } catch (e) {
    if (e instanceof DOMException && e.name === 'SecurityError') {
      throw new Error('This diagram draws HTML inside its SVG, which cannot be exported as PNG');
    }
    throw e;
  } finally {
    URL.revokeObjectURL(url);
  }
}

/**
 * A diagram as PNG, as it is shown (light or dark, on its card's colour): Mermaid from its source,
 * drawn again with SVG text labels; PlantUML (and anything else) from the SVG on screen.
 */
export async function diagramPng(
  lang: 'mermaid' | 'plantuml',
  source: string,
  shownSvg: string,
  { theme = 'light' as DiagramTheme, look = undefined as string | undefined, background = '#ffffff' } = {},
): Promise<Uint8Array> {
  const svg = lang === 'mermaid' ? await renderMermaid(source, { htmlLabels: false, theme, look }) : shownSvg;
  return svgToPng(svg, { background });
}
