/**
 * Lazy loader + render wrapper for Mermaid.
 *
 * Mermaid pulls in d3/cytoscape/katex, so it is dynamically imported on the
 * first diagram render only — it never touches startup. Mirrors `plantuml.ts`.
 *
 * Runs in the drawing window alone (src/engine/main.ts); the app's pages ask through $lib/drawing.
 */

import type { MermaidConfig } from 'mermaid';
import type { DiagramTheme } from './diagramTheme.svelte';
import { MERMAID_LOOKS, MERMAID_NEUTRAL_DARK, ownTheme } from './diagramLooks';

/**
 * Tree View (treeView-beta) takes its colours from `themeVariables.treeView`, which no Mermaid
 * theme sets: its labels and lines stay black and vanish on a dark background (Mermaid 11.17.2,
 * owner 2026-12-13). In dark they take the theme's own text and line colours.
 */
export const TREE_VIEW_DARK = { labelColor: '#cccccc', lineColor: '#cccccc', iconColor: '#90a4ae' } as const;
const TREE_VIEW_NEUTRAL_DARK = {
  labelColor: MERMAID_NEUTRAL_DARK.textColor,
  lineColor: MERMAID_NEUTRAL_DARK.lineColor,
  iconColor: '#a0a0a8',
} as const;

let enginePromise: Promise<typeof import('mermaid').default> | null = null;
/** From a random start: a drawing window made anew must not repeat the ids of drawings still shown. */
let idSeq = Math.floor(Math.random() * 1e6) * 1000;

async function loadEngine() {
  if (enginePromise) return enginePromise;
  enginePromise = import('mermaid').then((mod) => mod.default);
  return enginePromise;
}

/**
 * The site configuration for a render in `theme`, in one of its looks (OCU-31; lib/diagramLooks).
 * A theme the diagram sets itself (front matter, an init directive) overrides the site's, so a
 * diagram that asks for "forest" keeps it.
 */
export function mermaidConfig(theme: DiagramTheme, look?: string): MermaidConfig {
  const base = { startOnLoad: false, securityLevel: 'strict' } as const; // strict: sanitised output, shown in a sealed frame
  if (theme === 'dark' && look === 'neutral-dark') {
    return { ...base, theme: 'base', themeVariables: { ...MERMAID_NEUTRAL_DARK, treeView: { ...TREE_VIEW_NEUTRAL_DARK } } };
  }
  const known = MERMAID_LOOKS[theme].find((l) => l.id === look)?.id ?? MERMAID_LOOKS[theme][0].id;
  if (theme === 'dark') return { ...base, theme: known as MermaidConfig['theme'], themeVariables: { treeView: { ...TREE_VIEW_DARK } } };
  return { ...base, theme: known as MermaidConfig['theme'] };
}

/**
 * Renders run one at a time: each sets the site configuration (its theme) just before it renders,
 * and two in flight would race for it.
 */
let renderQueue: Promise<unknown> = Promise.resolve();

// A front-matter block, which Mermaid only recognises at the very start.
const FRONT_MATTER = /^-{3}[ \t]*\r?\n[\s\S]*?\r?\n-{3}[ \t]*(?:\r?\n|$)/;

/**
 * `source` with an init directive carrying `config`. Placed after any front
 * matter (which must stay first); a directive overrides front-matter config.
 */
export function withInitDirective(source: string, config: object): string {
  const directive = `%%{init: ${JSON.stringify(config)}}%%\n`;
  const fm = source.match(FRONT_MATTER)?.[0];
  if (!fm) return directive + source;
  return (fm.endsWith('\n') ? fm : fm + '\n') + directive + source.slice(fm.length);
}

/**
 * Render Mermaid source to an SVG string. Rejects with the parser's message.
 *
 * `htmlLabels: false` draws labels as SVG <text> instead of HTML in
 * <foreignObject>: what a PNG export needs (see $lib/diagramPng). `theme`: light or dark
 * (lib/diagramTheme.svelte.ts).
 */
export function renderMermaid(
  source: string,
  { htmlLabels = true, theme = 'light' as DiagramTheme, look = undefined as string | undefined } = {},
): Promise<string> {
  const run = renderQueue.then(async () => {
    const mermaid = await loadEngine();
    // A diagram that names its own theme gets a plain site configuration: the colours of a
    // look (Neutral dark's themeVariables) would otherwise paint over its theme.
    mermaid.initialize(ownTheme('mermaid', source) ? mermaidConfig('light') : mermaidConfig(theme, look));
    idSeq += 1;
    const code = htmlLabels
      ? source
      : withInitDirective(source, { htmlLabels: false, flowchart: { htmlLabels: false } });
    const { svg } = await mermaid.render(`kairo-mermaid-${idSeq}`, code);
    return svg;
  });
  renderQueue = run.catch(() => {});
  return run;
}
