/**
 * The guide's pages (guide/ at the top of the repo) as sections with a topic each. The app names topics,
 * never files or headings: `<!-- topic: window.tabs -->` on the line above a heading marks its section, up
 * to the next heading of the same level or a higher one. `os=mac` or `os=linux` after the id: only there.
 */
export type GuideOs = 'mac' | 'linux';

export interface Section {
  topic: string;
  title: string;
  /** 1 to 3, as the heading. */
  level: number;
  os?: GuideOs;
  /** The page's path in guide/. */
  page: string;
  /** Lines of the page's text, from 0: the heading, and the one after the last. */
  start: number;
  end: number;
}

export interface Page {
  /** In guide/: `03-the-window.md`, `appendices/01-shortcuts.md`. */
  path: string;
  title: string;
  description: string;
  order: number;
  /** The release and the commit it was last read against, whole. */
  reviewed: { version: string; commit: string };
  /** The text without its frontmatter. */
  text: string;
  /** The frontmatter's lines before it. */
  offset: number;
  sections: Section[];
}

export interface Problem {
  page: string;
  /** In the file, from 1. */
  line: number;
  text: string;
}

export interface Guide {
  /** In reading order: the numbered pages, then the appendices. */
  pages: Page[];
  topics: Map<string, Section>;
  problems: Problem[];
}

const TOPIC = /^[a-z][a-z0-9_-]*(?:\.[a-z0-9_-]+)+$/;
const FIELDS = ['title', 'description', 'order', 'reviewed'];

/** A heading's words, without Markdown. */
const plain = (s: string) => s.replace(/<[^>]*>/g, '').replace(/[*`]/g, '').replace(/\\(.)/g, '$1').trim();

/** Which lines are in a fenced code block, its fences included. */
export function fenced(lines: string[]): boolean[] {
  let fence = '';
  return lines.map((l) => {
    const mark = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(l);
    if (!fence) {
      if (mark) fence = mark[1];
      return !!mark;
    }
    if (mark && mark[1].startsWith(fence) && !mark[2].trim()) fence = '';
    return true;
  });
}

export function scanPage(path: string, file: string): { page: Page; problems: Problem[] } {
  const problems: Problem[] = [];
  const all = file.split('\n');
  const close = all[0] === '---' ? all.indexOf('---', 1) : -1;
  const offset = close + 1;
  const say = (line: number, text: string) => problems.push({ page: path, line: offset + line + 1, text });

  const fields = new Map<string, string>();
  for (const l of all.slice(1, Math.max(close, 1))) {
    const m = /^([a-z]+): (?:"(.*)"|(.*))$/.exec(l);
    if (m) fields.set(m[1], m[2] ?? m[3]);
  }
  for (const f of FIELDS) if (!fields.get(f)) say(-offset, `no ${f} in the frontmatter`);
  const reviewed = /^(\d+\.\d+\.\d+) ([0-9a-f]{8})$/.exec(fields.get('reviewed') ?? '');
  if (!reviewed && fields.get('reviewed')) say(-offset, 'reviewed is not a version and a commit of 8 characters');

  const lines = all.slice(offset);
  const code = fenced(lines);
  const headings = lines.flatMap((l, at) => {
    const m = code[at] ? null : /^(#{1,6}) (.+)$/.exec(l);
    return m ? [{ at, level: m[1].length, title: plain(m[2]) }] : [];
  });
  const first = headings.filter((h) => h.level === 1);
  if (first.length !== 1) say(0, `${first.length} headings of level 1, not one`);
  else if (first[0].title !== fields.get('title')) say(first[0].at, 'the title is not the first heading, word for word');

  const sections: Section[] = [];
  lines.forEach((l, at) => {
    if (code[at] || !/<!--\s*topic\b/.test(l)) return;
    const m = /^<!-- topic: (\S+)(?: os=(mac|linux))? -->$/.exec(l);
    if (!m || !TOPIC.test(m[1])) return say(at, `not a topic: ${l}`);
    const i = headings.findIndex((h) => h.at === at + 1);
    if (i < 0) return say(at, `no heading under the topic ${m[1]}`);
    const { level, title } = headings[i];
    const end = headings.slice(i + 1).find((h) => h.level <= level)?.at ?? lines.length;
    sections.push({ topic: m[1], title, level, ...(m[2] ? { os: m[2] as GuideOs } : {}), page: path, start: at + 1, end });
  });

  return {
    page: {
      path,
      title: fields.get('title') ?? path,
      description: fields.get('description') ?? '',
      order: Number(fields.get('order')),
      reviewed: { version: reviewed?.[1] ?? '', commit: reviewed?.[2] ?? '' },
      text: lines.join('\n'),
      offset,
      sections,
    },
    problems,
  };
}

/** The style guide is for those who write the pages: it is no part of the guide in the app. */
export const isShown = (path: string) => /^(appendices\/)?\d\d-[a-z0-9-]+\.md$/i.test(path) && !path.startsWith('99-');

/** All pages, by their paths in guide/. */
export function scanGuide(files: Record<string, string>): Guide {
  const problems: Problem[] = [];
  const pages: Page[] = [];
  const topics = new Map<string, Section>();
  const deep = (p: string) => (p.startsWith('appendices/') ? 1 : 0);
  for (const path of Object.keys(files).filter(isShown).sort((a, b) => deep(a) - deep(b) || (a < b ? -1 : 1))) {
    const scanned = scanPage(path, files[path]);
    pages.push(scanned.page);
    problems.push(...scanned.problems);
    for (const s of scanned.page.sections) {
      const other = topics.get(s.topic);
      if (other) problems.push({ page: path, line: scanned.page.offset + s.start, text: `the topic ${s.topic} is in ${other.page} already` });
      else topics.set(s.topic, s);
    }
  }
  return { pages, topics, problems };
}
