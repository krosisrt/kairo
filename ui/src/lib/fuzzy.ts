/**
 * Fuzzy matching for the search field's list (from skein's ⌘K palette): the
 * query's characters must appear in order. A plain substring is the best kind
 * of match; otherwise a match at the start, at word starts (after - . _ @
 * space / :) and in consecutive runs scores higher.
 * Returns null for no match, else a score (higher is better) and the matched
 * positions (string indices).
 */
export interface FuzzyMatch {
  score: number;
  positions: number[];
}

const BOUNDARY = /[\s\-._@/:]/;

export function fuzzy(query: string, text: string): FuzzyMatch | null {
  const q = query.trim().toLowerCase();
  if (!q) return { score: 0, positions: [] };
  const t = text.toLowerCase();
  const at = t.indexOf(q);
  if (at >= 0) {
    const positions = Array.from({ length: q.length }, (_, i) => at + i);
    const start = at === 0 ? 50 : BOUNDARY.test(t[at - 1]) ? 30 : 0;
    return { score: 100 + start + q.length * 4 - t.length * 0.1, positions };
  }
  const positions: number[] = [];
  let score = 0;
  let ti = 0;
  let prev = -2;
  for (const ch of q) {
    const found = t.indexOf(ch, ti);
    if (found < 0) return null;
    if (found === prev + 1) score += 6;
    if (found === 0 || BOUNDARY.test(t[found - 1])) score += 8;
    score += 1;
    positions.push(found);
    prev = found;
    ti = found + 1;
  }
  return { score: score - t.length * 0.1, positions };
}

/** Matched positions as [start, end) ranges, neighbours joined. */
export function toRanges(positions: number[]): [number, number][] {
  const out: [number, number][] = [];
  for (const p of [...positions].sort((a, b) => a - b)) {
    const last = out[out.length - 1];
    if (last && last[1] === p) last[1] = p + 1;
    else out.push([p, p + 1]);
  }
  return out;
}
