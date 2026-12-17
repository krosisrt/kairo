/**
 * Diagram blocks inside markdown.
 *
 * ```mermaid / ```plantuml (or ```puml) fenced blocks are lifted out of the
 * markdown *before* it reaches `marked` and replaced with a placeholder <div>
 * (markdown passes raw HTML blocks straight through). Once the engines have
 * rendered each block asynchronously, the SVGs are substituted into the HTML.
 *
 * Extracting on the source side rather than overriding marked's renderer keeps
 * this independent of marked's renderer API, which changes between majors.
 */

import { renderMermaid } from './mermaid';
import { renderPlantUml } from './plantuml';
import { DIAGRAM_TOKEN, DIAGRAM_TOKEN_ATTR } from './diagramToken';
import type { DiagramTheme } from './diagramTheme.svelte';
import { DEFAULT_DIAGRAM_LOOKS, cardStyle, lookFor, ownAppearance, type DiagramLooks } from './diagramLooks';

export interface DiagramBlock {
  lang: 'mermaid' | 'plantuml';
  code: string;
}

export interface ExtractResult {
  /** Markdown with each diagram fence replaced by a placeholder div. */
  source: string;
  blocks: DiagramBlock[];
}

// Fenced blocks tagged mermaid / plantuml / puml, at the start of a line.
const FENCE_RE = /^[ \t]*```[ \t]*(mermaid|plantuml|puml)[ \t]*\r?\n([\s\S]*?)^[ \t]*```[ \t]*$/gm;

export function extractDiagramBlocks(markdown: string): ExtractResult {
  const blocks: DiagramBlock[] = [];
  const source = markdown.replace(FENCE_RE, (_m, lang: string, code: string) => {
    const idx = blocks.length;
    blocks.push({
      lang: lang.toLowerCase() === 'mermaid' ? 'mermaid' : 'plantuml',
      code,
    });
    return `<div class="md-diagram" data-diagram="${idx}"></div>`;
  });
  return { source, blocks };
}

/** A block's source as its engine takes it: PlantUML needs the @startuml/@enduml envelope. */
export function blockSource(block: DiagramBlock): string {
  if (block.lang === 'mermaid' || /^\s*@start\w+/m.test(block.code)) return block.code;
  return `@startuml\n${block.code}\n@enduml`;
}

/** Render one extracted block with the engine matching its language, light or dark, in its look. */
export function renderDiagramBlock(
  block: DiagramBlock,
  theme: DiagramTheme = 'light',
  looks: DiagramLooks = DEFAULT_DIAGRAM_LOOKS,
): Promise<string> {
  const look = lookFor(looks, block.lang, theme);
  if (block.lang === 'mermaid') return renderMermaid(block.code, { theme, look });
  return renderPlantUml(blockSource(block), { theme, look });
}

/** The card each block is drawn on: its own theme's appearance, else the view's. */
export function blockCards(blocks: DiagramBlock[], theme: DiagramTheme): DiagramTheme[] {
  return blocks.map((b) => ownAppearance(b.lang, b.code) ?? theme);
}

/** An SVG's own width in px, from its viewBox (or width attribute). */
export function naturalWidth(svg: string): number | null {
  const open = svg.match(/<svg\b[^>]*>/i)?.[0] ?? '';
  const vb = open.match(/viewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)/i);
  const w = vb ? Number(vb[1]) : Number(open.match(/\swidth="([\d.]+)(?:px)?"/i)?.[1]);
  return Number.isFinite(w) && w > 0 ? Math.round(w) : null;
}

const ZOOM_BUTTON =
  '<button type="button" class="md-diagram-zoom" title="Open large (right-click the diagram to copy or export it)" aria-label="Zoom diagram">⤢</button>';

/**
 * Replace each placeholder with its rendered SVG. Blocks still rendering (or
 * that failed) fall back to a status/error node so the page stays coherent.
 *
 * Each diagram carries its natural width (`--dw`): the preview shows it at
 * that size, shrinks it to fit the column but never below 75% — beyond that
 * it scrolls — so a wide diagram's labels stay readable. `zoomable` adds the
 * button that opens it large (not inside Marp slides).
 */
export function injectDiagramSvgs(
  html: string,
  results: (string | Error | null)[],
  { zoomable = false, cards }: { zoomable?: boolean; cards?: DiagramTheme[] } = {},
): string {
  return html.replace(
    /<div class="md-diagram" data-diagram="(\d+)"><\/div>/g,
    (_m, i: string) => {
      const r = results[Number(i)];
      if (typeof r === 'string') {
        const w = naturalWidth(r);
        // Its card (OCU-31): a diagram in its own theme keeps that theme's card.
        const card = cards?.[Number(i)];
        const props = [w ? `--dw: ${w}px` : '', card ? cardStyle(card) : ''].filter(Boolean).join('; ');
        const size = props ? ` style="${props}"` : '';
        // The token lets the diagram's own <style> through the sanitizer (see $lib/diagramToken);
        // the index finds its block again (its source, for a PNG export).
        return `<div class="md-diagram" data-block="${i}" ${DIAGRAM_TOKEN_ATTR}="${DIAGRAM_TOKEN}"${size}>`
          + `${zoomable ? ZOOM_BUTTON : ''}${r}</div>`;
      }
      if (r instanceof Error) {
        const msg = r.message.replace(/[<>&]/g, (c) =>
          c === '<' ? '&lt;' : c === '>' ? '&gt;' : '&amp;');
        return `<div class="md-diagram-error">Diagram error: ${msg}</div>`;
      }
      return `<div class="md-diagram-pending">Rendering diagram…</div>`;
    },
  );
}
