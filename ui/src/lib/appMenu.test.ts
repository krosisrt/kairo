import { describe, expect, it, vi } from 'vitest';
import { appMenu, linuxShortcut as onLinux, paneOf } from './appMenu';
import { SHORTCUTS, answers } from './shortcuts';
import { COMMANDS } from './commands';

const press = (code: string, mods = '') => ({
  code,
  ctrlKey: mods.includes('c'),
  shiftKey: mods.includes('s'),
  altKey: mods.includes('a'),
  metaKey: mods.includes('m'),
});

const linuxShortcut = (e: ReturnType<typeof press>, inEditor: boolean) => onLinux(e as unknown as KeyboardEvent, inEditor ? 'editor' : 'app');

describe('linuxShortcut (OCU-65)', () => {
  it.each([
    ['KeyN', 'c', 'newDocument'],
    ['KeyN', 'cs', 'newWindow'],
    ['KeyQ', 'c', 'quit'],
    ['Comma', 'c', 'settings'],
    ['KeyW', 'c', 'closeTab'],
    ['KeyT', 'c', 'symbolsInWorkspace'],
    ['KeyT', 'cs', 'newTerminal'],
    ['KeyY', 'cs', 'reopenClosed'],
    ['KeyB', 'c', 'toggleSidebar'],
    ['KeyR', 'c', 'refresh'],
    ['Period', 'cs', 'showHidden'],
    ['ArrowLeft', 'a', 'back'],
    ['ArrowRight', 'a', 'forward'],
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
});

describe('paneOf', () => {
  it('is Ctrl+Shift+Alt+1 to 4', () => {
    const pane = (code: string, mods: string) => paneOf(linuxShortcut(press(code, mods), true) ?? '');
    expect(pane('Digit1', 'csa')).toBe(0);
    expect(pane('Digit4', 'csa')).toBe(3);
    expect(pane('Digit5', 'csa')).toBeNull();
    expect(pane('Digit1', 'c')).toBeNull();
  });
});

describe('appMenu', () => {
  const entries = (editor: boolean, run = (_: string) => {}) =>
    appMenu({ editor, showHidden: true }, run)
      .flatMap((g) => g.entries)
      .flatMap((e) => (e === 'line' ? [] : [e]));

  it('has the menu bar\'s menus, and every item that has a key', () => {
    expect(appMenu({ editor: true, showHidden: false }, () => {}).map((g) => g.label)).toEqual([
      'File', 'Edit', 'View', 'Go', 'Session', 'Tools', 'Window', 'Help',
    ]);
    const ids = entries(true).map((e) => e.id);
    expect(new Set(ids).size).toBe(ids.length);
    // All that the page answers for the menu, but the panes' numbers.
    for (const k of SHORTCUTS) if (answers(k, 'linux') === 'menu' && paneOf(k.id) === null) expect(ids).toContain(k.id);
    expect(entries(true).find((e) => e.id === 'find')?.keys).toBe('Ctrl+F');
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
    // Only what needs a terminal is left.
    expect(entries(true).filter((e) => e.disabled).map((e) => e.id)).toEqual(['hostFiles', 'macroBar', 'broadcast']);
    const database = appMenu({ editor: false, showHidden: false, database: true }, () => {}).find((g) => g.id === 'session')?.entries ?? [];
    expect(database.flatMap((e) => (e !== 'line' && e.disabled ? [e.id] : []))).toEqual(['hostFiles', 'broadcast']);
    const there = appMenu({ editor: false, showHidden: false, terminal: true }, () => {}).find((g) => g.id === 'session')?.entries ?? [];
    expect(there.some((e) => e !== 'line' && e.disabled)).toBe(false);
  });

  it('shows the keys that work in a terminal while one is in front', () => {
    const keys = (id: string, terminal: boolean) => appMenu({ editor: true, showHidden: false, terminal }, () => {}).flatMap((g) => g.entries).find((e) => e !== 'line' && e.id === id) as { keys?: string };
    expect([keys('closeTab', false).keys, keys('closeTab', true).keys]).toEqual(['Ctrl+W', 'Ctrl+Shift+W']);
    expect(keys('refresh', true).keys).toBeUndefined();
  });

  it('runs what it says', () => {
    const run = vi.fn();
    entries(true, run).find((e) => e.id === 'quit')?.run();
    expect(run).toHaveBeenCalledWith('quit');
    expect(entries(true).find((e) => e.id === 'showHidden')?.checked).toBe(true);
  });
});
