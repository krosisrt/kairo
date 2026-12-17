/**
 * What rendering a preview takes — markdown to HTML, and the sanitizer every
 * rendered document passes through. Loaded with the first preview rather than
 * at startup: most sessions edit source and never need it.
 */
import { marked } from 'marked';
import { alerts } from './mdAlerts';

// GitHub alerts (> [!NOTE] …) as callouts (OCU-27).
marked.use(alerts);

export { marked };
export { sanitizeHtml, sanitizeSvg } from './sanitize';
