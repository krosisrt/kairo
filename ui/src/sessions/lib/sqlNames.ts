/**
 * Where the caret stands in a statement, for completing names (SKEIN-68, P4): what is before the
 * dot, whether a table's name goes there, and the tables the statement uses. A reading of the
 * words only: what exists, the database says (`names.ts`).
 */
import { lexis, past, statementAt } from './sqlText';

/** A table a statement names, as written there. */
export interface Used {
  path: string[];
  alias: string | null;
}

export interface NamePlace {
  /** Where the word begins, and what of it is before the caret. */
  from: number;
  word: string;
  /** The names before it, each with a dot after it, as written. */
  of: string[];
  /** A table's name goes here: after `from`, `join`, a comma between tables. */
  table: boolean;
  tables: Used[];
  /** Names the statement makes itself: `with recent as (…)`. */
  made: string[];
}

interface Token {
  kind: 'word' | 'quoted' | 'mark' | 'closed';
  text: string;
  from: number;
  to: number;
}

const WORD = /[\p{L}_][\p{L}\p{N}_$]*/uy;
const OPENS = new Set(['from', 'join', 'update', 'into']);
/** Words that end a list of tables. */
const ENDS = new Set('select where group order having limit offset union intersect except set values returning window fetch for with'.split(' '));
/** Words after a table's name that are not its alias. */
const NOT_ALIAS = new Set([...OPENS, ...ENDS, ...'on using cross inner left right full natural outer as lateral only tablesample when default and or not'.split(' ')]);

/** A statement's words, names and marks; what cannot hold a name (strings, comments, values'
 *  places) is one closed token. */
function tokens(sql: string, from: number, to: number, dialect: string | null): Token[] {
  const lx = lexis(dialect);
  const out: Token[] = [];
  const text = sql.slice(0, to);
  for (let i = from; i < to; ) {
    const next = past(text, i, lx);
    if (next > i) {
      out.push({ kind: /["`[]/.test(text[i]) ? 'quoted' : 'closed', text: text.slice(i, next), from: i, to: next });
      i = next;
      continue;
    }
    WORD.lastIndex = i;
    const word = WORD.exec(text)?.[0];
    if (word) out.push({ kind: 'word', text: word, from: i, to: i + word.length });
    // A number with what is glued to it is no name.
    const other = word ?? /^\d[\w.]*/.exec(text.slice(i, i + 80))?.[0];
    if (!word && !/\s/.test(text[i])) out.push({ kind: other ? 'closed' : 'mark', text: other ?? text[i], from: i, to: i + (other?.length ?? 1) });
    i += other?.length ?? 1;
  }
  return out;
}

const isName = (t: Token | undefined): t is Token => t?.kind === 'word' || t?.kind === 'quoted';
const low = (t: Token | undefined) => (t?.kind === 'word' ? t.text.toLowerCase() : null);

/** The place of a caret at `pos`; null where no name can be: in a string, a comment, quotes, a
 *  number, the middle of a word, outside every statement. */
export function namePlace(sql: string, pos: number, dialect: string | null = null): NamePlace | null {
  const s = statementAt(sql, pos, dialect);
  if (!s || pos < s.from || (pos > s.to && sql.slice(s.to, pos).trim())) return null;
  const all = tokens(sql, s.from, Math.max(s.to, pos), dialect);

  for (const t of all) {
    if (t.from >= pos || t.to < pos) continue;
    if (t.kind === 'word' && t.to > pos) return null;
    // At the end of a string it is closed; a comment to the line's end is not, nor a number.
    if ((t.kind === 'closed' || t.kind === 'quoted') && (t.to > pos || t.text.startsWith('--') || /^\d/.test(t.text) || !closed(t.text))) return null;
  }
  /** The first token of the name at the caret, else the first one after the caret. */
  let at = all.findIndex((t) => t.from >= pos || (t.kind === 'word' && t.to === pos));
  if (at < 0) at = all.length;
  const typed = all[at]?.kind === 'word' && all[at].from < pos && all[at].to === pos ? all[at] : null;
  const from = typed?.from ?? pos;
  const of: string[] = [];
  let start = at;
  while (all[start - 1]?.text === '.' && all[start - 1].to === (of.length || typed ? all[start].from : pos) && isName(all[start - 2]) && all[start - 2].to === all[start - 1].from) {
    of.unshift(all[start - 2].text);
    start -= 2;
  }
  if (all[start - 1]?.text === '.' && all[start - 1].to === (of.length || typed ? all[start].from : pos)) return null;

  const tables: Used[] = [];
  let table = false;
  const levels = [{ list: false, expect: false }];
  for (let i = 0; i <= all.length; i++) {
    const level = levels[levels.length - 1];
    if (i === start) table = level.expect;
    const t = all[i];
    if (!t) break;
    const w = low(t);
    if (t.text === '(') {
      // `from (a join b)`; a query in brackets begins with a word that ends it.
      levels.push({ list: level.expect, expect: level.expect });
      level.expect = false;
    } else if (t.text === ')') {
      if (levels.length > 1) levels.pop();
    } else if (t.text === ',') {
      if (level.list) level.expect = true;
    } else if (w && OPENS.has(w) && !(w === 'update' && low(all[i - 1]) === 'for')) {
      level.list = w === 'from' || w === 'join';
      level.expect = true;
    } else if (w && ENDS.has(w)) level.list = level.expect = false;
    else if (level.expect && isName(t) && w !== 'only' && w !== 'lateral') {
      const path = [t.text];
      const first = i;
      while (all[i + 1]?.text === '.' && isName(all[i + 2])) {
        path.push(all[i + 2].text);
        i += 2;
      }
      level.expect = false;
      // The one being typed is not known yet.
      if (first === start && (typed || of.length)) {
        table = true;
        continue;
      }
      if (all[i + 1]?.text === '(') continue;
      const as = low(all[i + 1]) === 'as' ? 1 : 0;
      const name = all[i + 1 + as];
      const alias = isName(name) && name !== typed && !NOT_ALIAS.has(low(name) ?? '') ? name.text : null;
      if (alias) i += 1 + as;
      tables.push({ path, alias });
    }
  }

  const made: string[] = [];
  if (low(all[0]) === 'with')
    for (let i = 1; i < all.length; i++) {
      if (!isName(all[i]) || (low(all[i - 1]) !== 'with' && low(all[i - 1]) !== 'recursive' && all[i - 1].text !== ',')) continue;
      let j = i + 1;
      if (all[j]?.text === '(') while (j < all.length && all[j++].text !== ')');
      if (low(all[j]) !== 'as') continue;
      j++;
      while (low(all[j]) === 'not' || low(all[j]) === 'materialized') j++;
      if (all[j]?.text === '(') made.push(all[i].text);
    }
  return { from, word: typed?.text ?? '', of, table, tables, made };
}

/** Whether a string, a quoted name or a comment has its end. */
function closed(text: string): boolean {
  if (text.startsWith('/*')) return text.length > 3 && text.endsWith('*/');
  if (text.startsWith('{{')) return text.endsWith('}}');
  if (text[0] === '$') return text.length > 2 && text.endsWith(/^\$[^$]*\$/.exec(text)?.[0] ?? '$') && text !== /^\$[^$]*\$/.exec(text)?.[0];
  return text.length > 1 && text.endsWith(text[0] === '[' ? ']' : text[0]);
}
