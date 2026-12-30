/**
 * The highlight rules (Settings › Highlighting) on a text: which rule colours which part of it, for
 * the editor, the tables and the rendered Markdown alike; and a rule on its sample line, for the
 * settings. Rules compile global and case-insensitive.
 */

export interface ColorRule {
  /** Global (`g`) regex; its lastIndex is reset before each use. */
  re: RegExp;
  /** #rrggbb, validated when settings load. */
  color: string;
}

export interface RuleRange {
  start: number;
  end: number;
  color: string;
}

/**
 * What the rules colour in `text` (from `from` on), in order. The first rule to claim a span keeps it.
 * What is taken stays sorted and each rule goes along it once: a line of megabytes has more than
 * 100,000 matches, and each one compared with all the others took minutes.
 */
export function ruleRanges(text: string, rules: readonly ColorRule[], from = 0): RuleRange[] {
  let taken: RuleRange[] = [];
  for (const { re, color } of rules) {
    const fresh: RuleRange[] = [];
    let next = 0; // the first one taken that ends after this match starts
    re.lastIndex = from;
    for (let m = re.exec(text); m; m = re.exec(text)) {
      const start = m.index;
      const end = start + m[0].length;
      if (end === start) {
        re.lastIndex++;
        continue;
      }
      while (next < taken.length && taken[next].end <= start) next++;
      if (next === taken.length || taken[next].start >= end) fresh.push({ start, end, color });
    }
    if (fresh.length) taken = taken.concat(fresh).sort((a, b) => a.start - b.start);
  }
  return taken;
}

/**
 * The same for a long text of many lines (a rendered note), a line at a time as the editor does:
 * a rule sees the same text in both, and one line's many matches do not slow down the rest. The
 * first `most` of them: a note is anybody's, and each is a node on the page.
 */
export function ruleRangesByLine(text: string, rules: readonly ColorRule[], most = Infinity): RuleRange[] {
  const out: RuleRange[] = [];
  let at = 0;
  for (const line of text.split('\n')) {
    for (const r of ruleRanges(line, rules)) {
      if (out.length >= most) return out;
      out.push({ start: r.start + at, end: r.end + at, color: r.color });
    }
    at += line.length + 1;
  }
  return out;
}

export interface SampleSegment {
  text: string;
  hit: boolean;
}

export interface SamplePreview {
  segments: SampleSegment[];
  /** Matches in the sample. */
  count: number;
  /** Why the pattern doesn't compile, if it doesn't. */
  error: string | null;
}

/** Split `sample` into matched and unmatched runs of `pattern`. */
export function previewSample(pattern: string, sample: string): SamplePreview {
  if (!pattern) return { segments: [{ text: sample, hit: false }], count: 0, error: null };
  let re: RegExp;
  try {
    re = new RegExp(pattern, 'gi');
  } catch (e) {
    return { segments: [{ text: sample, hit: false }], count: 0, error: (e as Error).message };
  }
  const segments: SampleSegment[] = [];
  let last = 0;
  let count = 0;
  for (let m = re.exec(sample); m; m = re.exec(sample)) {
    if (m[0].length === 0) { re.lastIndex++; continue; }
    if (m.index > last) segments.push({ text: sample.slice(last, m.index), hit: false });
    segments.push({ text: m[0], hit: true });
    last = m.index + m[0].length;
    count++;
  }
  if (last < sample.length) segments.push({ text: sample.slice(last), hit: false });
  return { segments, count, error: null };
}
