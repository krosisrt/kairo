/**
 * What only some documents need: the grammars for their code blocks, and KaTeX for formulas. Fetched
 * when a document has use for them; until then a block is plain and a formula shows its text.
 */
import { EXT_TO_LANG } from '../langDetect';

let code: typeof import('./code') | null = null;
let math: typeof import('./math') | null = null;

const ALSO: Record<string, string> = {
  shell: 'bash', console: 'bash', dockerfile: 'bash', makefile: 'bash', golang: 'go', 'c++': 'cpp', 'c#': 'csharp',
  conf: 'ini', patch: 'diff', diff: 'diff', postgresql: 'sql', mysql: 'sql', psql: 'sql',
};
const NAMES = new Set(Object.values(EXT_TO_LANG));

/** The language a fence names in its first word (```js {1,3}), as langDetect calls it. */
export function fenceLang(info: string | undefined): string | null {
  const word = /^\s*([^\s`{,:]+)/.exec(info ?? '')?.[1].toLowerCase();
  if (!word) return null;
  if (Object.hasOwn(ALSO, word)) return ALSO[word];
  return NAMES.has(word) ? word : Object.hasOwn(EXT_TO_LANG, word) ? EXT_TO_LANG[word] : null;
}

const FENCE = /^[ \t>*+\-\d.):]*(?:`{3,}|~{3,}(?!~))([^\n`]+)$/gm;
const MATH = /\$\$|\$`|(?:^|[^\w$\\])\$(?![\s$])[^$\n]*\$(?![\w$({])|^[ \t>*+\-\d.):]*(?:`{3,}|~{3,})[ \t]*math\b/m;

/** By what it is for, the fetch; and what is over with, well or not. */
const asked = new Map<string, Promise<void>>();
const over = new Set<string>();

function ask(what: string, fetch: () => Promise<unknown>): Promise<void> {
  let p = asked.get(what);
  if (!p) {
    p = fetch().then(() => undefined, (e) => console.error(`The preview goes without ${what}:`, e)).then(() => { over.add(what); });
    asked.set(what, p);
  }
  return p;
}

/** Fetch what `source` needs; null: it is all here. Afterwards, render it again. */
export function loadExtras(source: string): Promise<unknown> | null {
  const jobs: Promise<void>[] = [];
  if (!over.has('formulas') && MATH.test(source)) jobs.push(ask('formulas', async () => { math = await import('./math'); }));
  for (const [, info] of source.matchAll(FENCE)) {
    const lang = fenceLang(info);
    if (!lang || over.has(lang)) continue;
    jobs.push(ask(lang, async () => {
      const m = await import('./code');
      await m.load(lang);
      code = m;
    }));
  }
  return jobs.length ? Promise.all(jobs) : null;
}

export const colouredCode = (text: string, info: string | undefined): string | null => {
  const lang = fenceLang(info);
  return lang && code ? code.coloured(text, lang) : null;
};

export const formulaHtml = (tex: string, display: boolean): string | null => math?.formula(tex, display) ?? null;
