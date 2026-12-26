/**
 * Split a PlantUML source into per-page sources at `newpage` directives.
 *
 * The engine renders only one page per call, so to page through a multi-page
 * diagram we render each segment separately. Leading declaration lines before
 * the first `newpage` (participants, skinparams, title, …) form a preamble that
 * PlantUML shares across all pages, so we prepend it to pages 2..N.
 *
 * Returns a single-element array (the original source) when there is no
 * `newpage`, so callers can treat everything uniformly.
 */
export function splitPlantUmlPages(source: string): string[] {
  const lines = source.split(/\r\n|\r|\n/);
  const newpageRe = /^\s*newpage\b/i;
  if (!lines.some((l) => newpageRe.test(l))) return [source];

  const startIdx = lines.findIndex((l) => /^\s*@start\w+/i.test(l));
  let endIdx = -1;
  for (let i = lines.length - 1; i >= 0; i--) {
    if (/^\s*@end\w+/i.test(lines[i])) { endIdx = i; break; }
  }
  if (startIdx === -1 || endIdx <= startIdx) return [source];

  const startLine = lines[startIdx];
  const endLine = lines[endIdx];
  const body = lines.slice(startIdx + 1, endIdx);

  const segments: string[][] = [[]];
  for (const line of body) {
    if (newpageRe.test(line)) segments.push([]);
    else segments[segments.length - 1].push(line);
  }
  if (segments.length <= 1) return [source];

  // Preamble: leading declaration/directive lines shared by every page.
  const declRe =
    /^\s*(participant|actor|boundary|control|entity|database|collections|queue|skinparam|title|header|footer|hide|show|autonumber|order|box|end\s*box|scale|mainframe|allow_?mixing|left to right|top to bottom|!|')/i;
  const preamble: string[] = [];
  for (const line of segments[0]) {
    if (line.trim() === '' || declRe.test(line)) preamble.push(line);
    else break;
  }

  return segments.map((seg, i) => {
    const pageLines = i === 0 ? seg : [...preamble, ...seg];
    return [startLine, ...pageLines, endLine].join('\n');
  });
}
