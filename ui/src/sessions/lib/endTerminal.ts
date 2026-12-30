import type { Terminal } from '@xterm/xterm';

/**
 * End a terminal so that its memory can go (OCU-137).
 *
 * @xterm/addon-webgl 0.19.0 does not stop the timer of the blinking cursor when it is disposed of, and the timer
 * holds the terminal with its whole history. Only the terminal with the keys has one, as a tab closed by itself
 * does. `blur` stops it, also where a program asked for the blinking; the option, where the keys are elsewhere.
 * To remove once xterm's own fix is released (`_cursorBlinkStateManager` registered in WebglRenderer.ts).
 */
export function endTerminal(term: Pick<Terminal, 'options' | 'blur' | 'dispose'>): void {
  term.options.cursorBlink = false;
  term.blur();
  term.dispose();
}
