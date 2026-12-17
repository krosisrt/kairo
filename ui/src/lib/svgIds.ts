/**
 * A second copy of an SVG in the same page (the diagram thumbnail beside the
 * preview) must not reuse its ids: `url(#arrow)`, `href="#node"` and a style
 * rule's `#mermaid-1 .edge` would then resolve to whichever copy comes first.
 * So the copy gets every id prefixed, and every reference to one rewritten.
 */

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

export function prefixSvgIds(svg: string, prefix: string): string {
  if (!svg.includes('id=')) return svg;
  const doc = new DOMParser().parseFromString(svg, 'image/svg+xml');
  if (doc.getElementsByTagName('parsererror').length) return svg;

  const ids = new Set<string>();
  for (const el of doc.querySelectorAll('[id]')) ids.add(el.getAttribute('id')!);
  if (!ids.size) return svg;

  const rename = (id: string) => (ids.has(id) ? prefix + id : id);
  const urlRef = /url\(\s*(['"]?)#([^'")\s]+)\1\s*\)/g;
  const fixUrls = (v: string) => v.replace(urlRef, (m, q, id) => (ids.has(id) ? `url(${q}#${prefix}${id}${q})` : m));

  for (const el of doc.querySelectorAll('*')) {
    for (const attr of [...el.attributes]) {
      const v = attr.value;
      let next = v;
      if (attr.name === 'id') next = rename(v);
      else if ((attr.name === 'href' || attr.name === 'xlink:href') && v.startsWith('#')) next = '#' + rename(v.slice(1));
      else if (attr.name === 'aria-labelledby' || attr.name === 'aria-describedby') next = v.split(/\s+/).map(rename).join(' ');
      else if (v.includes('url(')) next = fixUrls(v);
      if (next !== v) el.setAttribute(attr.name, next);
    }
  }

  // Selectors in <style>: `#id` not followed by more of a name.
  const idSelector = new RegExp(`#(${[...ids].map(escapeRe).join('|')})(?![\\w-])`, 'g');
  for (const style of doc.querySelectorAll('style')) {
    const css = style.textContent ?? '';
    const next = fixUrls(css).replace(idSelector, (_m, id) => `#${prefix}${id}`);
    if (next !== css) style.textContent = next;
  }
  return new XMLSerializer().serializeToString(doc.documentElement);
}
