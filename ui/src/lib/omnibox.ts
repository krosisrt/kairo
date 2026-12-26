/**
 * The title-bar search field's list (⌘K): what a query means and what it
 * finds — files by name, commands, symbols, a line — ranked the way skein's
 * palette ranks (palette.ts there). Pure functions; the field and the list
 * are in App.svelte and Omnibox.svelte.
 */
import { fuzzy, toRanges } from './fuzzy';
import { buildMatcher, findRanges, type SearchOptions } from './searchQuery';

export type Mode = 'search' | 'commands' | 'fileSymbols' | 'workspaceSymbols' | 'line';

/** A first character that turns the field into something other than a search. */
export const PREFIXES: Record<string, Mode> = { '>': 'commands', '@': 'fileSymbols', '#': 'workspaceSymbols', ':': 'line' };

/** What each prefix is for (`id`: the item of $lib/shortcuts whose key opens it), in the list shown before anything is typed. */
export const PREFIX_HELP: { prefix: string; label: string; id: string }[] = [
  { prefix: '>', label: 'a command', id: 'tools' },
  { prefix: '@', label: 'a symbol in this file', id: 'symbolsInFile' },
  { prefix: '#', label: 'a symbol in the workspace', id: 'symbolsInWorkspace' },
  { prefix: ':', label: 'a line number', id: 'goToLine' },
];

export interface ParsedQuery {
  mode: Mode;
  /** The query without its prefix. */
  text: string;
}

/** The mode a query asks for. `literal`: the user chose to search contents for it as typed. */
export function parseQuery(query: string, literal = false): ParsedQuery {
  const mode = literal ? undefined : PREFIXES[query.charAt(0)];
  return mode ? { mode, text: query.slice(1).trimStart() } : { mode: 'search', text: query };
}

export const baseName = (path: string) => path.slice(path.lastIndexOf('/') + 1);

// Ranking tiers, highest first. A file's name holding the query beats a
// command label holding it, which beats scattered letters in a name, which
// beat the query found only in the folders above the file.
export const TIER_EXACT = 4000;
export const TIER_NAME = 3000;
export const TIER_COMMAND = 2500;
export const TIER_NAME_LOOSE = 2000;
export const TIER_PATH = 1000;
export const TIER_LOOSE = 0;

export interface FileMatch {
  path: string;
  name: string;
  /** The folder it is in, relative to its indexed folder. */
  dir: string;
  score: number;
  /** Matched parts of `name`. */
  marks: [number, number][];
}

/**
 * Files for `query`, best first: by name (exact, containing it, then letters
 * in order), then by the path relative to the indexed folder.
 */
export function rankFiles(query: string, paths: string[], relative: (path: string) => string, limit: number): FileMatch[] {
  const q = query.trim();
  if (!q) return [];
  const ql = q.toLowerCase();
  const out: FileMatch[] = [];
  for (const path of paths) {
    const name = baseName(path);
    const lower = name.toLowerCase();
    const m = fuzzy(q, name);
    const rel = m ? '' : relative(path);
    let score: number;
    let marks: [number, number][] = [];
    if (m) {
      score = (lower === ql ? TIER_EXACT : lower.includes(ql) ? TIER_NAME : TIER_NAME_LOOSE) + m.score;
      marks = toRanges(m.positions);
    } else if (rel.toLowerCase().includes(ql)) {
      score = TIER_PATH - rel.length * 0.1;
    } else {
      continue;
    }
    const r = rel || relative(path);
    out.push({ path, name, dir: r.slice(0, Math.max(0, r.length - name.length - 1)), score, marks });
  }
  out.sort((a, b) => b.score - a.score || a.path.length - b.path.length);
  return out.slice(0, limit);
}

/** Every folder that holds an indexed file, up to and including the indexed folders. */
export function folderPaths(files: string[], roots: string[]): string[] {
  const out = new Set<string>(roots);
  const seen = new Set<string>();
  for (const file of files) {
    for (let dir = file.slice(0, file.lastIndexOf('/')); dir && !seen.has(dir); dir = dir.slice(0, dir.lastIndexOf('/'))) {
      if (!roots.some((r) => dir === r || dir.startsWith(r + '/'))) break;
      seen.add(dir);
      out.add(dir);
    }
  }
  return [...out];
}

/**
 * Folders for `query`, best first: those whose name holds it (or matches the
 * regex), or, for a query with a slash ("scripts/feeds"), whose path does. No
 * scattered letters, unlike files: folder names are short, and too many would match.
 */
export function rankFolders(
  query: string,
  folders: string[],
  opts: SearchOptions,
  relative: (path: string) => string,
  limit: number,
): FileMatch[] {
  const q = query.trim();
  if (!q) return [];
  const ql = q.toLowerCase().replace(/\/+$/, '');
  if (!opts.regex && !ql) return [];
  const matcher = opts.regex ? buildMatcher(q, { matchCase: false, wholeWord: false, regex: true }) : null;
  if (matcher && (matcher.error || !matcher.regexes.length)) return [];
  const out: FileMatch[] = [];
  for (const path of folders) {
    const name = baseName(path);
    let score: number;
    let marks: Marks;
    if (matcher) {
      marks = findRanges(name, matcher).map((r) => [r.start, r.end]);
      if (!marks.length) continue;
      score = TIER_NAME;
    } else if (ql.includes('/')) {
      // The end of the match must be in the folder's own name, or everything
      // below the folder would match too.
      const at = path.toLowerCase().lastIndexOf(ql);
      const nameAt = path.length - name.length;
      const end = at + ql.length;
      if (at < 0 || end <= nameAt) continue;
      score = end === path.length ? TIER_EXACT : TIER_NAME;
      marks = [[Math.max(0, at - nameAt), end - nameAt]];
    } else {
      const lower = name.toLowerCase();
      const m = lower.includes(ql) ? fuzzy(ql, name) : null;
      if (!m) continue;
      score = (lower === ql ? TIER_EXACT : TIER_NAME) + m.score;
      marks = toRanges(m.positions);
    }
    const rel = relative(path);
    out.push({ path, name, dir: rel.slice(0, Math.max(0, rel.length - name.length - 1)), score, marks });
  }
  out.sort((a, b) => b.score - a.score || a.path.length - b.path.length || (a.path < b.path ? -1 : 1));
  return out.slice(0, limit);
}

/** Files whose name is exactly the query (ignoring case). */
export function exactNameMatches(query: string, paths: string[]): string[] {
  const q = query.trim().toLowerCase();
  if (!q) return [];
  return paths.filter((p) => baseName(p).toLowerCase() === q);
}

/** A command's rank for `query`, or null: its label holding the query ranks with names, scattered letters last. */
export function commandScore(query: string, label: string): number | null {
  const q = query.trim().toLowerCase();
  if (!q) return TIER_COMMAND;
  const l = label.toLowerCase();
  if (l.includes(q)) {
    const wordStart = l.split(/[\s:›]+/).some((w) => w.startsWith(q));
    return TIER_COMMAND + (wordStart ? 100 : 0) - l.length * 0.1;
  }
  const m = fuzzy(q, label);
  return m ? TIER_LOOSE + m.score : null;
}

/** The matched parts of a name, as [start, end) pairs. */
export type Marks = [number, number][];

/**
 * Files whose name matches a content search, as the search rule reads it
 * (every term, or the regex, in the name): the sidebar pins them on top.
 */
export function namedFiles(query: string, paths: string[], opts: SearchOptions, limit = 50): { path: string; marks: Marks }[] {
  const matcher = buildMatcher(query, opts);
  if (matcher.error || !matcher.regexes.length) return [];
  const out: { path: string; marks: Marks }[] = [];
  for (const path of paths) {
    const name = baseName(path);
    const all = matcher.regexes.every((re) => {
      re.lastIndex = 0;
      const ok = re.test(name);
      re.lastIndex = 0;
      return ok;
    });
    if (!all) continue;
    out.push({ path, marks: findRanges(name, matcher).map((r) => [r.start, r.end]) });
    if (out.length >= limit) break;
  }
  return out;
}

/** How to mark the matched part of each file name in the sidebar while searching. */
export function nameMarker(query: string, opts: SearchOptions, namesOnly: boolean): (name: string) => Marks {
  const q = query.trim();
  if (!q) return () => [];
  if (namesOnly && !opts.regex) {
    return (name) => {
      const m = fuzzy(q, name);
      return m ? toRanges(m.positions) : [];
    };
  }
  const matcher = buildMatcher(q, namesOnly ? { ...opts, matchCase: false, wholeWord: false } : opts);
  if (matcher.error) return () => [];
  return (name) => findRanges(name, matcher).map((r) => [r.start, r.end] as [number, number]);
}

/**
 * Names-only search (the Name toggle): files by name, letters in order, or by
 * the regex when Regex is on. Match case and whole word don't apply to names.
 */
export function searchNames(
  query: string,
  paths: string[],
  opts: SearchOptions,
  relative: (path: string) => string,
  limit = 2000,
): { matches: FileMatch[]; error: string | null } {
  if (!opts.regex) return { matches: rankFiles(query, paths, relative, limit), error: null };
  const matcher = buildMatcher(query, { matchCase: false, wholeWord: false, regex: true });
  if (matcher.error) return { matches: [], error: matcher.error };
  const re = matcher.regexes[0];
  if (!re) return { matches: [], error: null };
  const matches: FileMatch[] = [];
  for (const path of paths) {
    const name = baseName(path);
    re.lastIndex = 0;
    if (!re.test(name)) continue;
    const rel = relative(path);
    matches.push({
      path,
      name,
      dir: rel.slice(0, Math.max(0, rel.length - name.length - 1)),
      score: TIER_NAME,
      marks: findRanges(name, matcher).map((r) => [r.start, r.end]),
    });
    if (matches.length >= limit) break;
  }
  return { matches, error: null };
}

/** "120" or "120:8" (also "120,8"): a line, and a column from 1. */
export function lineTarget(text: string): { line: number; col?: number } | null {
  const m = /^\s*(\d+)\s*(?:[:,]\s*(\d+))?\s*$/.exec(text);
  if (!m) return null;
  const line = Number(m[1]);
  if (line < 1) return null;
  return m[2] ? { line, col: Number(m[2]) } : { line };
}
