/** A saved query as Settings › Library edits it, and back: as `macroEdit.ts` does for a macro. */
import { splitList } from './macroEdit';
import type { Engine, Query } from './queries';

export interface QueryDraft {
  name: string;
  description: string;
  keys: string;
  bar: boolean;
  /** '': none. */
  icon: string;
  color: string;
  /** Comma-separated, as typed. */
  groups: string;
  hosts: string;
  /** '': every database. */
  engine: Engine | '';
  word: string;
  run: boolean;
  sql: string;
}

export function toQueryDraft(q: Query): QueryDraft {
  return {
    name: q.name,
    description: q.description ?? '',
    keys: q.keys ?? '',
    bar: q.bar,
    icon: q.icon ?? '',
    color: q.color ?? '',
    groups: (q.groups ?? []).join(', '),
    hosts: (q.hosts ?? []).join(', '),
    engine: q.engine ?? '',
    word: q.word ?? '',
    run: q.run,
    sql: q.sql,
  };
}

export function fromQueryDraft(d: QueryDraft): Query {
  return {
    name: d.name.trim(),
    description: d.description.trim() || null,
    keys: d.keys.trim() || null,
    bar: d.bar,
    icon: d.icon || null,
    color: d.color || null,
    groups: splitList(d.groups),
    hosts: splitList(d.hosts),
    engine: d.engine || null,
    word: d.word.trim() || null,
    run: d.run,
    sql: d.sql,
  };
}

export const blankQuery = (): QueryDraft => toQueryDraft({ name: '', bar: false, run: false, sql: '' });

/** What is wrong with a draft, by field; the core checks again on Save. */
export function queryProblems(d: QueryDraft): { name?: string; word?: string; sql?: string } {
  const out: ReturnType<typeof queryProblems> = {};
  if (!d.name.trim()) out.name = 'A query needs a name.';
  if (d.word.trim() && !/^[\p{Alphabetic}_][\p{Alphabetic}\p{N}_]{0,39}$/u.test(d.word.trim())) out.word = 'One word of letters, digits and _, not starting with a digit.';
  if (!d.sql.trim()) out.sql = 'There is no SQL in it.';
  return out;
}
