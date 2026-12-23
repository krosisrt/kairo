import { describe, expect, it, vi } from 'vitest';
import { LINUX_KEYS, appMenu, linuxShortcut, paneShortcut } from './appMenu';
import { COMMANDS } from './commands';

const press = (code: string, mods = '') => ({
  code,
  ctrlKey: mods.includes('c'),
  shiftKey: mods.includes('s'),
  altKey: mods.includes('a'),
  metaKey: mods.includes('m'),
});

describe('linuxShortcut (OCU-65)', () => {
  it.each([
    ['KeyN', 'c', 'newDocument'],
    ['KeyN', 'cs', 'newWindow'],
    ['KeyQ', 'c', 'quit'],
    ['Comma', 'c', 'settings'],
    ['KeyW', 'c', 'closeTab'],
    ['KeyT', 'c', 'symbolsInWorkspace'],
    ['KeyT', 'cs', 'reopenClosed'],
    ['KeyB', 'c', 'toggleSidebar'],
    ['KeyR', 'c', 'refresh'],
    ['Period', 'cs', 'showHidden'],
    ['Minus', 'c', 'back'],
    ['Minus', 'cs', 'forward'],
    ['F12', '', 'definition'],
    ['F12', 's', 'references'],
    ['F2', '', 'rename'],
    ['KeyO', 'cs', 'symbolsInFile'],
    ['KeyG', 'c', 'goToLine'],
    ['Backslash', 'c', 'split'],
    ['F11', '', 'fullscreen'],
  ])('%s with [%s] is %s', (code, mods, id) => {
    expect(linuxShortcut(press(code, mods), true)).toBe(id);
    expect(linuxShortcut(press(code, mods), false)).toBe(id);
  });

  it('tells the text from the rest of the window', () => {
    expect(linuxShortcut(press('Backslash', 'cs'), true)).toBe('bracket');
    expect(linuxShortcut(press('Backslash', 'cs'), false)).toBe('splitDown');
    expect(linuxShortcut(press('Enter', 'c'), true)).toBe('runInTerminal');
    expect(linuxShortcut(press('Enter', 'c'), false)).toBeNull();
  });

  it('leaves the page its own keys, typing, and other modifiers', () => {
    for (const code of ['KeyC', 'KeyV', 'KeyX', 'KeyZ', 'KeyA', 'KeyF', 'KeyI', 'KeyS']) {
      expect(linuxShortcut(press(code, 'c'), true)).toBeNull();
    }
    expect(linuxShortcut(press('KeyN'), true)).toBeNull();
    expect(linuxShortcut(press('KeyN', 'ca'), true)).toBeNull();
    expect(linuxShortcut(press('KeyN', 'cm'), true)).toBeNull();
  });

  it('gives no key to two items in the same place', () => {
    for (const inEditor of [true, false]) {
      const own = LINUX_KEYS.filter((k) => !k.page && (inEditor || !k.editor)).map((k) => k.keys);
      const twice = own.filter((k, i) => own.indexOf(k) !== i);
      expect(twice).toEqual(inEditor ? ['Ctrl+Shift+\\'] : []);
    }
  });
});

describe('paneShortcut', () => {
  it('is Ctrl+1 to Ctrl+4', () => {
    expect(paneShortcut(press('Digit1', 'c'))).toBe(0);
    expect(paneShortcut(press('Digit4', 'c'))).toBe(3);
    expect(paneShortcut(press('Digit5', 'c'))).toBeNull();
    expect(paneShortcut(press('Digit1', 'cs'))).toBeNull();
  });
});

describe('appMenu', () => {
  const entries = (editor: boolean, run = (_: string) => {}) =>
    appMenu({ editor, showHidden: true }, run)
      .flatMap((g) => g.entries)
      .flatMap((e) => (e === 'line' ? [] : [e]));

  it('has the menu bar\'s menus, and every item that has a key', () => {
    expect(appMenu({ editor: true, showHidden: false }, () => {}).map((g) => g.label)).toEqual([
      'File', 'Edit', 'View', 'Go', 'Tools', 'Window', 'Help',
    ]);
    const ids = entries(true).map((e) => e.id);
    expect(new Set(ids).size).toBe(ids.length);
    for (const k of LINUX_KEYS) expect(ids).toContain(k.id);
  });

  it('holds everything the \u2318K list has but the search\'s own switch', () => {
    const ids = entries(true).map((e) => e.id);
    expect(COMMANDS.map((c) => c.id).filter((id) => !ids.includes(id))).toEqual(['toggleNames']);
  });

  it('turns off what needs a document without one, but not Find', () => {
    const off = entries(false).filter((e) => e.disabled).map((e) => e.id);
    expect(off).toContain('definition');
    expect(off).toContain('inspect');
    expect(off).not.toContain('find');
    expect(off).not.toContain('findReplace');
    expect(entries(true).some((e) => e.disabled)).toBe(false);
  });

  it('runs what it says', () => {
    const run = vi.fn();
    entries(true, run).find((e) => e.id === 'quit')?.run();
    expect(run).toHaveBeenCalledWith('quit');
    expect(entries(true).find((e) => e.id === 'showHidden')?.checked).toBe(true);
  });
});
