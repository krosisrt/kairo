/**
 * Marking runs of text inside already-rendered HTML.
 *
 * Shared by the pinned highlights, the source-view search hits and the markdown
 * preview search hits: all three need to wrap a run of *text* that may span
 * existing tag boundaries (a term already coloured by a rule, a phrase crossing
 * a `<strong>`) without producing invalid markup.
 *
 * Everything here is pure and offset-based, which is exactly why it lives out
 * here rather than in the component.
 */

export interface Range {
  start: number;
  end: number;
}

const ENTITIES: Record<string, string> = {
  '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#39;': "'",
};

/** One entry per decoded character, recording the html slice it came from. */
export interface CharSpan {
  hs: number;
  he: number;
}

/**
 * Build the plain-text ↔ HTML offset map.
 *
 * Tags contribute nothing, and `<svg>` subtrees are skipped whole: the markdown
 * preview inlines rendered diagrams, and an HTML `<mark>` spliced into SVG
 * markup is invalid and renders as nothing.
 */
export function buildCharMap(html: string): CharSpan[] {
  const charMap: CharSpan[] = [];
  const closeSvg = /<\/svg\s*>/gi;
  let hi = 0;
  while (hi < html.length) {
    if (html[hi] === '<') {
      if (/^<svg[\s>]/i.test(html.slice(hi, hi + 5))) {
        closeSvg.lastIndex = hi;
        const m = closeSvg.exec(html);
        hi = m ? m.index + m[0].length : html.length;
        continue;
      }
      const e = html.indexOf('>', hi);
      hi = e === -1 ? html.length : e + 1;
    } else if (html.startsWith('&amp;',  hi)) { charMap.push({ hs: hi, he: hi + 5 }); hi += 5; }
    else if   (html.startsWith('&lt;',   hi)) { charMap.push({ hs: hi, he: hi + 4 }); hi += 4; }
    else if   (html.startsWith('&gt;',   hi)) { charMap.push({ hs: hi, he: hi + 4 }); hi += 4; }
    else if   (html.startsWith('&quot;', hi)) { charMap.push({ hs: hi, he: hi + 6 }); hi += 6; }
    else if   (html.startsWith('&#39;',  hi)) { charMap.push({ hs: hi, he: hi + 5 }); hi += 5; }
    else { charMap.push({ hs: hi, he: hi + 1 }); hi++; }
  }
  return charMap;
}

/** The plain text a charMap describes — the coordinate space ranges live in. */
export function decodeFromMap(html: string, charMap: CharSpan[]): string {
  let out = '';
  for (const { hs, he } of charMap) {
    const s = html.slice(hs, he);
    out += ENTITIES[s] ?? s;
  }
  return out;
}

/** Wrap one html slice, closing and reopening the mark around any inner tags. */
function wrapFragment(frag: string, open: string): string {
  let out = '', inMark = false, j = 0;
  while (j < frag.length) {
    if (frag[j] === '<') {
      if (inMark) { out += '</mark>'; inMark = false; }
      const e = frag.indexOf('>', j);
      out += frag.slice(j, e === -1 ? frag.length : e + 1);
      j = e === -1 ? frag.length : e + 1;
    } else {
      if (!inMark) { out += open; inMark = true; }
      out += frag[j++];
    }
  }
  if (inMark) out += '</mark>';
  return out;
}

/**
 * Wrap decoded-text ranges in their `open` tag (closed with `</mark>`).
 * Ranges must be sorted; overlapping ones are dropped, first wins.
 */
export function wrapRanges(
  html: string,
  charMap: CharSpan[],
  ranges: Array<Range & { open: string }>,
): string {
  if (!ranges.length || !charMap.length) return html;
  const parts: string[] = [];
  let prevHe = 0;
  for (const { start, end, open } of ranges) {
    if (start < 0 || start >= charMap.length || end <= start) continue;
    const hs = charMap[start].hs;
    const he = charMap[Math.min(end, charMap.length) - 1].he;
    if (hs < prevHe) continue;
    parts.push(html.slice(prevHe, hs));
    parts.push(wrapFragment(html.slice(hs, he), open));
    prevHe = he;
  }
  parts.push(html.slice(prevHe));
  return parts.join('');
}

/**
 * Case-insensitive occurrences of any term, in text order with overlaps merged.
 *
 * Occurrences, not lines: this is what the find counter counts and what
 * next/prev steps through.
 */
export function termRanges(text: string, terms: string[]): Range[] {
  if (!terms.length || !text) return [];
  const hay = text.toLowerCase();
  const found: Range[] = [];
  for (const t of terms) {
    if (!t) continue;
    let from = 0;
    for (;;) {
      const i = hay.indexOf(t, from);
      if (i === -1) break;
      found.push({ start: i, end: i + t.length });
      from = i + t.length; // occurrences of a single term never overlap
    }
  }
  if (found.length < 2) return found;
  // Two different terms can hit overlapping spans ("doc" and "document"); merge
  // them so the pair counts — and highlights — as one hit.
  found.sort((a, b) => a.start - b.start || b.end - a.end);
  const merged: Range[] = [];
  for (const r of found) {
    const last = merged[merged.length - 1];
    if (last && r.start < last.end) last.end = Math.max(last.end, r.end);
    else merged.push({ ...r });
  }
  return merged;
}
