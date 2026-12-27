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
    expect([line('not-one'), line('no-heading'), line('x')]).toEqual([0, 0, 0]);
  });
});
