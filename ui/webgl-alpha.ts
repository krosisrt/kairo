import type { Plugin } from 'vite';

/**
 * A see-through terminal (theme-kit DESIGN §4b, requirement 4): two one-expression patches to
 * @xterm/addon-webgl 0.19.0, applied at build time. The anchors are the minified module's, so
 * the version is pinned in package.json and the build fails unless each is found exactly once.
 *
 * 1. `RectangleRenderer._updateRectangle` hard-codes alpha 1 and draws a default-background box
 *    behind dim, italic and underlined text: alpha 0 unless the cell is inverse or has a
 *    background colour of its own.
 * 2. The glyph renderer blends alpha with the colour's factors (`blendFunc`), so on a see-through
 *    canvas a half-transparent glyph leaves alpha² behind and the page shows through it twice:
 *    dim text (alpha .5) came out at a fifth of its strength on a light scheme, and every
 *    antialiased edge was thinner (Mac measure, 2026-12-12: 212 for 146 on a 251 ground).
 *    `blendFuncSeparate` keeps the colour factors and accumulates alpha properly.
 */
const WEBGL_FILE = /@xterm[\\/]addon-webgl[\\/]lib[\\/]addon-webgl\.mjs$/;
const WEBGL_PATCHES: { what: string; from: string; to: string }[] = [
  {
    what: 'rectangle alpha',
    from: 'Vn=1,this._addRectangle(',
    to: 'Vn=s&67108864||o&50331648?1:0,this._addRectangle(',
  },
  {
    what: 'alpha blending',
    from: 'r.blendFunc(r.SRC_ALPHA,r.ONE_MINUS_SRC_ALPHA)',
    to: 'r.blendFuncSeparate(r.SRC_ALPHA,r.ONE_MINUS_SRC_ALPHA,r.ONE,r.ONE_MINUS_SRC_ALPHA)',
  },
];
export function patchWebglAlpha(): Plugin {
  let patched = false;
  return {
    name: 'skein:webgl-alpha',
    enforce: 'pre',
    transform(code, id) {
      if (!WEBGL_FILE.test(id.split('?')[0])) return null;
      if (!code.includes('_updateRectangle(t,n,s,o,r,a,l){')) {
        throw new Error(`skein:webgl-alpha: ${id} is not the @xterm/addon-webgl 0.19.0 the patches were written for`);
      }
      let out = code;
      for (const p of WEBGL_PATCHES) {
        const found = out.split(p.from).length - 1;
        if (found !== 1) {
          throw new Error(`skein:webgl-alpha: the ${p.what} anchor was found ${found} times in ${id}; @xterm/addon-webgl must be 0.19.0`);
        }
        out = out.replace(p.from, () => p.to);
      }
      patched = true;
      return { code: out, map: null };
    },
    buildEnd(error) {
      if (!error && this.meta.watchMode === false && !patched && process.env.VITEST === undefined) {
        throw new Error('skein:webgl-alpha: @xterm/addon-webgl was not in the build, so it was not patched');
      }
    },
  };
}
