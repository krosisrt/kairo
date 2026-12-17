/**
 * Syntax colours for CodeMirror, drawn from the `--hl-*` custom properties
 * (see syntaxTheme.ts), so the palette, its light/dark values and the settings
 * viewer stay in one place.
 *
 * Plain identifiers stay in the body text colour.
 */
import { HighlightStyle } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';

const v = (name: string) => `var(--hl-${name})`;

export const kairoHighlightStyle = HighlightStyle.define([
  { tag: [t.keyword, t.controlKeyword, t.definitionKeyword, t.moduleKeyword, t.operatorKeyword, t.modifier,
          t.bool, t.null, t.atom, t.self], color: v('keyword') },
  { tag: [t.string, t.special(t.string), t.character, t.regexp, t.escape], color: v('string') },
  { tag: [t.number, t.integer, t.float], color: v('number') },
  { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], color: v('comment'), fontStyle: 'italic' },
  { tag: [t.function(t.variableName), t.function(t.definition(t.variableName)), t.function(t.propertyName)],
    color: v('title') },
  { tag: [t.typeName, t.className, t.namespace, t.standard(t.variableName), t.standard(t.typeName)],
    color: v('type') },
  { tag: [t.attributeName, t.definition(t.propertyName)], color: v('attr') },
  { tag: t.propertyName, color: v('property') },
  { tag: [t.special(t.variableName), t.labelName], color: v('variable') },
  { tag: t.tagName, color: v('name') },
  { tag: [t.angleBracket], color: v('tag') },
  { tag: [t.meta, t.documentMeta, t.annotation, t.processingInstruction], color: v('meta') },
  { tag: [t.heading, t.heading1, t.heading2, t.heading3, t.heading4, t.heading5, t.heading6],
    color: v('section'), fontWeight: '600' },
  { tag: t.list, color: v('bullet') },
  { tag: t.monospace, color: v('code') },
  { tag: [t.link, t.url], color: v('link'), textDecoration: 'underline' },
  { tag: t.deleted, color: v('deletion') },
  { tag: t.inserted, color: v('addition') },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strong, fontWeight: '600' },
]);
