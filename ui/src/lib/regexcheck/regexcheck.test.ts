import { describe, expect, it } from 'vitest';
import {
  FLAVOURS, clipText, copyAsCode, detectFeatures, explain, flavoursFor, groupNames, parseJsReplacement, tokenize, translateReplacement, verdict,
  type Flags,
} from './flavours';
import { runJs } from './jsRun';
import { matrix, summarize, type FlavourResult } from './engine';
import { checkers, noteActive, openRegexChecker, sourceOf, testOn } from './store.svelte';

const NO_FLAGS: Flags = { i: false, m: false, s: false, x: false, u: false };

describe('flavours', () => {
  it('have unique ids and an engine each', () => {
    expect(new Set(FLAVOURS.map((f) => f.id)).size).toBe(FLAVOURS.length);
    for (const f of FLAVOURS) expect(f.engine).toBeTruthy();
  });
});

describe('what is only nearly the same', () => {
  const nearly = (mac: boolean) => flavoursFor(mac).filter((f) => f.approx).map((f) => f.id);
  it('is the other system\u2019s grep', () => {
    expect(nearly(true)).toEqual(['gnuEre', 'gnuBre', 'go']);
    expect(nearly(false)).toEqual(['bsdEre', 'bsdBre', 'go']);
  });
});

describe('a long text', () => {
  it('is cut at the same place for every flavour', () => {
    expect(clipText('abc', 3)).toBe('abc');
    expect(clipText('aéé', 3)).toBe('aé');
    expect(clipText('aéé', 4)).toBe('aé');
    expect(clipText('a😀b', 4)).toBe('a');
    expect(clipText('a😀b', 5)).toBe('a😀');
  });
});

describe('the feature table', () => {
  it('knows the grep of macOS', () => {
    expect(verdict('\\d', ['bsdEre', 'bsdBre', 'gnuEre']).bsdEre.support).toBe('p');
    expect(verdict('\\bx', ['bsdBre']).bsdBre.support).toBe('p');
  });
  it('finds what a pattern uses', () => {
    expect(detectFeatures('(?<=user_id=)(?<id>\\d+)').map((f) => f.id)).toEqual(['lookbehind', 'named', 'shorthand']);
    expect(detectFeatures('[0-9]+').map((f) => f.id)).toEqual([]);
  });
  it('says which flavours reject it', () => {
    const v = verdict('(?<=user_id=)(?<id>\\d+)', ['js', 'python', 'rust', 'postgres', 'dotnet']);
    expect(v.js.support).toBe('p'); // \d is ASCII only
    expect(v.python.support).toBe('n'); // (?<id>…)
    expect(v.rust.support).toBe('n'); // lookbehind
    expect(v.postgres.support).toBe('n'); // no named groups
    expect(v.dotnet.support).toBe('y');
    expect(v.python.why.join()).toMatch(/\(\?P<n>…\)/);
  });
});

describe('tokens', () => {
  it('reads groups, classes, escapes and quantifiers', () => {
    const t = tokenize('(?<id>\\d{4})-[a-z\\]]+?|x');
    expect(t.map((x) => x.kind)).toEqual(['groupOpen', 'escape', 'quantifier', 'groupClose', 'literal', 'class', 'quantifier', 'alternation', 'literal']);
    expect(t[0]).toMatchObject({ group: 'named', name: 'id' });
    expect(t[5].text).toBe('[a-z\\]]');
    expect(t[6].text).toBe('+?');
  });
  it('numbers capturing groups as the Perl family does', () => {
    expect(groupNames('(a)(?:b)(?<n>c)(?=d)(?P<m>e)\\(')).toEqual([null, null, 'n', 'm']);
  });
  it('explains in nested rows', () => {
    const rows = explain('(?<=id=)(\\d+)', ['rust', 'python']);
    expect(rows[0].means).toBe('Only if preceded by');
    expect(rows[0].notes.map((n) => n.id)).toEqual(['rust', 'python']);
    expect(rows[1]).toMatchObject({ text: 'id=', depth: 1 });
    expect(rows.find((r) => r.text === '\\d+')?.means).toBe('a digit (one or more times, as many as possible)');
  });
});

describe('replacements', () => {
  it('parses JavaScript’s syntax', () => {
    expect(parseJsReplacement('$1-$<y>$$x$&')).toEqual([{ group: 1 }, { lit: '-' }, { name: 'y' }, { lit: '$x' }, { group: 0 }]);
  });
  it('spells it for each flavour', () => {
    const t = '$3/$2/$1 ($<y>)';
    expect(translateReplacement(t, 'python').text).toBe('\\g<3>/\\g<2>/\\g<1> (\\g<y>)');
    expect(translateReplacement(t, 'rust').text).toBe('${3}/${2}/${1} (${y})');
    expect(translateReplacement(t, 'java').text).toBe('$3/$2/$1 (${y})');
    expect(translateReplacement('$1 costs $$5', 'java').text).toBe('$1 costs \\$5');
    expect(translateReplacement('[$&] \\', 'sed').text).toBe('[&] \\\\');
    expect(translateReplacement('[$&] $1', 'perl').text).toBe('[$&] ${1}');
    expect(translateReplacement('[$&]', 'postgres').text).toBe('[\\&]');
    expect(translateReplacement('$<y>', 'sed').problem).toMatch(/no named groups/);
    expect(translateReplacement('$12', 'postgres').problem).toMatch(/1 to 9/);
  });
});

describe('copy as code', () => {
  it('writes each language’s literal', () => {
    const flags = { ...NO_FLAGS, i: true };
    const code = Object.fromEntries(copyAsCode('(?<id>\\d+)/"', flags).map((c) => [c.language, c]));
    expect(code.JavaScript.code).toBe('/(?<id>\\d+)\\/"/gi');
    expect(code.Python.code).toBe('re.compile("(?P<id>\\\\d+)/\\"", re.I)');
    expect(code.Python.warning).toMatch(/rewritten/);
    expect(code.Java.code).toBe('Pattern.compile("(?<id>\\\\d+)/\\"", Pattern.CASE_INSENSITIVE)');
    expect(code['C# / .NET'].code).toBe('new Regex(@"(?<id>\\d+)/""", RegexOptions.IgnoreCase)');
    expect(code.PostgreSQL.warning).toMatch(/named groups/);
  });
});

describe('the JavaScript engine', () => {
  const text = 'é user_id=4821\nx user_id=77';
  it('finds matches with groups in UTF-16 units', () => {
    const r = runJs({ pattern: '(?<=user_id=)(?<id>\\d+)', flags: NO_FLAGS, text, replace: '[$<id>]' });
    expect(r.outcome.kind).toBe('matched');
    expect(r.matches.map((m) => [m.span.start, m.span.end])).toEqual([[10, 14], [25, 27]]);
    expect(r.matches[0].groups[0]).toEqual({ index: 1, name: 'id', span: { start: 10, end: 14 } });
    expect(r.replaced).toBe('é user_id=[4821]\nx user_id=[77]');
  });
  it('rejects what it can’t read', () => {
    expect(runJs({ pattern: 'a(b', flags: NO_FLAGS, text, replace: null }).outcome.kind).toBe('rejected');
    expect(runJs({ pattern: 'a', flags: { ...NO_FLAGS, x: true }, text, replace: null }).outcome.kind).toBe('rejected');
  });
  it('steps over empty matches', () => {
    expect(runJs({ pattern: 'x*', flags: NO_FLAGS, text: 'abc', replace: null }).total).toBe(4);
  });
});

describe('comparing flavours', () => {
  const ok = (flavour: FlavourResult['flavour'], spans: [number, number][]): FlavourResult => ({
    flavour, engine: flavour, version: '', outcome: { kind: 'matched' }, total: spans.length, more: false, replaced: null, elapsedUs: 0,
    matches: spans.map(([start, end]) => ({ span: { start, end }, groups: [] })),
  });
  const text = 'naïve café';
  const results: FlavourResult[] = [
    ok('js', [[0, 2], [3, 5], [6, 9]]),
    ok('python', [[0, 5], [6, 10]]),
    ok('pcre2', [[0, 2], [3, 5], [6, 9]]),
    { ...ok('rust', []), outcome: { kind: 'rejected', message: 'x', at: null } },
  ];
  it('sums up who agrees', () => {
    const s = summarize(results);
    expect(s.agree).toBe(false);
    expect(s.lines[0]).toMatch(/^JavaScript and PCRE2 find 3 matches/);
    expect(s.lines).toContain('Rust rejects the pattern.');
  });
  it('builds the matrix of matches', () => {
    const rows = matrix(results, text);
    expect(rows.map((r) => r.text)).toEqual(['na', 'naïve', 've', 'caf', 'café']);
    expect(rows.every((r) => r.split)).toBe(true);
    expect(rows[1].has).toEqual({ python: true });
  });
});

describe('what a checker tests on', () => {
  it('follows the active document tab, then a picked one', () => {
    const path = openRegexChecker({ pattern: 'a', sourcePath: '/logs/a.log' });
    const s = checkers.sessions[path];
    expect(s.source).toEqual({ kind: 'follow' });
    expect(sourceOf(s)).toBe('/logs/a.log');
    noteActive('/logs/b.log');
    expect(sourceOf(s)).toBe('/logs/b.log');
    noteActive(path); // the checker tab itself doesn't count
    expect(sourceOf(s)).toBe('/logs/b.log');
    testOn(path, '/tmp/dropped.log');
    expect(sourceOf(s)).toBe('/tmp/dropped.log');
    expect(s.lastDoc).toBe('/tmp/dropped.log');
  });
});
