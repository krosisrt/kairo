/**
 * Line endings between a file's text and the editor's. CodeMirror takes `\r\n`, `\r` and `\n` all
 * as one line break, so its document is shorter than the text of a file with `\r\n`: a place
 * counted in one is not that place in the other.
 */

/** The text as the editor holds it. */
export const asShown = (text: string): string => (text.includes('\r') ? text.replace(/\r\n?/g, '\n') : text);

/** The line ending to write the editor's text with: `\r\n` only where every line of the file has it. */
export const lineEndOf = (text: string): '\r\n' | '\n' =>
  text.includes('\r\n') && !/(^|[^\r])\n|\r(?!\n)/.test(text) ? '\r\n' : '\n';

/** The smallest edit, in the editor's own places, that turns a document showing `prev` into `next`. */
export function editBetween(prev: string, next: string, length: number): { from: number; to: number; insert: string } {
  // Text added at the end (a followed log, OCU-32): no need to compare megabytes to find it.
  // (A lone \r at the end may be half of a \r\n: that one is compared.)
  if (next.length > prev.length && !prev.endsWith('\r') && next.startsWith(prev)) {
    return { from: length, to: length, insert: next.slice(prev.length) };
  }
  const a = asShown(prev);
  const b = asShown(next);
  let from = 0;
  const min = Math.min(a.length, b.length);
  while (from < min && a.charCodeAt(from) === b.charCodeAt(from)) from++;
  let to = a.length;
  let end = b.length;
  while (to > from && end > from && a.charCodeAt(to - 1) === b.charCodeAt(end - 1)) {
    to--;
    end--;
  }
  return { from, to, insert: b.slice(from, end) };
}
