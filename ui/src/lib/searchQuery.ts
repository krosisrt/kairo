/**
 * The search rule, in the browser — the same rule the backend applies across
 * the index (see src/search.rs), so what the sidebar finds is what the
 * document highlights:
 *
 * - whitespace-separated terms; "quoted phrases" stay one term, spaces included;
 *   punctuation is kept;
 * - a term matches anywhere, inside words too, ignoring case — except terms of
 *   one or two characters, which match only at the start of a word;
 * - options: match case, whole word, regex (the whole query is one pattern).
 *
 * A document "matches" when every term occurs in it; the hits shown are every
 * occurrence of any term.
 */

export interface SearchOptions {
  matchCase: boolean;
  wholeWord: boolean;
  regex: boolean;
}

export const DEFAULT_SEARCH_OPTIONS: SearchOptions = { matchCase: false, wholeWord: false, regex: false };

/** Terms shorter than this match only at the start of a word. */
const MIN_FRAGMENT = 3;

const WORD_CHAR = /[\p{L}\p{N}_]/u;

/** Split a query into terms: whitespace-separated, "quoted phrases" kept whole. */
export function parseTerms(query: string): string[] {
  const terms: string[] = [];
  let rest = query.trim();
  while (rest) {
    if (rest.startsWith('"')) {
      const close = rest.indexOf('"', 1);
      const phrase = close === -1 ? rest.slice(1) : rest.slice(1, close);
      if (phrase.trim()) terms.push(phrase);
      rest = close === -1 ? '' : rest.slice(close + 1).trimStart();
    } else {
      const m = /\s/.exec(rest);
      const end = m ? m.index : rest.length;
      terms.push(rest.slice(0, end));
      rest = rest.slice(end).trimStart();
    }
  }
  return terms;
}

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function termRegex(term: string, opts: SearchOptions): RegExp {
  let pattern = opts.regex ? term : escapeRe(term);
  const chars = [...term];
  const startsWord = WORD_CHAR.test(chars[0] ?? '');
  const endsWord = WORD_CHAR.test(chars[chars.length - 1] ?? '');
  // \b in JS only knows ASCII word characters, so word edges are written out.
  const before = '(?<![\\p{L}\\p{N}_])';
  const after = '(?![\\p{L}\\p{N}_])';
  if (opts.wholeWord) {
    if (opts.regex || startsWord) pattern = `${before}(?:${pattern})`;
    if (opts.regex || endsWord) pattern = `(?:${pattern})${after}`;
  } else if (!opts.regex && chars.length < MIN_FRAGMENT && startsWord) {
    pattern = `${before}${pattern}`;
  }
  return new RegExp(pattern, `gu${opts.matchCase ? '' : 'i'}m`);
}

export interface Matcher {
  /** One per term (one in regex mode); all must match for a document to match. */
  regexes: RegExp[];
  /** Why the query is unusable (a broken regex), if it is. */
  error: string | null;
  /** The query is one regular expression (which may span lines). */
  isRegex: boolean;
}

export function buildMatcher(query: string, opts: SearchOptions): Matcher {
  try {
    if (opts.regex) {
      const q = query.trim();
      return { regexes: q ? [termRegex(q, opts)] : [], error: null, isRegex: true };
    }
    return { regexes: parseTerms(query).map((t) => termRegex(t, opts)), error: null, isRegex: false };
  } catch (e) {
    return { regexes: [], error: e instanceof Error ? e.message : String(e), isRegex: opts.regex };
  }
}

export interface Range { start: number; end: number }

/**
 * Every hit of any term in `text`, sorted, overlaps merged (two terms hitting
 * "doc" and "document" count as one).
 */
export function findRanges(text: string, m: Matcher, limit = 100_000): Range[] {
  if (!m.regexes.length || !text) return [];
  const found: Range[] = [];
  for (const re of m.regexes) {
    re.lastIndex = 0;
    for (let hit = re.exec(text); hit; hit = re.exec(text)) {
      if (hit[0].length === 0) {
        re.lastIndex++;
        continue;
      }
      found.push({ start: hit.index, end: hit.index + hit[0].length });
      if (found.length >= limit) break;
    }
  }
  if (found.length < 2) return found;
  found.sort((a, b) => a.start - b.start || b.end - a.end);
  const merged: Range[] = [];
  for (const r of found) {
    const last = merged[merged.length - 1];
    if (last && r.start < last.end) last.end = Math.max(last.end, r.end);
    else merged.push({ ...r });
  }
  return merged;
}

const OPTIONS_KEY = 'kairo-search-options';

export function loadSearchOptions(): SearchOptions {
  try {
    const raw = localStorage.getItem(OPTIONS_KEY);
    if (raw) {
      const o = JSON.parse(raw);
      return { matchCase: !!o.matchCase, wholeWord: !!o.wholeWord, regex: !!o.regex };
    }
  } catch { /* unavailable or malformed: defaults */ }
  return { ...DEFAULT_SEARCH_OPTIONS };
}

export function saveSearchOptions(o: SearchOptions): void {
  try { localStorage.setItem(OPTIONS_KEY, JSON.stringify(o)); } catch { /* not essential */ }
}
