// @vitest-environment jsdom
import { EditorView } from '@codemirror/view';
import { expect, it } from 'vitest';
import { steadyLongLines } from './longLines';

it('gives the hidden part of a long wrapped line a height that does not hang on what is drawn', () => {
  const length = 1_000_000;
  const view = new EditorView({ parent: document.body, doc: 'x'.repeat(length), extensions: EditorView.lineWrapping });
  expect(steadyLongLines(view)).toBe(true);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const state = (view as any).viewState;
  const size = (from: number, to: number, current: unknown[]) =>
    state.gapSize({ from: 0, to: length, length, height: 500 }, from, to, { total: length, ranges: [{ from: 0, to: length }] }, current);
  const whole = size(0, length, []);
  expect(whole).toBe(state.heightOracle.heightForLine(length));
  // With all of it hidden before: CodeMirror's own answer is NaN.
  expect(size(0, length, [{ from: 0, to: length, size: 500 }])).toBe(whole);
  expect(size(0, length / 2, [{ from: 0, to: length, size: 500 }])).toBeCloseTo(whole / 2);
  view.destroy();
});
