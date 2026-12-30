/**
 * How high CodeMirror takes the hidden part of a very long wrapped line to be. It goes by the height
 * of the part it has drawn, so every scroll in a line of 8 MB changes the height of the whole by
 * thousands of pixels. At the end of the file that puts the view past the end: the whole line is
 * hidden, the next height is 0 / 0, and the line is then drawn whole (15 seconds for 8 MB).
 *
 * Here it goes by the characters that fit on a row, which does not change while scrolling. The method
 * is CodeMirror's own (`ViewState.gapSize`, view 6.44) and there is no setting for it: if an update
 * renames it, longLines.test.ts says so.
 */
import type { EditorView } from '@codemirror/view';

interface ViewState {
  heightOracle: { lineWrapping: boolean; heightForLine(length: number): number };
  gapSize(line: { length: number }, from: number, to: number, structure: Structure, current: unknown): number;
}
/** The parts of a line that are not folded, and their length together. */
interface Structure { total: number; ranges: { from: number; to: number }[] }

const done = new WeakSet<object>();

/** For every editor, from the first one on. False if this CodeMirror has no such method. */
export function steadyLongLines(view: EditorView): boolean {
  const proto = Object.getPrototypeOf((view as unknown as { viewState: ViewState }).viewState) as ViewState;
  if (typeof proto.gapSize !== 'function') return false;
  if (done.has(proto)) return true;
  done.add(proto);
  const unwrapped = proto.gapSize;
  proto.gapSize = function (line, from, to, structure, current) {
    if (!this.heightOracle.lineWrapping) return unwrapped.call(this, line, from, to, structure, current);
    const hidden = structure.ranges.reduce((n, r) => n + Math.max(0, Math.min(r.to, to) - Math.max(r.from, from)), 0);
    return (this.heightOracle.heightForLine(structure.total) * hidden) / structure.total;
  };
  return true;
}
