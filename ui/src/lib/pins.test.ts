import { describe, it, expect } from 'vitest';
import { childrenOf, cleanPins, MAX_PINS, pinAt, pinKind, renamePins, sharedNames, unpin } from './pins';

describe('pinning', () => {
  it('adds at the end, or where the drop line was', () => {
    expect(pinAt([], '/a')).toEqual(['/a']);
    expect(pinAt(['/a', '/b'], '/c')).toEqual(['/a', '/b', '/c']);
    expect(pinAt(['/a', '/b'], '/c', 1)).toEqual(['/a', '/c', '/b']);
    expect(pinAt(['/a', '/b'], '/c', 0)).toEqual(['/c', '/a', '/b']);
  });

  it('moves a pinned path to the line, never twice', () => {
    // Down: dropped before /d, so it lands after /c.
    expect(pinAt(['/a', '/b', '/c', '/d'], '/a', 3)).toEqual(['/b', '/c', '/a', '/d']);
    // Up.
    expect(pinAt(['/a', '/b', '/c', '/d'], '/d', 1)).toEqual(['/a', '/d', '/b', '/c']);
    // To the end, and onto its own place.
    expect(pinAt(['/a', '/b', '/c'], '/a', 3)).toEqual(['/b', '/c', '/a']);
    expect(pinAt(['/a', '/b', '/c'], '/b', 1)).toEqual(['/a', '/b', '/c']);
    expect(pinAt(['/a', '/b'], '/b')).toEqual(['/a', '/b']);
  });

  it('keeps at most MAX_PINS', () => {
    const many = Array.from({ length: MAX_PINS }, (_, i) => `/f${i}`);
    expect(pinAt(many, '/new')).toHaveLength(MAX_PINS);
  });

  it('unpins', () => {
    expect(unpin(['/a', '/b'], '/a')).toEqual(['/b']);
    expect(unpin(['/a'], '/x')).toEqual(['/a']);
  });
});

describe('renames on disk', () => {
  it('follows a renamed file and everything under a renamed folder', () => {
    const list = ['/r/a.md', '/r/docs/b.md', '/r/docs-old/c.md', '/r/docs'];
    expect(renamePins(list, '/r/a.md', '/r/A.md')).toEqual(['/r/A.md', '/r/docs/b.md', '/r/docs-old/c.md', '/r/docs']);
    expect(renamePins(list, '/r/docs', '/r/notes')).toEqual(['/r/a.md', '/r/notes/b.md', '/r/docs-old/c.md', '/r/notes']);
  });
});

describe('the list as stored', () => {
  it('drops what is not a path and repeats', () => {
    expect(cleanPins(['/a', '', 3, '/a', null, '/b'])).toEqual(['/a', '/b']);
    expect(cleanPins('nope')).toEqual([]);
  });
});

describe('same names', () => {
  it('marks the pins whose file name another pin shares', () => {
    expect([...sharedNames(['/x/README.md', '/y/README.md', '/x/a.md'])].sort()).toEqual(['/x/README.md', '/y/README.md']);
    expect(sharedNames(['/x/a.md']).size).toBe(0);
  });
});

describe('pinned folders', () => {
  const files = new Set(['/r/a.md', '/r/docs/b.md', '/r/docs/sub/c.md', '/r/file10.txt', '/r/file2.txt']);

  it('tells a file, a folder and a missing pin apart', () => {
    expect(pinKind('/r/a.md', files, ['/r'])).toBe('file');
    expect(pinKind('/r/docs', files, ['/r'])).toBe('folder');
    expect(pinKind('/r', files, ['/r'])).toBe('folder');
    expect(pinKind('/r/gone.md', files, ['/r'])).toBe('missing');
    // A prefix of a name is not a folder.
    expect(pinKind('/r/doc', files, ['/r'])).toBe('missing');
  });

  it("lists a folder's own entries: folders first, then files, by name as Finder does", () => {
    expect(childrenOf('/r', files).map((e) => `${e.isDir ? 'd' : 'f'} ${e.name}`)).toEqual([
      'd docs', 'f a.md', 'f file2.txt', 'f file10.txt',
    ]);
    expect(childrenOf('/r/docs', files).map((e) => e.path)).toEqual(['/r/docs/sub', '/r/docs/b.md']);
  });
});
