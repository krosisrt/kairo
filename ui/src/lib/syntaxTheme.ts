/**
 * The code colours' names, as data.
 *
 * The editor's highlight style (lib/editor/highlight.ts) colours each token
 * kind from a `--hl-*` custom property. Those are part of the notes content
 * (lib/notesTheme.ts): Kairo classic (VS Code Light+ / Dark+) by default, or
 * the scheme's own. The colours live in theme-kit (the Kairo classic schemes'
 * `[syntax]`); this table adds what the settings' palette viewer shows.
 */

import { type SyntaxName, SYNTAX_STYLE, classicSyntax } from '@krosis/theme-kit';

export interface SyntaxToken {
  /** CSS custom property, without the leading `--`. */
  varName: string;
  /** Human label shown in the settings palette viewer. */
  label: string;
  /** Short sample rendered in the token's own colour. */
  sample: string;
  /** Kairo classic's colours. */
  light: string;
  dark:  string;
  italic?:    boolean;
  bold?:      boolean;
  underline?: boolean;
}

const KINDS: [SyntaxName, string, string][] = [
  ['keyword',        'Keyword / operator',    'return'],
  ['string',         'String / regex',        '"text"'],
  ['number',         'Number',                '42'],
  ['comment',        'Comment',               '# note'],
  ['title',          'Function / class name', 'doThing()'],
  ['type',           'Type / built-in',       'String'],
  ['attr',           'Attribute / key',       'host:'],
  ['name',           'Name',                  'server'],
  ['tag',            'Tag',                   '<div>'],
  ['variable',       'Variable / parameter',  '$path'],
  ['property',       'Property',              '.length'],
  ['meta',           'Meta / preprocessor',   '#!/bin/sh'],
  // Dark deviates from VS Code Dark+ here: its #569cd6 was all but identical to
  // the key colour (#9cdcfe), so a TOML/INI section header didn't separate from
  // the keys underneath it. Light keeps the stock maroon, which already contrasts.
  ['section',        'Section heading',       '[section]'],
  ['selector-tag',   'CSS selector (tag)',    'body'],
  ['selector-id',    'CSS selector (id)',     '#main'],
  ['selector-class', 'CSS selector (class)',  '.row'],
  ['bullet',         'List bullet',           '- item'],
  ['code',           'Inline code',           '`code`'],
  ['link',           'Link',                  'https://…'],
  ['deletion',       'Diff removed',          '- old'],
  ['addition',       'Diff added',            '+ new'],
];

const LIGHT = classicSyntax('light');
const DARK = classicSyntax('dark');

export const SYNTAX_TOKENS: SyntaxToken[] = KINDS.map(([kind, label, sample]) => ({
  varName: `hl-${kind}`,
  label,
  sample,
  light: LIGHT[kind],
  dark: DARK[kind],
  ...SYNTAX_STYLE[kind],
}));
