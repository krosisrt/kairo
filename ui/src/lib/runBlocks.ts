/**
 * ▶ on shell code blocks in the Markdown preview: which blocks get one, and
 * what each runs. It runs through Tools › Run Selection in Terminal's path.
 *
 * The text that runs comes from the document's own Markdown source, the fenced
 * blocks its lexer finds, never from the rendered page. A button goes on a
 * rendered block only when its text is exactly one of those fences, in order.
 * So raw HTML in the document can't add a runnable block, or one that shows
 * one command and runs another. The buttons are made here after sanitizing,
 * so no markup in the document can be one.
 */
import type { Token, Tokens } from 'marked';

export const SHELL_LANGS = new Set(['sh', 'bash', 'zsh', 'shell', 'console']);

export interface ShellBlock {
  lang: string;
  /** The fence's contents, as the lexer gives them (no trailing newline). */
  text: string;
}

/** The fence's language: its info string's first word, lower-cased. */
function langOf(info: string | undefined): string {
  return (info ?? '').trim().split(/\s+/)[0].toLowerCase();
}

/**
 * The fenced shell blocks in document order, nested ones (in lists, quotes)
 * included. `walk` is marked's `walkTokens`.
 */
export function shellBlocks(
  tokens: Token[],
  walk: (tokens: Token[], cb: (t: Token) => void) => unknown,
): ShellBlock[] {
  const out: ShellBlock[] = [];
  walk(tokens, (t) => {
    if (t.type !== 'code') return;
    const code = t as Tokens.Code;
    if (code.codeBlockStyle === 'indented') return;
    const lang = langOf(code.lang);
    if (SHELL_LANGS.has(lang)) out.push({ lang, text: code.text });
  });
  return out;
}

/**
 * What a block runs. Blank lines at either end go. In a `console` block that
 * shows prompts, only the prompted lines run (and their `\` continuations),
 * without the `$ ` prompt; the rest is output.
 */
export function commandsOf(block: ShellBlock): string {
  let lines = block.text.replace(/\r\n?/g, '\n').split('\n');
  if (block.lang === 'console' && lines.some((l) => /^\s*\$ /.test(l))) {
    const kept: string[] = [];
    let continued = false;
    for (const l of lines) {
      const m = /^\s*\$ (.*)$/.exec(l);
      if (m) kept.push(m[1]);
      else if (continued) kept.push(l);
      else continue;
      continued = /\\$/.test(kept[kept.length - 1]);
    }
    lines = kept;
  }
  while (lines.length && !lines[0].trim()) lines.shift();
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
  return lines.join('\n');
}

/** A rendered `<code>`'s language, from marked's `language-…` class. */
function renderedLang(code: Element): string | null {
  for (const c of code.classList) {
    if (c.startsWith('language-')) return c.slice('language-'.length).toLowerCase();
  }
  return null;
}

/**
 * Pair each rendered shell block under `root` with the fence it shows, in
 * order. A rendered block whose text matches no remaining fence gets nothing.
 */
export function matchBlocks(root: ParentNode, blocks: ShellBlock[]): { pre: HTMLElement; block: ShellBlock }[] {
  const out: { pre: HTMLElement; block: ShellBlock }[] = [];
  let next = 0;
  for (const code of root.querySelectorAll('pre > code')) {
    if (next >= blocks.length) break;
    const lang = renderedLang(code);
    if (!lang || !SHELL_LANGS.has(lang)) continue;
    const shown = (code.textContent ?? '').replace(/\n$/, '');
    // A forged block matches no fence. It is skipped, and the fences after it still pair up.
    const i = blocks.findIndex((b, k) => k >= next && b.lang === lang && b.text === shown);
    if (i < 0) continue;
    out.push({ pre: code.parentElement as HTMLElement, block: blocks[i] });
    next = i + 1;
  }
  return out;
}

/** The ▶ buttons' class; anything with it in the document's own markup is removed first. */
export const RUN_BUTTON_CLASS = 'kairo-run-block';

/**
 * Put a ▶ button on each matched block under `root`, calling `onRun` with what
 * the block runs. Returns how many it added.
 */
export function addRunButtons(
  root: ParentNode,
  blocks: ShellBlock[],
  title: string,
  onRun: (text: string) => void,
): number {
  for (const old of root.querySelectorAll(`.${RUN_BUTTON_CLASS}`)) old.remove();
  let n = 0;
  for (const { pre, block } of matchBlocks(root, blocks)) {
    const text = commandsOf(block);
    if (!text) continue;
    const button = pre.ownerDocument.createElement('button');
    button.type = 'button';
    button.className = RUN_BUTTON_CLASS;
    button.textContent = '▶';
    button.title = title;
    button.setAttribute('aria-label', title);
    button.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      onRun(text);
    });
    pre.classList.add('kairo-runnable');
    pre.appendChild(button);
    n++;
  }
  return n;
}
