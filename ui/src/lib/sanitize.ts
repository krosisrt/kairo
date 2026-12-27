/**
 * Sanitizers for markup built from file contents.
 *
 * Everything shown that derives from a file (rendered markdown, PlantUML and
 * Mermaid SVG) passes through here first: a document must never be able to run
 * script. The sealed frame it is shown in ($lib/sealed) is the second line of
 * defence, and the only place where markup is put in a page.
 */
import DOMPurify, { type Config } from 'dompurify';
import { DIAGRAM_TOKEN, DIAGRAM_TOKEN_ATTR } from './diagramToken';

/** Links may only point at the web, mail, or (relative) other documents. */
const ALLOWED_URI = /^(?:(?:https?|mailto):|[^a-z]|[a-z+.-]+(?:[^a-z+.\-:]|$))/i;

const BASE: Config = {
  USE_PROFILES: { html: true, svg: true, svgFilters: true, mathMl: true },
  // Mermaid draws its labels as HTML inside <foreignObject>: allow the element,
  // and allow (sanitized) HTML inside it, which DOMPurify otherwise drops.
  ADD_TAGS: ['foreignobject'],
  HTML_INTEGRATION_POINTS: { 'annotation-xml': true, foreignobject: true },
  // (<input> stays: GFM task lists render disabled checkboxes.)
  FORBID_TAGS: ['iframe', 'frame', 'object', 'embed', 'form', 'base', 'meta', 'link'],
  ALLOWED_URI_REGEXP: ALLOWED_URI,
};

// The app's own DOMPurify instance, not the shared default one. Mermaid
// (securityLevel 'strict') runs every SVG it renders through the default
// instance, so a hook added there also ran inside Mermaid's render and stripped
// the diagram's <style> before the app ever saw it: every Mermaid diagram drew
// with SVG defaults (black fills, unstroked lines). Mermaid's own hooks on the
// default instance likewise stay out of this one.
const purify = DOMPurify(window);

// A <style> applies to the whole window, wherever it sits — an <svg> doesn't
// scope it — so a document could restyle the app: hide its controls or dress
// itself up as them. Only diagrams keep theirs (Mermaid scopes its rules to the
// diagram's id): in a standalone diagram any <style> inside the <svg>; in
// rendered markdown only one inside a diagram the app rendered itself, marked
// with the launch's DIAGRAM_TOKEN (a document's own <svg><style> is dropped).
let svgMode = false;
purify.addHook('uponSanitizeElement', (node, data) => {
  if (data.tagName !== 'style') return;
  const parent = node.parentNode as Element | null;
  const inSvg = !!parent?.closest?.('svg');
  const ok = svgMode
    ? inSvg
    : inSvg && !!parent?.closest?.(`[${DIAGRAM_TOKEN_ATTR}="${DIAGRAM_TOKEN}"]`);
  if (!ok) parent?.removeChild(node);
});

/** Rendered markdown (which may embed diagram SVGs marked by $lib/mdDiagrams). */
export function sanitizeHtml(html: string): string {
  return purify.sanitize(html, BASE) as string;
}

/** A standalone diagram SVG. */
export function sanitizeSvg(svg: string): string {
  svgMode = true;
  try {
    return purify.sanitize(svg, BASE) as string;
  } finally {
    svgMode = false;
  }
}

// Kept here too for the tests and older imports; the app imports it from
// $lib/links, which doesn't pull in DOMPurify.
export { resolveLink, type LinkTarget } from './links';
