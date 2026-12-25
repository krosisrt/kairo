/**
 * Which language a document is in (the names lib/editor/languages.ts loads).
 *
 * The extension map handles the unambiguous cases. Everything else — `.conf`,
 * `.cfg`, `.txt`, extensionless files, anything not listed — falls through to
 * `detectLanguageFromContent`, which sniffs the text itself. That is why a
 * `krshome.conf` holding YAML still gets YAML colours.
 */

/** Extension → language. Only extensions that unambiguously imply one. */
export const EXT_TO_LANG: Record<string, string> = {
  js: 'javascript', mjs: 'javascript', cjs: 'javascript',
  ts: 'typescript',
  jsx: 'javascript', tsx: 'typescript',
  py: 'python',
  rs: 'rust',
  json: 'json', jsonc: 'json', jsonl: 'json', ndjson: 'json',
  yaml: 'yaml', yml: 'yaml',
  toml: 'toml',
  ini: 'ini', properties: 'ini',
  css: 'css', scss: 'scss',
  html: 'html', htm: 'html',
  xml: 'xml', svg: 'xml',
  sh: 'bash', bash: 'bash', zsh: 'bash',
  sql: 'sql',
  c: 'c', h: 'c',
  cpp: 'cpp', cc: 'cpp', cxx: 'cpp',
  go: 'go',
  rb: 'ruby',
  java: 'java',
  kt: 'kotlin',
  swift: 'swift',
  cs: 'csharp',
  php: 'php',
  md: 'markdown',
};

/**
 * Filenames that carry no extension but are always one format.
 * Matched case-insensitively against the whole basename.
 */
const NAME_TO_LANG: Record<string, string> = {
  dockerfile:      'bash',
  makefile:        'bash',
  '.env':          'ini',
  '.gitconfig':    'ini',
  '.editorconfig': 'ini',
  '.bashrc':       'bash',
  '.zshrc':        'bash',
  '.profile':      'bash',
};

export function getLanguageByName(fileName: string): string | null {
  const base = fileName.split('/').pop() ?? fileName;
  const byName = NAME_TO_LANG[base.toLowerCase()];
  if (byName) return byName;
  // Only treat a trailing segment as an extension when there is a real stem —
  // ".gitignore" is a dotfile, not a file with a "gitignore" extension.
  const dot = base.lastIndexOf('.');
  if (dot <= 0) return null;
  return EXT_TO_LANG[base.slice(dot + 1).toLowerCase()] ?? null;
}

/**
 * Sniff the language from the text. Deliberately conservative: it returns null
 * unless a format is clearly indicated, because mis-highlighting a plain log
 * file is worse than leaving it plain.
 *
 * Only the head of the document is examined — enough to classify, cheap enough
 * to run on every load.
 */
export function detectLanguageFromContent(text: string): string | null {
  const head = text.slice(0, 8000);
  if (!head.trim()) return null;

  // ── Shebang wins outright ────────────────────────────────────────────────
  const shebang = /^#!.*$/m.exec(head.startsWith('#!') ? head.split('\n', 1)[0] : '');
  if (shebang) {
    const line = shebang[0];
    if (/\b(bash|sh|zsh|dash|ksh)\b/.test(line)) return 'bash';
    if (/\bpython[\d.]*\b/.test(line))           return 'python';
    if (/\bnode\b/.test(line))                   return 'javascript';
    if (/\bruby\b/.test(line))                   return 'ruby';
    if (/\bphp\b/.test(line))                    return 'php';
    return 'bash';
  }

  const trimmed = head.trimStart();

  // ── Structural openers ───────────────────────────────────────────────────
  if (trimmed.startsWith('<?xml') || trimmed.startsWith('<!DOCTYPE') || /^<[a-zA-Z]/.test(trimmed))
    return trimmed.toLowerCase().includes('<html') ? 'html' : 'xml';

  if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
    try { JSON.parse(text); return 'json'; } catch { /* not JSON — keep sniffing */ }
  }

  // YAML document marker is unambiguous.
  if (/^---\s*$/m.test(head.split('\n').slice(0, 3).join('\n'))) return 'yaml';

  // ── Line-shape voting for the config formats ─────────────────────────────
  // Comments and blanks carry no signal; ignore them so a heavily commented
  // file isn't classified on its two lines of content.
  const lines = head.split('\n')
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith('#') && !l.startsWith(';') && !l.startsWith('//'));
  if (lines.length < 3) return null;

  let section = 0;   // [section]
  let equals  = 0;   // key = value
  let colon   = 0;   // key: value
  let dash    = 0;   // - list item
  for (const l of lines) {
    if (/^\[[^\]]+\]$/.test(l))                { section++; continue; }
    if (/^[\w.$-]+\s*=\s*\S/.test(l))          { equals++;  continue; }
    if (/^-\s+\S/.test(l))                     { dash++;    continue; }
    // `key:` or `key: value`, but not a bare URL or a "12:34:56" timestamp.
    if (/^["']?[\w.-]+["']?\s*:(\s|$)/.test(l)) colon++;
  }

  const total = lines.length;
  // TOML/INI: section headers, or a document dominated by key=value pairs.
  if (section > 0 && equals > 0)          return 'toml';
  if (equals / total > 0.6)               return section > 0 ? 'toml' : 'ini';
  // YAML: mappings and/or sequences dominate, and no = pairs competing.
  if ((colon + dash) / total > 0.6 && equals === 0) return 'yaml';

  return null;
}

/** Extension map first, content sniffing second. */
export function resolveLanguage(fileName: string, text: string | null): string | null {
  return getLanguageByName(fileName) ?? (text ? detectLanguageFromContent(text) : null);
}

/** Display names for the languages this module can return. */
export const LANG_LABELS: Record<string, string> = {
  javascript: 'JavaScript', typescript: 'TypeScript', python: 'Python',
  rust: 'Rust', json: 'JSON', yaml: 'YAML', toml: 'TOML', ini: 'INI',
  css: 'CSS', scss: 'SCSS', html: 'HTML', xml: 'XML', bash: 'Shell',
  sql: 'SQL', c: 'C', cpp: 'C++', go: 'Go', ruby: 'Ruby', java: 'Java',
  kotlin: 'Kotlin', swift: 'Swift', csharp: 'C#', php: 'PHP',
  markdown: 'Markdown',
};

export const langLabel = (lang: string | null): string | null =>
  lang ? (LANG_LABELS[lang] ?? lang) : null;
