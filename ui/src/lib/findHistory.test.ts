import { describe, it, expect } from 'vitest';
import { FindHistory, HistoryCursor } from './findHistory';

describe('FindHistory', () => {
  it('keeps each entry once, most recent last, and ignores blanks', () => {
    const h = new FindHistory(null);
    h.push('a');
    h.push('b');
    h.push('a');
    h.push('  ');
    expect(h.items).toEqual(['b', 'a']);
  });
});

describe('HistoryCursor', () => {
  it('steps back through older entries and returns to the draft', () => {
    const c = new HistoryCursor(new FindHistory(null, ['one', 'two', 'three']));
    expect(c.up('typing')).toBe('three');
    expect(c.up('three')).toBe('two');
    expect(c.up('two')).toBe('one');
    expect(c.up('one')).toBeNull();
    expect(c.down()).toBe('two');
    expect(c.down()).toBe('three');
    expect(c.down()).toBe('typing');
    expect(c.down()).toBeNull();
  });

  it('skips the latest entry when the field already shows it', () => {
    const c = new HistoryCursor(new FindHistory(null, ['one', 'two']));
    expect(c.up('two')).toBe('one');
  });

  it('does nothing with an empty history', () => {
    const c = new HistoryCursor(new FindHistory(null));
    expect(c.up('x')).toBeNull();
    expect(c.down()).toBeNull();
  });
});
