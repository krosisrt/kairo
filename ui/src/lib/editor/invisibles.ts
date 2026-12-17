/**
 * Show invisible characters: spaces as faint dots, tabs as arrows, the end of
 * each line as what it really is (↵ LF, ␍␊ CRLF, ␍ CR), and the characters you
 * can't see at all — zero-width spaces, a BOM, non-breaking spaces, bidi marks,
 * control characters — as small labelled boxes.
 *
 * CodeMirror splits lines on every kind of line break and doesn't keep which
 * one it was, so line endings are read from the document's own text (what was
 * loaded from disk, until the first edit).
 */
import type { Extension } from '@codemirror/state';
import {
  Decoration, EditorView, ViewPlugin, WidgetType, highlightSpecialChars, highlightWhitespace,
  type DecorationSet, type ViewUpdate,
} from '@codemirror/view';
import { charName, INVISIBLE_RE } from '$lib/tools/chars';

export type LineEnding = 'LF' | 'CRLF' | 'CR';

/** The ending of each line of `text` (index 0 = line 1); the last line has none unless the text ends with a break. */
export function lineEndings(text: string): LineEnding[] {
  const out: LineEnding[] = [];
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    if (c === 10) out.push('LF');
    else if (c === 13) {
      if (text.charCodeAt(i + 1) === 10) {
        out.push('CRLF');
        i++;
      } else out.push('CR');
    }
  }
  return out;
}

const EOL_GLYPH: Record<LineEnding, string> = { LF: '↵', CRLF: '␍␊', CR: '␍' };

class EolWidget extends WidgetType {
  constructor(readonly eol: LineEnding | 'none') {
    super();
  }
  eq(o: EolWidget): boolean {
    return o.eol === this.eol;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = `cm-eol cm-eol-${this.eol.toLowerCase()}`;
    el.textContent = this.eol === 'none' ? '∅' : EOL_GLYPH[this.eol];
    el.title = this.eol === 'none' ? 'No line break at the end of the file' : `Line ends with ${this.eol}`;
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/** The short label drawn for an invisible character ("ZWSP", "BOM", "NBSP"). */
function renderChar(code: number): HTMLElement {
  const el = document.createElement('span');
  el.className = 'cm-invisibleChar';
  const n = charName(code);
  el.textContent = n.short;
  el.title = `U+${code.toString(16).toUpperCase().padStart(4, '0')} ${n.name}`;
  return el;
}

/** `rawText` gives the document's own text, for its line endings. */
export function invisibles(rawText: () => string): Extension {
  let cachedFor = '';
  let cached: LineEnding[] = [];
  const endings = () => {
    const t = rawText();
    if (t !== cachedFor) {
      cachedFor = t;
      cached = lineEndings(t);
    }
    return cached;
  };

  const eols = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = this.build(view);
      }
      update(u: ViewUpdate) {
        if (u.docChanged || u.viewportChanged) this.decorations = this.build(u.view);
      }
      build(view: EditorView): DecorationSet {
        const doc = view.state.doc;
        const ends = endings();
        // Once edited, the editor's text has plain \n breaks: that's what will be saved.
        const edited = ends.length !== doc.lines - 1 && ends.length !== doc.lines;
        const ranges = [];
        for (const { from, to } of view.visibleRanges) {
          for (let pos = from; pos <= to; ) {
            const line = doc.lineAt(pos);
            const last = line.number === doc.lines;
            let eol: LineEnding | 'none' | null;
            // The last line ends the file: flag it only when it has text and no break after it.
            if (last) eol = line.length ? 'none' : null;
            else eol = edited ? 'LF' : ends[line.number - 1] ?? 'LF';
            if (eol) ranges.push(Decoration.widget({ widget: new EolWidget(eol), side: 1 }).range(line.to));
            pos = line.to + 1;
          }
        }
        return Decoration.set(ranges, true);
      }
    },
    { decorations: (v) => v.decorations },
  );

  return [
    highlightWhitespace(),
    highlightSpecialChars({
      addSpecialChars: INVISIBLE_RE,
      render: (code) => renderChar(code),
    }),
    eols,
    EditorView.baseTheme({
      '.cm-highlightSpace': {
        backgroundImage: 'radial-gradient(circle at 50% 55%, color-mix(in srgb, currentColor 35%, transparent) 12%, transparent 15%)',
      },
      '.cm-highlightTab': { opacity: '0.6' },
      '.cm-eol': {
        marginLeft: '2px',
        opacity: '0.45',
        fontSize: '0.85em',
        color: 'var(--text-secondary)',
        userSelect: 'none',
      },
      '.cm-eol-crlf, .cm-eol-cr': { opacity: '0.8', color: 'var(--orange, #ff9500)' },
      '.cm-invisibleChar': {
        display: 'inline-block',
        margin: '0 1px',
        padding: '0 3px',
        borderRadius: '3px',
        fontSize: '0.7em',
        lineHeight: '1.3',
        verticalAlign: '1px',
        color: 'var(--red, #ff3b30)',
        border: '1px solid color-mix(in srgb, var(--red, #ff3b30) 50%, transparent)',
      },
    }),
  ];
}
