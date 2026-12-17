/**
 * Paths in stack traces and compiler messages, as links: underlined while ⌘
 * is held, followed on ⌘-click (the backend's `resolve_path_hint` works out
 * which file a path means). Active in every document, not only logs — a
 * traceback pasted into a note counts too.
 */
import { RangeSetBuilder } from '@codemirror/state';
import { Decoration, ViewPlugin, type DecorationSet, type EditorView, type ViewUpdate } from '@codemirror/view';

export interface TraceLink {
  /** Where it is in the text given. */
  from: number;
  to: number;
  /** The path as written (or, for Java, the package path of the file). */
  hint: string;
  /** From 1. */
  line: number;
  /** From 1, when given. */
  col?: number;
}

type Groups = Record<string, string | undefined>;

interface Pattern {
  re: RegExp;
  /** The group the link starts at; it ends where the match does. */
  start: string;
  hint: (g: Groups) => string;
}

/** `com.acme.Foo$Inner.run` and `Foo.java` → `com/acme/Foo.java`. */
function javaPath(qualified: string, file: string): string {
  const pkg = qualified.split('.').slice(0, -2);
  return [...pkg, file].join('/');
}

const PATTERNS: Pattern[] = [
  // Python: File "/app/main.py", line 12, in run
  { re: /File "(?<path>[^"]+)", line (?<line>\d+)/dg, start: 'path', hint: (g) => g.path! },
  // Java / Kotlin: at com.acme.Foo.run(Foo.java:12)
  {
    re: /\bat (?<qual>[\w$.]+)\((?<file>[\w$-]+\.(?:java|kt|kts|scala|groovy)):(?<line>\d+)\)/dg,
    start: 'file',
    hint: (g) => javaPath(g.qual!, g.file!),
  },
  // tsc: src/app.ts(12,5)
  {
    re: /(?<![\w/.~-])(?<path>(?:[\w.~@+-]+\/)*[\w.~+-]*\w\.[A-Za-z]\w*)\((?<line>\d+),(?<col>\d+)\)/dg,
    start: 'path',
    hint: (g) => g.path!,
  },
  // Everything else: path:line[:col] — Node (`at f (/x.js:1:2)`), Rust
  // (`--> src/main.rs:4:9`), Go (`/x/y.go:12 +0x1d`), linters (`a.py:3:1: E501`).
  // A path needs an extension, and mustn't sit inside a URL. `@` is for folders
  // (node_modules/@scope), not names: `user@host.com:22` isn't a file.
  {
    re: /(?<![\w/.~:\\@-])(?<path>(?:file:\/\/)?(?:~?\/)?(?:[\w.~@+-]+\/)*[\w.~+-]*\w\.[A-Za-z]\w*):(?<line>\d+)(?::(?<col>\d+))?/dg,
    start: 'path',
    hint: (g) => g.path!,
  },
];

/** Lines longer than this are only searched this far (a minified file has no traces). */
const LINE_SCAN_MAX = 4000;

/** The links in one line of text, in order, none overlapping. */
export function findTraceLinks(text: string): TraceLink[] {
  const line = text.length > LINE_SCAN_MAX ? text.slice(0, LINE_SCAN_MAX) : text;
  const found: TraceLink[] = [];
  for (const p of PATTERNS) {
    p.re.lastIndex = 0;
    for (let m = p.re.exec(line); m; m = p.re.exec(line)) {
      const g = (m.groups ?? {}) as Groups;
      const from = m.indices?.groups?.[p.start]?.[0] ?? m.index;
      const to = m.index + m[0].length;
      if (found.some((f) => from < f.to && to > f.from)) continue;
      found.push({ from, to, hint: p.hint(g), line: Number(g.line), col: g.col ? Number(g.col) : undefined });
    }
  }
  return found.sort((a, b) => a.from - b.from);
}

const linkMark = (link: TraceLink) => Decoration.mark({ class: 'cm-traceLink', link });

/** Marks the links on the lines in view (dashed underline while ⌘ is held; see CodeEditor). */
export const traceLinks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = this.build(view);
    }

    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged) this.decorations = this.build(u.view);
    }

    build(view: EditorView): DecorationSet {
      const b = new RangeSetBuilder<Decoration>();
      const doc = view.state.doc;
      for (const { from, to } of view.visibleRanges) {
        for (let pos = from; pos <= to; ) {
          const line = doc.lineAt(pos);
          for (const l of findTraceLinks(line.text)) {
            b.add(line.from + l.from, line.from + l.to, linkMark(l));
          }
          pos = line.to + 1;
        }
      }
      return b.finish();
    }
  },
  { decorations: (p) => p.decorations },
);

/** The link at a document position, if there is one. */
export function traceLinkAt(view: EditorView, pos: number): TraceLink | null {
  let found: TraceLink | null = null;
  view.plugin(traceLinks)?.decorations.between(pos, pos, (from, to, deco) => {
    if (from <= pos && pos <= to) {
      found = deco.spec.link as TraceLink;
      return false;
    }
  });
  return found;
}
