import { describe, expect, it } from 'vitest';
import { FAMILY_SURFACES, contrastRatio, TEXT_RAMP, classicSyntax, fontStack } from '@krosis/theme-kit';
import {
  ACCENT_SELECTION,
  type NotesSettings,
  classicNotesColors,
  defaultNotesColors,
  fontFrom,
  notesColorsFrom,
  notesPaint,
  resolveNotes,
} from './notesTheme';
import { SYNTAX_TOKENS } from './syntaxTheme';

/** Kairo classic on the window: the look before 0.18, which these cases pin. */
const settings = (patch: Partial<NotesSettings['notesColors']> = {}): NotesSettings => ({
  notesColors: { ...classicNotesColors(), ...patch },
  notesFont: 'system',
  codeFont: 'system',
});
/** macOS, the OS in the mode shown, the window at 30 %. */
const mac = (dark: boolean, strength = 3) => ({ osDark: dark, opacity: 30, strength, material: true });

describe('Kairo classic on the window looks as before TK4b', () => {
  for (const mode of ['light', 'dark'] as const) {
    const paint = notesPaint(settings(), mode, mac(mode === 'dark'), '#007AFF');

    it(`${mode}: the notes stay on the window's surface`, () => {
      expect(paint.data).toEqual({ notesBg: 'window', notesSurface: 'window', notesSelection: 'accent' });
      expect(paint.props['--content-fg-2']).toBeUndefined();
    });

    it(`${mode}: the text is the interface's Normal step, the cursor that text`, () => {
      expect(paint.props['--content-fg']).toBe(TEXT_RAMP[mode][2]!.primary);
      expect(paint.props['--content-cursor']).toBe(TEXT_RAMP[mode][2]!.primary);
    });

    it(`${mode}: the selection is the accent tint`, () => {
      expect(paint.props['--content-selection']).toBe(ACCENT_SELECTION);
    });

    it(`${mode}: the code colours are Kairo classic's`, () => {
      const classic = classicSyntax(mode);
      for (const t of SYNTAX_TOKENS) expect(paint.props[`--${t.varName}`]).toBe(t[mode]);
      expect(paint.props['--hl-keyword']).toBe(classic.keyword);
    });

    it(`${mode}: the fonts are the ones app.css names`, () => {
      expect(paint.props['--content-font']).toBe("-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif");
      expect(paint.props['--content-code-font']).toBe("'SF Mono', 'Fira Code', 'Cascadia Code', Consolas, monospace");
    });
  }

  it('keeps the code colours Kairo shipped (VS Code Light+ / Dark+, and the section orange)', () => {
    const by = (name: string) => SYNTAX_TOKENS.find((t) => t.varName === name)!;
    expect(by('hl-keyword')).toMatchObject({ light: '#0000ff', dark: '#569cd6' });
    expect(by('hl-string')).toMatchObject({ light: '#a31515', dark: '#ce9178' });
    expect(by('hl-comment')).toMatchObject({ light: '#008000', dark: '#6a9955', italic: true });
    expect(by('hl-section')).toMatchObject({ light: '#800000', dark: '#ff9e5e', bold: true });
    expect(by('hl-link')).toMatchObject({ light: '#0451a5', dark: '#9cdcfe', underline: true });
    expect(SYNTAX_TOKENS).toHaveLength(21);
  });

  it('follows the text strength, as the notes always have', () => {
    for (const strength of [1, 2, 3, 4, 5]) {
      const p = notesPaint(settings(), 'dark', mac(true, strength)).props;
      expect(p['--content-fg']).toBe(TEXT_RAMP.dark[strength - 1]!.primary);
    }
  });
});

describe('Kairo classic gives way to a chosen colour', () => {
  it('a text colour replaces the text strength; the cursor follows it', () => {
    const s = settings({ dark: { scheme: 'kairo-classic-dark', overrides: { foreground: '#ffeecc' } } });
    const r = resolveNotes(s.notesColors, 'dark', 5);
    expect(r.textFromInterface).toBe(false);
    expect(r.foreground).toBe('#ffeecc');
    expect(r.cursor).toBe('#ffeecc');
  });

  it('a selection colour replaces the accent tint', () => {
    const s = settings({ dark: { scheme: 'kairo-classic-dark', overrides: { selection: '#335577' } } });
    const paint = notesPaint(s, 'dark', mac(true));
    expect(paint.props['--content-selection']).toBe('#335577');
    expect(paint.data.notesSelection).toBe('scheme');
  });

  it('another scheme brings its own text and selection', () => {
    const s = settings({ dark: { scheme: 'dracula' } });
    const r = resolveNotes(s.notesColors, 'dark', 5);
    expect(r.textFromInterface).toBe(false);
    expect(r.selectionFromAccent).toBe(false);
    expect(r.foreground).toBe(r.scheme.foreground);
  });
});

describe('a scheme background', () => {
  const s = settings({ background: 'scheme', dark: { scheme: 'dracula' }, code: 'scheme' });
  const paint = notesPaint(s, 'dark', mac(true));
  const r = resolveNotes(s.notesColors, 'dark', 3);

  it('paints the scheme colour at the window opacity, as its own surface', () => {
    expect(paint.data.notesBg).toBe('scheme');
    expect(paint.data.notesSurface).toBe('own');
    expect(paint.props['--content-bg']).toMatch(/^rgb\(.* \/ 30%\)$/);
  });

  it('is solid where nothing shows through', () => {
    expect(notesPaint(s, 'dark', { ...mac(true), material: false }).props['--content-bg']).toBe(r.background);
    // A forced Dark on a light system: the material follows the OS.
    expect(notesPaint(s, 'dark', mac(false)).props['--content-bg']).toBe(r.background);
  });

  it('takes the code colours from the scheme, and derives the quiet colours', () => {
    expect(paint.props['--hl-keyword']).toBe(r.syntax.keyword);
    for (const name of ['--content-fg-2', '--content-fg-3', '--content-code-bg', '--content-line', '--content-line-2']) {
      expect(paint.props[name]).toMatch(/^#[0-9a-f]{6}$/);
    }
    expect(paint.props['--ui-text-primary']).toBe(TEXT_RAMP.dark[2]!.primary);
  });

  it('dims the text under the line numbers with its own colour, dark or light', () => {
    expect(paint.props['--content-line-numbers']).toBe(`${r.background}d9`);
    const light = notesPaint(settings({ background: 'scheme' }), 'light', mac(false)).props['--content-line-numbers'];
    expect(light).toMatch(/^#[0-9a-f]{6}d9$/);
    expect(notesPaint(settings({ background: 'window' }), 'light', mac(false)).props['--content-line-numbers']).toBeUndefined();
  });

  it('uses classic code colours for the scheme\'s own appearance', () => {
    // One dark scheme always, under a light interface: light code colours would not read on it.
    const fixed = settings({ follow: 'fixed', fixed: { scheme: 'dracula' }, background: 'scheme' });
    expect(notesPaint(fixed, 'light', mac(false)).props['--hl-keyword']).toBe(classicSyntax('dark').keyword);
    expect(notesPaint(fixed, 'light', mac(false)).props['--content-color-scheme']).toBe('dark');
  });
});

describe('the notes opacity', () => {
  it('"window" stacks nothing: the notes stay on the window\'s surface', () => {
    expect(notesPaint(settings({ opacity: 'window' }), 'dark', mac(true)).data.notesSurface).toBe('window');
  });

  it('its own value paints the panel colour at that opacity', () => {
    const paint = notesPaint(settings({ opacity: 80 }), 'dark', mac(true));
    expect(paint.data).toMatchObject({ notesBg: 'window', notesSurface: 'own' });
    expect(paint.props['--content-bg']).toMatch(/ \/ 80%\)$/);
    expect(notesPaint(settings({ opacity: 100 }), 'dark', mac(true)).props['--content-bg']).toBe(FAMILY_SURFACES.dark.panel);
  });

  it('equal to the window\'s is the window\'s surface again', () => {
    expect(notesPaint(settings({ opacity: 30 }), 'dark', mac(true)).data.notesSurface).toBe('window');
  });
});

describe('the minimum contrast guard', () => {
  it('lifts text that is too dim for the background drawn', () => {
    const dim = settings({ minContrast: 7, dark: { scheme: 'kairo-classic-dark', overrides: { foreground: '#444444' } } });
    const off = settings({ minContrast: 1, dark: { scheme: 'kairo-classic-dark', overrides: { foreground: '#444444' } } });
    expect(notesPaint(off, 'dark', mac(true)).props['--content-fg']).toBe('#444444');
    expect(notesPaint(dim, 'dark', mac(true)).props['--content-fg']).not.toBe('#444444');
  });
});

describe('fonts', () => {
  it('a chosen family comes first, with fallbacks', () => {
    const p = notesPaint({ ...settings(), notesFont: 'Literata', codeFont: 'JetBrains Mono' }, 'light', mac(false)).props;
    expect(p['--content-font']).toBe(fontStack('Literata', 'text'));
    expect(p['--content-code-font']).toMatch(/^'JetBrains Mono', /);
  });

  it('a stored family is a plain name', () => {
    expect(fontFrom('JetBrains Mono')).toBe('JetBrains Mono');
    expect(fontFrom("x'; } body { display: none")).not.toMatch(/['";{}]/);
    expect(fontFrom(42)).toBe('system');
    expect(fontFrom('')).toBe('system');
    expect(fontFrom('a'.repeat(200))).toBe('system');
  });
});

describe('stored notesColors', () => {
  it('absent or nonsense is the default', () => {
    expect(notesColorsFrom(undefined)).toEqual(defaultNotesColors());
    expect(notesColorsFrom('dark')).toEqual(defaultNotesColors());
    expect(notesColorsFrom([])).toEqual(defaultNotesColors());
  });

  it('keeps valid choices', () => {
    const v = notesColorsFrom({
      follow: 'fixed', fixed: { scheme: 'nord', overrides: { background: '#102030', ansi: { red: '#FF0000' }, palette: { 208: '#ff8700' } } },
      minContrast: 4.5, palette256: 'generated', opacity: 62, background: 'scheme', code: 'scheme',
    });
    expect(v).toMatchObject({ follow: 'fixed', minContrast: 4.5, palette256: 'generated', opacity: 60, background: 'scheme', code: 'scheme' });
    expect(v.fixed).toEqual({ scheme: 'nord', overrides: { background: '#102030', ansi: { red: '#ff0000' }, palette: { 208: '#ff8700' } } });
    expect(v.light).toEqual(defaultNotesColors().light);
  });

  it('drops what is not a colour, a known name or a number 16-255', () => {
    const v = notesColorsFrom({
      dark: { scheme: 'dracula', overrides: {
        background: 'url(x)', foreground: 'red; }', ansi: { red: 'nope', pink: '#ff00ff' }, palette: { 3: '#000000', 300: '#000000', x: '#000000' },
      } },
      minContrast: 99, opacity: 'half', background: 'desk', code: 'rainbow',
    });
    expect(v.dark).toEqual({ scheme: 'dracula' });
    expect(v).toMatchObject({ minContrast: 1, opacity: 'window', background: 'scheme', code: 'scheme' });
  });
});

describe('the defaults are Skein\'s style (owner, 2026-12-12)', () => {
  const d: NotesSettings = { notesColors: defaultNotesColors(), notesFont: 'system', codeFont: 'system' };

  it('Graphite following the interface, on its own background, code colours from the scheme', () => {
    expect(d.notesColors).toMatchObject({
      follow: 'interface', light: { scheme: 'graphite-light' }, dark: { scheme: 'graphite-dark' },
      background: 'scheme', code: 'scheme', opacity: 'window', minContrast: 1,
    });
  });

  for (const mode of ['light', 'dark'] as const) {
    it(`${mode}: paints Graphite's own colours`, () => {
      const r = resolveNotes(d.notesColors, mode, 5);
      const paint = notesPaint(d, mode, { ...mac(mode === 'dark'), opacity: 100 });
      expect(r.id).toBe(`graphite-${mode}`);
      expect(r.textFromInterface).toBe(false);
      expect(paint.data).toEqual({ notesBg: 'scheme', notesSurface: 'own', notesSelection: 'scheme' });
      expect(paint.props['--content-bg']).toBe(r.scheme.background);
      expect(paint.props['--content-fg']).toBe(r.scheme.foreground);
      expect(paint.props['--hl-keyword']).toBe(r.syntax.keyword);
    });
  }

  it('a stored value from before the change keeps the choices it names', () => {
    const v = notesColorsFrom({ background: 'window', code: 'classic', dark: { scheme: 'kairo-classic-dark' } });
    expect(v).toMatchObject({ background: 'window', code: 'classic', dark: { scheme: 'kairo-classic-dark' } });
    expect(v.light).toEqual({ scheme: 'graphite-light' });
  });
});

describe('links read whatever the accent', () => {
  // A dark blue vanished on the dark window (owner, 2026-12-23).
  for (const accent of ['#2B2B8C', '#FFE066', '#636E72']) {
    for (const mode of ['light', 'dark'] as const) {
      it(`${accent} on the ${mode} window`, () => {
        const link = notesPaint(settings(), mode, mac(mode === 'dark'), accent).props['--content-link']!;
        expect(contrastRatio(link, FAMILY_SURFACES[mode].panel)).toBeGreaterThanOrEqual(4.5);
      });
    }
  }

  it('on a scheme of its own, against that background', () => {
    const own = settings({ background: 'scheme', follow: 'fixed', fixed: { scheme: 'kairo-classic-light' } });
    const { props } = notesPaint(own, 'dark', mac(true), '#FFE066');
    expect(contrastRatio(props['--content-link']!, '#ffffff')).toBeGreaterThanOrEqual(4.4);
  });

  it('no stylesheet uses the raw accent as text (theme-kit STYLE.md)', () => {
    const files = import.meta.glob('../**/*.{svelte,css}', { query: '?raw', import: 'default', eager: true });
    const bad = Object.entries(files).filter(([, css]) => /(?<![-\w])color:\s*var\(--accent[,)]/.test(css as string));
    expect(Object.keys(files).length).toBeGreaterThan(20);
    // Vitest hands over empty .css files unless vite.config.ts sets test.css.
    expect(files['../app.css']).toContain('--accent');
    expect(bad.map(([f]) => f)).toEqual([]);
  });
});
