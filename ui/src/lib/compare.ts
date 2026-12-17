/**
 * One side of the compare view. Open documents are compared as they are in
 * the editor, unsaved edits included; `saved` is a document's text on disk.
 */
export type CompareSource =
  | { kind: 'doc'; path: string }
  | { kind: 'saved'; path: string }
  | { kind: 'text'; label: string; text: string };

export function sourceLabel(s: CompareSource): string {
  if (s.kind === 'text') return s.label;
  const name = s.path.split('/').pop() ?? s.path;
  return s.kind === 'saved' ? `${name} (saved)` : name;
}
