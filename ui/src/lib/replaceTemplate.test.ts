import { describe, it, expect } from 'vitest';
import fixture from '../../../tests/fixtures/replace_template.json';
import { matchAt, parseTemplate, preserveCase, replaceAllIn, replacementFor } from './replaceTemplate';

interface Case {
  name: string;
  pattern: string;
  input: string;
  template: string;
  expected: string;
  regex?: boolean;
  ignoreCase?: boolean;
  preserveCase?: boolean;
}

describe('replacement templates (shared fixture)', () => {
  for (const c of fixture.cases as Case[]) {
    it(c.name, () => {
      const re = new RegExp(c.pattern, `gmu${c.ignoreCase ? 'i' : ''}`);
      const tpl = parseTemplate(c.template, c.regex ?? true);
      expect(replaceAllIn(c.input, re, tpl, !!c.preserveCase).text).toBe(c.expected);
    });
  }
});

describe('preserveCase', () => {
  it('follows the shape of the matched text', () => {
    expect(preserveCase('THRESHOLD', 'limit')).toBe('LIMIT');
    expect(preserveCase('Threshold', 'limit')).toBe('Limit');
    expect(preserveCase('threshold', 'Limit')).toBe('limit');
    expect(preserveCase('tHreshold', 'Limit')).toBe('limit');
    expect(preserveCase('Größe', 'maß')).toBe('Maß');
  });
});

describe('matchAt', () => {
  it('finds the groups of a hit again, with the text before it in view', () => {
    const re = /(?<=v)(\d+)\.(\d+)/gu;
    const text = 'x 1.2 v3.4';
    const m = matchAt(re, text, 7, 10);
    expect(m.groups).toEqual(['3.4', '3', '4']);
    expect(replacementFor(parseTemplate('$2.$1', true), m, 1, false)).toBe('4.3');
  });

  it('falls back to the plain text when the pattern does not span the hit', () => {
    expect(matchAt(/doc/giu, 'document', 0, 8)).toEqual({ text: 'document', groups: ['document'] });
    expect(matchAt(null, 'abc', 1, 2)).toEqual({ text: 'b', groups: ['b'] });
  });
});
