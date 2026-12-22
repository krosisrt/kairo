import { describe, expect, it } from 'vitest';
import { crumbs, escapePattern, formatBytes, formatShare, rowPattern, usageLevel } from './indexUsage';

const row = (key: string) => ({ key, files: 1, bytes: 1, folders: 1 });

describe('index usage', () => {
  it('colours a bar by its share of the whole index', () => {
    expect(usageLevel(10, 100)).toBe('high');
    expect(usageLevel(9, 100)).toBe('mid');
    expect(usageLevel(5, 100)).toBe('mid');
    expect(usageLevel(4, 100)).toBe('low');
    expect(usageLevel(47, 1000)).toBe('mid'); // written as 5%
    expect(usageLevel(0, 0)).toBe('low');
  });

  it('writes sizes and shares', () => {
    expect(formatBytes(0)).toBe('0 bytes');
    expect(formatBytes(1500)).toBe('2 KB');
    expect(formatBytes(3_147_337)).toBe('3.1 MB');
    expect(formatBytes(299_000_000)).toBe('299 MB');
    expect(formatBytes(999_960_000)).toBe('1.0 GB');
    expect(formatShare(1, 1000)).toBe('<1%');
    expect(formatShare(0, 0)).toBe('0%');
  });

  it('turns a row into the pattern that leaves it out', () => {
    expect(rowPattern('names', row('.next-*'), [])).toBe('.next-*');
    expect(rowPattern('types', row('json'), [])).toBe('*.json');
    expect(rowPattern('types', row(''), [])).toBeNull();
    expect(rowPattern('heavy', row('/r/a[1]'), ['/r'])).toBe('/r/a\\[1\\]');
    expect(rowPattern('folders', row('/r'), ['/r'])).toBeNull();
    expect(escapePattern('#a ')).toBe('\\#a\\ ');
  });

  it('gives the way down to a folder', () => {
    expect(crumbs('/r/x/y', ['/r', '/r/x'])).toEqual([
      { label: 'r', path: '/r' }, { label: 'x', path: '/r/x' }, { label: 'y', path: '/r/x/y' },
    ]);
    expect(crumbs('/other', ['/r'])).toEqual([]);
    expect(crumbs(null, ['/r'])).toEqual([]);
  });
});
