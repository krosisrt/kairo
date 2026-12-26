/**
 * Saved queries (SKEIN-68, docs/postgres/PROPOSAL.md §7, §10): the parts without a screen. The
 * files are the core's (`src/queries.rs`).
 *
 * **Loading a query never runs it.** Which of the two a gesture does is decided in one place,
 * `action`, and what each does in another, `useQuery`: both are tested for every way in.
 */
import { rank } from '$lib/fuzzy';
import type { Host } from './hosts.svelte';
import { matchKeys, parseKeys } from './macros';
import type { Platform } from './platform';
import { appTakes, type Place } from '$lib/shortcuts';
import { wordsOf } from '$lib/shortcutWords';
import { bind, statements } from './sqlText';

export type Engine = 'postgres' | 'sqlite';
export const ENGINES: Record<Engine, string> = { postgres: 'PostgreSQL', sqlite: 'SQLite' };

/** A query, as the core's `queries::Query`. */
export interface Query {
  name: string;
  word?: string | null;
  keys?: string | null;
  bar: boolean;
  /** Its shortcut and its button on the bar run it instead of loading it. */
  run: boolean;
  engine?: Engine | null;
  hosts?: string[];
  groups?: string[];
  sql: string;
}

export type Fit = 'everywhere' | 'group' | 'host';

/** A file of `queries/`, as `queries_list` answers. */
export interface QueryFile {
  file: string;
  query: Query | null;
  problem: string | null;
  /** The database hosts it applies to. */
  databases: { host: string; fit: Fit }[];
}

export interface Saved extends QueryFile {
  query: Query;
}
export const isSaved = (f: QueryFile): f is Saved => f.query !== null;

// ----- Loading or running -----

/** Every way a saved query is chosen. */
export const WAYS = ['click', 'enter', 'new-tab', 'palette', 'word', 'bar', 'shortcut', 'play', 'mod-enter', 'palette-mod-enter'] as const;
export type Way = (typeof WAYS)[number];

/** What choosing a query does. Only its play button and ⌘Enter run it; its shortcut and its button
 *  on the bar do when the query says so (`run`). Everything else loads. */
export function action(q: Pick<Query, 'run'>, way: Way): 'load' | 'run' {
  if (way === 'play' || way === 'mod-enter' || way === 'palette-mod-enter') return 'run';
  if ((way === 'shortcut' || way === 'bar') && q.run === true) return 'run';
  return 'load';
}

/** What a query tab gives to `useQuery`. */
export interface QueryTab {
  dialect(): string | null;
  /** A statement is running. */
  busy(): boolean;
  /** Puts the query in the editor, as one edit, and has it checked. Runs nothing. */
  load(q: Saved): void;
  /** Asks for the values; false when the user leaves. */
  ask(labels: string[]): Promise<boolean>;
  /** Waits for a connection that is opening. False when there is none: it opens none again. */
  connected(): Promise<boolean>;
  /** The editor's text. */
  text(): string;
  /** Runs the text, always reading only. */
  read(): Promise<void>;
  say(what: string): void;
}

/** Loads a query into a tab, or runs it there directly. */
export async function useQuery(q: Saved, what: 'load' | 'run', tab: QueryTab): Promise<void> {
  const busy = () => {
    if (tab.busy()) tab.say(`A statement is still running here: stop it, or wait for it, before “${q.query.name}”.`);
    return tab.busy();
  };
  if (busy()) return;
  if (what !== 'run') return tab.load(q);
  const several = statements(q.query.sql, tab.dialect()).length;
  if (several !== 1) {
    tab.load(q);
    if (several) tab.say(`“${q.query.name}” holds ${several} statements, so it was not run. Run each from the editor.`);
    return;
  }
  const b = bind(q.query.sql, tab.dialect());
  // What is wrong shows where it is.
  if (b.problem) return tab.load(q);
  if (b.labels.length && !(await tab.ask(b.labels))) return;
  if (busy()) return;
  tab.load(q);
  const loaded = tab.text();
  if (!(await tab.connected())) return tab.say(`“${q.query.name}” was not run: there is no connection. It is in the editor.`);
  // Changed, or run by hand, while it connected: that is the user's now.
  if (tab.busy() || tab.text() !== loaded) return;
  await tab.read();
}

// ----- The list -----

/** Where a query applies, in words. */
export function whereOf(q: Query): string {
  const names = [...(q.hosts ?? []), ...(q.groups ?? [])];
  if (names.length) return names.join(', ');
  return q.engine ? `Any ${ENGINES[q.engine]}` : 'Every database';
}

export interface Section {
  title: string;
  items: Saved[];
}

const FIT: Fit[] = ['host', 'group', 'everywhere'];

/** The list's sections: what applies to `host` (null: no database is in front), the closest
 *  first, and what does not. */
export function sections(files: readonly QueryFile[], host: string | null): { here: Section[]; others: Saved[] } {
  const all = files.filter(isSaved);
  const fit = (q: Saved): Fit | null => {
    if (host !== null) return fitOf(q, host);
    return q.query.hosts?.length ? 'host' : q.query.groups?.length ? 'group' : 'everywhere';
  };
  const here: Section[] = [];
  for (const one of FIT) {
    const some = new Map<string, Saved[]>();
    for (const q of all) if (fit(q) === one) some.set(whereOf(q.query), [...(some.get(whereOf(q.query)) ?? []), q]);
    for (const [title, items] of [...some].sort(([a], [b]) => a.localeCompare(b))) here.push({ title, items: items.sort((a, b) => a.query.name.localeCompare(b.query.name)) });
  }
  return { here, others: all.filter((q) => fit(q) === null).sort((a, b) => a.query.name.localeCompare(b.query.name)) };
}

/** The queries that match what was typed: name, short word, shortcut, where, and text. */
export function findQueries(files: readonly QueryFile[], typed: string): QueryFile[] {
  if (!typed.trim()) return [...files];
  const hits = new Set(rank(typed, files.filter(isSaved), (f) => [f.query.name, f.query.word ?? '', f.query.keys ?? '', whereOf(f.query)]).map((h) => h.item.file));
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return files.filter((f) => hits.has(f.file) || (f.query && words.every((w) => f.query?.sql.toLowerCase().includes(w))));
}

/** How a query applies to a database, named by its host or, for a SQLite file opened by itself, by its
 *  path. A file is no host and in no folder: what is for every database, or every SQLite one. */
export function fitOf(q: QueryFile, database: string): Fit | null {
  if (!isFile(database)) return q.databases.find((d) => d.host === database)?.fit ?? null;
  const { engine, hosts, groups } = q.query ?? { hosts: ['?'] };
  return hosts?.length || groups?.length || (engine && engine !== 'sqlite') ? null : 'everywhere';
}
/** No host's name starts with a slash. */
export const isFile = (database: string): boolean => database.startsWith('/');

export const applies = (q: QueryFile, database: string | null | undefined): boolean => !!database && fitOf(q, database) !== null;

/** The query whose shortcut a key press is: one that applies to the database in front, else any. */
export function withKeys(files: readonly QueryFile[], e: Parameters<typeof matchKeys>[0], host: string | null): Saved | null {
  const hits = files.filter(isSaved).filter((f) => {
    const k = f.query.keys ? parseKeys(f.query.keys) : null;
    return k && matchKeys(e, k);
  });
  return hits.find((f) => applies(f, host)) ?? hits[0] ?? null;
}

/** The query a word in the editor stands for, on that database. */
export function withWord(files: readonly QueryFile[], word: string, host: string): Saved | null {
  return files.filter(isSaved).find((f) => f.query.word === word && applies(f, host)) ?? null;
}

// ----- Saving -----

export interface Scope {
  id: string;
  label: string;
  engine: Engine | null;
  hosts: string[];
  groups: string[];
}

const sameList = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((x, i) => x === b[i]);

/** Where a query can apply, for the dialog: this database, its folder, its kind, every one; and
 *  what its file says when that is none of them. */
export function scopes(host: Pick<Host, 'alias' | 'group' | 'kind'> | null, q: Query | null, kinds: readonly Engine[]): Scope[] {
  const out: Scope[] = [];
  const kind = host && host.kind && host.kind in ENGINES ? (host.kind as Engine) : null;
  if (host) {
    out.push({ id: 'host', label: `This database (${host.alias})`, engine: null, hosts: [host.alias], groups: [] });
    if (host.group) out.push({ id: 'group', label: kind ? `${ENGINES[kind]} in the folder ${host.group}` : `The folder ${host.group}`, engine: kind, hosts: [], groups: [host.group] });
  }
  for (const k of new Set([...(kind ? [kind] : []), ...kinds])) out.push({ id: k, label: `Any ${ENGINES[k]}`, engine: k, hosts: [], groups: [] });
  out.push({ id: 'all', label: 'Every database', engine: null, hosts: [], groups: [] });
  if (q && !scopeOf(q, out)) out.push({ id: 'file', label: `As in its file: ${whereOf(q)}`, engine: q.engine ?? null, hosts: q.hosts ?? [], groups: q.groups ?? [] });
  return out;
}

/** The scope a query has among those, if one is the same. */
export function scopeOf(q: Query, all: readonly Scope[]): Scope | undefined {
  return all.find((s) => s.engine === (q.engine ?? null) && sameList(s.hosts, q.hosts ?? []) && sameList(s.groups, q.groups ?? []));
}

/** Why a shortcut cannot be a query's, or null: the app, the editor or the system has it. */
export function keysTaken(e: Parameters<typeof appTakes>[0], os: Platform): string | null {
  const id = (['app', 'editor', 'terminal'] as Place[]).map((at) => appTakes(e, os, at)).find(Boolean);
  if (id) return `Kairo uses it itself: ${wordsOf(id)}. Settings › Shortcuts can change that.`;
  const alone = os === 'mac' ? e.metaKey && !e.ctrlKey && !e.altKey : e.ctrlKey && !e.metaKey && !e.altKey;
  if (alone && /^Key[ACFHMQSVXYZ]$/.test(e.code)) return 'That shortcut already has a use while you edit.';
  if (!e.metaKey && !e.ctrlKey && !/^F\d+$/.test(e.code)) return 'Use it with Ctrl or Cmd: on its own it types.';
  return null;
}
