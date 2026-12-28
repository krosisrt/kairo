/**
 * One row read as a record (OCU-105): what its panel shows of a value, and where a foreign key leads.
 * The screen is RecordRows.svelte.
 */
import type { DbObject } from './browse';
import type { Column, Value } from './resultGrid';

/** What is known of a table's columns beyond a result's own words. */
export interface Facts {
  /** Names in the primary key. */
  key: ReadonlySet<string>;
  links: { columns: string[]; to: DbObject; toColumns: string[] }[];
  /** PostgreSQL's: a server may be set to read a backslash in plain quotes as the start of an escape. */
  escapes?: boolean;
}

/** What `db_keys` says of a table. */
export interface Keys {
  key: string[];
  links: (Pick<DbObject, 'schema' | 'name' | 'kind'> & { columns: string[]; toColumns: string[] })[];
}

/** Characters of one value on the page; Copy takes the rest too. */
export const SHOWN = 20_000;
/** Longer JSON stays as it came. */
const MAX_JSON = 200_000;

/** JSON with a line for each member, every number and string as it was written (parsing and writing it
 *  again would round a long number): its first `most` characters, and how many come after them. The rest
 *  is counted, not made: a row is read again at every step through the rows. Null: it is not JSON. */
export function prettyJson(text: string, most = Infinity): { text: string; left: number } | null {
  if (text.length > MAX_JSON || !/^\s*[[{]/.test(text)) return null;
  try {
    JSON.parse(text);
  } catch {
    return null;
  }
  let out = '';
  let length = 0;
  let depth = 0;
  const add = (t: string) => {
    if (out.length < most) out += t;
    length += t.length;
  };
  const line = () => add(`\n${'  '.repeat(Math.min(depth, 40))}`);
  for (const [t] of text.matchAll(/"[^"\\]*(?:\\.[^"\\]*)*"|[[{]\s*[\]}]|[[\]{},:]|[^\s"[\]{},:]+/g)) {
    if (t === '{' || t === '[') {
      add(t);
      depth++;
      line();
    } else if (t === '}' || t === ']') {
      depth--;
      line();
      add(t);
    } else if (t === ',') {
      add(t);
      line();
    } else if (t === ':') add(': ');
    // An empty one stays on its line.
    else if (t[0] === '{' || t[0] === '[') add(t[0] + t[t.length - 1]);
    else add(t);
  }
  return { text: out.slice(0, most), left: Math.max(0, length - most) };
}

/** A value as the panel shows it, and how many characters it leaves out. */
export function shownValue(v: string): { text: string; left: number } {
  return prettyJson(v, SHOWN) ?? { text: v.slice(0, SHOWN), left: Math.max(0, v.length - SHOWN) };
}

/** A table's keys, as its records show them. `dialect`: the database's. */
export function factsOf(keys: Keys, dialect: string | null = null): Facts {
  // Of the keys on one column the first is shown. A file can have any number of them, and each column of
  // the record looks through the list.
  const led = new Set<string>();
  const links = keys.links.filter(({ columns }) => {
    const more = columns.some((c) => !led.has(c));
    for (const c of columns) led.add(c);
    return more;
  });
  return {
    key: new Set(keys.key),
    links: links.map(({ columns, toColumns, schema, name, kind }) => ({ columns, to: { schema, name, kind, partition: false, rows: null }, toColumns })),
    escapes: dialect === 'postgres',
  };
}

const quoted = (name: string) => `"${name.replace(/"/g, '""')}"`;
/** A value in a condition; a number bare, as a column without a type compares it. With `escapes` a backslash
 *  is written so that it means itself on every server: a quote after one could end the text. */
function literal(v: string, numeric: boolean, escapes: boolean): string {
  if (numeric && /^-?\d+(\.\d+)?$/.test(v)) return v;
  const text = `'${v.replace(/'/g, "''")}'`;
  return escapes && v.includes('\\') ? `E${text.replace(/\\/g, '\\\\')}` : text;
}

/** The row a foreign key points to, as a filter of its table. Null: it points to nothing, or part of the
 *  key is not in this result. */
export function leadsTo(link: Facts['links'][number], columns: readonly Column[], row: readonly Value[], escapes = false): string | null {
  const parts: string[] = [];
  for (const [i, name] of link.columns.entries()) {
    const at = columns.findIndex((c) => c.name === name);
    const v = at < 0 ? null : row[at];
    // A cut value would find nothing.
    if (v == null || v.length > 1000 || link.toColumns[i] === undefined) return null;
    parts.push(`${quoted(link.toColumns[i])} = ${literal(v, columns[at].numeric, escapes)}`);
  }
  return parts.length ? parts.join(' and ') : null;
}
