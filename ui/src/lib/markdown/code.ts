/**
 * Colours for the code blocks of a document, by the editor's own grammars and its colours
 * (lib/editor): a token gets the class of its `--hl-…` colour (`hl-keyword`), document.css gives it.
 * Loaded with the first block in a language that has a grammar (extras.ts); no DOM in here.
 */
import { StreamLanguage, LanguageSupport } from '@codemirror/language';
import { highlightCode, tagHighlighter } from '@lezer/highlight';
import { kairoHighlightStyle } from '../editor/highlight';
import { loadLanguage } from '../editor/languages';

const kind = (color: unknown): string => /--(hl-[\w-]+)/.exec(String(color))?.[1] ?? '';

const highlighter = tagHighlighter(
  kairoHighlightStyle.specs.filter((s) => kind(s.color)).map((s) => ({ tag: s.tag, class: kind(s.color) })),
);

/** The classes a block can have. */
export const CODE_CLASSES = [...new Set(kairoHighlightStyle.specs.map((s) => kind(s.color)).filter(Boolean))];

type Parser = StreamLanguage<unknown>['parser'];
const parsers = new Map<string, Parser>();

/** Get the grammar for `lang`, a name langDetect knows. */
export async function load(lang: string): Promise<void> {
  const found = await loadLanguage(lang, lang === 'javascript' ? 'a.js' : ''); // with JSX
  if (found instanceof LanguageSupport) parsers.set(lang, found.language.parser);
  else if (found instanceof StreamLanguage) parsers.set(lang, found.parser);
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** Longer blocks stay plain: they would hold up the preview. */
const LONGEST = 40_000;
/** Characters of blocks and their HTML that are kept: a long block being typed in is a new one at every change. */
export const KEEP = 4_000_000;
const kept = new Map<string, string>();
let size = 0;
export const keptSize = (): number => size;

/** The block as HTML; null: no grammar for it. Its text is `text`, letter for letter. */
export function coloured(text: string, lang: string): string | null {
  const parser = parsers.get(lang);
  if (!parser || text.length > LONGEST) return null;
  const key = `${lang}\n${text}`;
  let html = kept.get(key);
  if (html === undefined) {
    html = '';
    highlightCode(text, parser.parse(text), highlighter,
      (part, classes) => { html += classes ? `<span class="${classes}">${esc(part)}</span>` : esc(part); },
      () => { html += '\n'; });
    size += key.length + html.length;
  } else kept.delete(key);
  kept.set(key, html);
  for (const [k, h] of kept) {
    if (size <= KEEP) break;
    kept.delete(k);
    size -= k.length + h.length;
  }
  return html;
}
