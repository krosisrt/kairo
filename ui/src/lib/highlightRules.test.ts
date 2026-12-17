import { describe, expect, it } from 'vitest';
import { previewSample } from './highlightRules';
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
