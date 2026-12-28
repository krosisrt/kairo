/**
 * `{{ask:Label}}` and ``{{ask:Label:`default`}}``, in a query and in a macro (owner, 2026-12-27). The
 * default is shown in the empty field, in grey, and is the value when nothing is typed. The backticks fence it: all between
 * them is taken exactly as written, quotes, backslashes, braces and all, up to the first backtick with
 * `}}` right after it. Without them a colon is part of the label, as it always was.
 */

/** An ask with a default, as a RegExp's source: on one line. Tried at every place of a long text it
 *  takes too long: that is `askAt`. */
export const ASK_WITH_DEFAULT = String.raw`\{\{ask:(?:(?!:\x60)[^{}\n])*:\x60(?:(?!\x60\}\})[^\n])*\x60\}\}`;

/** What stands between the braces; null: it asks nothing. Without a name the label is empty. */
export function askOf(inside: string): { label: string; fallback: string } | null {
  if (!inside.startsWith('ask:')) return null;
  const m = /^ask:((?:(?!:`)[^{}\n])*):`([^\n]*)`$/.exec(inside);
  return m ? { label: m[1]!.trim(), fallback: m[2]! } : { label: inside.slice(4).trim(), fallback: '' };
}

/** The ask with a default that stands at `from`, `to` its end; null: none does. `seen`: one object for
 *  all the questions about a text, asked from its start on, so that no part is searched twice. */
export function askAt(text: string, from: number, seen: { close?: number; line?: number }): { label: string; fallback: string; to: number } | null {
  if (!text.startsWith('{{ask:', from)) return null;
  const label = /[^{}\n]*?:`/y;
  label.lastIndex = from + 6;
  if (!label.test(text)) return null;
  const at = label.lastIndex;
  const next = (what: string, was = -1) => (was >= at ? was : (text.indexOf(what, at) + 1 || Infinity) - 1);
  seen.close = next('`}}', seen.close);
  seen.line = next('\n', seen.line);
  return seen.close < seen.line ? { label: text.slice(from + 6, at - 2), fallback: text.slice(at, seen.close), to: seen.close + 3 } : null;
}
