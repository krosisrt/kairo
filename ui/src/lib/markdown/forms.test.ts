// @vitest-environment jsdom
import { beforeAll, describe, expect, it } from 'vitest';
import css from '../sealed/document.css?raw';
import { sanitizeHtml } from '../sanitize';
import { CODE_CLASSES, coloured, KEEP, keptSize } from './code';
import { fenceLang, loadExtras } from './extras';
import { forms } from './forms';
import { renderPieces } from './pieces';

const html = (s: string) => renderPieces(s).pieces.join('');
const dom = (s: string) => { const d = document.createElement('div'); d.innerHTML = sanitizeHtml(html(s)); return d; };

describe('footnotes', () => {
  it('are numbered as they are met, and listed at the end', () => {
    const d = dom('One[^b], two[^a], one again[^b].\n\n[^a]: First *text*.\n[^b]: Second,\n    with more.\n\n    And a part.\n\n[^c]: Never used.\n\nThe end.');
    expect([...d.querySelectorAll('sup')].map((s) => s.textContent)).toEqual(['1', '2', '1']);
    const items = [...d.querySelectorAll('.md-footnotes li')];
    expect(items.map((i) => i.id)).toEqual(['footnote-1', 'footnote-2']);
    expect(items[0].textContent).toMatch(/Second,\s+with more\.\s+And a part\./);
    expect(items[1].querySelector('em')?.textContent).toBe('text');
    expect(d.lastElementChild?.className).toBe('md-footnotes');
    for (const a of d.querySelectorAll('a')) expect(d.querySelector(`[id="${a.getAttribute('href')!.slice(1)}"]`), a.outerHTML).toBeTruthy();
    expect(items[0].querySelectorAll('a')).toHaveLength(2);
    expect(d.textContent).not.toContain('Never used');
  });

  it('leave a mark without a note as it is', () => {
    expect(html('A[^x] and [^1].')).toBe('<p>A[^x] and [^1].</p>\n');
    expect(html('`a[^1]`\n\n[^1]: x')).toContain('<code>a[^1]</code>');
  });

  it('may refer to each other, and to themselves', () => {
    const d = dom('A[^1].\n\n[^1]: See[^2].\n[^2]: And[^2].');
    expect(d.querySelectorAll('.md-footnotes li')).toHaveLength(2);
  });
});

describe('links between notes', () => {
  const link = (s: string) => { const a = dom(s).querySelector('a'); return a && [a.getAttribute('href'), a.getAttribute('data-wiki'), a.textContent]; };
  it('name a file, a heading, a text', () => {
    expect(link('[[Other note]]')).toEqual(['Other%20note.md', 'Other note.md', 'Other note']);
    expect(link('[[sub/a.txt|see *this*]]')).toEqual(['sub/a.txt', 'sub/a.txt', 'see *this*']);
    expect(link('[[a#Part & two]]')).toEqual(['a.md#part--two', 'a.md', 'a › Part & two']);
    expect(link('[[#Part]]')).toEqual(['#part', null, 'Part']);
  });
  it('are not what only looks like one', () => {
    for (const s of ['`[[a]]`', 'if [[ -f x ]]; then', 'm[[1]]', '![[a.png]]', '[[]]']) expect(link(s), s).toBeNull();
    expect(link('[[1]](https://example.com)')).toEqual(['https://example.com', null, '[1]']);
  });
});

describe('terms', () => {
  it('have their meanings', () => {
    expect(html('Term\n: Meaning with `code`\n')).toBe('<dl>\n<dt>Term</dt>\n<dd>Meaning with <code>code</code></dd>\n</dl>\n');
    const d = dom('A\nB\n: One\n  goes on\n: Two\n\nC\n\n: Three\n\n    ```sh\n    ls\n    ```\n\nAfter it.');
    expect([...d.querySelectorAll('dl > *')].map((e) => e.tagName)).toEqual(['DT', 'DT', 'DD', 'DD', 'DT', 'DD']);
    expect(d.querySelector('dd pre')?.textContent).toBe('ls\n');
    expect(d.lastElementChild?.outerHTML).toBe('<p>After it.</p>');
  });
  it('are not made of other text', () => {
    for (const s of ['# A\n: b', 'a\n:b', 'a | b\n:--|--:\n1 | 2', ': b', 'Note: this\nand that']) expect(html(s), s).not.toContain('<dl>');
  });
  it('take no time over a long text', () => {
    const at = performance.now();
    html('a line of words\n'.repeat(3000) + ': x');
    expect(performance.now() - at).toBeLessThan(1000);
  });
});

describe('formulas', () => {
  beforeAll(() => loadExtras('$x$'));

  it('are MathML that passes the sanitizer', () => {
    const d = dom('With $a_1 + \\frac{b}{2}$ in it.\n\n$$\n\\sum_{i=0}^n i\n$$\n\n```math\nx^2\n```\n\nAnd $`y`$.');
    expect(d.querySelectorAll('math')).toHaveLength(4);
    expect(d.querySelectorAll('.md-math > * math, .md-math > math')).toHaveLength(2);
    expect(d.querySelector('mfrac')?.children).toHaveLength(2);
    expect(d.querySelector('msub')).toBeTruthy();
    expect(d.textContent).not.toMatch(/frac|sum_/); // the TeX is not in the text a second time
  });

  it('leave money, variables and shell text alone', () => {
    for (const s of ['It costs $5 and $10.', '$20 and 30$ more', 'US$5, US$ 6', '$HOME/$USER', '${A}:${B}', '`$a$`', '\\$a$', 'a $ b $ c', '$(a)$(b)']) expect(html(s), s).not.toContain('<math');
  });

  it('show the text of one that is wrong, and can carry nothing', () => {
    expect(html('$\\frac{a$')).toContain('<code>$\\frac{a$</code>');
    expect(dom('$\\href{javascript:alert(1)}{x}$ $\\htmlId{a}{x}$').querySelector('[href], [id], a')).toBeNull();
  });
});

describe('code blocks', () => {
  const blocks = '```js {1}\nconst a = "<b>"; // x\n```\n\n```console\n$ ls "a"\n```\n\n```diff\n- a\n+ b\n```\n\n```zzz\nif x\n```\n\n    indented';
  beforeAll(() => loadExtras(blocks));

  it('have the editor’s colours, and the text they had', () => {
    const d = dom(blocks);
    const code = [...d.querySelectorAll('pre code')];
    expect(code.map((c) => c.textContent)).toEqual(['const a = "<b>"; // x\n', '$ ls "a"\n', '- a\n+ b\n', 'if x\n', 'indented\n']);
    expect(code[0].className).toBe('language-js');
    expect(code[0].querySelector('.hl-keyword')?.textContent).toBe('const');
    expect(code[0].querySelector('.hl-string')?.textContent).toBe('"<b>"');
    expect(code[1].querySelector('.hl-string')).toBeTruthy();
    expect(code[2].querySelectorAll('.hl-deletion, .hl-addition')).toHaveLength(2);
    expect(code[3].children).toHaveLength(0);
  });

  it('know the names fences use', () => {
    expect(['js', 'JSON', 'c++', 'yml', 'sh', 'text', 'constructor', ''].map(fenceLang)).toEqual(['javascript', 'json', 'cpp', 'yaml', 'bash', null, null, null]);
  });

  it('have a colour for every class', () => {
    for (const c of CODE_CLASSES) expect(css, c).toContain(`.md-view .${c} { color: var(--${c}); }`);
  });

  it('are kept, but not every version of a long one that is typed in', () => {
    const long = 'const a = "b"; // c\n'.repeat(1900);
    for (let i = 0; i < 60; i++) coloured(`${long}// ${i}`, 'javascript');
    expect(keptSize()).toBeGreaterThan(KEEP / 2);
    expect(keptSize()).toBeLessThanOrEqual(KEEP);
  });

  it('are asked for once', () => expect(loadExtras(blocks)).toBeNull());
});

describe('a long document', () => {
  it('is not looked through again at every paragraph', () => {
    const starts = forms.extensions!.flatMap((e) => ('level' in e && e.level === 'block' && e.start ? [e.start] : []));
    expect(starts).toHaveLength(2);
    const at = (src: string) => starts.map((s) => s.call({ lexer: null! }, src)).filter((i) => i !== undefined);
    expect(at('text\n$$\nx\n$$\n')).toEqual([5]);
    expect(at('text\n[^1]: note\n')).toEqual([5]);
    expect(at('text\n\n$$\nx\n$$\n\n[^1]: note\n')).toEqual([]);
  });

  it('takes no time that grows with the square of its length', () => {
    const before = performance.now();
    html('a few words\n\n'.repeat(80_000));
    expect(performance.now() - before).toBeLessThan(5000);
  }, 120_000);

  it.each([
    ['a note and a line of spaces', `[^1]: a\n\n${' '.repeat(150_000)}\nend`],
    ['a meaning and a line of spaces', `a\n: b\n\n${' '.repeat(150_000)}\nend`],
    ['a meaning and a last line that does not end', `a\n: b\n\n${'x'.repeat(150_000)}`],
  ])('is not held up by %s', (_, source) => {
    const before = performance.now();
    html(source);
    expect(performance.now() - before).toBeLessThan(2000);
  }, 300_000);

  it('is not held up by a line of ~ while its code blocks are looked for', () => {
    const before = performance.now();
    loadExtras(`${'~'.repeat(150_000)}\``);
    expect(performance.now() - before).toBeLessThan(2000);
  }, 300_000);

  it('has its forms wherever they stand', () => {
    const d = dom('text\n$$\nx\n$$\nmore [[a]] and ![[b]], x[^1], [[[c]] [y] [^1]\n  \nlast\n[^1]: note');
    expect(d.querySelectorAll('.md-math')).toHaveLength(1);
    expect([...d.querySelectorAll('[data-wiki]')].map((a) => a.textContent)).toEqual(['a', 'c']);
    expect([...d.querySelectorAll('sup')].map((x) => x.textContent)).toEqual(['1', '1']);
    expect(d.querySelectorAll('.md-footnotes li')).toHaveLength(1);
  });
});
