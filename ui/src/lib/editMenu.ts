/**
 * The editor's right-click Cut, Copy, Paste and Select All (OCU-54; owner, 2026-12-17: first in
 * the menu, and a Copy that copies what was selected).
 *
 * Copy and Cut act on the selection read when the menu opened, through the clipboard plugin. The
 * system's own items (`copy:` and `cut:`, what `{ predefined }` gives) went to the key window's
 * focus: nowhere when Kairo was not the active app, and the selection as it was by then, which a
 * ⌃-click's mouse-up could have collapsed (CodeMirror then copies the whole line). Paste stays the
 * system's: macOS knows it as a paste the user asked for, and the menu raises the window first.
 */
import type { EditorState } from '@codemirror/state';
import type { MenuEntry } from './contextMenu';

/** What Copy and Cut take: every selected range, joined by line breaks, as ⌘C does. */
export interface Clip {
  text: string;
  ranges: { from: number; to: number }[];
}

/** The selection to copy or cut, or null when nothing is selected. */
export function clipOf(state: EditorState): Clip | null {
  const ranges = state.selection.ranges.filter((r) => !r.empty).map((r) => ({ from: r.from, to: r.to }));
  if (!ranges.length) return null;
  return { text: textOf(state, ranges), ranges };
}

function textOf(state: EditorState, ranges: Clip['ranges']): string {
  return ranges.map((r) => state.sliceDoc(r.from, r.to)).join(state.lineBreak);
}

/** Whether `clip` still holds the same text in `state`: Cut deletes nothing that has changed since. */
export function clipStillThere(state: EditorState, clip: Clip): boolean {
  return clip.ranges.every((r) => r.to <= state.doc.length) && textOf(state, clip.ranges) === clip.text;
}

export interface EditActions {
  copy: (clip: Clip) => void;
  cut: (clip: Clip) => void;
  selectAll: () => void;
}

/** The menu's first group. A read-only document has no Cut or Paste. */
export function editEntries(clip: Clip | null, readOnly: boolean, a: EditActions): MenuEntry[] {
  const entries: MenuEntry[] = [];
  if (!readOnly) entries.push({ label: 'Cut', accelerator: 'CmdOrCtrl+X', enabled: !!clip, action: () => clip && a.cut(clip) });
  entries.push({ label: 'Copy', accelerator: 'CmdOrCtrl+C', enabled: !!clip, action: () => clip && a.copy(clip) });
  if (!readOnly) entries.push({ predefined: 'Paste' });
  entries.push({ label: 'Select All', accelerator: 'CmdOrCtrl+A', action: () => a.selectAll() });
  return entries;
}
