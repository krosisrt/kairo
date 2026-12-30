/**
 * A result sorted and filtered by its columns (OCU-131), as a CSV file's table is. The database does it, over
 * all of the rows: what is asked here is sent with the query, and becomes SQL in `src/db/shape.rs`. The screen is
 * ResultGrid.svelte (the header), ColumnMenu.svelte and RecordRows.svelte (the filters above the rows).
 */
import type { Column, Value } from './resultGrid';
import { firstWord } from './sqlText';

/** What a row must have in one column: all of it holds. */
export interface ColumnFilter {
  column: number;
  kind: Kind;
  /** The value as text contains this. */
  has?: string;
  /** Only these values, or none of these; null is NULL. */
  only?: Value[];
  not?: Value[];
  from?: string;
  to?: string;
}
export type Kind = 'text' | 'number' | 'date';
export interface Shaped {
  sort: { column: number; down: boolean } | null;
  filters: ColumnFilter[];
}
/** As the core takes it. */
export interface Shape extends Shaped {
  columns: string[];
  /** Not the rows: this column's different values, and how many rows have each. */
  count?: number;
}

export const AS_IT_CAME: Shaped = { sort: null, filters: [] };
export const isShaped = (s: Shaped): boolean => !!s.sort || s.filters.length > 0;

/** Values listed for one column. */
export const MOST_VALUES = 200;
/** A longer value is not offered: it may have been cut, and would find nothing. */
const LONG_VALUE = 2000;

/** The rows of a query can be asked for again, sorted: a cursor or a list of settings cannot. */
export const canShape = (sql: string, dialect: string | null): boolean => ['select', 'with', 'values', 'table'].includes(firstWord(sql, dialect));

/** How a column's from and to are compared. An amount of money goes as text, which PostgreSQL reads itself. */
export function kindOf(c: Column): Kind {
  if (c.typeName === 'money') return 'text';
  if (c.numeric) return 'number';
  return /^(date|datetime|time|timetz|timestamp|timestamptz)\b/.test(c.typeName) ? 'date' : 'text';
}
/** PostgreSQL knows no order for these. */
export const canSort = (c: Column, dialect: string | null): boolean => dialect !== 'postgres' || !/^(json|xml|point|line|lseg|box|path|polygon|circle)(\[\])?$/.test(c.typeName);

/** A click on a column's name: up, down, then as it came. */
export function nextSort(sort: Shaped['sort'], column: number): Shaped['sort'] {
  if (sort?.column !== column) return { column, down: false };
  return sort.down ? null : { column, down: true };
}

export const isEmpty = (f: ColumnFilter): boolean => !f.has && !f.only && !f.not?.length && !f.from?.trim() && !f.to?.trim();

/** One column's filter in the place of its last one. */
export function withFilter(s: Shaped, f: ColumnFilter): Shaped {
  const at = s.filters.findIndex((x) => x.column === f.column);
  const filters = s.filters.filter((x) => x.column !== f.column);
  if (!isEmpty(f)) filters.splice(at < 0 ? filters.length : at, 0, f);
  return { ...s, filters };
}

export const toShape = (columns: readonly Column[], s: Shaped): Shape => ({ columns: columns.map((c) => c.name), sort: s.sort, filters: s.filters });
/** The question for a column's values: those the other columns' filters leave. */
export const toCount = (columns: readonly Column[], s: Shaped, column: number): Shape => ({ columns: columns.map((c) => c.name), sort: null, filters: s.filters.filter((f) => f.column !== column), count: column });

export interface Listed {
  values: [Value, number][];
  /** There are others. */
  more: boolean;
}
export function listed(rows: Value[][], more: boolean): Listed {
  const short = rows.filter(([v]) => (v?.length ?? 0) <= LONG_VALUE);
  const values = short.slice(0, MOST_VALUES).map(([v, n]): [Value, number] => [v ?? null, Number(n)]);
  return { values, more: more || values.length < rows.length };
}

export const isTicked = (f: ColumnFilter, v: Value): boolean => (f.only ? f.only.includes(v) : !f.not?.includes(v));
/** Ticks or unticks a value; `all`: every value there is, when they are known. */
export function tick(f: ColumnFilter, v: Value, on: boolean, all: readonly Value[] | null): ColumnFilter {
  const { only, not, ...rest } = f;
  if (only) {
    const next = on ? [...new Set([...only, v])] : only.filter((x) => x !== v);
    return all && all.every((x) => next.includes(x)) ? rest : { ...rest, only: next };
  }
  const next = on ? (not ?? []).filter((x) => x !== v) : [...new Set([...(not ?? []), v])];
  return next.length ? { ...rest, not: next } : rest;
}

export const valueText = (v: Value): string => (v === null ? '(null)' : v === '' ? '(empty)' : v.slice(0, 120).replace(/\s+/g, ' '));

/** A filter in a few words. */
export function filterWords(f: ColumnFilter): string {
  const some = (list: Value[]) =>
    list
      .slice(0, 2)
      .map((v) => valueText(v))
      .map((t) => (t.length > 24 ? `${t.slice(0, 23)}…` : t))
      .join(', ') + (list.length > 2 ? ` +${list.length - 2}` : '');
  const out: string[] = [];
  if (f.has) out.push(`contains “${f.has}”`);
  if (f.only) out.push(f.only.length ? some(f.only) : 'none');
  if (f.not?.length) out.push(`not ${some(f.not)}`);
  if (f.from?.trim()) out.push(`from ${f.from.trim()}`);
  if (f.to?.trim()) out.push(`to ${f.to.trim()}`);
  return out.join(' · ');
}
