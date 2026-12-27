// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest';
import { DEFAULT_SETTINGS, loadSettings, rulesFor } from './settings';
import { defaultNotesColors } from './notesTheme';

const KEY = 'oculus-settings';
const stored = (v: Record<string, unknown>) => localStorage.setItem(KEY, JSON.stringify(v));

describe('windowMaterial becomes windowOpacity (theme-kit TK4a)', () => {
  beforeEach(() => localStorage.clear());

  it('starts at 30 % with nothing stored', () => {
    expect(DEFAULT_SETTINGS.windowOpacity).toBe(30);
    expect(loadSettings().windowOpacity).toBe(30);
  });

  it('keeps each user\'s material: translucent is 30, matte is 100', () => {
    stored({ windowMaterial: 'translucent' });
    expect(loadSettings().windowOpacity).toBe(30);
    stored({ windowMaterial: 'matte' });
    expect(loadSettings().windowOpacity).toBe(100);
  });

  it('drops the old key, and settings stored before it existed are translucent', () => {
    stored({ windowMaterial: 'matte' });
    expect('windowMaterial' in loadSettings()).toBe(false);
    stored({ theme: 'dark' });
    expect(loadSettings().windowOpacity).toBe(30);
  });

  it('lets a stored opacity win over a leftover material, in steps of 5', () => {
    stored({ windowMaterial: 'matte', windowOpacity: 60 });
    expect(loadSettings().windowOpacity).toBe(60);
    stored({ windowOpacity: 62 });
    expect(loadSettings().windowOpacity % 5).toBe(0);
    stored({ windowOpacity: 'nonsense' });
    expect(loadSettings().windowOpacity).toBe(30);
  });
});

describe('the notes content settings (theme-kit TK4b)', () => {
  beforeEach(() => localStorage.clear());

  it('settings stored before them get the defaults: Graphite, as Skein', () => {
    stored({ theme: 'dark', textStrength: 5 });
    const s = loadSettings();
    expect(s.notesColors).toEqual(defaultNotesColors());
    expect(s.notesFont).toBe('system');
    expect(s.codeFont).toBe('system');
    expect(s.textStrength).toBe(5);
  });

  it('a fresh start has its own copy of the defaults', () => {
    const a = loadSettings();
    a.notesColors.dark = { scheme: 'dracula' };
    expect(loadSettings().notesColors.dark.scheme).toBe('graphite-dark');
    expect(DEFAULT_SETTINGS.notesColors.dark.scheme).toBe('graphite-dark');
  });

  it('reads stored choices back, and cleans what is not valid', () => {
    stored({
      notesColors: { background: 'scheme', code: 'scheme', dark: { scheme: 'nord', overrides: { foreground: 'javascript:1' } } },
      notesFont: 'Literata', codeFont: { family: 'x' }, textStrength: 9,
    });
    const s = loadSettings();
    expect(s.notesColors).toMatchObject({ background: 'scheme', code: 'scheme', dark: { scheme: 'nord' } });
    expect(s.notesColors.dark.overrides).toBeUndefined();
    expect(s.notesFont).toBe('Literata');
    expect(s.codeFont).toBe('system');
    expect(s.textStrength).toBe(5);
  });
});

describe('the default accent is Slate in both apps (owner, 2026-12-12)', () => {
  beforeEach(() => localStorage.clear());

  it('a fresh start is Slate; a stored accent stays', () => {
    expect(loadSettings().accentColor).toBe('#636E72');
    stored({ accentColor: '#007AFF' });
    expect(loadSettings().accentColor).toBe('#007AFF');
  });
});

describe('diagrams in light or dark (OCU-31)', () => {
  beforeEach(() => localStorage.clear());

  it('follow the notes by default, and settings stored before it follow too', () => {
    expect(DEFAULT_SETTINGS.diagramTheme).toBe('follow');
    stored({ theme: 'dark' });
    expect(loadSettings().diagramTheme).toBe('follow');
  });

  it('a theme per engine and appearance: known ones kept, others back to the default', () => {
    expect(loadSettings().diagramLooks).toEqual({ mermaidLight: 'default', mermaidDark: 'dark', plantumlLight: '', plantumlDark: '' });
    stored({ diagramLooks: { mermaidLight: 'forest', mermaidDark: 'neutral-dark', plantumlLight: 'nope', plantumlDark: 'cyborg' } });
    expect(loadSettings().diagramLooks).toEqual({ mermaidLight: 'forest', mermaidDark: 'neutral-dark', plantumlLight: '', plantumlDark: 'cyborg' });
  });

  it('keeps a choice, and a value it does not know becomes follow', () => {
    stored({ diagramTheme: 'dark' });
    expect(loadSettings().diagramTheme).toBe('dark');
    stored({ diagramTheme: 'sepia' });
    expect(loadSettings().diagramTheme).toBe('follow');
  });
});

describe('where Run Selection in Terminal runs', () => {
  beforeEach(() => localStorage.clear());
  const from = (v: Record<string, unknown>) => { stored(v); return loadSettings().runIn; };

  it('is this app, unless another terminal was chosen', () => {
    expect(loadSettings().runIn).toBe('app');
    // The old default, saved with the first change of any setting.
    expect(from({ runTerminal: 'terminal' })).toBe('app');
    expect(from({ runTerminal: 'skein' })).toBe('app');
    expect(from({ runTerminal: 'kitty' })).toBe('kitty');
    expect(from({ runTerminal: 'kitty', runIn: 'terminal' })).toBe('terminal');
    expect(from({ runIn: 'xterm' })).toBe('app');
  });
});

describe('settings that did nothing', () => {
  beforeEach(() => localStorage.clear());

  it('a sidebar width is one the sidebar can have', () => {
    stored({ sidebarMinWidth: 100, sidebarDefaultWidth: 700, sidebarMaxWidth: 800 });
    const s = loadSettings();
    expect([s.sidebarMinWidth, s.sidebarDefaultWidth, s.sidebarMaxWidth]).toEqual([180, 360, 360]);
    stored({ sidebarMinWidth: 200, sidebarDefaultWidth: 240, sidebarMaxWidth: 300 });
    const own = loadSettings();
    expect([own.sidebarMinWidth, own.sidebarDefaultWidth, own.sidebarMaxWidth]).toEqual([200, 240, 300]);
  });

  it('a built-in highlight rule that was removed stays away; a new one still arrives', () => {
    const all = DEFAULT_SETTINGS.globalHighlights;
    stored({ globalHighlights: all.slice(2), removedHighlights: [all[0].id] });
    const ids = loadSettings().globalHighlights.map((r) => r.id);
    expect(ids).not.toContain(all[0].id);
    expect(ids).toContain(all[1].id);
  });

  it('every group of rules for an ending counts', () => {
    const rule = (id: string) => ({ id, name: id, regex: id, sample: '', color: '#112233', enabled: true });
    const s = { ...DEFAULT_SETTINGS, globalHighlights: [{ ...rule('off'), enabled: false }], extensionHighlights: [{ extension: 'log', rules: [rule('a')] }, { extension: '.LOG', rules: [rule('b')] }, { extension: 'txt', rules: [rule('c')] }] };
    expect(rulesFor(s, 'app.log').map((r) => r.id)).toEqual(['a', 'b']);
  });
});
