import { describe, it, expect } from 'vitest';
import {
  BUILTIN_SCHEMES, BUILTIN_THEMES, formatScheme, formatTheme, placeThemeSchemes, readTheme, readThemes, themeId, themeSummary,
  type Scheme,
} from '@krosis/theme-kit';
import { DEFAULT_SETTINGS, type AppSettings } from './settings';
import { defaultNotesColors } from './notesTheme';
import { settingsWithTheme, themeFromSettings } from './themes';

// The theme Skein's session made for this test: docs/align-skein/midnight-test.toml (TESTS.md, OCU-38).
const MIDNIGHT = `name = "Midnight test"
[interface]
mode = "dark"
accent = "#3b82f6"
opacity = 100
strength = 4
[colours]
follow = "interface"
[colours.light]
scheme = "graphite-light"
[colours.dark]
scheme = "midnight-test"
[colours.dark.overrides]
cursor = "#ffcc00"
[fonts]
mono = "Menlo"
mono_size = 15
[schemes.midnight-test]
name = "Midnight test"
appearance = "dark"
background = "#0a1020"
foreground = "#d8e0ff"
[schemes.midnight-test.ansi]
black = "#1c1c1c"
red = "#ef6b6b"
green = "#7fcf95"
yellow = "#e0a84e"
blue = "#8fb8e8"
magenta = "#c9a2ff"
cyan = "#6cc5ff"
white = "#d0d0d0"
bright_black = "#6b6b6b"
bright_red = "#ff8f8f"
bright_green = "#9fe0b0"
bright_yellow = "#f0c47a"
bright_blue = "#b0cff0"
bright_magenta = "#dcc0ff"
bright_cyan = "#9ad8ff"
bright_white = "#ffffff"
`;

const settings = (over: Partial<AppSettings> = {}): AppSettings => ({ ...DEFAULT_SETTINGS, notesColors: defaultNotesColors(), ...over });

describe('the themes folder, read (OCU-38)', () => {
  it('themes by name; a file that does not read is kept, with its reason', () => {
    const list = readThemes([
      { id: 'zeta', text: 'name = "Alpha"\n' },
      { id: 'broken', text: 'name = "unterminated\n' },
      { id: 'midnight-test', text: MIDNIGHT },
    ]);
    expect(list.map((e) => e.theme?.name ?? e.id)).toEqual(['Alpha', 'broken', 'Midnight test']);
    const broken = list.find((e) => e.id === 'broken')!;
    expect(broken.theme).toBeNull();
    expect(broken.problem).toBeTruthy();
  });

  it('a file name from a theme name, never one already taken nor a built-in theme’s (theme-kit 0.8.1)', () => {
    expect(themeId('Midnight look', [])).toBe('midnight-look');
    expect(themeId('Midnight look', ['midnight-look'])).toBe('midnight-look-2');
    expect(themeId('My Look! (2026)', [])).toBe('my-look-2026');
    expect(themeId('!!!', [])).toBe('theme');
    expect(themeId('Nord', [])).toBe('nord-2');
  });

  it('what a theme holds, in words: the text font is the notes’', () => {
    const { theme } = readTheme(MIDNIGHT, 'midnight-test');
    expect(themeSummary(theme, {}, { text: 'notes' })).toBe('dark · Midnight test / Graphite Light · Menlo 15');
    theme.fonts.text = 'Inter';
    expect(themeSummary(theme, {}, { text: 'notes' })).toBe('dark · Midnight test / Graphite Light · Menlo 15 · notes in Inter');
  });
});

describe('the built-in themes, applied to Kairo (OCU-45)', () => {
  it('each sets the accent and the notes’ schemes, all built in; no font, nothing to save', () => {
    expect(BUILTIN_THEMES.length).toBeGreaterThan(0);
    for (const theme of BUILTIN_THEMES) {
      const placed = placeThemeSchemes(theme, {});
      expect(placed.save).toEqual([]);
      const s = settings({ codeFont: 'Menlo', notesFont: 'Inter', fontSize: 15 });
      const out = settingsWithTheme(s, theme, placed.colours);
      expect(out.accentColor).toBe(theme.interface.accent);
      const n = out.notesColors!;
      const c = theme.colours!;
      for (const slot of ['light', 'dark', 'fixed'] as const) {
        const want = c[slot]?.scheme;
        if (want) {
          expect(n[slot].scheme).toBe(want);
          expect(BUILTIN_SCHEMES[want], `${theme.id}: ${want}`).toBeTruthy();
        }
      }
      expect(n.follow).toBe(c.follow);
      expect(out.codeFont).toBeUndefined();
      expect(out.notesFont).toBeUndefined();
      expect(out.fontSize).toBeUndefined();
      // A one-scheme theme also sets its appearance; a pair follows the interface as it is.
      expect(out.theme).toBe(theme.interface.mode);
    }
  });
});

describe('a theme made in Skein, applied to Kairo', () => {
  it('sets the interface, the dark slot with its embedded scheme, and Menlo 15; the notes font stays', () => {
    const { theme } = readTheme(MIDNIGHT, 'midnight-test');
    const placed = placeThemeSchemes(theme, {});
    expect(placed.save.map((s) => s.id)).toEqual(['midnight-test']);
    const s = settings();
    const out = settingsWithTheme(s, theme, placed.colours);
    expect(out).toMatchObject({ theme: 'dark', accentColor: '#3b82f6', windowOpacity: 100, textStrength: 4, codeFont: 'Menlo', fontSize: 15 });
    expect(out.notesFont).toBeUndefined();
    expect(out.notesColors?.follow).toBe('interface');
    expect(out.notesColors?.dark).toEqual({ scheme: 'midnight-test', overrides: { cursor: '#ffcc00' } });
    expect(out.notesColors?.light.scheme).toBe('graphite-light');
    // Kairo's own notes keys are not a theme's: they stay.
    expect(out.notesColors?.background).toBe(s.notesColors.background);
    expect(out.notesColors?.code).toBe(s.notesColors.code);
  });

  it('a scheme already there with the same colours is used as it is, under its own id', () => {
    const { theme } = readTheme(MIDNIGHT, 'midnight-test');
    const mine: Scheme = { ...theme.schemes[0]!, id: 'my-midnight' };
    const placed = placeThemeSchemes(theme, { 'my-midnight': mine });
    expect(placed.save).toEqual([]);
    expect(placed.colours?.dark?.scheme).toBe('my-midnight');
  });

  it('a size out of Kairo’s range is brought into it', () => {
    const { theme } = readTheme('[fonts]\nmono = "Menlo"\nmono_size = 40\n', 'big');
    expect(settingsWithTheme(settings(), theme, theme.colours).fontSize).toBe(24);
  });
});

describe('Save current look…, then Apply it back', () => {
  it('the saved file reads back, and applying it returns every value it holds', () => {
    const custom: Record<string, Scheme> = {};
    const mine = settings({ theme: 'light', accentColor: '#636e72', windowOpacity: 30, textStrength: 3, codeFont: 'system', notesFont: 'system', fontSize: 13 });
    const text = formatTheme(themeFromSettings(mine, custom, 'my-look', 'My look'));
    expect(text).toContain('[interface]');
    expect(text).toContain('[colours]');
    expect(text).toContain('[fonts]');
    const { theme } = readTheme(text, 'my-look');
    // Something else in between (Skein's theme), then the saved look back.
    const { theme: midnight } = readTheme(MIDNIGHT, 'midnight-test');
    const changed = { ...mine, ...settingsWithTheme(mine, midnight, placeThemeSchemes(midnight, custom).colours) };
    expect(changed.theme).toBe('dark');
    const back = { ...changed, ...settingsWithTheme(changed, theme, placeThemeSchemes(theme, custom).colours) };
    for (const k of ['theme', 'accentColor', 'windowOpacity', 'textStrength', 'codeFont', 'notesFont', 'fontSize'] as const) {
      expect(back[k], k).toEqual(mine[k]);
    }
    expect(back.notesColors).toEqual(mine.notesColors);
  });

  it('a custom scheme the look uses goes into the file, whole', () => {
    const { theme: midnight } = readTheme(MIDNIGHT, 'midnight-test');
    const scheme = midnight.schemes[0]!;
    const s = settings();
    s.notesColors = { ...s.notesColors, dark: { scheme: scheme.id } };
    const t = themeFromSettings(s, { [scheme.id]: scheme }, 'x', 'X');
    expect(t.schemes.map((x) => x.id)).toEqual([scheme.id]);
    expect(formatTheme(t)).toContain(`[schemes.${scheme.id}]`);
    expect(formatScheme(t.schemes[0]!)).toBe(formatScheme(scheme));
  });
});
