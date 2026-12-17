/**
 * Whether a markdown document is a Marp slide deck. Kept apart from $lib/marp
 * so deciding costs nothing: the renderer is loaded only for decks.
 *
 * A deck says so in its front matter (`marp: true`), as the Marp CLI and the
 * VS Code extension require; a plain markdown file is never shown as slides.
 */

// YAML front matter: `---` on the first line, closed by `---` or `...`.
const FRONT_MATTER = /^﻿?---[ \t]*\r?\n([\s\S]*?)^(?:---|\.\.\.)[ \t]*$/m;
const MARP_TRUE = /^marp[ \t]*:[ \t]*true[ \t]*(?:#.*)?$/m;

export function isMarpDocument(source: string): boolean {
  if (!source.startsWith('---') && !source.startsWith('﻿---')) return false;
  const m = FRONT_MATTER.exec(source);
  return !!m && m.index === 0 && MARP_TRUE.test(m[1]);
}
