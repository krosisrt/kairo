/**
 * Themes (theme-kit TK12, DESIGN §3a; OCU-38): the whole look in one file, the same file for
 * Kairo and Skein. Reading the folder and naming what a theme holds are theme-kit's now
 * (`readThemes`, `themeSummary`; 0.8.1); here is the mapping between a theme and Kairo's settings (DESIGN §3a,
 * "Kairo `theme`, `accentColor`, `windowOpacity`, `textStrength`, `notesColors`, `codeFont` and
 * `notesFont` with their sizes"). Kairo has one size for the notes and the code (`fontSize`).
 */
import {
  clampOpacity,
  clampStrength,
  schemesNamed,
  type Scheme,
  type Theme,
  type ThemeColours,
} from '@krosis/theme-kit';
import type { AppSettings } from './settings';
import type { NotesColors } from './notesTheme';

/** The look as it is now, as a theme: Save current look…. Kairo's own notes keys (the
 *  background, the code colours) are not a theme's. */
export function themeFromSettings(
  s: AppSettings,
  custom: Readonly<Record<string, Scheme>>,
  id: string,
  name: string,
): Theme {
  const n = s.notesColors;
  const colours: ThemeColours = JSON.parse(
    JSON.stringify({ follow: n.follow, light: n.light, dark: n.dark, fixed: n.fixed, minContrast: n.minContrast }),
  );
  if (n.palette256) colours.palette256 = n.palette256;
  if (n.opacity !== undefined) colours.opacity = n.opacity;
  return {
    id,
    name,
    interface: { mode: s.theme, accent: s.accentColor, opacity: s.windowOpacity, strength: clampStrength(s.textStrength) },
    colours,
    fonts: { mono: s.codeFont, monoSize: s.fontSize, text: s.notesFont, textSize: s.fontSize },
    schemes: schemesNamed(colours, custom),
  };
}

/**
 * What applying a theme changes, and only that (every section of a theme is optional). `colours`
 * is the theme's with its schemes placed among the user's own (theme-kit `placeThemeSchemes`).
 * One size for notes and code: the theme's text size, else its mono size (a theme from Skein).
 */
export function settingsWithTheme(s: AppSettings, theme: Theme, colours: ThemeColours | undefined): Partial<AppSettings> {
  const out: Partial<AppSettings> = {};
  const i = theme.interface;
  if (i.mode) out.theme = i.mode;
  if (i.accent) out.accentColor = i.accent;
  if (i.opacity !== undefined) out.windowOpacity = clampOpacity(i.opacity);
  if (i.strength !== undefined) out.textStrength = clampStrength(i.strength);
  if (colours) {
    const next: NotesColors = { ...s.notesColors };
    if (colours.follow) next.follow = colours.follow;
    for (const slot of ['light', 'dark', 'fixed'] as const) {
      const v = colours[slot];
      if (v) next[slot] = v;
    }
    if (colours.minContrast !== undefined) next.minContrast = colours.minContrast;
    if (colours.palette256) next.palette256 = colours.palette256;
    if (colours.opacity !== undefined) next.opacity = colours.opacity;
    out.notesColors = next;
  }
  const f = theme.fonts;
  if (f.mono) out.codeFont = f.mono;
  if (f.text) out.notesFont = f.text;
  const size = f.textSize ?? f.monoSize;
  if (size !== undefined) out.fontSize = Math.min(24, Math.max(10, Math.round(size)));
  return out;
}
