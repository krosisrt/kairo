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
  | { kind: 'file'; path: string; heading?: string };

/** An address without its %20s; one with a stray % is taken as it stands. */
function decoded(s: string): string {
  try { return decodeURIComponent(s); } catch { return s; }
}

export function resolveLink(href: string | null, docPath: string | null): LinkTarget | null {
  if (!href) return null;
  if (href.startsWith('#')) {
    const id = decoded(href.slice(1));
    return id ? { kind: 'anchor', id } : null;
  }
  if (/^(?:https?|mailto):/i.test(href)) return { kind: 'external', url: href };
  // Any other scheme (javascript:, file:, data:, …) is refused.
  if (/^[a-z][a-z0-9+.-]*:/i.test(href) || !docPath) return null;

  const rel = decoded(href.replace(/[?#].*$/, ''));
  if (!rel) return null;
  const base = rel.startsWith('/') ? [] : docPath.split('/').slice(0, -1);
  for (const part of rel.split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') base.pop();
    else base.push(part);
  }
  const heading = decoded(/#(.+)$/.exec(href)?.[1] ?? '');
  return { kind: 'file', path: '/' + base.filter(Boolean).join('/'), ...(heading && { heading }) };
}

/** The name a link calls a heading by, as on GitHub: small letters, no signs but - and _, a - for
 *  every space. */
export const slug = (heading: string): string =>
  heading.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}\s_-]/gu, '').replace(/\s/g, '-');

/**
 * Which heading `#id` means, among a document's headings in order; -1: none. A name's second and
 * third have -1, -2 after it, as on GitHub.
 * Failing that, one that differs only in how many - stand together.
 */
export function headingAt(texts: string[], id: string): number {
  const want = id.toLowerCase();
  const seen = new Map<string, number>();
  const names = texts.map((t) => {
    const name = slug(t);
    const n = seen.get(name) ?? 0;
    seen.set(name, n + 1);
    return n ? `${name}-${n}` : name;
  });
  const at = names.indexOf(want);
  const loose = (s: string) => s.replace(/-+/g, '-');
  return at >= 0 ? at : names.findIndex((n) => loose(n) === loose(want));
}

/** Headings are read this far: the patterns below take the square of a line's length, and a hostile file can have one
 *  of a megabyte. */
const HEADING_MAX = 500;
/** And the patterns see this much of all headings together: it can have a hundred thousand of them too. */
const HEADINGS_MAX = 100_000;

/** The line (from 1) of the heading `#id` means in a document's Markdown; 0: none. */
export function headingLine(source: string, id: string): number {
  const lines = source.split(/\r?\n/);
  const texts: string[] = [];
  const at: number[] = [];
  let seen = 0;
  const add = (text: string, line: number) => {
    at.push(line);
    seen += text.length;
    if (seen > HEADINGS_MAX) { texts.push(text); return; }
    texts.push(text
      .replace(/!\[[^\]]*\]\([^)]*\)|<[^>]+>/g, '')
      .replace(/\[\[(?:[^\]|]*\|)?([^\]]+)\]\]/g, '$1')
      .replace(/\[([^\]]*)\](?:\([^)]*\)|\[[^\]]*\])/g, '$1')
      .replace(/(^|[^\p{L}\p{N}_])_{1,2}(\S(?:.*?\S)?)_{1,2}(?![\p{L}\p{N}_])/gu, '$1$2'));
  };
  let i = 0;
  // YAML at the top has no headings.
  if (/^\uFEFF?---\s*$/.test(lines[0]) && /^[\w"'#]/.test(lines[1] ?? '')) {
    const end = lines.findIndex((l, n) => n > 0 && /^(?:---|\.\.\.)\s*$/.test(l));
    if (end > 0) i = end + 1;
  }
  let fence = '';
  for (; i < lines.length; i++) {
    const line = lines[i].slice(0, HEADING_MAX);
    const mark = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
    if (fence) {
      if (mark && mark[1].startsWith(fence) && !mark[2].trim()) fence = '';
      continue;
    }
    if (mark) { fence = mark[1]; continue; }
    const head = /^ {0,3}#{1,6}[ \t]+(.*)$/.exec(line);
    // Without the #s that close it. One pattern for both takes the square of the blanks inside.
    if (head) add(head[1].trimEnd().replace(/[ \t]#+$/, '').trimEnd(), i + 1);
    else if (/^ {0,3}(?:=+|-+)[ \t]*$/.test(line) && i && /^ {0,3}[^\s#>*+|-]/.test(lines[i - 1])) add(lines[i - 1].slice(0, HEADING_MAX), i);
  }
  const n = headingAt(texts, id);
  return n < 0 ? 0 : at[n];
}
