/**
 * Markdown to HTML in pieces: whole blocks, cut mostly at headings, whose texts one after the other
 * are the document's HTML. Each piece is cleaned and shown by itself, so an edit costs the piece it is
 * in and a long document never holds up the keyboard. No DOM in here: a long document is prepared in
 * a worker (prepare.ts).
 */
import { marked, type Token, type Tokens } from 'marked';
import { alerts } from '../mdAlerts';
import type { DiagramBlock } from '../mdDiagrams';
import { footnotes, forms } from './forms';
import { shellBlocks, type ShellBlock } from '../runBlocks';

// GitHub alerts (> [!NOTE] …) as callouts (OCU-27).
marked.use(alerts);
marked.use(forms);

export { marked };
export { loadExtras } from './extras';

export interface Prepared {
  pieces: string[];
  /** The fenced shell blocks, which get a run button ($lib/runBlocks). */
  shell: ShellBlock[];
  /** The diagrams, in the order of their places in the HTML ($lib/mdDiagrams). */
  blocks: DiagramBlock[];
}

/** YAML at the very top, between two `---`: it is about the document, not a part of it. A line that
 *  reads `name:` has to come first, else the `---` is a rule. */
const FRONT_MATTER = /^---[ \t]*\r?\n(?:[ \t]*(?:#.*)?\r?\n)*[\w"'][^\r\n:]*:(?:[ \t][^\r\n]*)?\r?\n(?:[^\r\n]*\r?\n)*?(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/;

export const withoutFrontMatter = (source: string): string => source.replace(/^\uFEFF/, '').replace(FRONT_MATTER, '');

/** Fenced ```mermaid and ```plantuml become empty places, in lists and quotes too; what they hold is returned. */
function takeDiagrams(tokens: Token[]): DiagramBlock[] {
  const blocks: DiagramBlock[] = [];
  marked.walkTokens(tokens, (t) => {
    if (t.type !== 'code' || t.codeBlockStyle === 'indented') return;
    const lang = (t.lang ?? '').trim().split(/\s+/)[0].toLowerCase();
    if (lang !== 'mermaid' && lang !== 'plantuml' && lang !== 'puml') return;
    const place = `<div class="md-diagram" data-diagram="${blocks.length}"></div>\n`;
    blocks.push({ lang: lang === 'mermaid' ? 'mermaid' : 'plantuml', code: t.text });
    Object.assign(t, { type: 'html', block: true, pre: false, raw: place, text: place });
  });
  return blocks;
}

/** Characters of Markdown: a heading starts a new piece from here on, any block from `MOST` on. */
const LEAST = 6 * 1024;
const MOST = 20 * 1024;

const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);
const TAG = /<(\/?)([a-z][\w-]*)((?:"[^"]*"|'[^']*'|[^'">])*)>/gi;

/** Follow the tags of raw HTML: what is still open may hold the blocks after it. */
export function track(html: string, open: string[]): void {
  const text = html.replace(/<!--[\s\S]*?-->/g, '');
  if (text.includes('<!--')) { open.push('!'); return; }
  for (const [, end, tag, rest] of text.matchAll(TAG)) {
    const name = tag.toLowerCase();
    if (end) {
      const i = open.lastIndexOf(name);
      if (i >= 0) open.splice(i);
    } else if (!VOID.has(name) && !(rest.endsWith('/') && open.includes('svg'))) open.push(name);
  }
}

export function renderPieces(source: string): Prepared {
  source = withoutFrontMatter(source);
  const tokens = marked.lexer(source);
  const blocks = /mermaid|plantuml|puml/i.test(source) ? takeDiagrams(tokens) : [];
  const notes = source.includes('[^') ? footnotes(tokens, (ts, cb) => marked.walkTokens(ts, cb), (ts) => marked.parser(ts)) : '';
  const pieces: string[] = [];
  const open: string[] = [];
  let group: Token[] = [];
  let size = 0;
  const cut = () => {
    if (!group.length) return;
    const html = marked.parser(group);
    if (html) pieces.push(html);
    group = [];
    size = 0;
  };
  let last: Token | undefined;
  for (const t of tokens) {
    // marked makes one paragraph of loose text tokens that follow each other.
    const joined = t.type === 'text' && last?.type === 'text';
    if (!open.length && !joined && size >= (t.type === 'heading' ? LEAST : MOST)) cut();
    group.push(t);
    size += t.raw.length;
    if (t.raw.includes('<')) marked.walkTokens([t], (x) => { if (x.type === 'html') track((x as Tokens.HTML).raw, open); });
    last = t;
  }
  cut();
  if (notes) pieces.push(notes);
  const shell = /^\s*(```|~~~)/m.test(source) ? shellBlocks(tokens, (ts, cb) => marked.walkTokens(ts, cb)) : [];
  return { pieces, shell, blocks };
}
