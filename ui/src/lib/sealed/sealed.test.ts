import { describe, expect, it } from 'vitest';
import { FRAME_PAGE, FRAME_POLICY, FRAME_SANDBOX, wholeUrls } from './frame';
import conf from '../../../../src-tauri/tauri.conf.json';

const sources = import.meta.glob(['/src/**/*.svelte', '/src/**/*.ts', '!/src/**/*.test.ts'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
/** Ways to turn text into live markup. */
const MARKUP = /\{@html|\.(?:inner|outer)HTML\s*=[^=]|insertAdjacentHTML|createContextualFragment|setHTMLUnsafe|document\.write|\.srcdoc\s*=/g;

describe('nothing from a document reaches the app’s page (PLAN 2.2)', () => {
  it('markup is made only in the sealed frame', () => {
    const found = Object.entries(sources).flatMap(([file, text]) => [...text.matchAll(MARKUP)].map((m) => `${file.replace('/src/', '')} ${m[0].trim()}`));
    expect(Object.keys(sources).length).toBeGreaterThan(100);
    expect(found.sort()).toEqual([
      // The deck's shadow root, whose host is made in the frame's document.
      'components/MainPanel.svelte .innerHTML =',
      'lib/sealed/Sealed.svelte .innerHTML =',
      'lib/sealed/Sealed.svelte .srcdoc =',
      'lib/sealed/pieceView.ts .innerHTML =',
    ].sort());
  });

  it('the frame runs no script, and its policy comes before anything else', () => {
    expect(FRAME_POLICY).toContain("script-src 'none'");
    expect(FRAME_PAGE).toMatch(/^<!doctype html><html><head><meta http-equiv="Content-Security-Policy" content="script-src 'none'; [^"]*"><\/head><body><\/body><\/html>$/);
    expect(FRAME_SANDBOX.split(' ').sort()).toEqual(['allow-same-origin', 'allow-scripts']);
  });

  it('the app’s pages have no WebAssembly and no eval: only the drawing window does', () => {
    for (const csp of [conf.app.security.csp, conf.app.security.devCsp]) {
      expect(csp).toContain("script-src 'self';");
      expect(csp).not.toMatch(/unsafe-eval/);
    }
  });

  it('makes addresses in rules whole', () => {
    expect(wholeUrls('a { src: url("./f.woff2"); b: url(data:x); c: url(#d) }', 'tauri://localhost/assets/x.css'))
      .toBe('a { src: url("tauri://localhost/assets/f.woff2"); b: url(data:x); c: url(#d) }');
  });
});
