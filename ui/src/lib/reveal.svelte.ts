/**
 * "Open this file at line N" — a search result clicked in the sidebar, a
 * definition or reference jumped to. The request waits here until the editor
 * showing that file (in the active pane) takes it.
 */
export interface RevealRequest {
  path: string;
  /** From 1. */
  line: number;
  /** Where on the line, in UTF-16 units; absent: the line's first find hit. */
  col?: number;
  /** How much to select from `col`. */
  len?: number;
  /** Go to this heading instead, a link's `#name`: the line is not known yet. */
  heading?: string;
}

class Reveal {
  pending = $state<RevealRequest | null>(null);

  request(path: string, line: number, col?: number, len?: number): void {
    this.pending = { path, line, col, len };
  }

  requestHeading(path: string, heading: string): void {
    this.pending = { path, line: 1, heading };
  }
}

export const revealLine = new Reveal();
