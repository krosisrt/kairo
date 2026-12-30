import { describe, expect, it } from 'vitest';
import { previewSample, ruleRanges, ruleRangesByLine, type ColorRule } from './highlightRules';
import { DEFAULT_HIGHLIGHT_RULES } from './settings';

describe('default highlight rules', () => {
  it.each(DEFAULT_HIGHLIGHT_RULES.map((r) => [r.name ?? r.id, r] as const))(
    '%s has a name, a sample, and matches it',
    (_name, rule) => {
      expect(rule.name).toBeTruthy();
      expect(rule.sample).toBeTruthy();
      const p = previewSample(rule.regex, rule.sample!);
      expect(p.error).toBeNull();
      expect(p.count).toBeGreaterThan(0);
    },
  );

  it('have unique ids', () => {
    const ids = DEFAULT_HIGHLIGHT_RULES.map((r) => r.id);
    expect(new Set(ids).size).toBe(ids.length);
  });

  it('colour only the status code of an HTTP error', () => {
    const r = DEFAULT_HIGHLIGHT_RULES.find((x) => x.id === 'preset-http-error')!;
    const hits = previewSample(r.regex, r.sample!).segments.filter((s) => s.hit).map((s) => s.text);
    expect(hits).toEqual(['503', '404']);
  });
});

describe('previewSample', () => {
  it('splits a sample into matched and unmatched runs', () => {
    expect(previewSample('\\bINFO\\b', 'a INFO b info').segments).toEqual([
      { text: 'a ', hit: false },
      { text: 'INFO', hit: true },
      { text: ' b ', hit: false },
      { text: 'info', hit: true },
    ]);
  });

  it('reports a pattern that does not compile', () => {
    const p = previewSample('(unclosed', 'x');
    expect(p.error).toBeTruthy();
    expect(p.segments).toEqual([{ text: 'x', hit: false }]);
  });

  it('survives patterns that match the empty string', () => {
    expect(previewSample('x*', 'abc').count).toBe(0);
  });
});

describe('ruleRanges', () => {
  const red = { re: /error/gi, color: '#ff0000' };
  const any = { re: /\w+/g, color: '#00ff00' };

  it('gives a span to the first rule that claims it, in the order of the text', () => {
    expect(ruleRanges('an error now', [red, any])).toEqual([
      { start: 0, end: 2, color: '#00ff00' }, { start: 3, end: 8, color: '#ff0000' }, { start: 9, end: 12, color: '#00ff00' },
    ]);
  });

  it('survives rules that match nothing long', () => {
    expect(ruleRanges('abc', [{ re: /x*/g, color: '#ff0000' }])).toEqual([]);
  });

  /** The rule in its plainest words: each match compared with all that were taken before it. */
  const plain = (text: string, rules: ColorRule[]) => {
    const taken: { start: number; end: number; color: string }[] = [];
    for (const { re, color } of rules) for (const m of text.matchAll(re)) {
      const start = m.index, end = start + m[0].length;
      if (end > start && !taken.some((t) => start < t.end && end > t.start)) taken.push({ start, end, color });
    }
    return taken.sort((a, b) => a.start - b.start);
  };
  const presets = DEFAULT_HIGHLIGHT_RULES.map((r) => ({ re: new RegExp(r.regex, 'gi'), color: r.color }));
  const entry = (i: number) => `{"id":${i},"ok":${i % 3 === 0},"at":"2026-11-13T10:00:21.467Z","from":"10.0.0.${i % 256}","took":"${i} ms","url":"https://example.com/${i}?x=<a>"}`;

  it('gives the same as comparing each match with all others', () => {
    const texts = [Array.from({ length: 60 }, (_, i) => entry(i)).join(','), 'aab abba 12 ab1 <a b> aa', '', 'b'];
    const some = [/ab/g, /a+b?/g, /\w{2,5}/g, /<[^>]+>/g, /b*/g].map((re, i) => ({ re, color: `#00000${i}` }));
    for (const text of texts) for (const rules of [presets, some, [...some].reverse()]) expect(ruleRanges(text, rules)).toEqual(plain(text, rules));
  });

  it('takes no minute for a line of megabytes, as minified JSON is', () => {
    const line = `[${Array.from({ length: 25_000 }, (_, i) => entry(i)).join(',')}]`;
    const from = performance.now();
    expect(ruleRanges(line, presets).length).toBeGreaterThan(100_000);
    expect(performance.now() - from).toBeLessThan(3000);
  });

  it('looks at one line at a time, as the editor does', () => {
    expect(ruleRangesByLine('a\nerror\n\nerror', [red])).toEqual([{ start: 2, end: 7, color: '#ff0000' }, { start: 9, end: 14, color: '#ff0000' }]);
    expect(ruleRangesByLine('ab\ncd', [{ re: /b\sc|^cd$/g, color: '#ff0000' }])).toEqual([{ start: 3, end: 5, color: '#ff0000' }]);
  });
  it('stop at the most a note may have', () => {
    expect(ruleRangesByLine('error error\nerror\nerror', [red], 3).map((r) => r.start)).toEqual([0, 6, 12]);
  });
});
