import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import * as icons from './icons';

const svg = (Icon: icons.Icon, props: icons.IconProps = {}) => render(Icon, { props }).body;

describe('icons', () => {
  it('draws every one, under its own name', () => {
    expect(Object.keys(icons).length).toBeGreaterThan(60);
    for (const [name, Icon] of Object.entries(icons)) expect(svg(Icon), name).toMatch(/<svg[^>]*lucide-icon lucide lucide-[a-z0-9-]+[\s\S]*<(path|circle|rect|line)/);
  });

  it('takes a size, a class and the like', () => {
    const out = svg(icons.Eye, { size: 13, class: 'mine', strokeWidth: 1.5, 'aria-label': 'Preview' });
    for (const s of ['width="13"', 'height="13"', 'stroke-width="1.5"', 'aria-label="Preview"', 'lucide-eye mine']) expect(out).toContain(s);
  });

  it('reads its props when it draws, not when it is made', () => {
    let size = 10;
    const props = { get size() { return size; } };
    size = 20;
    expect(svg(icons.X, props)).toContain('width="20"');
  });
});
