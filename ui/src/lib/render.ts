/**
 * What rendering a preview takes — markdown to HTML, and the sanitizer every
 * rendered document passes through. Loaded with the first preview rather than
 * at startup: most sessions edit source and never need it.
 */
export { loadExtras, marked, renderPieces } from './markdown/pieces';
export { sanitizeHtml, sanitizeSvg } from './sanitize';
