import { describe, expect, it } from 'vitest';
import { SHORTCUTS, answers, appTakes, helpKeys, keyCaps, keysAt, keysOf, label, parts, pressed, shortcut, withKey, type Os, type Place } from './shortcuts';

const press = (code: string, mods = '', key?: string) => ({
  code, key, ctrlKey: mods.includes('c'), shiftKey: mods.includes('s'), altKey: mods.includes('a'), metaKey: mods.includes('m'),
});
const PLACES = ['app', 'editor', 'terminal'] as const;
/** The system answers copy and paste in a terminal on a Mac, as it does elsewhere: listed twice, for the label. */
const all = (os: Os, at: Place) => SHORTCUTS.filter((s) => s.where !== 'terminal' || answers(s, os) !== 'system').flatMap((s) => keysAt(s, os, at).map((k) => [k, s.id] as const));

describe('Help Here in a terminal', () => {
  it('has its function keys only: the others are the shell’s', () => {
    expect(helpKeys('mac', {})).toEqual(['F1']);
    expect(helpKeys('linux', { helpHere: { keys: ['Ctrl+H', 'F3'] } })).toEqual(['F3']);
    // To the list a terminal keeps F1: a full-screen program has it.
    expect(appTakes(press('F1'), 'mac', 'terminal')).toBeNull();
  });
});

describe('the shortcut list', () => {
  it('names every item once, with keys the matcher knows', () => {
    expect(new Set(SHORTCUTS.map((s) => s.id)).size).toBe(SHORTCUTS.length);
    for (const s of SHORTCUTS) for (const os of ['mac', 'linux'] as const) for (const k of [...s[os], ...(s.terminal ?? [])]) {
      const { mods, key } = parts(k);
      expect(mods.every((m) => ['Ctrl', 'Alt', 'Cmd', 'Shift'].includes(m)), k).toBe(true);
      expect(/^([A-Z0-9]|[,./\\[\]=_+-]|F\d+|Enter|Space|Tab|Arrow(Left|Right|Up|Down))$/.test(key), k).toBe(true);
      // The desktop has the Super key.
      expect(os === 'linux' && mods.includes('Cmd'), k).toBe(false);
    }
  });

  it('gives a key to one item, but where an editor has its own meaning for it', () => {
    for (const os of ['mac', 'linux'] as const) for (const at of PLACES) {
      const keys = all(os, at);
      const twice = keys.filter(([k], i) => keys.findIndex(([x]) => x === k) !== i).map(([k]) => k);
      expect(twice).toEqual(at === 'editor' ? [os === 'mac' ? 'Cmd+Shift+\\' : 'Ctrl+Shift+\\'] : []);
    }
  });

  // The keys of 1.3.0's menu bar, but ⌘T (PLAN §8).
  it.each([
    ['quit', 'Cmd+Q'], ['settings', 'Cmd+,'], ['newWindow', 'Cmd+Shift+N'], ['newDocument', 'Cmd+N'], ['back', 'Ctrl+-'], ['forward', 'Ctrl+Shift+-'],
    ['definition', 'F12'], ['references', 'Shift+F12'], ['rename', 'F2'], ['symbolsInFile', 'Cmd+Shift+O'], ['symbolsInWorkspace', 'Alt+Cmd+T'], ['newTerminal', 'Cmd+T'], ['goToLine', 'Ctrl+G'],
    ['bracket', 'Cmd+Shift+\\'], ['find', 'Cmd+F'], ['findReplace', 'Alt+Cmd+F'], ['findInFiles', 'Cmd+Shift+F'], ['showHidden', 'Cmd+Shift+.'], ['refresh', 'Cmd+R'],
    ['inspect', 'Cmd+I'], ['tools', 'Cmd+Shift+P'], ['runInTerminal', 'Ctrl+Cmd+Enter'],
  ])('%s is %s on a Mac', (id, keys) => expect(keysOf(id, 'mac')).toBe(keys));
});

describe('shortcut', () => {
  // What the page answered itself in 1.3.0, on a Mac; ⌘1 to ⌘9 are the tabs now.
  it.each([
    ['app', 'KeyB', 'm', 'b', 'toggleSidebar'], ['app', 'KeyW', 'm', 'w', 'closeTab'], ['app', 'KeyT', 'ms', 't', 'reopenClosed'], ['app', 'KeyF', 'ms', 'f', 'findInFiles'],
    ['app', 'KeyF', 'cs', 'F', 'findInFiles'], ['app', 'Backslash', 'm', '\\', 'split'], ['app', 'Backslash', 'ms', '|', 'splitDown'], ['app', 'Digit3', 'm', '3', 'tab3'], ['app', 'Digit3', 'mc', '3', 'pane3'],
    ['panel', 'KeyS', 'm', 's', 'save'], ['panel', 'KeyS', 'ms', 's', 'saveAs'], ['panel', 'KeyS', 'c', 's', 'save'], ['panel', 'KeyF', 'm', 'f', 'find'], ['panel', 'KeyF', 'ma', 'ƒ', 'findReplace'],
    ['panel', 'KeyP', 'ms', 'p', 'tools'], ['panel', 'KeyI', 'm', 'i', 'inspect'], ['panel', 'Equal', 'm', '=', 'zoomIn'], ['panel', 'Equal', 'ms', '+', 'zoomIn'], ['panel', 'NumpadAdd', 'm', '+', 'zoomIn'],
    ['panel', 'Minus', 'm', '-', 'zoomOut'], ['panel', 'Minus', 'ms', '_', 'zoomOut'], ['panel', 'Digit0', 'm', '0', 'zoomReset'], ['panel', 'Space', 'a', '\u00a0', 'pinHighlight'],
    ['search', 'KeyK', 'm', 'k', 'searchField'], ['search', 'Slash', 'm', '/', 'searchField'], ['search', 'KeyN', 'ma', 'Dead', 'toggleNames'],
  ] as const)('%s: %s with [%s] is %s', (by, code, mods, key, id) => expect(shortcut(press(code, mods, key), 'mac', by)).toBe(id));

  it('zooms with Ctrl on Linux, and goes back and forward with Alt and an arrow', () => {
    for (const [code, mods, key, id] of [['Equal', 'c', '=', 'zoomIn'], ['Equal', 'cs', '+', 'zoomIn'], ['Minus', 'c', '-', 'zoomOut'], ['Minus', 'cs', '_', 'zoomOut'], ['Digit0', 'c', '0', 'zoomReset']])
      expect(shortcut(press(code, mods, key), 'linux', 'panel', 'editor'), key).toBe(id);
    expect(shortcut(press('Equal', 'm', '='), 'linux', 'panel')).toBeNull();
    for (const at of ['app', 'editor'] as const) {
      expect(shortcut(press('ArrowLeft', 'a'), 'linux', 'menu', at)).toBe('back');
      expect(shortcut(press('ArrowRight', 'a'), 'linux', 'menu', at)).toBe('forward');
    }
  });

  it('is answered by one listener', () => {
    for (const by of ['app', 'panel', 'search', 'system'] as const) expect(shortcut(press('KeyN', 'm', 'n'), 'mac', by)).toBeNull();
    expect(shortcut(press('KeyW', 'c', 'w'), 'linux', 'app')).toBeNull();
    expect(shortcut(press('KeyW', 'c', 'w'), 'linux', 'menu')).toBe('closeTab');
  });

  it('follows the letters of the keyboard, and the places of a script without them', () => {
    expect(pressed(press('KeyZ', 'm', 'w'), 'Cmd+W')).toBe(true); // French
    expect(pressed(press('KeyW', 'm', 'z'), 'Cmd+W')).toBe(false);
    expect(pressed(press('KeyW', 'm', 'ц'), 'Cmd+W')).toBe(true); // Russian
    expect(pressed(press('Digit7', 'ms', '/'), 'Cmd+/')).toBe(true); // Italian, German
  });

  it('wants the modifiers exactly', () => {
    expect(pressed(press('KeyB', 'mc', 'b'), 'Cmd+B')).toBe(false);
    expect(pressed(press('KeyB', '', 'b'), 'Cmd+B')).toBe(false);
    expect(pressed(press('Minus', 'c', '-'), 'Ctrl+Shift+-')).toBe(false);
    expect(pressed(press('Minus', 'cs', '_'), 'Ctrl+-')).toBe(false);
  });
});

describe('in a terminal', () => {
  const linux = (code: string, mods = '', key?: string) => appTakes(press(code, mods, key), 'linux', 'terminal');
  const mac = (code: string, mods = '', key?: string) => appTakes(press(code, mods, key), 'mac', 'terminal');

  it('leaves the shell its keys', () => {
    for (let c = 65; c <= 90; c++) {
      const letter = String.fromCharCode(c);
      for (const mods of ['c', 'a']) expect(linux(`Key${letter}`, mods, letter.toLowerCase()), `${mods} ${letter}`).toBeNull();
      expect(mac(`Key${letter}`, 'c', letter.toLowerCase()), letter).toBeNull();
    }
    for (let n = 1; n <= 12; n++) for (const mods of ['', 's']) for (const takes of [linux, mac]) expect(takes(`F${n}`, mods), `F${n}`).toBeNull();
    for (const code of ['Backslash', 'Minus', 'Digit3', 'Digit4', 'Slash']) expect(linux(code, 'c'), code).toBeNull();
    expect(linux('Digit1', 'a', '1')).toBeNull();
    for (const code of ['ArrowLeft', 'ArrowRight']) expect(linux(code, 'a'), code).toBeNull();
    for (const code of ['Equal', 'Digit0']) expect(linux(code, 'c'), code).toBeNull();
    expect(linux('Enter', 'c')).toBeNull();
  });

  it.each([
    ['KeyT', 'cs', 'newTerminal'], ['KeyW', 'cs', 'closeTab'], ['KeyY', 'cs', 'reopenClosed'], ['KeyN', 'cs', 'newWindow'], ['KeyK', 'cs', 'searchField'], ['KeyB', 'cs', 'toggleSidebar'],
    ['KeyF', 'cs', 'terminalFind'], ['KeyC', 'cs', 'terminalCopy'], ['KeyV', 'cs', 'terminalPaste'], ['Comma', 'cs', 'settings'], ['Digit7', 'cs', 'tab7'], ['Digit2', 'csa', 'pane2'],
    ['Backslash', 'cs', 'split'], ['KeyD', 'cs', 'split'], ['Minus', 'cs', 'splitDown'], ['ArrowUp', 'csa', 'focusUp'], ['Tab', 'c', 'nextTab'], ['Tab', 'cs', 'previousTab'],
    ['KeyF', 'csa', 'hostFiles'], ['KeyS', 'csa', 'macroList'], ['KeyL', 'csa', 'sessionLogs'],
  ])('Linux: %s with [%s] is %s', (code, mods, id) => expect(linux(code, mods)).toBe(id));

  it.each([
    ['KeyT', 'm', 'newTerminal'], ['KeyN', 'm', 'newDocument'], ['KeyW', 'm', 'closeTab'], ['KeyF', 'm', 'terminalFind'], ['KeyF', 'ms', 'findInFiles'], ['KeyD', 'm', 'split'],
    ['KeyS', 'ms', 'macroList'], ['KeyE', 'ms', 'hostFiles'], ['Digit9', 'm', 'tab9'], ['Digit1', 'cm', 'pane1'], ['ArrowLeft', 'ma', 'focusLeft'], ['BracketRight', 'ms', 'nextTab'], ['Tab', 'c', 'nextTab'],
  ])('macOS: %s with [%s] is %s', (code, mods, id) => expect(mac(code, mods)).toBe(id));

  it('copies and pastes on a Mac by the Edit menu', () => {
    expect(mac('KeyC', 'm')).toBeNull();
    expect(label('terminalCopy', 'mac')).toBe('⌘C');
  });
  it('and its keys mean nothing elsewhere', () => {
    expect(appTakes(press('KeyC', 'cs'), 'linux', 'app')).toBeNull();
    expect(appTakes(press('KeyE', 'ms'), 'mac', 'editor')).toBeNull();
  });
});

describe('labels', () => {
  it('are the system’s own', () => {
    expect(label('findReplace', 'mac')).toBe('⌥⌘F');
    expect(label('runInTerminal', 'mac')).toBe('⌃⌘↩');
    expect(label('splitDown', 'linux')).toBe('Ctrl+Shift+\\');
    expect(label('zoomIn', 'mac')).toBe('⌘+');
    expect(label('focusLeft', 'mac')).toBe('⌥⌘←');
    expect(label('closeTab', 'linux', 'terminal')).toBe('Ctrl+Shift+W');
    expect(keyCaps('Cmd+Shift+S', 'mac')).toEqual(['⌘', '⇧', 'S']);
    expect(withKey('Save', 'save', 'linux')).toBe('Save (Ctrl+S)');
    expect(withKey('Zoom in', 'zoomIn', 'linux')).toBe('Zoom in (Ctrl++)');
  });
});
