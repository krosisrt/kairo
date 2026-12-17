import { describe, expect, it, vi } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import { clipOf, clipStillThere, editEntries, type EditActions } from './editMenu';
import type { MenuEntry } from './contextMenu';

const state = (doc: string, ...ranges: [number, number][]) =>
  EditorState.create({
    doc,
    selection: EditorSelection.create(ranges.map(([a, h]) => EditorSelection.range(a, h))),
    extensions: EditorState.allowMultipleSelections.of(true),
  });
const labels = (m: MenuEntry[]) => m.map((e) => (e === 'separator' ? e : 'predefined' in e ? `[${e.predefined}]` : e.label));
const enabled = (m: MenuEntry[], label: string) => {
  const e = m.find((x) => typeof x === 'object' && 'label' in x && x.label === label) as { enabled?: boolean };
  return e.enabled ?? true;
};
const actions = (): EditActions => ({ copy: vi.fn(), cut: vi.fn(), selectAll: vi.fn() });

describe('the editor right-click menu’s Cut, Copy and Paste (OCU-54)', () => {
  it('takes the selection, every range joined by line breaks', () => {
    expect(clipOf(state('alpha beta gamma', [6, 10]))).toEqual({ text: 'beta', ranges: [{ from: 6, to: 10 }] });
    // Backwards (head before anchor) is the same text.
    expect(clipOf(state('alpha beta gamma', [10, 6]))?.text).toBe('beta');
    expect(clipOf(state('one\ntwo\nthree', [0, 3], [8, 13]))?.text).toBe('one\nthree');
  });

  it('takes nothing when nothing is selected (empty ranges are left out)', () => {
    expect(clipOf(state('alpha', [2, 2]))).toBeNull();
    expect(clipOf(state('alpha beta', [1, 1], [6, 10]))?.ranges).toEqual([{ from: 6, to: 10 }]);
  });

  it('cuts only text that is still there', () => {
    const clip = clipOf(state('alpha beta', [6, 10]))!;
    expect(clipStillThere(state('alpha beta', [0, 0]), clip)).toBe(true);
    expect(clipStillThere(state('alpha bets', [0, 0]), clip)).toBe(false);
    expect(clipStillThere(state('alpha', [0, 0]), clip)).toBe(false);
  });

  it('puts Cut, Copy, Paste and Select All in that order, with their keys', () => {
    const m = editEntries(clipOf(state('alpha beta', [0, 5])), false, actions());
    expect(labels(m)).toEqual(['Cut', 'Copy', '[Paste]', 'Select All']);
    expect(m.map((e) => (typeof e === 'object' && 'accelerator' in e ? e.accelerator : undefined)))
      .toEqual(['CmdOrCtrl+X', 'CmdOrCtrl+C', undefined, 'CmdOrCtrl+A']);
  });

  it('copies and cuts the selection the menu opened on', () => {
    const clip = clipOf(state('alpha beta', [0, 5]))!;
    const a = actions();
    const m = editEntries(clip, false, a);
    (m[0] as { action: () => void }).action();
    (m[1] as { action: () => void }).action();
    (m[3] as { action: () => void }).action();
    expect(a.cut).toHaveBeenCalledWith(clip);
    expect(a.copy).toHaveBeenCalledWith(clip);
    expect(a.selectAll).toHaveBeenCalled();
  });

  it('greys Cut and Copy when nothing is selected', () => {
    const m = editEntries(null, false, actions());
    expect(enabled(m, 'Cut')).toBe(false);
    expect(enabled(m, 'Copy')).toBe(false);
    expect(enabled(m, 'Select All')).toBe(true);
  });

  it('leaves Cut and Paste out of a read-only document', () => {
    expect(labels(editEntries(clipOf(state('log line', [0, 3])), true, actions()))).toEqual(['Copy', 'Select All']);
  });
});
