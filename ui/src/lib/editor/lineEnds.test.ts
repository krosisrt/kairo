import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { asShown, editBetween, lineEndOf } from './lineEnds';

/** The editor showing `prev`, after it took `next`. */
const taken = (prev: string, next: string) => {
  const state = EditorState.create({ doc: prev });
  return state.update({ changes: editBetween(prev, next, state.doc.length) }).state.doc.toString();
};

describe('the text of another file in the editor', () => {
  const texts = ['', 'one', 'a\nb\nc', 'a\r\nb\r\nc\r\n', 'a\r\nb\nc\r', '\r\n\r\n', 'a\r\nb\r\nc\r\nd', 'a\rb'];
  for (const prev of texts) {
    for (const next of texts) {
      it(`${JSON.stringify(prev)} becomes ${JSON.stringify(next)}`, () => expect(taken(prev, next)).toBe(asShown(next)));
    }
  }

  it('text added at the end is only added', () => {
    expect(editBetween('a\r\nb', 'a\r\nb\r\nc', 3)).toEqual({ from: 3, to: 3, insert: '\r\nc' });
    expect(taken('a\r', 'a\r\nb')).toBe('a\nb');
  });

  it('only what differs is changed, so cursors elsewhere stay', () => {
    expect(editBetween('a\r\nb\r\nc', 'a\r\nX\r\nc', 5)).toEqual({ from: 2, to: 3, insert: 'X' });
  });
});

describe('the line ending a file is written with', () => {
  it('is its own where every line has the same', () => {
    expect(lineEndOf('a\r\nb\r\n')).toBe('\r\n');
    expect(lineEndOf('a\nb')).toBe('\n');
    expect(lineEndOf('')).toBe('\n');
    expect(lineEndOf('a\r\nb\nc')).toBe('\n');
    expect(lineEndOf('\na\r\n')).toBe('\n');
    expect(lineEndOf('a\rb\r\n')).toBe('\n');
  });
});
