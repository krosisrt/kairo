/**
 * Local images in rendered documents (markdown images, Marp slide backgrounds).
 *
 * The CSP lets the webview show images only from the app, data: and blob: URLs,
 * so `![](shot.png)` next to a document shows nothing by itself. The bytes come
 * from the backend instead (`read_image`, which applies the same path policy as
 * opening a file) and are shown through a blob: URL substituted into the
 * already-sanitized HTML. Exports keep the original relative paths.
 */
import { SvelteMap } from 'svelte/reactivity';
import { resolveLink } from './links';
import { readImage } from './tauri';

const MIME: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif',
  webp: 'image/webp', avif: 'image/avif', bmp: 'image/bmp', ico: 'image/x-icon',
  svg: 'image/svg+xml',
};

const IMG_SRC = /(<img\b[^>]*?\ssrc=")([^"]*)(")/gi;
const STYLE_ATTR = /(\sstyle=")([^"]*)(")/gi;
const CSS_URL = /url\(\s*(&quot;|'|)(.*?)\1\s*\)/gi;

const unescapeAttr = (s: string) =>
  s.replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

function mimeOf(path: string): string | undefined {
  const dot = path.lastIndexOf('.');
  return dot < 0 ? undefined : MIME[path.slice(dot + 1).toLowerCase()];
}

/** The absolute path a reference points at, if it is a local image. */
export function localImagePath(ref: string, docPath: string | null): string | null {
  const href = unescapeAttr(ref.trim());
  if (!href || href.startsWith('//')) return null;
  const t = resolveLink(href, docPath);
  return t?.kind === 'file' && mimeOf(t.path) ? t.path : null;
}

/**
 * Replace every local image reference in sanitized HTML (img src, url() in a
 * style attribute) for which `lookup` has a URL. `lookup` returns only blob:
 * URLs the app made, so the substitution can't introduce markup.
 */
export function rewriteLocalImages(
  html: string,
  docPath: string | null,
  lookup: (path: string) => string | undefined,
): string {
  const swap = (ref: string) => {
    const p = localImagePath(ref, docPath);
    return (p && lookup(p)) || null;
  };
  return html
    .replace(IMG_SRC, (m, pre: string, src: string, post: string) => {
      const url = swap(src);
      return url ? pre + url + post : m;
    })
    .replace(STYLE_ATTR, (m, pre: string, style: string, post: string) => {
      if (!style.includes('url(')) return m;
      const out = style.replace(CSS_URL, (u, q: string, ref: string) => {
        const url = swap(ref);
        return url ? `url(${q}${url}${q})` : u;
      });
      return pre + out + post;
    });
}

/** Every local image path the HTML refers to. */
export function localImageRefs(html: string, docPath: string | null): string[] {
  const found = new Set<string>();
  rewriteLocalImages(html, docPath, (p) => { found.add(p); return undefined; });
  return [...found];
}

class LocalImages {
  /** Absolute path → blob: URL, once loaded. */
  private urls = new SvelteMap<string, string>();
  /** Loading, or failed (not retried until the cache is cleared). */
  private tried = new Set<string>();

  get = (path: string): string | undefined => this.urls.get(path);

  load(path: string): void {
    if (this.tried.has(path)) return;
    this.tried.add(path);
    readImage(path)
      .then((bytes) => {
        const blob = new Blob([bytes], { type: mimeOf(path) ?? 'application/octet-stream' });
        this.urls.set(path, URL.createObjectURL(blob));
      })
      .catch((e) => console.warn('Could not load image:', path, e));
  }

  /** Forget everything (an image changed on disk, say): the next render reloads. */
  clear(): void {
    for (const url of this.urls.values()) URL.revokeObjectURL(url);
    this.urls.clear();
    this.tried.clear();
  }
}

export const localImages = new LocalImages();
