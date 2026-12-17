// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { prepareSvg, canvasSize } from './diagramPng';
import { withInitDirective } from './mermaid';

describe('prepareSvg', () => {
  it("gives Mermaid's width=100% root a pixel size from its viewBox", () => {
    const { markup, width, height } = prepareSvg(
      '<svg id="m1" width="100%" xmlns="http://www.w3.org/2000/svg" style="max-width: 225px;" viewBox="0 0 225.5 70"><g></g></svg>',
    );
    expect([width, height]).toEqual([225.5, 70]);
    expect(markup).toContain('width="225.5"');
    expect(markup).toContain('height="70"');
  });

  it('falls back to width/height (PlantUML writes px), and declares the SVG namespace', () => {
    const { markup, width, height } = prepareSvg('<svg width="300px" height="120px"><text>a</text></svg>');
    expect([width, height]).toEqual([300, 120]);
    expect(markup).toContain('xmlns="http://www.w3.org/2000/svg"');
  });

  it('refuses markup without a diagram or a size', () => {
    expect(() => prepareSvg('<p>no</p>')).toThrow();
    expect(() => prepareSvg('<svg></svg>')).toThrow();
  });
});

describe('canvasSize', () => {
  it('scales up', () => {
    expect(canvasSize(200, 100, 2)).toEqual({ w: 400, h: 200 });
  });
  it("stays within WebKit's canvas area", () => {
    const { w, h } = canvasSize(6000, 4000, 2);
    expect(w * h).toBeLessThanOrEqual(16_777_216);
    expect(w / h).toBeCloseTo(1.5, 2);
  });
});

describe('withInitDirective', () => {
  const cfg = { htmlLabels: false };
  it('goes first in plain source', () => {
    expect(withInitDirective('flowchart LR\n A --> B', cfg)).toBe('%%{init: {"htmlLabels":false}}%%\nflowchart LR\n A --> B');
  });
  it('goes after front matter, which must stay first', () => {
    const src = '---\nconfig:\n  theme: base\n---\nflowchart LR\n A --> B';
    expect(withInitDirective(src, cfg)).toBe('---\nconfig:\n  theme: base\n---\n%%{init: {"htmlLabels":false}}%%\nflowchart LR\n A --> B');
  });
  it('on its own line after front matter that ends the text', () => {
    expect(withInitDirective('---\ntitle: x\n---', cfg)).toBe('---\ntitle: x\n---\n%%{init: {"htmlLabels":false}}%%\n');
  });
});
