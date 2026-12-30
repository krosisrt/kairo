import { describe, expect, it } from 'vitest';
import { headingAt, headingLine, resolveLink } from './links';

describe('resolveLink', () => {
  it('takes a stray % as it stands', () => {
    expect(resolveLink('100%.png', '/notes/a.md')).toEqual({ kind: 'file', path: '/notes/100%.png' });
    expect(resolveLink('#50%', '/notes/a.md')).toEqual({ kind: 'anchor', id: '50%' });
    expect(resolveLink('a%20b.md', '/notes/a.md')).toEqual({ kind: 'file', path: '/notes/a b.md' });
  });
});

describe('headingAt', () => {
  const texts = ['Kairo', 'A & B', 'some_name', 'Größe?', 'Same', 'Same', 'What’s next'];
  it('finds a heading by its text, as on GitHub', () => {
    const at = (id: string) => headingAt(texts, id);
    expect(['kairo', 'a--b', 'some_name', 'größe', 'same', 'same-1', 'whats-next'].map(at)).toEqual([0, 1, 2, 3, 4, 5, 6]);
    expect(at('A-B')).toBe(1); // written by hand
    expect(at('none')).toBe(-1);
  });
});

describe('links into another file', () => {
  it('say which heading', () => {
    expect(resolveLink('../b.md#a%20b', '/n/x/a.md')).toEqual({ kind: 'file', path: '/n/b.md', heading: 'a b' });
    expect(resolveLink('b.md#', '/n/a.md')).toEqual({ kind: 'file', path: '/n/b.md' });
  });

  it('find its line', () => {
    const doc = '---\ntitle: x\n# no: heading\n---\n# A & B\n\n```sh\n# not one\n```\n## `code` and [a link](x.md) ##\n\nUnder\n-----\n\n## _Same_\n## Same\n## some_name\n';
    const line = (id: string) => headingLine(doc, id);
    expect([line('a--b'), line('code-and-a-link'), line('under'), line('same'), line('same-1'), line('some_name')]).toEqual([5, 10, 12, 15, 16, 17]);
    // A megabyte of what the patterns are slow at, in one line and in the one above a rule.
    const slow = `# ${'<'.repeat(500_000)}\n${'[['.repeat(250_000)}\n---\n# ${'a '.repeat(250_000)}\n${' '.repeat(500_000)}\n# After\n`;
    const began = performance.now();
    expect(headingLine(slow, 'after')).toBe(6);
    expect(performance.now() - began).toBeLessThan(1000);
    expect([line('not-one'), line('no-heading'), line('x')]).toEqual([0, 0, 0]);
  });

  it('find it soon among megabytes of headings made to be slow', () => {
    const many = (one: string) => `${`${one}\n`.repeat(16_000)}# After ##\n`;
    for (const one of [`# ${' '.repeat(495)}a a`, `# a${' '.repeat(490)}a`, `# ${'<'.repeat(490)}`, `# ${'['.repeat(490)}`, `# ${'_a'.repeat(245)}`]) {
      const began = performance.now();
      expect(headingLine(many(one), 'after')).toBe(16_001);
      expect(performance.now() - began).toBeLessThan(2000);
    }
  });
});
