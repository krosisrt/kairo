import { describe, expect, it } from 'vitest';
import { checkGuide } from './check';
import { withGenerated } from './generated';
import { isShown, scanGuide } from './scan';

const raw = (files: Record<string, string>, root: string) => Object.fromEntries(Object.entries(files).map(([k, v]) => [k.slice(k.indexOf(root) + root.length), v]));
const files = raw(import.meta.glob<string>('../../../../guide/**/*.md', { query: '?raw', import: 'default', eager: true }), '/guide/');
/** The icons Kairo's interface draws: Lucide's that a file of the app names, and theme-kit's Menu button (Linux). */
const sources = import.meta.glob<string>(['../../**/*.{ts,svelte}', '!../../**/*.test.ts'], { query: '?raw', import: 'default', eager: true });
const used = new Set(['menu', ...Object.values(sources).flatMap((s) => [...s.matchAll(/lucide\/dist\/esm\/icons\/([a-z0-9-]+)\.mjs|\bicon\('([a-z0-9-]+)', \[/g)].map((m) => m[1] ?? m[2]))]);
/** Not in the public repo: there is nothing to compare with there. */
const ledgers = raw(import.meta.glob<string>('../../../../docs/help-guide/ledgers/**/*.md', { query: '?raw', import: 'default', eager: true }), '/ledgers/');

const said = (list: { page: string; line: number; text: string }[]) => list.map((p) => `${p.page}:${p.line} ${p.text}`);

describe('the guide', () => {
  const guide = scanGuide(files);

  it('has its pages, and no fault in any', () => {
    expect(guide.pages.map((p) => p.path)).toContain('00-INDEX.md');
    expect(guide.topics.has('guide.index')).toBe(true);
    expect(used.size).toBeGreaterThan(60);
    expect(said(checkGuide(guide, used))).toEqual([]);
  });

  it('links every page from the index', () => {
    const index = files['00-INDEX.md'];
    for (const p of guide.pages.slice(1)) expect(index, p.path).toContain(`](${p.path})`);
  });

  it('has its generated parts as the code has them (node ui/scripts/guide.mjs)', () => {
    for (const [path, text] of Object.entries(files)) if (isShown(path)) expect(withGenerated(text), path).toBe(text);
    expect(files['appendices/01-shortcuts.md']).toContain('| New document | <kbd>⌘N</kbd> | <kbd>Ctrl+N</kbd> |');
  });

  it.skipIf(!Object.keys(ledgers).length)('has a ledger for every chapter', () => {
    for (const p of guide.pages) if (/^(0[1-9]|[12]\d)-/.test(p.path)) expect(Object.keys(ledgers), p.path).toContain(p.path);
  });
});

/** A page with `body` under its first heading, and what is wrong with it. */
const page = (body: string, top = '') => `---\ntitle: "T"\ndescription: "d"\norder: 21\nreviewed: 1.9.0 80711460\n${top}---\n\n<!-- topic: t.one -->\n# T\n\n${body}\n`;
const faults = (body: string) => checkGuide(scanGuide({ '21-t.md': page(body), '22-u.md': page('x').replace('21', '22').replace('t.one', 'u.one') }), new Set(['plus'])).map((p) => p.text);

describe('the scanner', () => {
  it('cuts a page at its headings, the marked ones inside others too', () => {
    const { pages, topics, problems } = scanGuide({
      '21-t.md': page('a\n\n<!-- topic: t.two os=linux -->\n## Two **bold**\n\nb\n\n<!-- topic: t.in -->\n### In\n\nc\n\n## Three\n\nd\n\n```sh\n# no heading\n<!-- topic: no -->\n```'),
    });
    expect(problems).toEqual([]);
    const text = (id: string) => { const s = topics.get(id)!; return pages[0].text.split('\n').slice(s.start, s.end).join('\n').trim(); };
    expect([...topics.keys()]).toEqual(['t.one', 't.two', 't.in']);
    expect(topics.get('t.two')).toMatchObject({ title: 'Two bold', level: 2, os: 'linux', page: '21-t.md' });
    expect(text('t.two')).toBe('## Two **bold**\n\nb\n\n<!-- topic: t.in -->\n### In\n\nc');
    expect(text('t.in')).toBe('### In\n\nc');
    expect(text('t.one').endsWith('```')).toBe(true);
  });

  it('puts the appendices last and leaves the style guide out', () => {
    const p = scanGuide({ 'appendices/01-a.md': '', '99-style-guide.md': '', '20-b.md': '', '00-INDEX.md': '' }).pages.map((x) => x.path);
    expect(p).toEqual(['00-INDEX.md', '20-b.md', 'appendices/01-a.md']);
  });

  it.each([
    ['<!-- topic: t.one -->\n## Again', 'the topic t.one is in 21-t.md already'],
    ['<!-- topic: t.two -->\n\n## Two', 'no heading under the topic t.two'],
    ['<!-- topic: Two -->\n## Two', 'not a topic: <!-- topic: Two -->'],
    ['<!-- topic: t.two os=windows -->\n## Two', 'not a topic: <!-- topic: t.two os=windows -->'],
    ['# Another', '2 headings of level 1, not one'],
  ])('says what is wrong: %s', (body, want) => expect(faults(body)).toContain(want));

  it('wants the lines at the top', () => {
    const of = (text: string) => scanGuide({ '21-t.md': text }).problems.map((p) => p.text);
    expect(of(page('').replace('reviewed: 1.9.0 80711460', 'reviewed: soon'))).toEqual(['reviewed is not a version and a commit of 8 characters']);
    expect(of(page('').replace('description: "d"\n', ''))).toEqual(['no description in the frontmatter']);
    expect(of(page('').replace('# T', '# Other'))).toEqual(['the title is not the first heading, word for word']);
  });
});

describe('the checks', () => {
  it('pass a page that keeps the rules', () => {
    expect(faults([
      '<kbd data-key="split">⌘\\\\</kbd>, <kbd data-key="terminalFind" data-in="terminal">⌘F</kbd> and <kbd>Esc</kbd>',
      '<i data-icon="plus"></i> **Add** [u](22-u.md#u.one), [u](22-u.md)',
      'and <i data-icon="plus"></i>', '**Add**',
      '`ssh anna@web1.example.com`, 192.0.2.7, `<name>` and `[a](b.md)`',
      '', '```sh', 'ping 203.0.113.9  # <b>', '```',
    ].join('\n'))).toEqual([]);
  });

  it.each([
    ['[x](23-gone.md)', 'no such page: 23-gone.md'],
    ['[x](22-u.md#t.one)', 'no such topic there: 22-u.md#t.one'],
    ['[x](https://example.com)', 'a link names a page of the guide in full: https://example.com'],
    ['[x](#t.one)', 'a link names a page of the guide in full: #t.one'],
    ['![x](22-u.md)', 'a picture: the guide has none'],
    ['<kbd data-key="split">⌘\\</kbd>', 'a <kbd> does not close: write a backslash twice'],
    ['<kbd data-key="split">⌘D</kbd>', 'split is ⌘\\, not ⌘D'],
    ['<kbd data-key="nothing">⌘D</kbd>', 'no such shortcut: <kbd data-key="nothing">'],
    ['<kbd data-key="find" data-in="terminal">⌘F</kbd>', 'find has no key in a terminal'],
    ['<kbd>⌘T</kbd>', '⌘T can be changed: name it with data-key'],
    ['<i data-icon="rocket"></i> **Go**', 'Kairo does not use the icon rocket'],
    ['<i data-icon="plus"></i> and so on', 'the icon plus stands without its label'],
    ['<i data-icon="plus"></i> **+** below', 'the label only draws the icon plus again: leave the icon out'],
    ['<b>x</b>', 'no HTML but <kbd> and <i>: <b>'],
    ['`10.0.0.1`', 'not an address for examples: 10.0.0.1'],
    ['web1.internal', 'not a host for examples: web1.internal'],
    ['```\nx\n```', 'a code block without its language'],
    ['#### Deep', 'a heading below level 3'],
  ])('refuse %s', (body, want) => expect(faults(body)).toContain(want));

  it('want a chapter to end with what comes next', () => {
    const chapter = page('x').replace('order: 21', 'order: 5');
    const of = (text: string) => checkGuide(scanGuide({ '05-t.md': text }), used).map((p) => p.text);
    expect(of(chapter)).toEqual(['a chapter ends with "## What’s next"']);
    expect(of(`${chapter}\n## What’s next\n`)).toEqual([]);
    expect(of(chapter.replace('order: 5', 'order: 6'))).toContain('order 6 is not the file\'s number (an appendix: 100 more)');
  });
});
