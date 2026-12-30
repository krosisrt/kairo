import { expect, it } from 'vitest';
import { endTerminal } from './endTerminal';

it('the blinking ends before the terminal does: its timer would hold it (OCU-137)', () => {
  const said: string[] = [];
  const options = { set cursorBlink(v: boolean) { said.push(`blink ${v}`); } };
  endTerminal({ options, blur: () => said.push('blur'), dispose: () => said.push('dispose') } as never);
  expect(said).toEqual(['blink false', 'blur', 'dispose']);
});
