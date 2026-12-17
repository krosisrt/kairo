import { describe, expect, it } from 'vitest';
import { renameTarget } from './renameTarget';

describe('renameTarget', () => {
  it('keeps the folder', () => {
    expect(renameTarget('/n/sub/a.md', 'b.md')).toBe('/n/sub/b.md');
  });
  it('is null when cancelled, blank or unchanged', () => {
    for (const name of [null, '', '  ', 'a.md']) expect(renameTarget('/n/a.md', name)).toBeNull();
  });
  it('refuses a name that would move the file', () => {
    for (const name of ['../b.md', 'x/b.md', '.', '..']) expect(() => renameTarget('/n/a.md', name)).toThrow();
  });
});
