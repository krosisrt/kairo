/**
 * The notes content (theme-kit DESIGN §2 layer 2, T11; TK4b): the editor and
 * the preview take a colour scheme the way Skein's terminal does. The
 * interface around them stays theme-kit's interface layer (lib/theme.ts).
 *
 * `notesColors` is theme-kit's `ContentColors` plus two choices of Kairo's:
 *   background  "window": the notes sit on the window's own surface (today's
 *               look); "scheme": they paint the scheme's background.
 *   code        "classic": Kairo's code colours (VS Code Light+ / Dark+, T6);
 *               "scheme": the scheme's syntax colours.
 *
 * Kairo classic is "Kairo as it looked before 0.18", so until a colour is
 * changed its text is the interface's text strength and its selection is the
 * accent tint. The defaults are Skein's (Graphite), see defaultNotesColors.
 */

import {
  type Appearance,
  type ContentColors,
  type InterfaceOptions,
  type Overrides,
  type ResolvedScheme,
  type Scheme,
  type SchemeSlot,
  FAMILY_SURFACES,
  KAIRO_CONTENT_DEFAULTS,
  SKEIN_CONTENT_DEFAULTS,
  clampOpacity,
  contentOpacity,
  contentProperties,
  hex6,
  interfaceProperties,
  interfaceText,
  isAnsiName,
  mix,
  resolve,
  windowOpacity,
  ensureContrast,
} from '@krosis/theme-kit';

export interface NotesColors extends ContentColors {
  background: 'window' | 'scheme';
  code: 'classic' | 'scheme';
}

export type NotesSlot = 'light' | 'dark' | 'fixed';
const SLOTS: readonly NotesSlot[] = ['light', 'dark', 'fixed'];

/**
 * The defaults (owner, 2026-12-12: both apps default to the same style): Skein's own, the
 * Graphite schemes following the interface, on the scheme's background, with the code colours
 * built from the scheme. Kairo classic on the window (the look before 0.18) is one choice away.
 */
export function defaultNotesColors(): NotesColors {
  const d = SKEIN_CONTENT_DEFAULTS;
  return {
    follow: 'interface',
    light: { scheme: d.light.scheme },
    dark: { scheme: d.dark.scheme },
    fixed: { scheme: d.fixed.scheme },
    minContrast: 1,
    palette256: 'standard',
    opacity: 'window',
    background: 'scheme',
    code: 'scheme',
  };
}

/** Kairo as it looked before 0.18: Kairo classic on the window, classic code colours. */
export function classicNotesColors(): NotesColors {
  const d = KAIRO_CONTENT_DEFAULTS;
  return {
    ...defaultNotesColors(),
    light: { scheme: d.light.scheme },
    dark: { scheme: d.dark.scheme },
    fixed: { scheme: d.fixed.scheme },
    background: 'window',
    code: 'classic',
  };
}

/** What the notes need from the settings. */
export interface NotesSettings {
  notesColors: NotesColors;
  /** A family name, or "system" (T7). */
  notesFont: string;
  codeFont: string;
}

function isObject(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

/** Only `#rrggbb` colours, known ANSI names and palette numbers 16-255 survive. */
function cleanOverrides(v: unknown): Overrides | undefined {
  if (!isObject(v)) return undefined;
  const out: Overrides = {};
  for (const k of ['background', 'foreground', 'cursor', 'selection'] as const) {
    const c = typeof v[k] === 'string' ? hex6(v[k] as string) : undefined;
    if (c) out[k] = c;
  }
  if (isObject(v.ansi)) {
    const ansi: NonNullable<Overrides['ansi']> = {};
    for (const [k, c] of Object.entries(v.ansi)) {
      const h = typeof c === 'string' ? hex6(c) : undefined;
      if (isAnsiName(k) && h) ansi[k] = h;
    }
    if (Object.keys(ansi).length) out.ansi = ansi;
  }
  if (isObject(v.palette)) {
    const palette: Record<number, string> = {};
    for (const [k, c] of Object.entries(v.palette)) {
      const n = Number(k);
      const h = typeof c === 'string' ? hex6(c) : undefined;
      if (Number.isInteger(n) && n >= 16 && n <= 255 && h) palette[n] = h;
    }
    if (Object.keys(palette).length) out.palette = palette;
  }
  return Object.keys(out).length ? out : undefined;
}

/**
 * Stored `notesColors` (anything: absent, hand-edited, from a later version)
 * as valid settings. What is missing or wrong is the default. Colours are
 * interpolated into styles, so only plain hex values are kept.
 */
export function notesColorsFrom(value: unknown): NotesColors {
  const d = defaultNotesColors();
  if (!isObject(value)) return d;
  const slot = (name: NotesSlot): SchemeSlot => {
    const s = value[name];
    if (!isObject(s) || typeof s.scheme !== 'string' || !s.scheme.trim()) return d[name];
    const overrides = cleanOverrides(s.overrides);
    return overrides ? { scheme: s.scheme.trim(), overrides } : { scheme: s.scheme.trim() };
  };
  const min = Number(value.minContrast);
  return {
    follow: value.follow === 'fixed' ? 'fixed' : 'interface',
    light: slot('light'),
    dark: slot('dark'),
    fixed: slot('fixed'),
    minContrast: min >= 1 && min <= 21 ? min : 1,
    palette256: value.palette256 === 'generated' ? 'generated' : 'standard',
    opacity: typeof value.opacity === 'number' && Number.isFinite(value.opacity) ? clampOpacity(value.opacity) : 'window',
    background: value.background === 'window' ? 'window' : value.background === 'scheme' ? 'scheme' : d.background,
    code: value.code === 'classic' ? 'classic' : value.code === 'scheme' ? 'scheme' : d.code,
  };
}

/** A stored font family as one: a name of reasonable length, else "system". */
export function fontFrom(value: unknown): string {
  if (typeof value !== 'string') return 'system';
  const f = value.replace(/['"\\;{}]/g, '').trim();
  return f && f.length <= 80 ? f : 'system';
}

export function isClassic(id: string): boolean {
  return id === 'kairo-classic-light' || id === 'kairo-classic-dark';
}

/** The accent tint Kairo has always selected text with (CodeEditor.svelte). */
export const ACCENT_SELECTION = 'color-mix(in srgb, var(--accent, #007aff) 30%, transparent)';

export interface ResolvedNotes extends ResolvedScheme {
  /** The text follows Interface › Text strength (Kairo classic, text not changed). */
  textFromInterface: boolean;
  /** The selection is the accent tint (Kairo classic, selection not changed). */
  selectionFromAccent: boolean;
}

/**
 * The scheme the notes draw for the interface shown, with Kairo classic's two
 * rules applied: its text is the text strength step and its cursor that text,
 * its selection the accent tint, each until the user changes that colour.
 */
export function resolveNotes(
  colors: NotesColors,
  mode: Appearance,
  strength: unknown,
  accent?: string,
  custom?: Readonly<Record<string, Scheme>>,
): ResolvedNotes {
  // A scheme that is not found (a custom file since deleted) falls back to Graphite, `missing`.
  const r = resolve(colors, mode, { custom });
  const key = colors.follow === 'fixed' ? 'fixed' : mode;
  const o = colors[key]?.overrides ?? {};
  const classic = isClassic(r.id);
  const textFromInterface = classic && !o.foreground;
  const selectionFromAccent = classic && !o.selection;
  const out: ResolvedNotes = { ...r, textFromInterface, selectionFromAccent };
  if (textFromInterface) out.foreground = interfaceText(r.appearance, strength).primary;
  if (classic && !o.cursor) out.cursor = out.foreground;
  // What the tint looks like on the background, for the settings' colour field.
  if (selectionFromAccent && accent && hex6(accent)) {
    out.selection = mix(notesBackground(colors, r, mode), hex6(accent) as string, 0.3);
  }
  return out;
}

/** The solid colour the notes are drawn on: the window's panel, or the scheme's background. */
export function notesBackground(colors: NotesColors, resolved: ResolvedScheme, mode: Appearance): string {
  return colors.background === 'scheme' ? resolved.background : FAMILY_SURFACES[mode].panel;
}

export interface NotesPaint {
  /** CSS custom properties for `<html>`. */
  props: Record<string, string>;
  /** `data-*` attributes for `<html>` (without the prefix). */
  data: Record<string, string>;
}

/** The interface tokens the notes redefine around themselves when they paint a scheme background. */
const UI_ALIASES = ['--text-primary', '--text-secondary', '--text-snippet', '--bg-code', '--border-subtle', '--border-divider'];

/**
 * Everything the notes are painted from, for the interface shown:
 *
 * - theme-kit's content properties (`--content-bg`, `--content-fg`,
 *   `--content-cursor`, `--content-selection`, `--ansi-0…15`, `--hl-*`,
 *   `--content-font`, `--content-code-font`);
 * - with a scheme background, the secondary colours derived from it
 *   (`--content-fg-2`, `--content-fg-3`, `--content-code-bg`,
 *   `--content-line`, `--content-line-2`, `--content-line-numbers`), and the interface's own values as
 *   `--ui-*`, for interface parts that float over the notes;
 * - `data-notes-bg` ("window" | "scheme"), `data-notes-surface` ("own" when the
 *   notes paint their own surface: a scheme background, or their own opacity)
 *   and `data-notes-selection` ("accent" | "scheme").
 */
export function notesPaint(
  s: NotesSettings,
  mode: Appearance,
  options: InterfaceOptions,
  accent?: string,
  custom?: Readonly<Record<string, Scheme>>,
): NotesPaint {
  const colors = s.notesColors;
  const resolved = resolveNotes(colors, mode, options.strength, accent, custom);
  const own = colors.background === 'scheme';
  const bg = notesBackground(colors, resolved, mode);
  const opacity = contentOpacity(colors.opacity, mode, options);
  const props = contentProperties(resolved, {
    // Classic code colours are per interface; on a scheme background, per the scheme's.
    code: colors.code,
    interface: own ? resolved.appearance : mode,
    background: bg,
    opacity,
    font: s.notesFont,
    codeFont: s.codeFont,
    fontKind: 'text',
  });
  if (resolved.selectionFromAccent) props['--content-selection'] = ACCENT_SELECTION;
  // Links: the accent, moved until it reads as text on what the notes are painted on.
  props['--content-link'] = ensureContrast((accent && hex6(accent)) || '#007aff', bg, 4.5);
  props['--content-color-scheme'] = own ? resolved.appearance : mode;

  if (own) {
    const fg = props['--content-fg'] as string;
    const dark = resolved.appearance === 'dark';
    props['--content-fg-2'] = mix(fg, bg, 0.4);
    props['--content-fg-3'] = mix(fg, bg, 0.22);
    props['--content-code-bg'] = mix(bg, fg, dark ? 0.07 : 0.05);
    props['--content-line'] = mix(bg, fg, 0.2);
    props['--content-line-2'] = mix(bg, fg, 0.14);
    // Behind the line numbers: the scheme's own colour at 85 %, which dims the text under them.
    props['--content-line-numbers'] = `${bg}d9`;
    const ui = interfaceProperties(mode, options);
    for (const name of UI_ALIASES) props[`--ui-${name.slice(2)}`] = ui[name] as string;
  }

  return {
    props,
    data: {
      notesBg: colors.background,
      notesSurface: own || opacity !== windowOpacity(mode, options) ? 'own' : 'window',
      notesSelection: resolved.selectionFromAccent ? 'accent' : 'scheme',
    },
  };
}

/** The properties only a scheme background sets: removed when the notes go back on the window. */
export const OWN_SURFACE_PROPS = [
  '--content-fg-2', '--content-fg-3', '--content-code-bg', '--content-line', '--content-line-2', '--content-line-numbers',
  ...UI_ALIASES.map((n) => `--ui-${n.slice(2)}`),
];

export { SLOTS as NOTES_SLOTS };
