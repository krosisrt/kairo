/**
 * Where a block component goes (OCU-27): on lines of its own, and in Markdown with a blank line
 * between it and the text around it. Pure, so it is tested without an editor.
 */
export interface Around {
  /** The text on the cursor's line before the cursor (or the selection's start). */
  before: string;
  /** The text on the line after the cursor (or the selection's end). */
  after: string;
  /** The whole line above, if any. */
  lineAbove: string | null;
  /** The whole line below, if any. */
  lineBelow: string | null;
}

export interface Placement {
  /** Newlines put before the block. */
  prefix: string;
  /** Newlines put after it. */
  suffix: string;
  /** The block replaces from the start of the line (only blanks were before the cursor). */
  startOfLine: boolean;
  /** And to its end (only blanks were after). */
  endOfLine: boolean;
}

const blank = (s: string | null) => s === null || s.trim() === '';

export function blockPlacement(a: Around, blankLines: boolean): Placement {
  const textBefore = a.before.trim() !== '';
  const textAfter = a.after.trim() !== '';
  let prefix = textBefore ? '\n' : '';
  let suffix = textAfter ? '\n' : '';
  if (blankLines) {
    // Text right before the block (on its line, or the line above): a blank line between.
    if (textBefore || !blank(a.lineAbove)) prefix += '\n';
    if (textAfter || !blank(a.lineBelow)) suffix += '\n';
  }
  return { prefix, suffix, startOfLine: !textBefore, endOfLine: !textAfter };
}
