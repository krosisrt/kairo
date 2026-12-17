import { describe, expect, it } from 'vitest';
import { injectDiagramSvgs, naturalWidth } from './mdDiagrams';

describe('naturalWidth', () => {
  it('reads the viewBox width', () => {
    expect(naturalWidth('<svg viewBox="0 0 650.5 300" width="100%"><g/></svg>')).toBe(651);
    expect(naturalWidth('<svg viewBox="-8 -8 420,200"></svg>')).toBe(420);
  });
  it('falls back to the width attribute', () => {
    expect(naturalWidth('<svg width="312px" height="80px"></svg>')).toBe(312);
  });
  it('is null when the SVG gives no size', () => {
    expect(naturalWidth('<svg width="100%"></svg>')).toBeNull();
  });
});

describe('injectDiagramSvgs', () => {
  const ph = '<div class="md-diagram" data-diagram="0"></div>';
  const svg = '<svg viewBox="0 0 500 100"></svg>';
  it('carries the natural width and, when asked, a zoom button', () => {
    const out = injectDiagramSvgs(ph, [svg], { zoomable: true });
    expect(out).toContain('style="--dw: 500px"');
    expect(out).toContain('class="md-diagram-zoom"');
  });
  it('keeps the block index, for exporting the block from its source', () => {
    expect(injectDiagramSvgs('<p>x</p>' + ph.replace('"0"', '"3"'), [null, null, null, svg])).toContain('data-block="3"');
  });
  it('adds no zoom button by default (Marp slides)', () => {
    expect(injectDiagramSvgs(ph, [svg])).not.toContain('md-diagram-zoom');
  });
});
