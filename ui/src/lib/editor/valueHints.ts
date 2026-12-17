/**
 * Value hints: a small ghost label after values the toolbox is sure about —
 * an epoch's local time, "1.84 s" after "1840ms", "1.4 MiB" after
 * "bytes=1482211". Widgets, not text: never copied, searched or saved.
 * Only the lines in view are scanned.
 */
import type { Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, WidgetType, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { INSPECTORS } from '$lib/tools/inspectors';
import type { Ctx } from '$lib/tools/types';

class HintWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: HintWidget): boolean {
    return other.text === this.text;
  }
  toDOM(): HTMLElement {
    const el = document.createElement('span');
    el.className = 'cm-valueHint';
    el.textContent = this.text;
    el.setAttribute('aria-hidden', 'true');
    return el;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

/** Lines longer than this are scanned only this far (a minified file has no log values). */
const LINE_MAX = 2000;

/** Hints for one line: [offset after the value, label], in order, one per position. */
export function lineHints(text: string, ctx: Ctx): [number, string][] {
  const line = text.length > LINE_MAX ? text.slice(0, LINE_MAX) : text;
  const out = new Map<number, string>();
  const taken: [number, number][] = [];
  for (const ins of INSPECTORS) {
    if (!ins.hint) continue;
    const re = new RegExp(ins.pattern.source, ins.pattern.flags);
    let m: RegExpExecArray | null;
    while ((m = re.exec(line))) {
      if (!m[0]) {
        re.lastIndex++;
        continue;
      }
      const value = ins.trim ? ins.trim(m[0]) : m[0];
      const from = m.index;
      const to = from + value.length;
      // An earlier inspector already explained this stretch (a date's digits aren't an epoch).
      if (taken.some(([a, b]) => from < b && to > a)) continue;
      let label: string | null = null;
      try {
        label = ins.hint(value, ctx, line.slice(Math.max(0, from - 24), from));
      } catch {
        label = null;
      }
      taken.push([from, to]);
      if (label && !out.has(to)) out.set(to, label);
    }
  }
  return [...out.entries()].sort((a, b) => a[0] - b[0]);
}

export function valueHints(getCtx: () => Ctx): Extension {
  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = this.build(view);
      }
      update(u: ViewUpdate) {
        if (u.docChanged || u.viewportChanged) this.decorations = this.build(u.view);
      }
      build(view: EditorView): DecorationSet {
        const ctx = getCtx();
        const ranges = [];
        const doc = view.state.doc;
        for (const { from, to } of view.visibleRanges) {
          for (let pos = from; pos <= to; ) {
            const line = doc.lineAt(pos);
            for (const [end, label] of lineHints(line.text, ctx)) {
              ranges.push(Decoration.widget({ widget: new HintWidget(label), side: 1 }).range(line.from + end));
            }
            pos = line.to + 1;
          }
        }
        return Decoration.set(ranges, true);
      }
    },
    { decorations: (v) => v.decorations },
  );
  return [
    plugin,
    EditorView.baseTheme({
      '.cm-valueHint': {
        marginLeft: '4px',
        padding: '0 4px',
        borderRadius: '3px',
        fontSize: '0.85em',
        fontStyle: 'italic',
        opacity: '0.75',
        color: 'var(--text-secondary)',
        background: 'var(--bg-item-hover)',
      },
    }),
  ];
}
