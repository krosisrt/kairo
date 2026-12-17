/**
 * GitHub alerts in rendered Markdown (OCU-27; owner, 2026-12-13: the preview renders them first,
 * then Add Markdown offers them): a quote whose first line is `[!NOTE]`, `[!TIP]`,
 * `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]` becomes a callout with its title. Any other quote
 * stays a quote. The colours come from the notes' scheme (`--ansi-*`, MainPanel), so they follow
 * any scheme, light or dark.
 */
import type { MarkedExtension, Tokens } from 'marked';

export const ALERT_KINDS = ['note', 'tip', 'important', 'warning', 'caution'] as const;
export type AlertKind = (typeof ALERT_KINDS)[number];

export const ALERT_TITLES: Record<AlertKind, string> = {
  note: 'Note',
  tip: 'Tip',
  important: 'Important',
  warning: 'Warning',
  caution: 'Caution',
};

// The marker alone on the quote's first line, as GitHub requires.
const MARKER = /^[ \t]*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(?:\r?\n|$)/i;
// The same marker at the start of the rendered first paragraph, with the line break after it.
const RENDERED_MARKER = /^\s*<p>\s*\[!(?:NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*(?:<br\s*\/?>)?\s*/i;

/** The alert a quote is, if it is one. */
export function alertKind(quoteText: string): AlertKind | null {
  const m = quoteText.match(MARKER);
  return m ? (m[1].toLowerCase() as AlertKind) : null;
}

/** marked's extension: `marked.use(alerts)`. */
export const alerts: MarkedExtension = {
  renderer: {
    blockquote(token: Tokens.Blockquote) {
      const kind = alertKind(token.text);
      if (!kind) return false; // an ordinary quote: marked's own rendering
      const body = this.parser
        .parse(token.tokens)
        .replace(RENDERED_MARKER, '<p>')
        .replace(/^<p>\s*<\/p>\s*/, '');
      return `<div class="md-alert md-alert-${kind}">\n<p class="md-alert-title">${ALERT_TITLES[kind]}</p>\n${body}</div>\n`;
    },
  },
};
