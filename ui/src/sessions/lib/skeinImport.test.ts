import { describe, expect, it } from 'vitest';
import { type Found, lines, rows, secretLine } from './skeinImport';

const found: Found = { hosts: 10, macros: 1, aliases: 2, queries: 0, tunnels: 2, rules: 1, themes: 2, logs: 3, log_bytes: 3 * 1024 * 1024, secrets: [], problems: [] };

describe('the import from Skein', () => {
  it('has a row for each kind there is, and the logs only if asked for', () => {
    const r = rows(found);
    expect(r.map((x) => [x.kind, x.what, x.on])).toEqual([
      ['hosts', '10 hosts', true],
      ['macros', '1 macro, 2 aliases', true],
      ['tunnels', '2 tunnels', true],
      ['rules', '1 set', true],
      ['themes', '2 files', true],
      ['logs', '3 files, 3.0 MB', false],
    ]);
    expect(rows({ ...found, macros: 0 }).find((x) => x.kind === 'macros')?.what).toBe('2 aliases');
  });

  it('says what was added, was here and was left out', () => {
    const none = { added: 0, same: 0, left: [] };
    expect(lines({ hosts: { added: 7, same: 3, left: ['pi: another'] }, macros: none, logs: null, tunnels: { added: 2, same: 0, left: [] } })).toEqual([
      { label: 'Hosts', what: '7 added, 3 here already, 1 left out', left: ['pi: another'] },
      { label: 'Tunnels', what: '2 added', left: [] },
    ]);
  });

  it('says which passwords are asked for later', () => {
    expect(secretLine([{ name: 'a', got: 'taken' }, { name: 'b', got: 'here' }], 2)).toEqual({ label: 'Passwords', what: '1 added, 1 here already', left: [] });
    expect(secretLine([{ name: 'a', got: 'no' }, { name: 'b', got: 'none' }], 4)).toEqual({
      label: 'Passwords',
      what: '0 added. Kairo asks for the others at the next login',
      left: ['a: not given', 'b: not in Skein’s keychain', '2 more, skipped'],
    });
  });
});
