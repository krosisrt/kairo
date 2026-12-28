/**
 * The Library (docs/commands/PROPOSAL.md; owner, 2026-12-27): macros and saved queries as one list. Both
 * are something the user picks, and either runs or puts where it can be changed first. What each holds,
 * and how it runs, stays with `macros.ts` and `queries.ts`. The parts without a screen.
 */
import { rank } from '$lib/fuzzy';
import { oneLine } from './databases';
import { whereText, type MacroData, type MacroFile } from './macroEdit';
import { fitOf, isSaved, whereOf, type QueryFile, type Saved } from './queries';
import { preview, sendsSecret, sentText } from './snippets';

export type Kind = 'macro' | 'query';
/** The icons offered before anything is looked for. */
export const ICONS: Record<Kind, string[]> = {
  macro: ['terminal', 'play', 'activity', 'scroll-text', 'database', 'hard-drive', 'cpu', 'container', 'rotate-cw', 'search', 'bug', 'zap'],
  query: ['database', 'table', 'chart-bar', 'chart-line', 'list', 'users', 'shopping-cart', 'calendar', 'clock', 'triangle-exclamation-point', 'search', 'sigma'],
};
export type Filter = 'all' | Kind | 'alias';

interface Common {
  /** Its file's name, without the extension. */
  file: string;
  name: string;
  description: string;
  icon: string | null;
  color: string | null;
  keys: string | null;
  /** The short word the SQL editor offers it for. */
  word: string;
  bar: boolean;
  /** It is for the tab in front. */
  here: boolean;
  /** How closely: its host 0, its folder 1, everywhere 2. */
  far: number;
  /** Where it applies, in words. */
  where: string;
  /** What it does, on one line. */
  line: string;
  /** All it holds, for the search. */
  text: string;
  /** Choosing it runs it; else it is put in the editor. */
  runs: boolean;
  problem: string | null;
}
export type Entry = Common & ({ kind: 'macro'; macro: MacroData; secret: boolean } | { kind: 'query'; query: Saved });

export const keyOf = (e: Pick<Entry, 'kind' | 'file'>): string => `${e.kind}:${e.file}`;

/** `here`: the names of the macros the terminal in front has. */
export function macroEntries(files: readonly MacroFile[], here: readonly string[]): Entry[] {
  return files.flatMap(({ file, macro: m }) =>
    m
      ? [
          {
            kind: 'macro' as const,
            file,
            name: m.name,
            description: m.description ?? '',
            icon: m.icon ?? null,
            color: m.color ?? null,
            keys: m.keys ?? null,
            word: '',
            bar: m.bar,
            here: here.includes(m.name),
            far: m.hosts?.length ? 0 : m.groups?.length ? 1 : 2,
            where: whereText(m.groups, m.hosts, m.where ?? ''),
            line: preview(m),
            text: sentText(m),
            runs: true,
            problem: null,
            macro: m,
            secret: sendsSecret(m),
          },
        ]
      : [],
  );
}

/** `database`: the one in front, by its host or its file; null: none is. */
export function queryEntries(files: readonly QueryFile[], database: string | null): Entry[] {
  return files.filter(isSaved).map((q) => {
    const fit = database === null ? null : fitOf(q, database);
    const { name, description, icon, color, keys, word, bar, run, sql } = q.query;
    return {
      kind: 'query' as const,
      file: q.file,
      name,
      description: description ?? '',
      icon: icon ?? null,
      color: color ?? null,
      keys: keys ?? null,
      word: word ?? '',
      bar,
      here: fit !== null,
      far: fit === 'host' ? 0 : fit === 'group' ? 1 : 2,
      where: whereOf(q.query),
      line: oneLine(sql),
      text: sql,
      runs: run === true,
      problem: q.problem,
      query: q,
    };
  });
}

/** What is for the tab in front first, the closest first, then by name. */
export function inOrder(entries: readonly Entry[]): Entry[] {
  return [...entries].sort((a, b) => Number(b.here) - Number(a.here) || (a.here ? a.far - b.far : 0) || a.name.localeCompare(b.name) || a.kind.localeCompare(b.kind));
}

/** What matches: by name, words and place, the best first; then by what it holds, word by word. */
export function find(entries: readonly Entry[], typed: string): Entry[] {
  const all = inOrder(entries);
  if (!typed.trim()) return all;
  const named = rank(typed, all, (e) => [e.name, e.description, e.word, e.keys ?? '', e.where]).map((h) => h.item);
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  const holding = all.filter((e) => !named.includes(e) && words.every((w) => e.text.toLowerCase().includes(w)));
  const hits = [...named, ...holding];
  return [...hits.filter((e) => e.here), ...hits.filter((e) => !e.here)];
}

/** The words of a group of entries: “macros”, “queries”, “macros and queries”. */
export function kindsText(entries: readonly Entry[]): string {
  const has = (k: Kind) => entries.some((e) => e.kind === k);
  return [has('macro') && 'macros', has('query') && 'queries'].filter(Boolean).join(' and ');
}
