/**
 * SQL as text (SKEIN-68): where each statement begins and ends, so Run takes the one under the
 * caret, and an error's place in the whole text. The server decides what is valid; this only has
 * to tell a `;` that ends a statement from one inside a string, a name or a comment.
 */

import { ASK_WITH_DEFAULT, askOf } from './askText';

/** What differs between the databases' SQL, by the name the core gives (`About.dialect`). */
export interface Lexis {
  /** `$$ … $$` and `$tag$ … $tag$` strings. */
  dollar: boolean;
  /** `E'…\'…'` strings. */
  escapes: boolean;
  /** A comment inside a comment. */
  nested: boolean;
  /** Names in `[…]` and in backquotes too. */
  brackets: boolean;
  /** Whether a word opens a body that holds statements of its own, up to its END: `head`, the
   *  statement's first words, `before`, the word before this one. All in lower case. */
  opens: ((word: string, before: string, head: string) => boolean) | null;
}

const LEXIS: Record<string, Lexis> = {
  postgres: { dollar: true, escapes: true, nested: true, brackets: false, opens: (w, before) => w === 'atomic' && before === 'begin' },
  sqlite: { dollar: false, escapes: false, nested: false, brackets: true, opens: (w, _, head) => w === 'begin' && /^create (temp |temporary )?trigger /.test(head) },
};
const PLAIN: Lexis = { dollar: false, escapes: false, nested: false, brackets: false, opens: null };
export const lexis = (dialect: string | null | undefined): Lexis => LEXIS[dialect ?? ''] ?? PLAIN;

export interface Span {
  from: number;
  to: number;
}

/** The end of what starts at `i` and holds no statement's end: a comment, a string, a quoted
 *  name; `i` itself when nothing does. Something never closed runs to the end. */
export function past(sql: string, i: number, lx: Lexis): number {
  const c = sql[i];
  const find = (what: string, from: number) => {
    const at = sql.indexOf(what, from);
    return at < 0 ? sql.length : at + what.length;
  };
  if (c === '-' && sql[i + 1] === '-') return find('\n', i);
  if (c === '/' && sql[i + 1] === '*') {
    if (!lx.nested) return find('*/', i + 2);
    let depth = 1;
    let j = i + 2;
    while (j < sql.length && depth) {
      if (sql.startsWith('/*', j)) [depth, j] = [depth + 1, j + 2];
      else if (sql.startsWith('*/', j)) [depth, j] = [depth - 1, j + 2];
      else j++;
    }
    return j;
  }
  if (c === '[' && lx.brackets) return find(']', i + 1);
  if (c === "'" || c === '"' || (c === '`' && lx.brackets)) {
    // A doubled quote closes and opens again: the same end.
    const escaped = c === "'" && lx.escapes && /[eE]/.test(sql[i - 1] ?? '') && !/[\w$]/.test(sql[i - 2] ?? '');
    for (let j = i + 1; j < sql.length; j++) {
      if (escaped && sql[j] === '\\') j++;
      else if (sql[j] === c) {
        if (sql[j + 1] === c) j++;
        else return j + 1;
      }
    }
    return sql.length;
  }
  if (c === '$' && lx.dollar && !/[\w$]/.test(sql[i - 1] ?? '')) {
    const tag = /^\$(?:[A-Za-z_\u0080-\uffff][\w\u0080-\uffff]*)?\$/.exec(sql.slice(i, i + 70))?.[0];
    if (tag) return find(tag, i + tag.length);
  }
  // A value's place, `{{ask:Label}}`: its label is words, not SQL.
  if (c === '{' && sql[i + 1] === '{') return i + (HOLE.exec(sql.slice(i, i + 1000))?.[0].length ?? 0);
  return i;
}

/** A statement's first word in lower case, past comments and opening brackets. */
export function firstWord(sql: string, dialect: string | null = null): string {
  const lx = lexis(dialect);
  for (let i = 0; i < sql.length; ) {
    if (sql.startsWith('--', i) || sql.startsWith('/*', i)) i = past(sql, i, lx);
    else if (/[\s(]/.test(sql[i])) i++;
    else return /^[a-z]*/i.exec(sql.slice(i, i + 40))![0].toLowerCase();
  }
  return '';
}

/** `{{ask:Label}}` or ``{{ask:Label:`default`}}``, as the macros write it, on one line. */
const HOLE = new RegExp(`^${ASK_WITH_DEFAULT}|^\\{\\{[^{}\\n]*\\}\\}`);

/** Each statement, without the space around it and its `;`. Comments alone are none. */
export function statements(sql: string, dialect: string | null = null): Span[] {
  const lx = lexis(dialect);
  const out: Span[] = [];
  let start = -1;
  let end = 0;
  /** Something but comments has been seen. */
  let solid = false;
  /** Its first words, the last one, and how deep in a body: a CASE in it has an END too. */
  let head = '';
  let before = '';
  let depth = 0;
  const close = () => {
    if (solid) out.push({ from: start, to: end });
    start = -1;
    solid = false;
    head = before = '';
    depth = 0;
  };
  const word = /[A-Za-z_\u0080-\uffff][\w$\u0080-\uffff]*/y;
  for (let i = 0; i < sql.length; ) {
    word.lastIndex = i;
    const w = lx.opens && !/[\w$.]/.test(sql[i - 1] ?? '') ? word.exec(sql)?.[0].toLowerCase() : undefined;
    if (w) {
      if (head.length < 40) head += `${w} `;
      if (depth) depth += w === 'case' ? 1 : w === 'end' ? -1 : 0;
      else if (lx.opens?.(w, before, head)) depth = 1;
      before = w;
      if (start < 0) start = i;
      i += w.length;
      solid = true;
      end = i;
    } else if (sql[i] === ';' && !depth) {
      close();
      i++;
    } else if (/\s/.test(sql[i])) i++;
    else {
      const comment = sql.startsWith('--', i) || sql.startsWith('/*', i);
      if (start < 0) start = i;
      const next = past(sql, i, lx);
      i = next > i ? next : i + 1;
      if (!comment) solid = true;
      if (!comment || solid) end = comment && sql[i - 1] === '\n' ? i - 1 : i;
    }
  }
  close();
  return out;
}

/** The statement a caret at `pos` is in or just after; on a blank stretch the one before it, and
 *  before any the first. `all`: the text's statements, when they are known. */
export function statementAt(sql: string, pos: number, dialect: string | null = null, all = statements(sql, dialect)): Span | null {
  let found: Span | null = all[0] ?? null;
  for (const s of all) if (s.from <= pos) found = s;
  // At the very start of the next one's line, before it: that one.
  const next = all.find((s) => s.from > pos);
  if (next && found && pos > found.to && sql.lastIndexOf('\n', pos - 1) === sql.lastIndexOf('\n', next.from - 1) && sql.slice(found.to, pos).includes('\n')) return next;
  return found;
}

/** The offset of a line and column (from 1, the column in characters, as the core counts). */
export function offsetOf(sql: string, line: number, column: number): number {
  let at = 0;
  for (let l = 1; l < line; l++) {
    const n = sql.indexOf('\n', at);
    if (n < 0) return sql.length;
    at = n + 1;
  }
  for (let c = 1; c < column && at < sql.length && sql[at] !== '\n'; c++) at += (sql.codePointAt(at) ?? 0) > 0xffff ? 2 : 1;
  return at;
}

/** The word at an offset, to mark an error's place: at least one character. */
export function wordFrom(sql: string, at: number): Span {
  const word = /^(?:"[^"\n]*"|\[[^\]\n]*\]|`[^`\n]*`|[\w$\u0080-\uffff]+(?:\.[\w$\u0080-\uffff]+)*)/.exec(sql.slice(at, at + 200))?.[0];
  const to = Math.min(sql.length, at + Math.max(1, word?.length ?? 1));
  return at < sql.length ? { from: at, to } : { from: Math.max(0, sql.length - 1), to: sql.length };
}

// ----- Values: `{{ask:Label}}` (PROPOSAL.md §7) -----

/** The places of the values in a text: each `{{…}}` outside strings, names and comments. */
export function holes(sql: string, dialect: string | null = null): (Span & { label: string | null; fallback: string })[] {
  const out: ReturnType<typeof holes> = [];
  const lx = lexis(dialect);
  for (let i = 0; i < sql.length; ) {
    const next = past(sql, i, lx);
    if (next > i && sql[i] === '{') {
      const ask = askOf(sql.slice(i + 2, next - 2));
      out.push({ from: i, to: next, label: ask?.label || null, fallback: ask?.fallback ?? '' });
    }
    i = next > i ? next : i + 1;
  }
  return out;
}

/** A statement ready for the database: its values apart from it. */
export interface Bound {
  /** With `$1`, `$2`… in the values' places. */
  sql: string;
  /** What each stands for, in order. The same label twice is one value. */
  labels: string[];
  /** By label, the value when its field is left empty; '': it has none. */
  fallbacks: Record<string, string>;
  /** Why it cannot be sent, and where. */
  problem: (Span & { text: string }) | null;
  /** An offset in `sql` as one in the text it came from. */
  back(at: number): number;
}

/** The first `{{ask:…}}` or `{{secret:…}}` on one line of a quoted text. */
function holeIn(text: string): (Span & { ask: boolean }) | null {
  let end = -1;
  let line = -1;
  for (const m of text.matchAll(/\{\{(ask|secret):/g)) {
    const at = m.index + m[0].length;
    if (end < at) end = text.indexOf('}}', at);
    if (end < 0) return null;
    if (line < at) line = (text.indexOf('\n', at) + 1 || Infinity) - 1;
    if (end < line) return { from: m.index, to: end + 2, ask: m[1] === 'ask' };
  }
  return null;
}

/** Puts `$1`… where `{{ask:Label}}` stands. A value is never written into the SQL: it goes to the
 *  database apart, so nothing in it can be read as SQL. */
export function bind(sql: string, dialect: string | null = null): Bound {
  const labels: string[] = [];
  const fallbacks: Record<string, string> = {};
  let problem: Bound['problem'] = null;
  const wrong = (at: Span, text: string) => {
    if (!problem || at.from < problem.from) problem = { from: at.from, to: at.to, text };
  };
  /** Where each kept or put piece starts, in both texts; `put`: it stands for a hole. */
  const pieces: { out: number; from: number; put: boolean }[] = [{ out: 0, from: 0, put: false }];
  let out = '';
  let done = 0;
  const found = holes(sql, dialect);
  for (const h of found) {
    const inside = sql.slice(h.from + 2, h.to - 2);
    if (h.label === null) {
      wrong(h, inside.startsWith('ask:') ? 'A value needs a name: {{ask:Label}}.' : inside.startsWith('secret:') ? 'A query cannot use a secret from the keychain.' : `{{${inside}}} is not something a query knows. A value is {{ask:Label}}.`);
      continue;
    }
    let n = labels.indexOf(h.label);
    if (n < 0) n = labels.push(h.label) - 1;
    fallbacks[h.label] ||= h.fallback;
    out += sql.slice(done, h.from);
    // Never one word with what is beside it: `id{{ask:x}}` must not become the name `id$1`.
    if (/[\w$\u0080-\uffff]$/.test(out)) out += ' ';
    pieces.push({ out: out.length, from: h.from, put: true });
    out += `$${n + 1}`;
    if (/^[\w$\u0080-\uffff]/.test(sql.slice(h.to))) out += ' ';
    pieces.push({ out: out.length, from: h.to, put: false });
    done = h.to;
  }
  out += sql.slice(done);

  // In a string it would be sent as it is written: said, rather than a query that finds nothing.
  const lx = lexis(dialect);
  let own = false;
  for (let i = 0; i < sql.length; ) {
    const next = past(sql, i, lx);
    if (next > i && sql[i] !== '{' && !sql.startsWith('--', i) && !sql.startsWith('/*', i)) {
      const m = holeIn(sql.slice(i, next));
      if (m) wrong({ from: i + m.from, to: i + m.to }, m.ask ? 'A value is never inside quotes: take the quotes around it away.' : 'A query cannot use a secret from the keychain.');
    } else if (next === i && sql[i] === '$' && /^\$\d/.test(sql.slice(i, i + 2)) && !/[\w$]/.test(sql[i - 1] ?? '')) {
      if (found.length && !own) wrong({ from: i, to: i + 2 }, 'Write every value as {{ask:Label}}, or none.');
      own = true;
    }
    i = next > i ? next : i + 1;
  }
  return {
    sql: out,
    labels,
    fallbacks,
    problem,
    back(at) {
      let p = pieces[0];
      for (const x of pieces) if (x.out <= at) p = x;
      return p.put ? p.from : Math.min(sql.length, p.from + at - p.out);
    },
  };
}
