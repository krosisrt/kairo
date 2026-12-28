/**
 * The parts of the guide that repeat the code, made from it: `node ui/scripts/guide.mjs` writes them
 * between their marks, and a test fails when one is old. Not part of the app.
 */
import { COMMANDS } from '../commands';
import { SHORTCUTS, keysAt, shown, usual, type Os, type Shortcut } from '../shortcuts';
import { SHORTCUT_GROUPS } from '../shortcutWords';

/** A key in a table: Markdown reads a lone backslash as the start of an escape. */
const kbd = (keys: string, os: Os) => `<kbd>${shown(keys, os).replace(/[\\|]/g, '\\$&')}</kbd>`;
const cell = (keys: string[], os: Os) => keys.map((k) => kbd(k, os)).join(' or ');
const table = (head: string[], rows: string[][]) => [head, head.map(() => '---'), ...rows].map((r) => `| ${r.join(' | ')} |`).join('\n');

function shortcuts(): string {
  const byId = new Map(SHORTCUTS.map((s) => [s.id, s]));
  const row = (s: Shortcut, words: string) => {
    const there = keysAt(s, 'linux', 'terminal', {});
    const linux = usual(s, 'linux', {});
    return [words, cell(usual(s, 'mac', {}), 'mac'), s.where === 'terminal' ? '' : cell(linux, 'linux'), cell(there, 'linux')];
  };
  return SHORTCUT_GROUPS.map((g) => {
    const rows = Object.entries(g.items).flatMap(([id, words]) => {
      const s = byId.get(id);
      return s ? [row(s, words)] : [];
    });
    return `### ${g.title}\n\n${table(['What it does', 'Mac', 'Linux', 'Linux, in a terminal'], rows)}`;
  }).join('\n\n');
}

function commands(): string {
  const first = (id: string, os: Os) => {
    const s = SHORTCUTS.find((x) => x.id === id);
    if (!s) return '';
    return cell((s.where === 'terminal' && os === 'linux' ? keysAt(s, os, 'terminal', {}) : usual(s, os, {})).slice(0, 1), os);
  };
  const menus = [...new Set(COMMANDS.map((c) => c.menu))];
  return menus.map((menu) => {
    const rows = COMMANDS.filter((c) => c.menu === menu).map((c) => [
      `**${c.label}**`, first(c.id, 'mac'), first(c.id, 'linux'), c.editor ? 'A text in front' : c.database ? 'A terminal or a database in front' : c.terminal ? 'A terminal in front' : '',
    ]);
    return `### ${menu}\n\n${table(['Command', 'Mac', 'Linux', 'Needs'], rows)}`;
  }).join('\n\n');
}

const BLOCKS: Record<string, () => string> = { shortcuts, commands };

/** The page with its generated parts made again. */
export function withGenerated(text: string): string {
  return text.replace(/(<!-- generated:start ([a-z-]+) -->\n)[\s\S]*?(<!-- generated:end \2 -->)/g, (_, start: string, name: string, end: string) => {
    const make = BLOCKS[name];
    if (!make) throw new Error(`nothing makes the generated part ${name}`);
    return `${start}\n${make()}\n\n${end}`;
  });
}
