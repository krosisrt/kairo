/** The regex tester: every match of a pattern in a text, with its groups. */

export interface RegexMatch {
  /** Line (from 1) and column (from 0) where it starts. */
  line: number;
  col: number;
  text: string;
  groups: { name: string; value: string | undefined }[];
}

export interface RegexResult {
  error?: string;
  matches: RegexMatch[];
  /** More matches than were listed. */
  more: boolean;
  total: number;
}

/** "/ab+c/gi" or a bare pattern; flags default to g (always added) plus what's typed. */
export function compile(pattern: string, flags = ''): RegExp | string {
  let src = pattern;
  let fl = flags;
  const m = /^\/(.*)\/([dgimsuvy]*)$/s.exec(pattern);
  if (m) {
    src = m[1];
    fl = m[2] + flags;
  }
  fl = [...new Set((fl + 'g').split(''))].join('');
  try {
    return new RegExp(src, fl);
  } catch (e) {
    return (e as Error).message.replace(/^Invalid regular expression: /, '');
  }
}

export function testRegex(pattern: string, input: string, flags = '', limit = 500): RegexResult {
  if (!pattern) return { matches: [], more: false, total: 0 };
  const re = compile(pattern, flags);
  if (typeof re === 'string') return { error: re, matches: [], more: false, total: 0 };
  const starts = [0];
  for (let i = input.indexOf('\n'); i >= 0; i = input.indexOf('\n', i + 1)) starts.push(i + 1);
  let lineIdx = 0;
  const matches: RegexMatch[] = [];
  let total = 0;
  const deadline = Date.now() + 250;
  let m: RegExpExecArray | null;
  while ((m = re.exec(input))) {
    if (m[0] === '') re.lastIndex++;
    total++;
    if (matches.length < limit) {
      while (lineIdx + 1 < starts.length && starts[lineIdx + 1] <= m.index) lineIdx++;
      const named = m.groups ? Object.entries(m.groups).map(([name, value]) => ({ name, value })) : [];
      const numbered = m.slice(1).map((value, i) => ({ name: String(i + 1), value }));
      matches.push({
        line: lineIdx + 1, col: m.index - starts[lineIdx], text: m[0],
        groups: named.length ? named : numbered,
      });
    }
    if (total > 100_000 || Date.now() > deadline) {
      return { matches, more: true, total, error: total > 100_000 ? undefined : 'Stopped after 250 ms: the pattern is slow on this text' };
    }
  }
  return { matches, more: total > matches.length, total };
}
