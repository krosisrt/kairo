import { describe, expect, it } from 'vitest';
import { aboutText, asDbError, changedText, dropText, errorText, findRan, leftOut, lostText, oneLine, ranText, rowsText, took, waitingText, type Ran } from './databases';

const ran = (sql: string): Ran => ({ id: 1, sql, ranAt: '', elapsedMs: 1, outcome: 'done', rows: 0, more: false });

describe('a query tab’s words', () => {
  it('say how long and how many', () => {
    expect([took(38), took(4260), took(59_999), took(125_000)]).toEqual(['38 ms', '4.2 s', '59.9 s', '2 min 5 s']);
    expect([rowsText(1, false), rowsText(0, false), rowsText(10_000, true)]).toEqual(['1 row', '0 rows', 'first 10,000 rows']);
  });
  it('say what was left out', () => {
    const r = { columns: [], rows: [['1']], more: false, cut: 0, elapsedMs: 1 };
    expect(leftOut(r)).toBeNull();
    expect(leftOut({ ...r, more: true, cut: 2 })).toBe('These are the first 1 rows. The rest was not read. 2 long values are cut.');
  });
  it('say how the way is protected', () => {
    const a = { server: 'PostgreSQL 18.7', database: 'shop', dialect: 'postgres', via: 'bastion', route: 'through bastion', protection: { text: 'encrypted by ssh', detail: '', warn: false } };
    expect(aboutText(a)).toBe('PostgreSQL 18.7 · through bastion · encrypted by ssh');
    expect(aboutText({ ...a, server: 'SQLite 3.51.1', via: null, route: 'a file on this computer', protection: { text: '', detail: '/data/app.db', warn: false } })).toBe('SQLite 3.51.1 · a file on this computer');
    expect(aboutText({ ...a, via: null, route: 'direct', protection: { text: 'not encrypted', detail: '', warn: true } })).toBe('PostgreSQL 18.7 · direct · not encrypted');
  });
  it('say what changed, and what became of it', () => {
    expect([changedText(1), changedText(1200), changedText(0), changedText(null)]).toEqual(['1 row changed', '1,200 rows changed', '0 rows changed', 'Done']);
    expect([waitingText(2), waitingText(null)]).toEqual(['2 rows changed, not committed yet.', 'Not committed yet.']);
    const none = { unlocked: true, waiting: false, writing: false, unknown: false };
    expect(lostText({ ...none, unlocked: false })).toBeNull();
    expect(lostText(none)).toContain('No change was waiting');
    expect(lostText({ ...none, waiting: true })).toContain('rolls it back');
    // Never said to be undone when nobody knows.
    expect(lostText({ ...none, waiting: true, unknown: true })).toContain('may be done or not');
  });
  it('say what Reconnect gives up, and nothing when it is nothing', () => {
    const none = { saving: false, waiting: false, writing: false, exporting: false };
    expect(dropText(none)).toBeNull();
    expect(dropText({ ...none, waiting: true })).toContain('rolled back');
    // Never said to be undone when nobody knows.
    expect(dropText({ ...none, waiting: true, saving: true })).toContain('may be done or not');
    expect(dropText({ ...none, writing: true })).toContain('may be done or not');
    expect(dropText({ ...none, exporting: true })).toBe('The export is stopped.');
  });
  it('say what went wrong', () => {
    expect(errorText(asDbError({ kind: 'ended', message: 'gone' }))).toBe('gone');
    expect(asDbError('not allowed by ACL')).toEqual({ kind: 'other', message: 'not allowed by ACL' });
  });
});

describe('the history', () => {
  it('shows a statement on one line, without the comments before it', () => {
    expect(oneLine('-- mine\n/* and\nmore */ select 1,\n   2')).toBe('select 1, 2');
    expect(oneLine('-- only this')).toBe('-- only this');
  });
  it('finds by every word', () => {
    const all = [ran('select * from Orders where id = 1'), ran('select 1')];
    expect(findRan(all, 'orders SELECT')).toHaveLength(1);
    expect(findRan(all, ' ')).toHaveLength(2);
  });
  it('says when', () => {
    const now = new Date(2026, 11, 25, 15, 0);
    expect(ranText(new Date(2026, 11, 25, 9, 5).toISOString(), now)).toBe('09:05');
    expect(ranText(new Date(2026, 11, 24, 14, 29).toISOString(), now)).toBe('24 Dec, 14:29');
    expect(ranText('nonsense', now)).toBe('');
  });
});
