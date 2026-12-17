// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { prefixSvgIds } from './svgIds';

describe('prefixSvgIds', () => {
  it('renames ids and every reference to them', () => {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" id="mermaid-1">
      <style>#mermaid-1 .edge{stroke:red} #mermaid-10{fill:blue} .x{fill:url(#grad)}</style>
      <defs><marker id="arrow"/><linearGradient id="grad"/></defs>
      <path marker-end="url(#arrow)" style="fill: url('#grad')"/>
      <use xlink:href="#arrow"/><use href="#arrow"/><use href="#elsewhere"/>
    </svg>`;
    const out = prefixSvgIds(svg, 'm-');
    expect(out).toContain('id="m-mermaid-1"');
    expect(out).toContain('#m-mermaid-1 .edge');
    // Not a reference to mermaid-1: no such id here, so left alone.
    expect(out).toContain('#mermaid-10{');
    expect(out).toContain('url(#m-grad)');
    expect(out).toContain('marker-end="url(#m-arrow)"');
    expect(out).toContain(`url('#m-grad')`);
    expect(out).toContain('xlink:href="#m-arrow"');
    expect(out).toContain('href="#m-arrow"');
    expect(out).toContain('href="#elsewhere"');
    expect(out).not.toMatch(/id="(arrow|grad)"/);
  });

  it('leaves an SVG without ids, or one that does not parse, alone', () => {
    expect(prefixSvgIds('<svg><rect/></svg>', 'p-')).toBe('<svg><rect/></svg>');
    expect(prefixSvgIds('<svg id="a"><unclosed></svg>', 'p-')).toBe('<svg id="a"><unclosed></svg>');
  });
});
