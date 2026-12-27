// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import { marked, renderPieces, track, withoutFrontMatter } from './pieces';
import { Kept, byPiece, inSlices } from './slices';
import { PieceView } from '../sealed/pieceView';

const para = (n: number) => `Words of paragraph ${n}, with **bold**, \`code\` and [a link][ref]. `.repeat(12);
const long = Array.from({ length: 60 }, (_, i) => `## Part ${i}\n\n${para(i)}\n\n- one\n- two\n\n| a | b |\n|---|---|\n| ${i} | x |\n`).join('\n') + '\n\n[ref]: other.md\n';

describe('renderPieces', () => {
  it('is the document’s HTML, cut', () => {
    const { pieces } = renderPieces(long);
    expect(pieces.length).toBeGreaterThan(4);
    expect(pieces.join('')).toBe(marked(long));
    expect(pieces[3]).toContain('href="other.md"'); // defined at the very end
  });

  it('leaves a short one whole', () => expect(renderPieces('# A\n\nb\n\n## C\n').pieces).toHaveLength(1));

  it('never cuts inside raw HTML that is still open', () => {
    const { pieces } = renderPieces(`# A\n\n<details>\n<summary>More</summary>\n\n${long}\n\n</details>\n\n${long}`);
    expect(pieces[0]).toContain('</details>');
    expect(pieces.length).toBeGreaterThan(4);
  });

  it('cuts long texts without headings too, and never between loose texts', () => {
    const flat = Array.from({ length: 80 }, (_, i) => para(i)).join('\n\n');
    expect(renderPieces(flat).pieces.length).toBeGreaterThan(2);
    expect(renderPieces(flat).pieces.join('')).toBe(marked(flat));
  });

  it('changes one piece for one edit', () => {
    const a = renderPieces(long).pieces;
    const b = renderPieces(long.replace('Words of paragraph 30,', 'Other words of 30,')).pieces;
    expect(b).toHaveLength(a.length);
    expect(b.filter((p, i) => p !== a[i])).toHaveLength(1);
  });

  it('lists the shell blocks', () => expect(renderPieces('```sh\nls\n```\n\n```js\nx\n```').shell).toEqual([{ lang: 'sh', text: 'ls' }]));

  it('leaves front matter out, and only that', () => {
    const html = (s: string) => renderPieces(s).pieces.join('');
    for (const s of ['---\ntitle: x\ntags: [a]\n---\n\n# A\n', '\uFEFF---\r\n# a comment\r\ntitle: x\r\n---\r\n# A\r\n', '---\nlist:\n  - a\n\nb: 1\n...\n# A\n', '\uFEFF# A\n']) expect(html(s), s).toBe('<h1>A</h1>\n');
    expect(html('---\ntitle: x\n---')).toBe('');
    for (const s of ['---\n\nA rule, and text\n\n---\n', '---\nhttps://example.com\n---\n', 'x\n\n---\na: 1\n---\n', '---\na: never closed\n']) expect(withoutFrontMatter(s)).toBe(s);
  });

  it('gives each diagram its place, wherever its block stands', () => {
    const place = (n: number) => `<div class="md-diagram" data-diagram="${n}"></div>`;
    const { pieces, blocks } = renderPieces('1. a\n\n   ```mermaid\n   graph TD\n     A --> B\n   ```\n\n2. b\n\n> ```puml title="x"\n> A -> B\n> ```\n\n~~~Mermaid\npie\n~~~\n*after*');
    const html = pieces.join('');
    expect(blocks).toEqual([{ lang: 'mermaid', code: 'graph TD\n  A --> B' }, { lang: 'plantuml', code: 'A -> B' }, { lang: 'mermaid', code: 'pie' }]);
    for (let i = 0; i < 3; i++) expect(html).toContain(place(i));
    expect(html.match(/<ol/g)).toHaveLength(1);
    expect(html).toContain('<em>after</em>');
  });

  it('does not draw a diagram that is only quoted', () => {
    const { pieces, blocks } = renderPieces('````md\n```mermaid\ngraph TD\n```\n````\n');
    expect(blocks).toEqual([]);
    expect(pieces.join('')).toContain('```mermaid\ngraph TD\n```');
  });

  it('follows tags', () => {
    const left = (html: string) => { const open: string[] = []; track(html, open); return open; };
    expect(left('<div><img src="a>b"><br/><p>x</p>')).toEqual(['div']);
    expect(left('<svg><path d="M0"/><g></g></svg>')).toEqual([]);
    expect(left('<!-- <div> -->')).toEqual([]);
    expect(left('<!-- never closed')).toEqual(['!']);
  });
});

describe('slices', () => {
  it('does a short document at once, a long one with parts', async () => {
    const whole = vi.fn();
    inSlices(['a', 'b'], (s) => s + s, whole);
    expect(whole).toHaveBeenCalledWith(['aa', 'bb']);

    const part = vi.fn();
    const busy = (s: string) => { const end = performance.now() + 9; while (performance.now() < end); return s; };
    await new Promise<void>((done) => { inSlices(['a', 'b', 'c'], busy, (out) => { expect(out).toEqual(['a', 'b', 'c']); done(); }, part); });
    expect(part.mock.calls.map(([x]) => x)).toEqual([['a'], ['a', 'b']]);
  });

  it('stops', async () => {
    const whole = vi.fn();
    const busy = (s: string) => { const end = performance.now() + 9; while (performance.now() < end); return s; };
    inSlices(['a', 'b'], busy, whole).stop();
    await new Promise((r) => setTimeout(r, 30));
    expect(whole).not.toHaveBeenCalled();
  });

  it('works out again only what changed', () => {
    const kept = new Kept();
    const f = vi.fn((s: string) => s.toUpperCase());
    const round = (list: string[]) => { const r = list.map((s) => kept.get(s, () => f(s))); kept.turn(); return r; };
    expect(round(['a', 'b'])).toEqual(['A', 'B']);
    expect(round(['a', 'c'])).toEqual(['A', 'C']);
    expect(f).toHaveBeenCalledTimes(3);
    round(['b']);
    expect(f).toHaveBeenCalledTimes(4); // forgotten a round ago
  });

  it('hands ranges out to their pieces', () => {
    expect(byPiece([5, 0, 5], [{ start: 1, end: 2 }, { start: 4, end: 7 }, { start: 9, end: 10 }]))
      .toEqual([[{ start: 1, end: 2 }, { start: 4, end: 5 }], [], [{ start: 0, end: 2 }, { start: 4, end: 5 }]]);
  });
});

describe('PieceView', () => {
  const setUp = () => {
    const el = document.createElement('div');
    const changed = vi.fn();
    return { el, changed, view: new PieceView(el, changed) };
  };

  it('shows the pieces, and touches only what changed', async () => {
    const { el, view, changed } = setUp();
    view.set(['<h1>a</h1>text', '', '<p>b</p>', '<p>c</p>']);
    // Several slices on a slow machine: the last one says so.
    await vi.waitFor(() => expect(changed).toHaveBeenLastCalledWith(true), { timeout: 5000 });
    expect(el.innerHTML).toBe('<h1>a</h1>text<p>b</p><p>c</p>');
    const [a, , , c] = el.childNodes;
    for (const next of [['<h1>a</h1>text', '', '<p>B</p>', '<p>c</p>'], ['<h1>a</h1>text', '<p>c</p>'], ['<h1>a</h1>text', '<p>x</p>', '<p>y</p>', '<p>z</p>', '<p>c</p>'], ['<h1>a</h1>text', '<p>x</p>', '', '<p>c</p>']]) {
      view.set(next);
      await vi.waitFor(() => expect(el.innerHTML).toBe(next.join('')), { timeout: 5000 });
      expect(el.firstChild).toBe(a);
      expect(el.lastChild).toBe(c);
    }
    view.set([]);
    expect(el.childNodes).toHaveLength(0);
  });

  it('ends at the last thing asked for', async () => {
    const { el, view } = setUp();
    const many = (s: string) => Array.from({ length: 300 }, (_, i) => `<p>${s}${i}</p>`.repeat(20));
    view.set(many('a'));
    view.set(many('b'));
    await vi.waitFor(() => expect(el.innerHTML).toBe(many('b').join('')), { timeout: 5000 });
  });
});
