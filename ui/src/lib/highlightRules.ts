/**
 * Previewing a highlight rule on its sample line (Settings › Highlights).
 * Rules compile with the same flags as in the editor: global, case-insensitive.
 */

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
