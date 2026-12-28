/**
 * Where a query goes that is put into an editor with text in it (owner, 2026-12-27): below what is there,
 * under a comment with its name. Nothing of the user's is replaced.
 */
import { lexis, past, statements, type Span } from './sqlText';

export interface Piece {
  /** What the comment over it says; none without it. */
  name?: string;
  description?: string | null;
  sql: string;
}
export interface Put {
  /** In the text as it was. */
  changes: (Span & { insert: string })[];
  /** The new text, and where the query's own begins in it. */
  text: string;
  at: number;
}

const above = (q: Piece): string => (q.name ? `-- ${q.name}${q.description ? `: ${q.description}` : ''}\n` : '');

/** Where the last word of a statement ends, before the comments after it. */
function solidEnd(text: string, s: Span, dialect: string | null): number {
  const lx = lexis(dialect);
  let end = s.from;
  for (let i = s.from; i < s.to; ) {
    const comment = text.startsWith('--', i) || text.startsWith('/*', i);
    const next = Math.max(past(text, i, lx), i + 1);
    if (!comment && !/\s/.test(text[i])) end = Math.min(next, s.to);
    i = next;
  }
  return end;
}

/** The query below `text`. Null when something in the text is never closed: a quote or a comment would
 *  take the query in. */
export function putBelow(text: string, q: Piece, dialect: string | null): Put | null {
  const all = statements(text, dialect);
  const last = all.at(-1);
  const end = text.trimEnd().length;
  const semi = last && !/^\s*;/.test(text.slice(last.to)) ? solidEnd(text, last, dialect) : null;
  const sql = q.sql.trim();
  const lead = `${end ? '\n\n' : ''}${above(q)}`;
  const changes =
    semi === end
      ? [{ from: end, to: text.length, insert: `;${lead}${sql}` }]
      : [...(semi !== null ? [{ from: semi, to: semi, insert: ';' }] : []), { from: end, to: text.length, insert: `${lead}${sql}` }];
  let out = '';
  let done = 0;
  for (const c of changes) {
    out += text.slice(done, c.from) + c.insert;
    done = c.to;
  }
  const own = statements(sql, dialect);
  const now = statements(out, dialect);
  if (now.length !== all.length + own.length) return null;
  return { changes, text: out, at: out.length - sql.length };
}

/** The statement of the text that is this query's only one already, with its comment or without. */
export function placeOf(text: string, q: Piece, dialect: string | null): Span | null {
  const sql = q.sql.trim();
  const own = statements(sql, dialect);
  if (own.length !== 1) return null;
  const mine = sql.slice(own[0].from, own[0].to);
  return statements(text, dialect).find((s) => [mine, above(q) + mine].includes(text.slice(s.from, s.to))) ?? null;
}
