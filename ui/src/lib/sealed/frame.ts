/**
 * What a sealed frame is made of (Sealed.svelte; docs/one-app/PLAN.md §2.2). Nothing from a document
 * is ever put in the app's own page: that page can call the app's commands.
 *
 * The seal is the frame's own policy, first in its document: no script of the document's runs, by any
 * way in. `allow-scripts` lets the app's own listeners in the frame fire (WebKit stops those too
 * without it), and `allow-same-origin` lets the app read and mark the document. The app's policy
 * comes on top of it, and keeps the frame from opening another page.
 */
import { bundledFont } from '$lib/bundledFonts';

export const FRAME_POLICY = "script-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";
export const FRAME_SANDBOX = 'allow-same-origin allow-scripts';
export const FRAME_PAGE = `<!doctype html><html><head><meta http-equiv="Content-Security-Policy" content="${FRAME_POLICY}"></head><body></body></html>`;

/** The frame's own rules: it is all view, and its ancestors' copies take no room. */
const FRAME_CSS = `
html, body { margin: 0; height: 100%; overflow: hidden; background: none !important; }
.sealed-up { display: contents !important; }
.sealed-body { display: flex; height: 100%; width: 100%; }
`;

/** Addresses in a rule made whole: the frame's page has no folder to resolve them in. */
export function wholeUrls(css: string, base: string): string {
  return css.replace(/url\((["']?)(?!["']?(?:data:|blob:|#))([^"')]+)\1\)/g, (m, _q, url: string) => {
    try { return `url("${new URL(url, base).href}")`; } catch { return m; }
  });
}

let known: { key: string; css: string } | null = null;

/** The app's stylesheets as text: the document looks in the frame as it would in the page. */
function appCss(): string {
  const sheets = [...document.styleSheets];
  const count = (s: CSSStyleSheet) => { try { return s.cssRules.length; } catch { return 0; } };
  const key = sheets.map(count).join();
  if (known?.key === key) return known.css;
  let css = '';
  for (const s of sheets) {
    if (!count(s)) continue;
    css += wholeUrls([...s.cssRules].map((r) => r.cssText).join('\n'), s.href ?? document.baseURI) + '\n';
  }
  known = { key, css };
  return css;
}

/** Bundled fonts that were loaded from script (theme-kit's useBundledFont): no stylesheet names them. */
function fontCss(): string {
  if (!document.fonts) return '';
  const families = new Set([...document.fonts].map((f) => f.family.replace(/^["']|["']$/g, '')));
  return [...families].map(bundledFont).filter((f) => f !== undefined).map((f) =>
    ([['normal', f.files.upright], ['italic', f.files.italic]] as const).map(([style, file]) =>
      `@font-face { font-family: "${f.family}"; src: url("${new URL(`/fonts/${file}`, document.baseURI).href}") format("woff2"); font-style: ${style}; font-weight: 200 700; font-display: swap; }`).join('\n'),
  ).join('\n');
}

/** Keeps `to` looking like `from`: its classes, styles and data attributes. */
function mirror(from: Element, to: Element, extra = '', then = () => {}): MutationObserver {
  const copy = () => {
    for (const name of ['class', 'style', 'lang', ...from.getAttributeNames().filter((n) => n.startsWith('data-'))]) {
      let v = from.getAttribute(name);
      if (name === 'class' && extra) v = v ? `${v} ${extra}` : extra;
      if (v === null) to.removeAttribute(name);
      else if (to.getAttribute(name) !== v) to.setAttribute(name, v);
    }
    for (const name of to.getAttributeNames()) if (name.startsWith('data-') && !from.hasAttribute(name)) to.removeAttribute(name);
    then();
  };
  copy();
  const seen = new MutationObserver(copy);
  seen.observe(from, { attributes: true });
  return seen;
}

/**
 * Fill a frame that has loaded FRAME_PAGE, and return the element the document goes in. It hangs under
 * copies of the frame's ancestors, so the app's rules match it as in the page, and variables, fonts
 * and colours come down the same way. `off` stops keeping it in step.
 */
export function furnish(frame: HTMLIFrameElement): { view: HTMLElement; off: () => void } {
  const doc = frame.contentDocument!;
  const sheet = doc.createElement('style');
  sheet.textContent = appCss() + FRAME_CSS;
  const fonts = doc.createElement('style');
  const dressed = () => { const css = fontCss(); if (fonts.textContent !== css) fonts.textContent = css; };
  dressed();
  doc.head.append(sheet, fonts);
  // Sent when a bundled font has loaded ($lib/bundledFonts).
  window.addEventListener('resize', dressed);

  const root = doc.documentElement;
  const seen = [mirror(document.documentElement, root, '', () => {
    // A frame whose page is of the other colour scheme gets an opaque ground from the browser.
    frame.style.colorScheme = doc.defaultView!.getComputedStyle(root).colorScheme;
  })];
  const up: Element[] = [];
  for (let p = frame.parentElement; p && p !== document.body; p = p.parentElement) up.unshift(p);
  let at: Element = doc.body;
  for (const p of up) {
    const c = doc.createElement('div');
    seen.push(mirror(p, c, 'sealed-up'));
    at.append(c);
    at = c;
  }
  const body = doc.createElement('div');
  body.className = 'sealed-body';
  const view = doc.createElement('div');
  body.append(view);
  at.append(body);

  passOn(doc, frame);
  return { view, off: () => { seen.forEach((m) => m.disconnect()); window.removeEventListener('resize', dressed); } };
}

/** Keys and presses in the frame go on to the app, as if they had happened on the frame. */
function passOn(doc: Document, frame: HTMLIFrameElement): void {
  for (const type of ['keydown', 'keyup'] as const) {
    doc.addEventListener(type, (e) => { if (!frame.dispatchEvent(new KeyboardEvent(type, e))) e.preventDefault(); });
  }
  const placed = (e: MouseEvent) => {
    const { x, y } = pagePoint(e);
    return { bubbles: true, cancelable: true, composed: true, detail: e.detail, button: e.button, buttons: e.buttons, clientX: x, clientY: y,
      shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey };
  };
  for (const type of ['pointerdown', 'pointerup'] as const) {
    doc.addEventListener(type, (e) => { frame.dispatchEvent(new PointerEvent(type, { ...placed(e), pointerId: e.pointerId, pointerType: e.pointerType, isPrimary: e.isPrimary })); });
  }
  for (const type of ['mousedown', 'mouseup'] as const) {
    doc.addEventListener(type, (e) => { frame.dispatchEvent(new MouseEvent(type, placed(e))); });
  }
}

/** A mouse event's place in the app's page, from inside a frame too. */
export function pagePoint(e: MouseEvent): { x: number; y: number } {
  const r = e.view?.frameElement?.getBoundingClientRect();
  return { x: e.clientX + (r?.left ?? 0), y: e.clientY + (r?.top ?? 0) };
}

/**
 * The browser's own right-click menu is kept where it is of use (Copy and Look Up on selected text, a
 * link, an image), and only there: elsewhere it offers to open or reload the frame.
 */
export function keepsBrowserMenu(e: MouseEvent): boolean {
  const on = e.composedPath()[0] as Element | null;
  if (on?.closest?.('a[href], img')) return true;
  return !!(on?.ownerDocument.getSelection()?.toString() ?? '');
}

// While a mouse button is held that was pressed in the app's page, frames take no pointer: the page
// does not hear one over a frame, and a drag that crosses it (a divider, a tab, the sidebar's edge)
// would stop there.
const frames = new Set<HTMLIFrameElement>();
let held = false;
function hold(on: boolean): void {
  if (held === on) return;
  held = on;
  for (const f of frames) f.style.pointerEvents = on ? 'none' : '';
}
let listening = false;
export function shieldFromDrags(frame: HTMLIFrameElement): () => void {
  if (!listening) {
    listening = true;
    // Trusted: not the presses passed on from a frame.
    for (const t of ['pointerdown', 'mousedown']) window.addEventListener(t, (e) => { if (e.isTrusted) hold(true); }, true);
    for (const t of ['pointerup', 'mouseup', 'pointercancel', 'blur']) window.addEventListener(t, () => hold(false), true);
    // A press the system took over (moving the window) never ends here.
    window.addEventListener('pointermove', (e) => { if (!e.buttons) hold(false); }, true);
  }
  frames.add(frame);
  if (held) frame.style.pointerEvents = 'none';
  return () => frames.delete(frame);
}
