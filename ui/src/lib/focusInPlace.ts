import type { EditorView } from '@codemirror/view';

/**
 * The editor takes the focus and leaves everything scrolled as it was. WebKit 26 scrolls to the old
 * selection even when told not to (`preventScroll`). CodeMirror puts that right only where the user
 * agent names Safari's version, which a web view inside an app does not. Skein's fix (SKEIN-68), on
 * the element, so that CodeMirror's own calls (a click in the text) go through it too.
 */
export function keepScrollOnFocus(view: EditorView): void {
  const content = view.contentDOM;
  content.focus = (options?: FocusOptions) => {
    const was: [Element, number, number][] = [];
    for (let e: Element | null = content; e; e = e.parentElement) was.push([e, e.scrollLeft, e.scrollTop]);
    HTMLElement.prototype.focus.call(content, options);
    for (const [e, left, top] of was) {
      if (e.scrollLeft !== left) e.scrollLeft = left;
      if (e.scrollTop !== top) e.scrollTop = top;
    }
  };
}
