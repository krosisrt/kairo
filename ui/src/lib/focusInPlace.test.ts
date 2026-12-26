// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest';
import { EditorView } from '@codemirror/view';
import { keepScrollOnFocus } from './focusInPlace';

afterEach(() => vi.restoreAllMocks());

it('the editor stays where it was scrolled when it takes the focus', () => {
  const view = new EditorView({ parent: document.body, doc: 'one\ntwo' });
  const real = HTMLElement.prototype.focus;
  // As WebKit 26: the old selection comes into view, whatever was asked.
  vi.spyOn(HTMLElement.prototype, 'focus').mockImplementation(function (this: HTMLElement, o?: FocusOptions) {
    real.call(this, o);
    view.scrollDOM.scrollTop = 0;
  });
  view.scrollDOM.scrollTop = 700;
  view.contentDOM.focus({ preventScroll: true });
  expect(view.scrollDOM.scrollTop).toBe(0); // the fault, without the fix

  view.contentDOM.blur();
  keepScrollOnFocus(view);
  view.scrollDOM.scrollTop = 700;
  view.focus();
  expect(view.scrollDOM.scrollTop).toBe(700);
  expect(view.hasFocus).toBe(true);
  view.destroy();
});
