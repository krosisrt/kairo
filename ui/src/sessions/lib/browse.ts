/**
 * What a database holds, as the tab's list and tables show it (SKEIN-68, P4): the core's answers
 * (`src/db/browse.rs`), the list's rows and their words. The screen is ObjectList.svelte and
 * TableView.svelte.
 */
import type { Rows } from './databases';

export interface Schema {
  name: string;
  /** The database's own. */
  system: boolean;
  /** Where a name without a schema is made. */
  first: boolean;
}
export type ObjectKind = 'table' | 'partitioned' | 'view' | 'materialized' | 'foreign' | 'virtual';
export interface DbObject {
  schema: string;
  name: string;
  kind: ObjectKind;
  partition: boolean;
  /** The database's estimate. */
  rows: number | null;
}
export interface Objects {
  items: DbObject[];
  more: boolean;
}
export interface Named {
  name: string;
  definition: string;
}
export interface Structure {
  kind: ObjectKind;
  rows: number | null;
  comment: string | null;
  columns: { name: string; typeName: string; nullable: boolean; /** In the primary key. */ key: boolean; default: string | null; comment: string | null }[];
  indexes: { name: string; definition: string; primary: boolean; unique: boolean; valid: boolean }[];
  constraints: Named[];
  referencedBy: Named[];
  partitionedBy: string | null;
  partitions: Named[];
  morePartitions: boolean;
  query: string | null;
}
/** Where a page begins, as the core's `Start`. */
export type Start = 'first' | { after: string[] } | { skip: number };
export interface Page {
  rows: Rows;
  /** The columns in whose order the rows are; empty: in no order. */
  key: string[];
  next: Start | null;
}

const WORDS: Record<ObjectKind, string> = { table: 'table', partitioned: 'partitioned table', view: 'view', materialized: 'materialized view', foreign: 'foreign table', virtual: 'virtual table' };
export const kindText = (o: Pick<DbObject, 'kind' | 'partition'>) => (o.partition ? 'partition' : WORDS[o.kind]);
export const isView = (k: ObjectKind) => k === 'view' || k === 'materialized';

/** An estimate, short: `~840`, `~18k`, `~1.2M`. */
export function roughly(n: number): string {
  for (const [size, unit] of [[1e9, 'B'], [1e6, 'M'], [1e3, 'k']] as const) {
    if (n < size * 0.9995) continue;
    const v = n / size;
    return `~${v < 9.95 ? v.toFixed(1).replace('.0', '') : Math.round(v)}${unit}`;
  }
  return `~${n}`;
}

/** `sales.orders: table, about 412,000 rows (the database’s estimate)`. */
export function objectText(o: DbObject): string {
  const rows = o.rows === null ? '' : `, about ${o.rows.toLocaleString('en-US')} ${o.rows === 1 ? 'row' : 'rows'} (the database’s estimate)`;
  return `${o.schema}.${o.name}: ${kindText(o)}${rows}`;
}

/** A schema in the list, once opened. */
export interface Opened {
  shown: boolean;
  /** Null: being read. */
  objects: Objects | null;
  error: string | null;
}

export type ListRow =
  | { kind: 'schema'; schema: Schema; shown: boolean }
  | { kind: 'object'; object: DbObject; /** Its schema is said on the row. */ far: boolean }
  | { kind: 'say'; text: string; wrong: boolean };

/** The list's rows: the schemas with what is open in them, or what a search found. */
export function listRows(schemas: readonly Schema[], opened: Readonly<Record<string, Opened>>, found: Objects | null): ListRow[] {
  const say = (text: string, wrong = false): ListRow => ({ kind: 'say', text, wrong });
  const out: ListRow[] = [];
  if (found) {
    for (const object of found.items) out.push({ kind: 'object', object, far: true });
    if (!found.items.length) out.push(say('No table or view has that name.'));
    if (found.more) out.push(say(`The first ${found.items.length}: type more of the name.`));
    return out;
  }
  for (const schema of schemas) {
    const o = opened[schema.name];
    const shown = !!o?.shown;
    out.push({ kind: 'schema', schema, shown });
    if (!shown) continue;
    if (o.error) out.push(say(o.error, true));
    else if (!o.objects) out.push(say('Reading…'));
    else {
      for (const object of o.objects.items) out.push({ kind: 'object', object, far: false });
      if (!o.objects.items.length) out.push(say('No tables or views.'));
      if (o.objects.more) out.push(say('There are more: find them by name.'));
    }
  }
  return out;
}

/** The nearest row that can be chosen from `at`, going `by` (never one that only says something). */
export function stepRow(rows: readonly ListRow[], at: number, by: number): number {
  const to = Math.max(0, Math.min(rows.length - 1, at + by));
  for (const dir of by < 0 ? [-1, 1] : [1, -1]) for (let i = to; i >= 0 && i < rows.length; i += dir) if (rows[i].kind !== 'say') return i;
  return -1;
}

/** `rows 501 to 1,000`. `first`: how many are on the pages before. */
export function pageText(first: number, n: number): string {
  if (!n) return first ? 'no more rows' : 'no rows';
  return `rows ${(first + 1).toLocaleString('en-US')} to ${(first + n).toLocaleString('en-US')}`;
}
