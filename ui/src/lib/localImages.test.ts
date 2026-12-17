import { describe, expect, it } from 'vitest';
import { localImagePath, localImageRefs, rewriteLocalImages } from './localImages.svelte';

const DOC = '/notes/talk/deck.md';

describe('localImagePath', () => {
  it('resolves relative and absolute image paths', () => {
    expect(localImagePath('img/a.png', DOC)).toBe('/notes/talk/img/a.png');
    expect(localImagePath('../b.JPG', DOC)).toBe('/notes/b.JPG');
    expect(localImagePath('/abs/c.svg', DOC)).toBe('/abs/c.svg');
    expect(localImagePath('a%20b.png', DOC)).toBe('/notes/talk/a b.png');
  });

  it('leaves remote, data, blob and non-image references alone', () => {
    expect(localImagePath('https://x.org/a.png', DOC)).toBeNull();
    expect(localImagePath('//x.org/a.png', DOC)).toBeNull();
    expect(localImagePath('data:image/png;base64,AA', DOC)).toBeNull();
    expect(localImagePath('blob:tauri://localhost/1', DOC)).toBeNull();
    expect(localImagePath('notes.txt', DOC)).toBeNull();
    expect(localImagePath('a.png', null)).toBeNull();
  });
});

describe('rewriteLocalImages', () => {
  const lookup = (p: string) => (p === '/notes/talk/a.png' ? 'blob:x/1' : undefined);

  it('swaps img src and style url() for loaded images only', () => {
    const html =
      '<p><img alt="a" src="a.png"><img src="missing.png"></p>'
      + '<figure style="background-image:url(&quot;a.png&quot;);background-size:cover"></figure>';
    expect(rewriteLocalImages(html, DOC, lookup)).toBe(
      '<p><img alt="a" src="blob:x/1"><img src="missing.png"></p>'
      + '<figure style="background-image:url(&quot;blob:x/1&quot;);background-size:cover"></figure>',
    );
  });

  it('lists every local image referenced', () => {
    const html = '<img src="a.png"><div style="background:url(b.webp)"></div><img src="https://x/c.png">';
    expect(localImageRefs(html, DOC).sort()).toEqual(['/notes/talk/a.png', '/notes/talk/b.webp']);
  });
});
