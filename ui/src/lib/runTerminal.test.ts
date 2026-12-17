import { describe, it, expect } from 'vitest';
import { textToRun, skeinChoices, waitForSkein } from './runTerminal';
import type { SkeinState } from './tauri';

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

describe('skeinChoices', () => {
  it('lists a new local tab, then a tab per host, then the open tabs', () => {
    const c = skeinChoices({
      installed: true, running: true, error: null,
      hosts: [{ alias: 'web1', group: 'prod', label: 'Web 1' }, { alias: 'pi', group: null, label: null }],
      tabs: [{ id: '7', title: 'zsh', host: null }, { id: '9', title: '', host: 'web1' }],
    });
    expect(c.map((x) => x.label)).toEqual(['New Local Tab', 'New Tab on Web 1', 'New Tab on pi', 'zsh', 'Tab 9']);
    expect(c[1]).toMatchObject({ description: 'prod · web1', target: { tab: 'new', host: 'web1' } });
    expect(c[2].description).toBeUndefined();
    expect(c[3]).toMatchObject({ description: 'local', target: { tab: '7' } });
    expect(c[4].description).toBe('Web 1');
  });
});

describe('waitForSkein', () => {
  const state = (running: boolean): SkeinState => ({ installed: true, running, hosts: [], tabs: [], error: null });
  /** A clock that moves only when the waiter sleeps. */
  function clock() {
    let t = 0;
    return { now: () => t, sleep: async (ms: number) => { t += ms; } };
  }

  it('returns the state once Skein says it is running', async () => {
    const answers = [state(false), state(false), state(true)];
    let calls = 0;
    const s = await waitForSkein(async () => answers[calls++], { ...clock(), everyMs: 500 });
    expect(s?.running).toBe(true);
    expect(calls).toBe(3);
  });

  it('keeps asking through a list that fails', async () => {
    let calls = 0;
    const s = await waitForSkein(async () => {
      if (calls++ === 0) throw new Error('not up');
      return state(true);
    }, clock());
    expect(s?.running).toBe(true);
  });

  it('gives up after the timeout', async () => {
    let calls = 0;
    const s = await waitForSkein(async () => { calls++; return state(false); }, { ...clock(), timeoutMs: 2000, everyMs: 500 });
    expect(s).toBeNull();
    expect(calls).toBe(5);
  });
});
