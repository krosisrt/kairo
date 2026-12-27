/** How a page of the guide is shown on this computer, and found. No DOM in here. */
import { keysAt, SHORTCUTS, shown, type Os } from '../shortcuts';
import type { IconNode } from '../LucideSvg.svelte';
import { fenced, type Guide, type Page, type Section } from './scan';

/** The id of a topic's heading in the page. */
export const anchor = (topic: string) => `topic-${topic}`;

/** The page's text without the sections for the other system. */
export function textFor(page: Page, os: Os): string {
  const lines = page.text.split('\n');
  for (const s of page.sections) {
    if (!s.os || s.os === os) continue;
    // Its mark is the line above the heading; the next heading's stays.
    const end = page.sections.some((x) => x.start === s.end) ? s.end - 1 : s.end;
    for (let i = s.start - 1; i < end; i++) lines[i] = '';
  }
  return lines.join('\n');
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

/** A key as it is here and now: this system's, or the one the user gave it. */
function keyOf(id: string, inTerminal: boolean, os: Os): string | undefined {
  const item = SHORTCUTS.find((s) => s.id === id);
  const key = item && keysAt(item, os, inTerminal || item.where === 'terminal' ? 'terminal' : item.where === 'editor' ? 'editor' : 'app')[0];
  return key && shown(key, os);
}
const keyHere = (id: string, inTerminal: boolean, os: Os) => `<kbd>${esc(keyOf(id, inTerminal, os) ?? 'no key')}</kbd>`;

function drawing(node: IconNode | null): string {
  if (!node) return '';
  const inside = node.map(([tag, attrs]) => `<${tag} ${Object.entries(attrs).map(([k, v]) => `${k}="${esc(String(v))}"`).join(' ')}></${tag}>`).join('');
  return `<svg class="guide-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${inside}</svg>`;
}

/** What Markdown made of a page, with this computer's keys, the icons, the pages' names in links and the topics' places. */
export function dress(html: string, guide: Guide, os: Os, icon: (name: string) => IconNode | null): string {
  return html
    .replace(/<!-- topic: (\S+)[^>]*-->\s*<h([1-6])>/g, (_, topic: string, n: string) => `<h${n} id="${anchor(topic)}">`)
    .replace(/<kbd data-key="(\w+)"( data-in="terminal")?>.*?<\/kbd>/g, (_, id: string, there?: string) => keyHere(id, !!there, os))
    .replace(/<i data-icon="([a-z0-9-]+)"><\/i>/g, (_, name: string) => drawing(icon(name)))
    .replace(/(<a href="(?:\.\.\/|appendices\/)?)([^"#]+)([^>]*>)\2<\/a>/g, (all, a: string, file: string, rest: string) => {
      const page = guide.pages.find((p) => p.path.endsWith(file));
      return page ? `${a}${file}${rest}${esc(page.title)}</a>` : all;
    });
}

/** Where a link in a page leads: another page, and a topic in it. */
export function follow(guide: Guide, from: string, href: string): { page: string; topic?: string } | null {
  const [file, topic] = href.split('#');
  const folder = from.includes('/') ? from.slice(0, from.lastIndexOf('/') + 1) : '';
  const page = file.startsWith('../') ? file.slice(3) : folder + file;
  return guide.pages.some((p) => p.path === page) ? { page, ...(topic && { topic }) } : null;
}

export const here = (s: Section, os: Os) => !s.os || s.os === os;

/** A section's own words, as they read: for the search. */
const words: Record<Os, Map<Section, string>> = { mac: new Map(), linux: new Map() };
function wordsOf(guide: Guide, s: Section, os: Os): string {
  let w = words[os].get(s);
  if (w === undefined) {
    const page = guide.pages.find((p) => p.path === s.page)!;
    const next = page.sections.find((x) => x.start > s.start && x.start < s.end);
    const lines = page.text.split('\n').slice(s.start + 1, next ? next.start - 1 : s.end);
    const code = fenced(lines);
    const plain = (l: string) => l
      .replace(/^\s*(?:-{3,}|[| :-]+)$|^\s*(?:-|\d+\.)\s+/, '')
      .replace(/<kbd data-key="(\w+)"( data-in="terminal")?>.*?<\/kbd>/g, (_, id: string, there?: string) => keyOf(id, !!there, os) ?? '')
      .replace(/<[^>]*>/g, '').replace(/\]\([^)]*\)/g, ']').replace(/[*`[\]|]/g, '');
    w = lines.map((l, i) => (code[i] ? l.replace(/^ {0,3}(?:```|~~~).*/, '') : plain(l))).join(' ').replace(/\s+/g, ' ').trim();
    words[os].set(s, w);
  }
  return w;
}

export interface Hit { section: Section; page: Page; /** Some words around the first one found; none: the title has it. */ around: string }

/** The sections that hold every word of `text`; those with them in the title first. */
export function find(guide: Guide, text: string, os: Os): Hit[] {
  const want = text.toLowerCase().split(/\s+/).filter(Boolean);
  if (!want.length) return [];
  const hits: (Hit & { score: number })[] = [];
  for (const page of guide.pages) {
    for (const section of page.sections) {
      if (!here(section, os)) continue;
      const title = section.title.toLowerCase();
      const body = wordsOf(guide, section, os);
      const low = body.toLowerCase();
      if (!want.every((w) => title.includes(w) || low.includes(w))) continue;
      const inTitle = want.filter((w) => title.includes(w)).length;
      const first = want.find((w) => !title.includes(w));
      const at = first ? low.indexOf(first) : -1;
      const from = Math.max(0, body.lastIndexOf(' ', Math.max(0, at - 30)));
      hits.push({
        section, page, score: inTitle * 10 + (title.startsWith(want[0]) ? 5 : 0) + (section.level === 1 ? 1 : 0),
        around: at < 0 ? '' : `${from ? '…' : ''}${body.slice(from, at + 60).trim()}…`,
      });
    }
  }
  return hits.sort((a, b) => b.score - a.score);
}
