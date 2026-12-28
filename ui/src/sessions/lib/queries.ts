/**
 * Saved queries (SKEIN-68, docs/postgres/PROPOSAL.md §7, §10): the parts without a screen. The
 * files are the core's (`src/queries.rs`).
 *
 * **Loading a query never runs it**, and it runs by itself only when it says so. Which of the two a gesture does is decided in one place,
 * `action`, and what each does in another, `useQuery`: both are tested for every way in.
 */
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
  description?: string | null;
  /** A Lucide icon's name and its colour, as a macro's. */
  icon?: string | null;
  color?: string | null;
  word?: string | null;
  keys?: string | null;
  bar: boolean;
  /** Choosing it runs it instead of loading it. */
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
export const WAYS = ['click', 'enter', 'new-tab', 'palette', 'word', 'bar', 'shortcut', 'insert', 'play', 'mod-enter', 'palette-mod-enter'] as const;
export type Way = (typeof WAYS)[number];

/** The ways that follow the query's own setting (`run`); the word typed in the editor and a new tab load. */
const CHOICES: readonly Way[] = ['click', 'enter', 'palette', 'bar', 'shortcut'];

/** What choosing a query does. Its play button and ⌘Enter run it, Insert loads it; a choice does what
 *  the query says (owner, 2026-12-27; until 1.9 only its shortcut and the bar did). */
export function action(q: Pick<Query, 'run'>, way: Way): 'load' | 'run' {
  if (way === 'play' || way === 'mod-enter' || way === 'palette-mod-enter') return 'run';
  if (CHOICES.includes(way) && q.run === true) return 'run';
  return 'load';
}

/** What a query tab gives to `useQuery`. */
export interface QueryTab {
  dialect(): string | null;
  /** A statement is running. */
  busy(): boolean;
  /** Puts the query in the editor, as one edit, and has it checked. Runs nothing. `reuse`: not again when
   *  it is there. False when it cannot be put there; the tab has said why. */
  load(q: Saved, reuse?: boolean): boolean;
  /** Asks for the values; false when the user leaves. */
  ask(labels: string[], fallbacks: Record<string, string>): Promise<boolean>;
  /** Waits for a connection that is opening. False when there is none: it opens none again. */
  connected(): Promise<boolean>;
  /** The editor's text. */
  text(): string;
  /** Runs the query `load` put there, always reading only. */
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
  if (what !== 'run') return void tab.load(q);
  const several = statements(q.query.sql, tab.dialect()).length;
  if (several !== 1) {
    if (tab.load(q) && several) tab.say(`“${q.query.name}” holds ${several} statements, so it was not run. Run each from the editor.`);
    return;
  }
  const b = bind(q.query.sql, tab.dialect());
  // What is wrong shows where it is.
  if (b.problem) return void tab.load(q);
  if (b.labels.length && !(await tab.ask(b.labels, b.fallbacks))) return;
  if (busy()) return;
  if (!tab.load(q, true)) return;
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
