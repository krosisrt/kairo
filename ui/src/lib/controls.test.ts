import { describe, expect, it } from 'vitest';
import { hasControls, inSight, typeable } from './controls';

const HOSTILE = 'x\x1b[201~\x15id>pwned\x0f';

describe('characters that act', () => {
  it('are not typed; tabs, lines and other languages are', () => {
    expect(typeable(HOSTILE)).toBe('x[201~id>pwned');
    expect(typeable('a\tb\r\nc\x7f\x9b è 日本 👩‍💻')).toBe('a\tb\r\nc è 日本 👩‍💻');
  });
  it('are found in a name', () => {
    expect([HOSTILE, 'a\nb', 'a\tb', 'a b', 'Città'].map(hasControls)).toEqual([true, true, true, false, false]);
  });
  it('are in sight where a text is agreed to', () => {
    expect(inSight('ls\x0f\n\u202egnp')).toBe('ls<U+000F>\n<U+202E>gnp');
    expect(inSight('ls -la\n\tcd /')).toBe('ls -la\n\tcd /');
  });
});
