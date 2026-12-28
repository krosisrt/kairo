// @vitest-environment jsdom
import { expect, it } from 'vitest';
import { sqlEditor, type Options } from './sqlEditor';

const options = (font: number): Options => ({
  hint: '',
  size: { font, line: 21 },
  mod: 'Ctrl+',
  onrun() {},
  onstop() {},
  onsave() {},
  onedit() {},
  onchange() {},
  offer: () => null,
  onloaded() {},
  names: async () => ({ items: [], more: false }),
});
const styles = () => [...document.querySelectorAll('style')].map((s) => s.textContent).join('') + [...document.adoptedStyleSheets].flatMap((s) => [...s.cssRules].map((r) => r.cssText)).join('');

it('an editor opened again puts nothing more on the page', () => {
  const open = (font: number) => sqlEditor(document.body, options(font)).destroy();
  open(13);
  const once = styles().length;
  expect(once).toBeGreaterThan(0);
  for (let i = 0; i < 5; i++) open(13);
  expect(styles().length).toBe(once);
  open(14);
  expect(styles().length).toBeGreaterThan(once);
});
