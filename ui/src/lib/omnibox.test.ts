import { describe, it, expect } from 'vitest';
import {
  commandScore, exactNameMatches, lineTarget, nameMarker, namedFiles, parseQuery, rankFiles, searchNames,
  TIER_COMMAND, TIER_NAME,
} from './omnibox';
import { DEFAULT_SEARCH_OPTIONS } from './searchQuery';

const ROOT = '/r';
const rel = (p: string) => p.slice(ROOT.length + 1);
const paths = [
  '/r/deploy/README.md',
  '/r/deploy/feeds.cron.conf',
  '/r/docs/feeds-runbook.md',
  '/r/logs/feeds/fetch_all.log',
  '/r/scripts/feeds/fetch_all.py',
  '/r/scripts/feeds/fetch_one.py',
  '/r/scripts/feeds/prefetch.py',
  '/r/tests/test_fetch_all.py',
  '/r/fetcher/notes.md',
];

describe('parseQuery', () => {
  it('reads a prefix as a mode, and plain text as a search', () => {
    expect(parseQuery('> close')).toEqual({ mode: 'commands', text: 'close' });
    expect(parseQuery('@fet')).toEqual({ mode: 'fileSymbols', text: 'fet' });
    expect(parseQuery('#Cache')).toEqual({ mode: 'workspaceSymbols', text: 'Cache' });
    expect(parseQuery(':120:8')).toEqual({ mode: 'line', text: '120:8' });
    expect(parseQuery('fetch_all.py')).toEqual({ mode: 'search', text: 'fetch_all.py' });
  });

  it('searches contents for a prefixed query when asked to', () => {
    expect(parseQuery('#include', true)).toEqual({ mode: 'search', text: '#include' });
  });
});

describe('rankFiles', () => {
  it('puts the exact name first, then names holding the query, then scattered letters, then paths', () => {
    const found = rankFiles('fetch_all.py', paths, rel, 10).map((f) => f.path);
    expect(found[0]).toBe('/r/scripts/feeds/fetch_all.py');
    expect(found[1]).toBe('/r/tests/test_fetch_all.py');
  });

  it('matches letters in order in a name, and marks them', () => {
    const [first] = rankFiles('fch', ['/r/scripts/feeds/fetch_one.py'], rel, 5);
    expect(first.name).toBe('fetch_one.py');
    expect(first.marks.length).toBeGreaterThan(0);
    expect(first.dir).toBe('scripts/feeds');
  });

  it('finds a file through its folder when the name does not match, ranked lower', () => {
    const found = rankFiles('fetcher', paths, rel, 10);
    expect(found.map((f) => f.path)).toContain('/r/fetcher/notes.md');
    const byName = rankFiles('prefetch', paths, rel, 10)[0];
    expect(byName.score).toBeGreaterThan(found.find((f) => f.path === '/r/fetcher/notes.md')!.score);
  });
});

describe('exactNameMatches', () => {
  it('finds files named exactly so, ignoring case', () => {
    expect(exactNameMatches('FETCH_ALL.PY', paths)).toEqual(['/r/scripts/feeds/fetch_all.py']);
    expect(exactNameMatches('fetch_all', paths)).toEqual([]);
  });
});

describe('namedFiles (pinned on top of a content search)', () => {
  it('takes files whose name holds every term, with the matched part marked', () => {
    const named = namedFiles('fetch_all.py', paths, DEFAULT_SEARCH_OPTIONS);
    expect(named.map((n) => n.path)).toEqual(['/r/scripts/feeds/fetch_all.py', '/r/tests/test_fetch_all.py']);
    expect(named[0].marks).toEqual([[0, 12]]);
  });

  it('follows the regex option', () => {
    const named = namedFiles('^fetch_\\w+\\.py$', paths, { ...DEFAULT_SEARCH_OPTIONS, regex: true });
    expect(named.map((n) => n.path)).toEqual(['/r/scripts/feeds/fetch_all.py', '/r/scripts/feeds/fetch_one.py']);
  });

  it('gives nothing for a broken regex', () => {
    expect(namedFiles('(', paths, { ...DEFAULT_SEARCH_OPTIONS, regex: true })).toEqual([]);
  });
});

describe('searchNames (the Name toggle)', () => {
  it('matches names only, letters in order', () => {
    const { matches } = searchNames('fch', paths, DEFAULT_SEARCH_OPTIONS, rel);
    expect(matches.map((m) => m.name)).toContain('fetch_all.py');
    expect(matches.map((m) => m.name)).not.toContain('README.md');
  });

  it('uses the regex on names when Regex is on, and reports a broken one', () => {
    const opts = { ...DEFAULT_SEARCH_OPTIONS, regex: true };
    expect(searchNames('\\.log$', paths, opts, rel).matches.map((m) => m.name)).toEqual(['fetch_all.log']);
    expect(searchNames('(', paths, opts, rel).error).toBeTruthy();
  });
});

describe('nameMarker', () => {
  it('marks the query in a name for a content search', () => {
    expect(nameMarker('fetch', DEFAULT_SEARCH_OPTIONS, false)('prefetch.py')).toEqual([[3, 8]]);
  });

  it('marks scattered letters for a names-only search', () => {
    expect(nameMarker('fa', DEFAULT_SEARCH_OPTIONS, true)('fetch_all.py')).toEqual([[0, 1], [6, 7]]);
  });
});

describe('commandScore', () => {
  it('ranks a label holding the query above scattered letters, word starts first', () => {
    const contains = commandScore('col', 'Close Column')!;
    const scattered = commandScore('cc', 'Close Column')!;
    expect(contains).toBeGreaterThanOrEqual(TIER_COMMAND);
    expect(scattered).toBeLessThan(TIER_COMMAND);
    expect(commandScore('re', 'Regex Checker…')!).toBeGreaterThan(commandScore('re', 'Find and Replace…')!);
    expect(commandScore('xyz', 'Close Column')).toBeNull();
  });

  it('ranks below a file whose name holds the query', () => {
    const file = rankFiles('regex', ['/r/regex.md'], rel, 1)[0];
    expect(file.score).toBeGreaterThan(commandScore('regex', 'Regex Checker…')!);
    expect(file.score).toBeGreaterThanOrEqual(TIER_NAME);
  });
});

describe('lineTarget', () => {
  it('reads a line and an optional column', () => {
    expect(lineTarget('120')).toEqual({ line: 120 });
    expect(lineTarget('120:8')).toEqual({ line: 120, col: 8 });
    expect(lineTarget(' 7, 2 ')).toEqual({ line: 7, col: 2 });
    expect(lineTarget('x')).toBeNull();
    expect(lineTarget('0')).toBeNull();
  });
});
