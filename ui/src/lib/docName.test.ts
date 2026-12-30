import { describe, expect, it } from 'vitest';
import { docName } from './docName';

describe('the name of a new document', () => {
  const at = new Date(2026, 2, 5, 7, 8, 9, 42);

  it.each([
    ['', 'note_20260305.txt'],
    ['note_{YYYY}{MM}{DD}_{HH}{mm}{ss}.md', 'note_20260305_070809.md'],
    ['{DD}-{MMM}-{YYYY}', '05-MAR-2026.txt'],
    ['{date}_{time}', '2026-03-05_070809.txt'],
    ['{ms}', '042000.txt'],
    ['{nothing}{MMM}{constructor}', '{nothing}MAR{constructor}.txt'],
  ])('%s', (template, name) => expect(docName(template, at)).toBe(name));

  it('has every month', () => {
    expect(Array.from({ length: 12 }, (_, m) => docName('{MMM}', new Date(2026, m, 1))).join(' ').replaceAll('.txt', ''))
      .toBe('JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC');
  });
});
