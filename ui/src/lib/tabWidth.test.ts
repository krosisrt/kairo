import { describe, expect, it } from 'vitest';
import { forgetTabWidths, hasTabWidth, setTabWidth, tabPresetsFrom, tabPresetsTyped, tabWidthFor } from './tabWidth.svelte';

describe('the widths to choose from', () => {
  it('as typed: in order, each once, none that is no width', () => {
    expect(tabPresetsTyped('8, 2 4;4')).toEqual([2, 4, 8]);
    expect(tabPresetsTyped('0, 3, 99')).toEqual([3]);
  });
  it('the usual ones when nothing is left, or what is kept is no list', () => {
    for (const v of ['', 'wide', '0']) expect(tabPresetsTyped(v)).toEqual([2, 4, 6, 8]);
    for (const v of [undefined, null, 'x', [], ['4'], [2.5]]) expect(tabPresetsFrom(v)).toEqual([2, 4, 6, 8]);
  });
});

describe("a view's own width", () => {
  it('stands over the default until it is the same, or the view is gone', () => {
    setTabWidth('t1', 8, 4);
    setTabWidth('t2', 2, 4);
    expect([tabWidthFor('t1', 4), tabWidthFor('t2', 4), tabWidthFor('t3', 4), tabWidthFor(null, 4)]).toEqual([8, 2, 4, 4]);
    setTabWidth('t1', 4, 4);
    expect([hasTabWidth('t1'), hasTabWidth('t2')]).toEqual([false, true]);
    forgetTabWidths(new Set(['t1']));
    expect(hasTabWidth('t2')).toBe(false);
  });
});
