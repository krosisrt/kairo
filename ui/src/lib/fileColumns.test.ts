import { describe, expect, it } from 'vitest';
import { fileRows } from './tauri';

describe('fileRows', () => {
  it('rebuilds rows from the column form', () => {
    const rows = fileRows({
      paths: ['/n/a.md', '/n/logs/x.log'],
      kinds: [0, 1],
      kind_names: ['note', 'log'],
      sizes: [10, 2048],
      mtimes: [1, 2],
      truncated: false,
    });
    expect(rows).toEqual([
      { path: '/n/a.md', name: 'a.md', file_kind: 'note', size: 10, mtime: 1 },
      { path: '/n/logs/x.log', name: 'x.log', file_kind: 'log', size: 2048, mtime: 2 },
    ]);
  });

  it('is empty for an empty index', () => {
    expect(fileRows({ paths: [], kinds: [], kind_names: [], sizes: [], mtimes: [], truncated: false })).toEqual([]);
  });
});
