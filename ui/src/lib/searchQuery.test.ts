import { describe, it, expect } from 'vitest';
import { parseTerms, buildMatcher, findRanges, DEFAULT_SEARCH_OPTIONS as D, type SearchOptions } from './searchQuery';

// The same cases as the Rust tests in src/search.rs: the sidebar search and the
// highlighting in open documents must agree.
const matches = (q: string, opts: SearchOptions, text: string) => {
  const m = buildMatcher(q, opts);
  return m.regexes.every((re) => { re.lastIndex = 0; return re.test(text); });
};

describe('parseTerms', () => {
  it('splits on whitespace and keeps quoted phrases whole', () => {
    expect(parseTerms('  error "connection refused"  db ')).toEqual(['error', 'connection refused', 'db']);
    expect(parseTerms('"unterminated phrase')).toEqual(['unterminated phrase']);
    expect(parseTerms('user@example.com foo(bar)')).toEqual(['user@example.com', 'foo(bar)']);
  });
});

describe('the matching rule', () => {
  it('matches fragments, phrases and punctuation, ignoring case', () => {
    expect(matches('erial.tools', D, 'from serial.tools import x')).toBe(true);
    expect(matches('ERIAL', D, 'serial')).toBe(true);
    expect(matches('"refused by"', D, 'connection refused by peer')).toBe(true);
    expect(matches('"refused by"', D, 'refused, by')).toBe(false);
    expect(matches('user@example.com', D, 'mail user@example.com now')).toBe(true);
  });

  it('matches short terms only at a word start (non-English letters count as word characters)', () => {
    expect(matches('go', D, "let's go")).toBe(true);
    expect(matches('go', D, 'algorithm')).toBe(false);
    expect(matches('ré', D, 'un réseau')).toBe(true);
    expect(matches('se', D, 'réseau')).toBe(false);
  });

  it('honours match case, whole word and regex', () => {
    expect(matches('Serial', { ...D, matchCase: true }, 'serial')).toBe(false);
    expect(matches('log', { ...D, wholeWord: true }, 'catalog')).toBe(false);
    expect(matches('log', { ...D, wholeWord: true }, 'the log file')).toBe(true);
    expect(matches('@user', { ...D, wholeWord: true }, 'ping @user now')).toBe(true);
    expect(matches('err(or)?\\s+\\d{3}', { ...D, regex: true }, 'Error 500')).toBe(true);
    expect(buildMatcher('(unclosed', { ...D, regex: true }).error).not.toBeNull();
  });
});

describe('findRanges', () => {
  it('finds every hit of any term, merging overlaps', () => {
    const m = buildMatcher('doc document', D);
    expect(findRanges('a document and a doc', m)).toEqual([{ start: 2, end: 10 }, { start: 17, end: 20 }]);
  });
});
