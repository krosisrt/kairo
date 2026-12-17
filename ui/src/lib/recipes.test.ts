import { describe, it, expect } from 'vitest';
import { parseRecipe, splitFields } from './recipes';

describe('splitFields', () => {
  it('reads CSV with quotes, and tab-separated lines', () => {
    expect(splitFields('a,b,c')).toEqual(['a', 'b', 'c']);
    expect(splitFields('"a, b","say ""hi""",r')).toEqual(['a, b', 'say "hi"', 'r']);
    expect(splitFields('a,')).toEqual(['a', '']);
    expect(splitFields('a\tb')).toEqual(['a', 'b']);
  });
});

describe('parseRecipe', () => {
  it('reads steps and flags, skipping a header, blanks and comments', () => {
    const { steps, errors } = parseRecipe('find,replace,flags\n# British to US\ncolour,color\n\n(\\d+)ms,$1 ms,r\nID,Id,cw\n');
    expect(errors).toEqual([]);
    expect(steps).toEqual([
      { find: 'colour', replace: 'color', regex: false, matchCase: false, wholeWord: false },
      { find: '(\\d+)ms', replace: '$1 ms', regex: true, matchCase: false, wholeWord: false },
      { find: 'ID', replace: 'Id', regex: false, matchCase: true, wholeWord: true },
    ]);
  });

  it('names the lines it cannot read', () => {
    const { steps, errors } = parseRecipe('only-one-field\n,x\na,b,z');
    expect(steps).toHaveLength(1);
    expect(errors).toEqual([
      'Line 1: write it as find,replace (or find,replace,flags)',
      'Line 2: nothing to find',
      'Line 3: unknown flag “z” (r regex, c match case, w whole word)',
    ]);
  });
});
