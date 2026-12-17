/** Putting a result back into the text: JSON-aware replacement, and the same change everywhere. */
import type { Ctx } from './types';
import type { Inspector } from './inspectors';
import { findAll } from './inspectors';
import type { Tool } from './types';

export interface Edit {
  from: number;
  to: number;
  insert: string;
}

/**
 * Where a position inside a piece of the document is in the document: `at` is
 * a line and column from 1 within the text that starts at offset `from`.
 */
export function positionInDoc(doc: string, from: number, at: { line: number; col: number }): { line: number; col: number } {
  let line = 1, lineStart = 0;
  for (let i = doc.indexOf('\n'); i !== -1 && i < from; i = doc.indexOf('\n', i + 1)) {
    line++;
    lineStart = i + 1;
  }
  return { line: line + at.line - 1, col: at.line === 1 ? from - lineStart + at.col : at.col };
}

const isJsonNumber = (s: string) => /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?$/.test(s);

/**
 * Inside JSON, a value that changes between number and string keeps the file
 * valid: a bare number replaced by text gets quotes, and a quoted value
 * replaced by a number loses them.
 */
export function jsonAware(doc: string, edit: Edit, ctx: Pick<Ctx, 'lang' | 'fileName'>): Edit {
  const isJson = ctx.lang === 'json' || /\.json$/i.test(ctx.fileName);
  if (!isJson) return edit;
  const quoted = doc[edit.from - 1] === '"' && doc[edit.to] === '"';
  if (!quoted && isJsonNumber(doc.slice(edit.from, edit.to)) && !isJsonNumber(edit.insert)) {
    return { ...edit, insert: JSON.stringify(edit.insert) };
  }
  if (quoted && isJsonNumber(edit.insert)) {
    // Only when the quotes hold exactly this value.
    return { from: edit.from - 1, to: edit.to + 1, insert: edit.insert };
  }
  return edit;
}

/**
 * The same tool applied to every value the inspector finds in `doc`
 * (Do All). Values the tool can't handle are left as they are.
 */
export async function editsForAll(doc: string, ins: Inspector, tool: Tool, ctx: Ctx): Promise<Edit[]> {
  const edits: Edit[] = [];
  const done = new Map<string, string | null>();
  for (const m of findAll(ins, doc, ctx)) {
    let out = done.get(m.text);
    if (out === undefined) {
      const r = await tool.run(m.text, ctx);
      out = r.type === 'text' ? r.text : null;
      done.set(m.text, out);
    }
    if (out === null || out === m.text) continue;
    edits.push(jsonAware(doc, { from: m.from, to: m.from + m.text.length, insert: out }, ctx));
  }
  return edits;
}
