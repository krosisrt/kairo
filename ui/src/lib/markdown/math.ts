/** Formulas (TeX) as MathML, which WebKit draws itself: no fonts and no styles come along. Loaded with
 *  the first formula (extras.ts); no DOM in here. */
import katex from 'katex';

const KEEP = 500;
const kept = new Map<string, string | null>();

/** The formula as MathML; null: KaTeX does not understand it. */
export function formula(tex: string, display: boolean): string | null {
  const key = `${display}${tex}`;
  let html = kept.get(key);
  if (html === undefined) {
    try {
      html = katex.renderToString(tex, { output: 'mathml', displayMode: display, trust: false, strict: 'ignore', maxSize: 50 })
        // The TeX once more, for programs that read it: here it would be text to find and to copy.
        .replace(/<annotation\b[^>]*>[^]*?<\/annotation>/g, '');
    } catch { html = null; }
    kept.set(key, html);
    if (kept.size > KEEP) kept.delete(kept.keys().next().value!);
  }
  return html;
}
