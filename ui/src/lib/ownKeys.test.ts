import { afterEach, describe, expect, it } from 'vitest';
import { appHas, asAppKey, sameKeys } from '$sessions/appKeys';
import { own } from './customKeys.svelte';
import { foldingKeymap } from './editor/folding';
import { TEXT_KEYS } from './editor/textKeys';
import { clashes, editorKeys, fixed, hasTerminal, recorded, refusal, taken, tidy, withKeys } from './ownKeys';
import { SHORTCUTS, keysAt, label, pressed, shortcut } from './shortcuts';
import { SHORTCUT_GROUPS } from './shortcutWords';

const press = (code: string, mods = '', key?: string) => ({
  code, key, ctrlKey: mods.includes('c'), shiftKey: mods.includes('s'), altKey: mods.includes('a'), metaKey: mods.includes('m'),
});
const item = (id: string) => SHORTCUTS.find((s) => s.id === id)!;
const text = { mac: editorKeys([...TEXT_KEYS, ...foldingKeymap], 'mac'), linux: editorKeys([...TEXT_KEYS, ...foldingKeymap], 'linux') };
afterEach(() => { own.map = {}; });

describe('the list in Settings', () => {
  it('has every item once', () => {
    expect(SHORTCUT_GROUPS.flatMap((g) => Object.keys(g.items)).sort()).toEqual(SHORTCUTS.map((s) => s.id).sort());
  });
  it('has nothing twice as it comes', () => {
    for (const os of ['mac', 'linux'] as const) for (const s of SHORTCUTS) expect(clashes({}, s, os), `${s.id} ${os}`).toEqual([]);
  });
});

describe('a changed key', () => {
  it('stands in for the list’s: for the press and in the labels', () => {
    own.map = withKeys({}, item('toggleSidebar'), 'mac', 'keys', ['Alt+Cmd+B']);
    expect(shortcut(press('KeyB', 'ma', '∫'), 'mac', 'app')).toBe('toggleSidebar');
    expect(shortcut(press('KeyB', 'm', 'b'), 'mac', 'app')).toBeNull();
    expect(label('toggleSidebar', 'mac')).toBe('⌥⌘B');
    own.map = withKeys({}, item('toggleSidebar'), 'mac', 'keys', []);
    expect(label('toggleSidebar', 'mac')).toBe('');
  });
  it('leaves the terminal’s own on Linux, which has its own', () => {
    const map = withKeys({}, item('toggleSidebar'), 'linux', 'keys', ['Ctrl+E']);
    expect(keysAt(item('toggleSidebar'), 'linux', 'terminal', map)).toEqual(['Ctrl+Shift+B']);
    const both = withKeys(map, item('toggleSidebar'), 'linux', 'terminal', ['Ctrl+Shift+E']);
    expect([keysAt(item('toggleSidebar'), 'linux', 'terminal', both), keysAt(item('toggleSidebar'), 'linux', 'editor', both)]).toEqual([['Ctrl+Shift+E'], ['Ctrl+E']]);
  });
  it('is not kept when it is the list’s again', () => {
    const map = withKeys({}, item('refresh'), 'mac', 'keys', ['F5']);
    expect(withKeys(map, item('refresh'), 'mac', 'keys', ['Cmd+R'])).toEqual({});
    expect(withKeys(map, item('refresh'), 'mac', 'keys', undefined)).toEqual({});
  });
  it('never changes one of the system’s', () => {
    own.map = { copy: { keys: ['Cmd+J'] } };
    expect(label('copy', 'mac')).toBe('⌘C');
    expect([fixed(item('copy'), 'mac'), fixed(item('fullscreen'), 'mac'), fixed(item('fullscreen'), 'linux')]).toEqual([true, true, false]);
  });
});

describe('a key something else has', () => {
  it('is named, and taken from it', () => {
    const next = withKeys({}, item('refresh'), 'mac', 'keys', ['Cmd+K']);
    const all = clashes(next, item('refresh'), 'mac');
    expect(new Set(all.map((c) => c.other.id))).toEqual(new Set(['searchField']));
    const map = taken(next, all, 'mac');
    expect(map.searchField.keys).toEqual(['Cmd+/', 'Ctrl+K', 'Ctrl+/']);
    expect(clashes(map, item('refresh'), 'mac')).toEqual([]);
  });
  it('counts where both work: a terminal’s key and a document’s are two', () => {
    // Find in Files has none in a terminal of Linux, where that key finds.
    const next = withKeys({}, item('refresh'), 'linux', 'terminal', ['Ctrl+Shift+F']);
    expect(clashes(next, item('refresh'), 'linux').map((c) => [c.other.id, c.at])).toEqual([['terminalFind', 'terminal']]);
    const there = withKeys({}, item('refresh'), 'linux', 'terminal', ['Ctrl+Shift+K']);
    const map = taken(there, clashes(there, item('refresh'), 'linux'), 'linux');
    expect(map.searchField).toEqual({ terminal: [] });
  });
  it('also when one goes back to its own', () => {
    const map = withKeys(withKeys({}, item('refresh'), 'mac', 'keys', ['F5']), item('definition'), 'mac', 'keys', ['Cmd+R']);
    const next = { ...map };
    delete next.refresh;
    expect(clashes(next, item('refresh'), 'mac').map((c) => c.other.id)).toContain('definition');
  });
});

describe('the key recorded', () => {
  it.each([
    [press('KeyB', 'ma', '∫'), 'Alt+Cmd+B'], [press('KeyQ', 'c', 'a'), 'Ctrl+A'], [press('Digit3', 'cs', '#'), 'Ctrl+Shift+3'], [press('Slash', 'm', '/'), 'Cmd+/'],
    [press('Period', 'ms', '>'), 'Shift+Cmd+.'], [press('F5', '', 'F5'), 'F5'], [press('ArrowUp', 'c', 'ArrowUp'), 'Ctrl+ArrowUp'], [press('Space', 'a', ' '), 'Alt+Space'],
  ])('%o', (e, want) => {
    expect(recorded(e)).toBe(want);
    expect(pressed(e, want!)).toBe(true);
  });
  it('is not a modifier, nor a key that cannot be one', () => {
    for (const e of [press('ShiftLeft', 's', 'Shift'), press('MetaLeft', 'm', 'Meta'), press('Escape', 'c', 'Escape'), press('AudioVolumeUp', '', 'AudioVolumeUp')]) expect(recorded(e)).toBeNull();
  });
  it('compares whatever the order, and a plus as the = with Shift', () => {
    expect(tidy('Cmd+Shift+F')).toBe(tidy('Shift+Cmd+F'));
    expect(tidy('Cmd++')).toBe('Shift+Cmd+=');
  });
});

describe('a key an item cannot have', () => {
  const no = (keys: string, id: string, os: 'mac' | 'linux', field: 'keys' | 'terminal' = 'keys') => refusal(keys, item(id), os, field, text[os]);
  it('types, or belongs to the system, the shell or the text', () => {
    expect(no('B', 'refresh', 'mac')).toMatch(/types/);
    expect(no('Shift+B', 'refresh', 'linux')).toMatch(/types/);
    expect(no('Alt+B', 'refresh', 'mac')).toMatch(/types/);
    expect(no('Alt+B', 'refresh', 'linux')).toBeNull();
    expect(no('Cmd+H', 'refresh', 'mac')).toMatch(/macOS/);
    expect(no('Cmd+E', 'refresh', 'linux')).toMatch(/Super/);
    expect(no('Ctrl+E', 'refresh', 'linux', 'terminal')).toMatch(/shell/);
    expect(no('Ctrl+E', 'hostFiles', 'mac')).toMatch(/shell/);
    expect(no('Cmd+[', 'refresh', 'mac')).toMatch(/edit a document/);
    expect(no('Ctrl+Home', 'refresh', 'linux')).toMatch(/edit a document/);
    expect(no('Cmd+E', 'refresh', 'mac')).toBeNull();
    expect(no('F5', 'refresh', 'linux')).toBeNull();
  });
  it('but its own from the list, always', () => {
    for (const os of ['mac', 'linux'] as const) for (const s of SHORTCUTS) {
      for (const k of s[os]) expect(no(k, s.id, os), `${s.id} ${k}`).toBeNull();
      if (hasTerminal(s, os)) for (const k of s.terminal ?? []) expect(no(k, s.id, os, 'terminal')).toBeNull();
    }
  });
});

describe('macros and saved queries', () => {
  it('have the same keys, written their way', () => {
    expect([asAppKey('Ctrl+Up'), asAppKey('Shift+Cmd+1'), asAppKey('Ctrl+Alt+P'), asAppKey('nonsense')]).toEqual(['Ctrl+ArrowUp', 'Shift+Cmd+1', 'Ctrl+Alt+P', null]);
    expect(sameKeys('Alt+Cmd+P', 'Cmd+Alt+P')).toBe(true);
  });
  it('cannot have one of the app’s, where theirs would work', () => {
    expect(appHas('Cmd+T', 'mac', ['terminal'])).toMatch(/New terminal/);
    // The shell's in a terminal: a macro may take it, a query, which works in documents too, may not.
    expect(appHas('Ctrl+B', 'linux', ['terminal'])).toBe('');
    expect(appHas('Ctrl+B', 'linux')).toMatch(/Toggle sidebar/);
    expect(appHas('', 'mac')).toBe('');
  });
  it('nor one the app has been given', () => {
    expect(appHas('Alt+Cmd+P', 'mac')).toBe('');
    own.map = withKeys({}, item('refresh'), 'mac', 'keys', ['Alt+Cmd+P']);
    expect(appHas('Alt+Cmd+P', 'mac')).toMatch(/Refresh index/);
  });
});
