import { describe, expect, it } from 'vitest';
import { isLink, readLink } from './jdbc';

const nothing = { host: null, port: null, database: null, user: null, password: null, tls: null, unused: [] };

describe('a PostgreSQL link', () => {
  it('as JDBC writes it', () => {
    expect(readLink('jdbc:postgresql://db.example.net:6432/shop?user=app&password=s%26cr%C3%A9t&sslmode=verify-full')).toEqual({
      ...nothing,
      host: 'db.example.net',
      port: 6432,
      database: 'shop',
      user: 'app',
      password: 's&crét',
      tls: 'require',
    });
    expect(readLink('  JDBC:postgresql://db.example.net/shop\n')).toEqual({ ...nothing, host: 'db.example.net', database: 'shop' });
    expect(readLink('jdbc:postgresql://db.example.net')).toEqual({ ...nothing, host: 'db.example.net' });
    expect(readLink('jdbc:postgresql://[2001:db8::7]:5433/shop')).toMatchObject({ host: '2001:db8::7', port: 5433 });
  });
  it('without a server it is this computer', () => {
    for (const l of ['jdbc:postgresql:shop', 'jdbc:postgresql:/shop', 'jdbc:postgresql:///shop']) expect(readLink(l)).toEqual({ ...nothing, host: 'localhost', database: 'shop' });
  });
  it('as psql and hosting pages write it', () => {
    expect(readLink('postgres://app:p%40ss@db.example.net:5432/shop?sslmode=require')).toEqual({ ...nothing, host: 'db.example.net', port: 5432, database: 'shop', user: 'app', password: 'p@ss', tls: 'require' });
    expect(readLink('postgresql:///shop?host=/var/run/postgresql&user=app')).toEqual({ ...nothing, host: '/var/run/postgresql', database: 'shop', user: 'app' });
  });
  it('its encryption, when it says one', () => {
    const tls = (q: string) => readLink(`jdbc:postgresql://db/shop?${q}`).tls;
    expect(['disable', 'allow', 'prefer', 'require', 'verify-ca', 'verify-full'].map((m) => tls(`sslmode=${m}`))).toEqual(['off', 'prefer', 'prefer', 'require', 'require', 'require']);
    expect([tls('ssl=true'), tls('ssl'), tls('ssl=false'), tls('ssl=true&sslmode=disable'), tls('sslmode=odd')]).toEqual(['require', 'require', null, 'off', null]);
  });
  it('names what it has no use for, never its value', () => {
    expect(readLink('jdbc:postgresql://a:5432,b:5433/shop?currentSchema=sales&ApplicationName=x').unused).toEqual(['its second server', 'currentSchema', 'ApplicationName']);
  });
  it('a password with a bare percent sign is taken as it is', () => {
    expect(readLink('postgres://app:100%@db/shop').password).toBe('100%');
  });
  it('what cannot be read is said, and nothing of the link with it', () => {
    const bad = ['jdbc:mysql://app:hunter2@db/shop', 'http://hunter2', 'postgres://app:hunter/2@db/shop', 'postgres://app:12/hunter2@db/shop', 'postgres://app:12?hunter2@db/shop', 'jdbc:postgresql://db:hunter2/shop', 'postgres://app:h@x/hunter2@db/shop', 'postgres://app:h@x?hunter2@db/shop', 'jdbc:postgresql://db/shop;user=app;password=hunter2', 'jdbc:postgresql://db/shop&password=hunter2', 'jdbc:postgresql://db;password=hunter2', 'jdbc:postgresql://db:70000/shop'];
    for (const l of bad) {
      let said = '';
      try {
        readLink(l);
      } catch (e) {
        said = (e as Error).message;
      }
      expect(said, l).toMatch(/\.$/);
      expect(said, l).not.toMatch(/hunter|12|70000/);
    }
  });
  it('a database may have an @ in its name, written as links ask', () => {
    expect(readLink('postgres://db/a%40b').database).toBe('a@b');
  });
  it('an encryption that is none is not used, whatever its name', () => {
    for (const m of ['constructor', '__proto__']) expect(readLink(`jdbc:postgresql://db/shop?sslmode=${m}`)).toMatchObject({ tls: null, unused: ['sslmode'] });
  });
  it('is known when it is pasted into another field', () => {
    expect([' jdbc:postgresql:shop', 'postgres://db/shop', 'POSTGRESQL://db', '"postgres://app:x@db/shop"', 'DATABASE_URL=postgres://app:x@db/shop'].map(isLink)).toEqual([true, true, true, true, true]);
    expect(['db.example.net', 'postgres', '/var/run/postgresql'].map(isLink)).toEqual([false, false, false]);
  });
});
