/**
 * The names the editor completes (SKEIN-68, P4): asked of the database a few at a time, by what
 * has been typed, so a database with thousands of tables is never read whole. An answer that was
 * complete also serves the longer words that begin the same way.
 */
import type { NamePlace } from './sqlNames';

export interface Name {
  name: string;
  /** As it must stand in SQL. */
  sql: string;
  kind: 'table' | 'view' | 'schema' | 'column';
  detail: string;
}
export interface Names {
  items: Name[];
  /** Others begin the same way: a longer word is asked about again. */
  more: boolean;
}

/** The database's answers; null: it is busy with a statement, and typing does not wait. */
export interface NameSource {
  names(schema: string | null, prefix: string): Promise<Names | null>;
  columns(table: string): Promise<Names | null>;
}

const NONE: Names = { items: [], more: false };
/** Tables of one statement whose columns are offered. */
const MOST = 12;

export class NameBook {
  #ask: NameSource;
  #tables = new Map<string, Map<string, Promise<Names | null>>>();
  #columns = new Map<string, Promise<Names | null>>();
  constructor(ask: NameSource) {
    this.#ask = ask;
  }

  /** Forgets everything: the list was refreshed, or the connection is another. */
  clear() {
    this.#tables.clear();
    this.#columns.clear();
  }

  async tables(schema: string | null, word: string): Promise<Names> {
    const typed = word.toLowerCase();
    let known = this.#tables.get(schema ?? '');
    if (!known) this.#tables.set(schema ?? '', (known = new Map()));
    for (let n = typed.length; n >= 0; n--) {
      const have = await known.get(typed.slice(0, n));
      if (have && (!have.more || n === typed.length)) return n === typed.length ? have : { items: have.items.filter((i) => i.name.toLowerCase().startsWith(typed)), more: false };
    }
    return this.#keep(known, typed, () => this.#ask.names(schema, typed));
  }

  columns(table: string): Promise<Names> {
    return this.#keep(this.#columns, table, () => this.#ask.columns(table));
  }

  /** Keeps an answer that says something: not a failure, a busy database, or nothing found (it
   *  may be made a moment later). */
  async #keep(known: Map<string, Promise<Names | null>>, key: string, ask: () => Promise<Names | null>): Promise<Names> {
    let asked = known.get(key);
    if (!asked) known.set(key, (asked = ask().catch(() => null)));
    const answer = await asked;
    if (!answer?.items.length && known.get(key) === asked) known.delete(key);
    return answer ?? NONE;
  }
}

/** Two names as SQL compares them: without quotes the case does not count. */
const meant = (raw: string) => (raw[0] === '"' || raw[0] === '`' ? raw.slice(1, -1).replaceAll(raw[0].repeat(2), raw[0]) : raw[0] === '[' ? raw.slice(1, -1) : raw.toLowerCase());
const own = (raw: string, detail: string): Name => ({ name: meant(raw), sql: raw, kind: 'table', detail });

/** The names that can stand at a place in a statement. */
export async function namesFor(place: NamePlace, book: NameBook): Promise<Names> {
  const { of, word, table, tables, made } = place;
  if (of.length) {
    if (of.length === 1) {
      const it = meant(of[0]);
      const used = table ? undefined : (tables.find((t) => t.alias !== null && meant(t.alias) === it) ?? tables.find((t) => t.alias === null && meant(t.path[t.path.length - 1]) === it));
      if (used) return isMade(used.path) ? NONE : book.columns(used.path.join('.'));
      if (made.some((m) => meant(m) === it)) return NONE;
      // A schema, else a table the statement names further on.
      const inside = await book.tables(of[0], word);
      return table || inside.items.length ? inside : book.columns(of[0]);
    }
    return table ? NONE : book.columns(of.join('.'));
  }
  if (table) {
    const found = await book.tables(null, word);
    return { items: [...made.map((m) => own(m, 'this query')), ...found.items], more: found.more };
  }
  const columns = await Promise.all(tables.filter((t) => !isMade(t.path)).slice(0, MOST).map((t) => book.columns(t.path.join('.'))));
  const items = new Map<string, Name>();
  for (const t of tables) {
    const short = t.alias ?? t.path[t.path.length - 1];
    items.set(short, own(short, t.alias ? t.path.join('.') : 'table'));
  }
  for (const c of columns.flatMap((c) => c.items)) if (!items.has(c.sql)) items.set(c.sql, c);
  return { items: [...items.values()], more: false };

  function isMade(path: string[]) {
    return path.length === 1 && made.some((m) => meant(m) === meant(path[0]));
  }
}
