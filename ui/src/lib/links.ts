/**
 * Following links in rendered documents. Apart from the sanitizer, so a click
 * can be resolved without loading DOMPurify.
 */

/**
 * Where a click on a link in a rendered document should go: an external URL to
 * hand to the browser, a fragment within the document, or a file path
 * resolved against the document's own folder. Anything else is ignored.
 */
export type LinkTarget =
  | { kind: 'external'; url: string }
  | { kind: 'anchor'; id: string }
  | { kind: 'file'; path: string };

export function resolveLink(href: string | null, docPath: string | null): LinkTarget | null {
  if (!href) return null;
  if (href.startsWith('#')) {
    const id = decodeURIComponent(href.slice(1));
    return id ? { kind: 'anchor', id } : null;
  }
  if (/^(?:https?|mailto):/i.test(href)) return { kind: 'external', url: href };
  // Any other scheme (javascript:, file:, data:, …) is refused.
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || !docPath) return null;

  const rel = decodeURIComponent(href.replace(/[?#].*$/, ''));
  if (!rel) return null;
  const base = rel.startsWith('/') ? [] : docPath.split('/').slice(0, -1);
  for (const part of rel.split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') base.pop();
    else base.push(part);
  }
  return { kind: 'file', path: '/' + base.filter(Boolean).join('/') };
}
