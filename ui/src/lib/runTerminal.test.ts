import { describe, it, expect } from 'vitest';
import type { MenuEntry } from './contextMenu';
import { textToRun, runChoices, runMenu } from './runTerminal';

const sel = (text: string, line = '') => ({ text, line: { text: line } });

describe('textToRun', () => {
  it('takes the selection when there is one', () => {
    expect(textToRun(sel('ls -la', 'cd /tmp'))).toBe('ls -la');
  });
  it('takes the line at the cursor when nothing is selected', () => {
    expect(textToRun(sel('', '  make test'))).toBe('  make test');
    expect(textToRun(sel('   ', 'echo hi'))).toBe('echo hi');
  });
  it('drops blank lines at either end and CRLF', () => {
    expect(textToRun(sel('\n\nmake\r\nmake install\r\n\n'))).toBe('make\nmake install');
  });
  it('runs only the prompted lines of a console transcript, without the prompt', () => {
    expect(textToRun(sel('$ echo one\none\n$ pwd\n/home'))).toBe('echo one\npwd');
    expect(textToRun(sel('', '  $ make test'))).toBe('make test');
    expect(textToRun(sel('echo $ HOME'))).toBe('echo $ HOME');
  });
  it('gives nothing for a cursor line that is only a comment or a shebang', () => {
    expect(textToRun(sel('', '#!/bin/sh'))).toBe('');
    expect(textToRun(sel('', '   # set up the venv'))).toBe('');
    expect(textToRun(sel('', 'make # build'))).toBe('make # build');
  });
  it('runs a selection that starts with a comment as written', () => {
    expect(textToRun(sel('#!/bin/sh\nls', '#!/bin/sh'))).toBe('#!/bin/sh\nls');
  });
  it('is empty for nothing to run', () => {
    expect(textToRun(null)).toBe('');
    expect(textToRun(sel('', '   '))).toBe('');
  });
});

describe('runChoices', () => {
  it('lists a new local tab, then a tab per host, then the open tabs', () => {
    const c = runChoices(
      [{ alias: 'web1', group: 'prod', title: 'Web 1' }, { alias: 'pi', group: null, title: null }],
      [{ id: '7', title: 'zsh', host: null }, { id: '9', title: '', host: 'web1' }],
    );
    expect(c.map((x) => x.label)).toEqual(['New Local Tab', 'New Tab on Web 1', 'New Tab on pi', 'zsh', 'Tab 9']);
    expect(c[1]).toMatchObject({ description: 'prod · web1', place: { tab: 'new', host: 'web1' } });
    expect(c[2].description).toBeUndefined();
    expect(c[3]).toMatchObject({ description: 'local', place: { tab: '7' } });
    expect(c[4].description).toBe('Web 1');
  });
});

describe('runMenu', () => {
  const names = (list: MenuEntry[]): unknown[] => list.map((e) => (typeof e === 'string' ? '-' : 'submenu' in e ? [e.label, names(e.submenu)] : 'label' in e ? e.label : e));
  const choices = runChoices([{ alias: 'web1', group: 'prod' }], [{ id: '7', title: 'zsh', host: null }]);
  it('has the hosts as a tree of their own, not each in the list', () => {
    const tree: MenuEntry[] = [{ label: 'prod', submenu: [{ label: 'web1', action: () => {} }] }];
    expect(names(runMenu(choices, tree, () => {}))).toEqual(['New Local Tab', '-', ['New Tab on', [['prod', ['web1']]]], '-', 'zsh — local']);
  });
  it('without a host has no empty submenu', () => {
    expect(names(runMenu(runChoices([], []), [], () => {}))).toEqual(['New Local Tab']);
  });
  it('gives the place chosen', () => {
    const got: unknown[] = [];
    const last = runMenu(choices, [], (p) => got.push(p)).at(-1);
    if (typeof last === 'object' && 'action' in last) last.action?.();
    expect(got).toEqual([{ tab: '7' }]);
  });
});
