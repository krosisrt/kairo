/** A typed address without the password some write in it (`ftp://user:password@host`): the address names the
 *  tab, its log's folder and what is opened again, so Kairo asks for the password instead. */
export function withoutPassword(address: string): string {
  const [, scheme = '', rest] = /^(ftps?:\/\/)?(.*)$/is.exec(address)!;
  const slash = rest.indexOf('/');
  const authority = slash < 0 ? rest : rest.slice(0, slash);
  let at = authority.lastIndexOf('@');
  // `user:pass/word@host`: what stands before the slash is a password's half when it is no port.
  if (at < 0 && /^[^:@[\]]*:(?!\d*$)/.test(authority)) at = rest.indexOf('@');
  const colon = rest.indexOf(':');
  if (at < 0 || colon < 0 || colon > at) return address;
  return `${scheme}${colon ? `${rest.slice(0, colon)}@` : ''}${rest.slice(at + 1)}`;
}

/** A password with both an @ and a / in it, or one before a folder with an @: nothing says where the password
 *  ends. What is cut out by a guess leaves a part of it as the host's name, so such an address is not used. */
export function unclearPassword(address: string): boolean {
  const rest = address.replace(/^ftps?:\/\//i, '');
  const slash = rest.indexOf('/');
  if (slash < 0) return false;
  const [authority, after] = [rest.slice(0, slash), rest.slice(slash)];
  if (/^[^@[\]]*:.*@/s.test(authority)) return after.includes('@');
  return /^[^:@[\]]*:(?!\d*$)/.test(authority) && after.indexOf('@') !== after.lastIndexOf('@');
}

/** What is said of such an address. */
export const UNCLEAR = 'Leave the password out of the address: Kairo asks for it';
