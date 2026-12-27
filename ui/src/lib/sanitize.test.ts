// @vitest-environment jsdom
import { describe, it, expect } from 'vitest';
import { marked } from 'marked';
import { sanitizeHtml, sanitizeSvg, resolveLink } from './sanitize';

const HOSTILE_MD = `# Title

<img src=x onerror="window.__pwned=1">
<iframe srcdoc="<script>parent.__pwned=2</script>"></iframe>

[js](javascript:window.__pwned=3) [web](https://example.com) [rel](../other/note.md#part)

<svg onload="window.__pwned=4"><a href="javascript:window.__pwned=7"><text>x</text></a></svg>
<a href="https://example.com" onclick="window.__pwned=5">ok</a>
<style>body{display:none}</style>
<form action="https://evil.example"><input name=q></form>
<math><mtext><table><mglyph><style><img src=x onerror=window.__pwned=6></style></mglyph></table></mtext></math>
<object data="x.swf"></object><embed src="x.swf"><base href="https://evil.example/">

- [ ] task one
- [x] task two
`;

describe('sanitizeHtml', () => {
  const html = sanitizeHtml(marked(HOSTILE_MD) as string);

  it('strips script, handlers and javascript: URLs', () => {
    expect(html).not.toMatch(/\son\w+=/i);
    expect(html).not.toMatch(/javascript:/i);
    expect(html).not.toMatch(/<script/i);
  });

  it('drops embedding, form, base and page-level style elements', () => {
    for (const tag of ['<iframe', '<form', '<object', '<embed', '<base', '<style']) {
      expect(html.toLowerCase()).not.toContain(tag);
    }
  });

  it('keeps ordinary content', () => {
    expect(html).toContain('<h1');
    expect(html).toContain('href="https://example.com"');
    expect(html).toContain('href="../other/note.md#part"');
    expect(html.match(/type="checkbox"/g)).toHaveLength(2);
  });

  it('re-sanitizing marked-up output is stable', () => {
    const marked = html.replace('Title', '<mark class="find-hit current">Title</mark>');
    expect(sanitizeHtml(marked)).toContain('<mark class="find-hit current">Title</mark>');
  });
});

describe('sanitizeSvg', () => {
  // The shape of Mermaid 11 output: scoped <style>, markers, HTML labels in <foreignObject>.
  const MERMAID = `<svg id="m1" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 300"><style>#m1 .node rect{fill:#ECECFF;}</style><g><marker id="m1-end" viewBox="0 0 10 10"><path d="M 0 0 L 10 5 L 0 10 z"></path></marker><path d="M100,50L100,80" marker-end="url(#m1-end)"></path><g class="node"><rect width="120" height="40"></rect><foreignObject width="90" height="24"><div xmlns="http://www.w3.org/1999/xhtml" style="display: table-cell;"><span class="nodeLabel"><p>Hello there</p></span></div></foreignObject></g></g></svg>`;

  it('keeps Mermaid labels and their scoped style', () => {
    const out = sanitizeSvg(MERMAID);
    expect(out).toContain('<style>');
    expect(out).toContain('<foreignObject');
    expect(out).toContain('Hello there');
    expect(out).toContain('marker-end="url(#m1-end)"');
  });

  it('strips script from diagram SVG, inside foreignObject too', () => {
    const out = sanitizeSvg(
      `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><a xlink:href="javascript:alert(1)"><rect/></a><a href="https://plantuml.com"><text>doc</text></a><script>alert(1)</script><foreignObject><div xmlns="http://www.w3.org/1999/xhtml"><img src="x" onerror="alert(1)"></div></foreignObject></svg>`,
    );
    expect(out).not.toMatch(/javascript:|<script|onerror/i);
    expect(out).toContain('https://plantuml.com');
  });
});

describe('resolveLink', () => {
  const doc = '/notes/sub/doc.md';
  it.each([
    ['https://a.example/x', { kind: 'external', url: 'https://a.example/x' }],
    ['mailto:me@example.com', { kind: 'external', url: 'mailto:me@example.com' }],
    ['#Some%20Heading', { kind: 'anchor', id: 'Some Heading' }],
    ['../other/note.md#part', { kind: 'file', path: '/notes/other/note.md', heading: 'part' }],
    ['my%20notes.md?x=1', { kind: 'file', path: '/notes/sub/my notes.md' }],
    ['/abs/file.txt', { kind: 'file', path: '/abs/file.txt' }],
  ])('%s', (href, expected) => {
    expect(resolveLink(href, doc)).toEqual(expected);
  });

  it.each(['javascript:alert(1)', 'JaVaScRiPt:alert(1)', 'file:///etc/passwd', 'data:text/html,x', '', null])(
    'refuses %s',
    (href) => {
      expect(resolveLink(href, doc)).toBeNull();
    },
  );
});

describe('style elements (a document must not restyle the app)', () => {
  it('drops a <style> a document hides inside its own <svg>', async () => {
    const md = '<svg width=0 height=0><style>body *{visibility:hidden}</style></svg>\n\ntext';
    const html = sanitizeHtml(marked(md) as string);
    expect(html.toLowerCase()).not.toContain('<style');
    expect(html).toContain('text');
  });

  it('drops one that copies the diagram marker without the launch token', () => {
    const html = sanitizeHtml('<div class="md-diagram" data-diagram-token="guess"><svg><style>a{}</style></svg></div>');
    expect(html.toLowerCase()).not.toContain('<style');
  });

  it('keeps the <style> of a diagram the app rendered', async () => {
    const { injectDiagramSvgs } = await import('./mdDiagrams');
    const placeholder = '<div class="md-diagram" data-diagram="0"></div>';
    const html = sanitizeHtml(injectDiagramSvgs(placeholder, ['<svg id="m1"><style>#m1 .node{fill:red}</style><g class="node"></g></svg>']));
    expect(html).toContain('<style>#m1 .node{fill:red}</style>');
    // …and still after the find-marks pass sanitizes it again.
    expect(sanitizeHtml(html)).toContain('<style>#m1 .node{fill:red}</style>');
  });

  it('keeps <style> inside a standalone diagram', () => {
    expect(sanitizeSvg('<svg><style>.a{fill:red}</style></svg>')).toContain('<style>');
  });
});

describe('the shared DOMPurify instance (Mermaid renders through it)', () => {
  // Mermaid (securityLevel 'strict') passes every SVG it renders through the
  // default DOMPurify instance, with these options. The app's style rule ran
  // there too once it was a hook on that instance, and every Mermaid diagram
  // lost its stylesheet: black fills, unstroked lines.
  const MERMAID_OWN = { ADD_TAGS: ['foreignobject'], ADD_ATTR: ['dominant-baseline'], HTML_INTEGRATION_POINTS: { foreignobject: true } };

  it("leaves Mermaid's own sanitize keeping the diagram <style>", async () => {
    const { default: shared } = await import('dompurify');
    sanitizeHtml('<p>load the app sanitizer first</p>');
    const out = shared.sanitize('<svg id="m1"><style>#m1 .node rect{fill:#ECECFF;}</style><g class="node"><rect/></g></svg>', MERMAID_OWN) as string;
    expect(out).toContain('<style>#m1 .node rect{fill:#ECECFF;}</style>');
  });

  it("still drops a document's <style> after the shared instance has been used", async () => {
    const { default: shared } = await import('dompurify');
    shared.sanitize('<svg><style>a{}</style></svg>', MERMAID_OWN);
    expect(sanitizeHtml('<svg><style>body{display:none}</style></svg>').toLowerCase()).not.toContain('<style');
  });
});
