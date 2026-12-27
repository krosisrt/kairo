/**
 * Forms of Markdown beyond GitHub's lists and tables: footnotes, formulas, links between notes
 * (`[[name]]`), lists of terms and their meaning, and colours in code. What is not quite one of them
 * stays the text it is.
 */
import type { MarkedExtension, Token, Tokens } from 'marked';
import { slug } from '../links';
import { colouredCode, formulaHtml } from './extras';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** The character before the place in the text now being read. */
const before = (tokens: Token[] | undefined): string => tokens?.at(-1)?.raw.slice(-1) ?? '';

/** The text up to its first empty line: a paragraph never goes past it. marked asks each `start` of a block at
 *  every paragraph; one that looked through all that follows took 20 s over a document of 3 MB. */
function paragraph(src: string): string {
  const end = /\n *\n/.exec(src);
  return end ? src.slice(0, end.index + 1) : src;
}

// ── Formulas: $…$, $`…`$, $$…$$ and ```math ──────────────────────────────────

const INLINE_MATH = /^\$(?![\s$])((?:\\[^]|[^$\\])*?(?:\\[^]|[^\s$\\]))\$(?![\w$({])/;
/** "$20 and 30$": money. */
const MONEY = /^\d[\d.,]*\s+[a-z]{2}/i;

function mathHtml(tex: string, display: boolean, raw: string): string {
  const html = formulaHtml(tex, display);
  if (html) return display ? `<div class="md-math">${html}</div>\n` : html;
  const text = `<code>${esc(raw.trim())}</code>`;
  return display ? `<div class="md-math">${text}</div>\n` : text;
}

// In the long expressions below no two parts beside each other take the same characters: over a line of spaces, or a
// last line without its end, they would be tried in every division, and the document would hold the window.

// ── Footnotes ────────────────────────────────────────────────────────────────

interface Ref extends Tokens.Generic { type: 'footnoteRef'; id: string; n?: number; k?: number }
interface Note extends Tokens.Generic { type: 'footnote'; id: string; tokens: Token[]; n?: number; refs?: number }

const NOTE = /^ {0,3}\[\^([^\]\s]+)\]:[ \t]*([^\n]*(?:\n(?!\s*\[\^[^\]\s]+\]:)(?![ \t]{0,3}(?:#{1,6}\s|```|~~~|[-*+>|]|\d+[.)]\s))[ \t]*\S[^\n]*|(?:\n[ \t]*)+\n(?: {2}|\t)[ \t]*\S[^\n]*)*)(?:\n+|$)/;

// ── Terms and their meaning ──────────────────────────────────────────────────

const TERM = String.raw`(?! {0,3}(?:#{1,6}\s|\`\`\`|~~~|[-*+>|:]|\d+[.)]\s|<))[^\S\n]*\S[^\n]*\n`;
const MEANING = String.raw`:[ \t]+\S[^\n]*(?:\n(?: {2}|\t)[ \t]*\S[^\n]*|\n[ \t]*\n(?: {2}|\t)[ \t]*\S[^\n]*)*(?:\n|$)`;
const GROUP = String.raw`(?:${TERM}){1,3}(?:[ \t]*\n)?${MEANING}(?:(?:[ \t]*\n)?${MEANING})*`;
const TERMS = new RegExp(`^${GROUP}(?:(?:[ \\t]*\\n)*${GROUP})*`);
/** Worth trying the long expression. */
const MAY_BE_TERMS = /^(?:[^\n]+\n){1,3}(?:[ \t]*\n)?:[ \t]+\S/;

interface Part { term: boolean; tokens: Token[]; loose?: boolean }

const WIKI = /^\[\[(?!\s)([^[\]|#\n]*)(?:#([^[\]|\n]+))?(?:\|([^[\]\n]+))?\]\](?![([:])/;

export const forms: MarkedExtension = {
  renderer: {
    code(token: Tokens.Code) {
      const lang = (token.lang ?? '').match(/^\S*/)?.[0] ?? '';
      if (lang.toLowerCase() === 'math') return mathHtml(token.text, true, token.text);
      const text = token.text.replace(/\n$/, '');
      const html = token.codeBlockStyle === 'indented' ? null : colouredCode(text, token.lang);
      return html !== null && `<pre><code class="language-${esc(lang)}">${html}\n</code></pre>\n`;
    },
  },
  extensions: [
    {
      name: 'mathBlock', level: 'block',
      start: (src) => /^ {0,3}\$\$/m.exec(paragraph(src))?.index,
      tokenizer(src) {
        const m = /^ {0,3}\$\$((?:(?!\$\$|\n[ \t]*\n)[^])+)\$\$[ \t]*(?:\n+|$)/.exec(src);
        return m && m[1].trim() ? { type: 'mathBlock', raw: m[0], text: m[1].trim() } : undefined;
      },
      renderer: (t) => mathHtml(t.text, true, t.raw),
    },
    {
      name: 'math', level: 'inline',
      start: (src) => { const i = src.indexOf('$'); return i < 0 ? undefined : i; },
      tokenizer(src, tokens) {
        if (/[\w$]/.test(before(tokens))) return undefined;
        const m = /^\$`([^`]+)`\$/.exec(src) ?? /^\$\$((?:\\[^]|[^$\\])+)\$\$(?!\$)/.exec(src) ?? INLINE_MATH.exec(src);
        if (!m || !m[1].trim() || MONEY.test(m[1])) return undefined;
        return { type: 'math', raw: m[0], text: m[1].trim() };
      },
      renderer: (t) => mathHtml(t.text, false, t.raw),
    },
    {
      name: 'footnote', level: 'block',
      start: (src) => /^ {0,3}\[\^[^\]\s]+\]:/m.exec(paragraph(src))?.index,
      tokenizer(src) {
        const m = NOTE.exec(src);
        if (!m) return undefined;
        const text = m[2].replace(/\n(?: {1,4}|\t)/g, '\n');
        const top = this.lexer.state.top;
        this.lexer.state.top = true;
        const tokens = this.lexer.blockTokens(text, []);
        this.lexer.state.top = top;
        return { type: 'footnote', raw: m[0], id: m[1].toLowerCase(), tokens };
      },
      renderer: () => '', // all of them at the end (footnotes, below)
    },
    {
      name: 'footnoteRef', level: 'inline', // no `start`: marked's text ends at every [
      tokenizer(src) {
        const m = /^\[\^([^\]\s]+)\](?![([])/.exec(src);
        return m ? { type: 'footnoteRef', raw: m[0], id: m[1].toLowerCase() } : undefined;
      },
      renderer(t) {
        const { n, k } = t as Ref;
        if (!n) return esc(t.raw);
        return `<sup class="md-footnote"><a id="footnote-ref-${n}${k! > 1 ? `-${k}` : ''}" href="#footnote-${n}">${n}</a></sup>`;
      },
    },
    {
      name: 'wiki', level: 'inline', // as footnoteRef
      tokenizer(src, tokens) {
        const m = WIKI.exec(src);
        if (!m || !(m[1] || m[2]) || /[\w!\]]/.test(before(tokens))) return undefined;
        return { type: 'wiki', raw: m[0], name: m[1].trim(), heading: m[2]?.trim() ?? '', label: m[3]?.trim() ?? '' };
      },
      renderer({ name, heading, label }) {
        const file = name && (/\.\w{1,8}$/.test(name) ? name : `${name}.md`);
        const href = encodeURI(file).replace(/\?/g, '%3F') + (heading ? `#${encodeURIComponent(slug(heading))}` : '');
        const text = label || [name, heading].filter(Boolean).join(' › ');
        return `<a href="${esc(href)}"${file ? ` data-wiki="${esc(file)}"` : ''}>${esc(text)}</a>`;
      },
    },
    {
      name: 'terms', level: 'block', childTokens: ['inner'],
      tokenizer(src) {
        const m = MAY_BE_TERMS.test(src) ? TERMS.exec(src) : null;
        if (!m) return undefined;
        const parts: Part[] = [];
        const lines = m[0].replace(/\n+$/, '').split('\n');
        let meaning: string[] | null = null;
        const close = () => {
          if (!meaning) return;
          const text = meaning.join('\n').trimEnd();
          parts.push({ term: false, tokens: this.lexer.blockTokens(text, []), loose: /\n[ \t]*\n/.test(text) });
          meaning = null;
        };
        for (const line of lines) {
          if (/^:[ \t]/.test(line)) { close(); meaning = [line.replace(/^:[ \t]+/, '')]; }
          else if (meaning && /^(?: {2,}|\t|[ \t]*$)/.test(line)) (meaning as string[]).push(line.replace(/^(?: {1,4}|\t)/, ''));
          else if (line.trim()) { close(); parts.push({ term: true, tokens: this.lexer.inline(line.trim(), []) }); }
        }
        close();
        return { type: 'terms', raw: m[0], parts, inner: parts.map((p) => p.tokens) };
      },
      renderer(t) {
        const html = (t.parts as Part[]).map(({ term, tokens, loose }) => {
          if (term) return `<dt>${this.parser.parseInline(tokens)}</dt>`;
          const only = tokens[0];
          return `<dd>${!loose && tokens.length === 1 && only.type === 'paragraph' ? this.parser.parseInline((only as Tokens.Paragraph).tokens) : this.parser.parse(tokens)}</dd>`;
        });
        return `<dl>\n${html.join('\n')}\n</dl>\n`;
      },
    },
  ],
};

/** Number the footnotes in the order they are first referred to; their list, for the document's end. */
export function footnotes(tokens: Token[], walk: (tokens: Token[], cb: (t: Token) => void) => unknown, html: (tokens: Token[]) => string): string {
  const notes = new Map<string, Note>();
  const inNotes = new Set<Token>();
  walk(tokens, (t) => {
    if (t.type !== 'footnote') return;
    const note = t as Note;
    if (!notes.has(note.id)) notes.set(note.id, note);
    walk(note.tokens, (x) => { inNotes.add(x); });
  });
  if (!notes.size) return '';
  const used: Note[] = [];
  const count = (t: Token) => {
    if (t.type !== 'footnoteRef') return;
    const ref = t as Ref;
    const note = notes.get(ref.id);
    if (!note) return;
    note.n ??= used.push(note);
    ref.n = note.n;
    ref.k = note.refs = (note.refs ?? 0) + 1;
  };
  walk(tokens, (t) => { if (!inNotes.has(t)) count(t); });
  for (const note of used) walk(note.tokens, count); // grows as notes refer to others
  if (!used.length) return '';
  const items = used.map(({ n, refs, tokens: own }) => {
    // U+FE0E: an arrow, not a picture of one.
    const back = Array.from({ length: refs! }, (_, i) => ` <a href="#footnote-ref-${n}${i ? `-${i + 1}` : ''}" title="Back to the text">↩\uFE0E</a>`).join('');
    const body = html(own).trimEnd();
    return `<li id="footnote-${n}">${body.endsWith('</p>') ? `${body.slice(0, -4)}${back}</p>` : body + back}</li>`;
  });
  return `<section class="md-footnotes">\n<ol>\n${items.join('\n')}\n</ol>\n</section>\n`;
}
