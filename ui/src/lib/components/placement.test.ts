import { describe, it, expect } from 'vitest';
import { blockPlacement } from './placement';

const at = (before: string, after: string, lineAbove: string | null, lineBelow: string | null) => ({ before, after, lineAbove, lineBelow });

describe('where a block goes (OCU-27)', () => {
  it('on an empty line between blank lines: just there', () => {
    expect(blockPlacement(at('', '', '', ''), true)).toEqual({ prefix: '', suffix: '', startOfLine: true, endOfLine: true });
  });

  it('in Markdown, a blank line between it and text above or below', () => {
    expect(blockPlacement(at('', '', 'A paragraph.', 'Another.'), true)).toMatchObject({ prefix: '\n', suffix: '\n' });
    expect(blockPlacement(at('', '', null, null), true)).toMatchObject({ prefix: '', suffix: '' });
  });

  it('in the middle of a line: on lines of its own', () => {
    expect(blockPlacement(at('text ', ' more', null, null), false)).toEqual({ prefix: '\n', suffix: '\n', startOfLine: false, endOfLine: false });
    expect(blockPlacement(at('text ', ' more', null, null), true)).toMatchObject({ prefix: '\n\n', suffix: '\n\n' });
  });

  it('a diagram file: own lines, no blank lines added', () => {
    expect(blockPlacement(at('', '', 'graph TD', 'A-->B'), false)).toMatchObject({ prefix: '', suffix: '' });
  });
});
