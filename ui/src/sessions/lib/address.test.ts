import { describe, expect, it } from 'vitest';
import { unclearPassword, withoutPassword } from './address';

describe('a password in a typed address', () => {
  it('is left out, whatever is in it', () => {
    for (const [typed, kept] of [
      ['ftp://bob:hunter2@files.example/in', 'ftp://bob@files.example/in'],
      ['FTPS://bob:p@ss:w@nas:990', 'FTPS://bob@nas:990'],
      ['ftp://bob:hun/ter2@nas/in', 'ftp://bob@nas/in'],
      ['ftp://:hunter2@nas', 'ftp://nas'],
      ['bob:hunter2@web:2222', 'bob@web:2222'],
    ]) expect(withoutPassword(typed), typed).toBe(kept);
  });
  it('is refused where nothing says where it ends', () => {
    for (const a of ['ftp://bob:p@ss/word@nas/in', 'bob:p@ss/word@web', 'ftp://:p@ss/word@nas', 'ftps://bob:pa/ss@wo@nas', 'ftp://bob:hunter2@nas/a@b']) expect(unclearPassword(a), a).toBe(true);
    for (const a of ['ftp://bob:hunter2@nas/in', 'FTPS://bob:p@ss:w@nas:990', 'ftp://bob:hun/ter2@nas/in', 'ftp://nas:21/a@b@c', 'ftp://bob@corp@nas:21/x@y', 'ftp://[2001:db8::1]:21/x@y@z', 'ops@web:2222', 'web']) expect(unclearPassword(a), a).toBe(false);
  });
  it('and an address without one stays as it is', () => {
    for (const a of ['web', 'ops@web:2222', 'ftp://nas:21/a@b', 'ftp://bob@corp@nas:21/x', 'ftps://nas/backup', 'ops@[2001:db8::1]:22', 'ftp://[2001:db8::1]:21/x@y']) expect(withoutPassword(a), a).toBe(a);
  });
});
