/** What the guide's tests hold every page to (guide/99-style-guide.md). Not part of the app. */
import { keysAt, SHORTCUTS, shown } from '../shortcuts';
import { fenced, type Guide, type Page, type Problem } from './scan';

/** A line's text without its inline code, which stays as blanks. */
const bare = (l: string) => l.replace(/(`+)[^`].*?\1/g, (c) => ' '.repeat(c.length));
/** Text as Markdown shows it: `\\` is one backslash. */
const unescaped = (s: string) => s.replace(/\\([!-/:-@[-`{-~])/g, '$1').replace(/&lt;/g, '<').replace(/&amp;/g, '&');

type Say = (line: number, text: string) => void;

/** The page's lines outside code, with inline code blanked. */
function prose(page: Page): string[] {
  const lines = page.text.split('\n');
  const code = fenced(lines);
  return lines.map((l, i) => (code[i] ? '' : bare(l)));
}

function links(lines: string[], page: Page, guide: Guide, say: Say) {
  const folder = page.path.includes('/') ? page.path.slice(0, page.path.lastIndexOf('/') + 1) : '';
  lines.forEach((l, i) => {
    if (/!\[/.test(l)) say(i, 'a picture: the guide has none');
    for (const [, target] of l.matchAll(/\]\(([^)]*)\)/g)) {
      const [file, topic] = target.split('#');
      if (!file || /^[a-z]+:/i.test(target)) {
        say(i, `a link names a page of the guide in full: ${target}`);
        continue;
      }
      const path = file.startsWith('../') ? file.slice(3) : folder + file;
      if (!guide.pages.some((p) => p.path === path)) say(i, `no such page: ${target}`);
      else if (topic !== undefined && guide.topics.get(topic)?.page !== path) say(i, `no such topic there: ${target}`);
    }
  });
}

const listed = new Set(SHORTCUTS.flatMap((s) => [...s.mac.map((k) => shown(k, 'mac')), ...[...s.linux, ...(s.terminal ?? [])].map((k) => shown(k, 'linux'))]));

/** `<kbd data-key="split">⌘\\</kbd>` is a key of the list, written as the Mac's default; `data-in="terminal"`: the one it has there. */
function keys(lines: string[], say: Say) {
  let made = false;
  lines.forEach((l, i) => {
    if (l.includes('<!-- generated:start')) made = true;
    if (l.includes('<!-- generated:end')) made = false;
    if (made) return;
    if ((l.match(/<kbd/g)?.length ?? 0) !== (l.match(/(?<!(?:^|[^\\])(?:\\\\)*\\)<\/kbd>/g)?.length ?? 0)) say(i, 'a <kbd> does not close: write a backslash twice');
    for (const [, attrs, text] of l.matchAll(/<kbd([^>]*)>(.*?)<\/kbd>/g)) {
      const said = unescaped(text);
      if (!attrs) {
        if (listed.has(said) && /[⌘⌃⌥⇧+]/.test(said)) say(i, `${said} can be changed: name it with data-key`);
        continue;
      }
      const m = /^ data-key="(\w+)"( data-in="terminal")?$/.exec(attrs);
      const item = m && SHORTCUTS.find((s) => s.id === m[1]);
      if (!m || !item) say(i, `no such shortcut: <kbd${attrs}>`);
      else if (m[2] && !keysAt(item, 'linux', 'terminal', {}).length) say(i, `${m[1]} has no key in a terminal`);
      else if (!item.mac[0] || said !== shown(item.mac[0], 'mac')) say(i, `${m[1]} is ${item.mac[0] ? shown(item.mac[0], 'mac') : 'without a key'}, not ${said}`);
    }
  });
}

/** `<i data-icon="panel-left"></i> **Toggle sidebar**`: a drawing of Kairo's own interface, never without its label. */
function icons(lines: string[], used: ReadonlySet<string>, say: Say) {
  lines.forEach((l, i) => {
    for (const m of l.matchAll(/<i\b[^>]*>/g)) {
      const name = /^<i data-icon="([a-z0-9-]+)">$/.exec(m[0])?.[1];
      if (!name) say(i, `not an icon: ${m[0]}`);
      else if (!used.has(name)) say(i, `Kairo does not use the icon ${name}`);
      else if (!/^<\/i>\s+\*\*[^*]+\*\*/.test(`${l.slice(m.index + m[0].length)}\n${lines[i + 1] ?? ''}`)) say(i, `the icon ${name} stands without its label`);
      else if (!/^<\/i>\s+\*\*[^*]*\p{L}/u.test(`${l.slice(m.index + m[0].length)}\n${lines[i + 1] ?? ''}`)) say(i, `the label only draws the icon ${name} again: leave the icon out`);
    }
  });
}

const EXAMPLE_IP = /^(192\.0\.2|198\.51\.100|203\.0\.113|127\.0\.0)\.\d+$|^0\.0\.0\.0$/;

/** Made-up hosts only (Kairo.app is the app's folder on a Mac): example.com and the like, and the addresses kept for documents. */
function names(page: Page, say: Say) {
  page.text.split('\n').forEach((l, i) => {
    for (const [ip] of l.matchAll(/\b\d{1,3}(?:\.\d{1,3}){3}\b/g)) if (!EXAMPLE_IP.test(ip)) say(i, `not an address for examples: ${ip}`);
    for (const [host] of l.matchAll(/\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:com|net|org|io|dev|app|lab|local|lan|internal|home)\b/gi)) {
      if (host !== 'Kairo.app' && !/(^|\.)example\.(com|net|org)$/i.test(host)) say(i, `not a host for examples: ${host}`);
    }
  });
}

function shape(lines: string[], page: Page, say: Say) {
  const at = /(\d\d)-[^/]*$/.exec(page.path);
  if (Number(at?.[1]) !== page.order % 100 || page.order >= 100 !== page.path.startsWith('appendices/')) say(-page.offset, `order ${page.order} is not the file's number (an appendix: 100 more)`);
  const heads = lines.flatMap((l, i) => (/^#{1,6} /.test(l) ? [{ l, i }] : []));
  for (const { l, i } of heads) if (/^#{4}/.test(l)) say(i, 'a heading below level 3');
  if (!page.sections.some((s) => s.level === 1)) say(0, 'the first heading has no topic');
  const chapter = /^(0[1-9]|1\d)-/.test(page.path);
  if (chapter && heads.at(-1)?.l !== '## What’s next') say(lines.length - 1, 'a chapter ends with "## What’s next"');
  if (chapter && lines.length > 300) say(300, `${lines.length} lines: a chapter has about 250`);
  lines.forEach((l, i) => {
    for (const [tag] of l.matchAll(/<\/?[a-z][^>]*>/gi)) if (!/^<\/?(kbd|i)\b/.test(tag)) say(i, `no HTML but <kbd> and <i>: ${tag}`);
  });
  page.text.split('\n').forEach((l, i, all) => {
    if (/^ {0,3}(```|~~~)\s*$/.test(l) && !fenced(all.slice(0, i)).at(-1)) say(i, 'a code block without its language');
  });
}

/** Every fault of every page. `used`: the icons Kairo's interface draws. */
export function checkGuide(guide: Guide, used: ReadonlySet<string>): Problem[] {
  const out = [...guide.problems];
  for (const page of guide.pages) {
    const say: Say = (line, text) => out.push({ page: page.path, line: page.offset + line + 1, text });
    const lines = prose(page);
    shape(lines, page, say);
    links(lines, page, guide, say);
    keys(lines, say);
    icons(lines, used, say);
    names(page, say);
  }
  return out;
}
