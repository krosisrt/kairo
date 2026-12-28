import { describe, expect, it } from 'vitest';
import { bind, offsetOf, statementAt, statements, wordFrom } from './sqlText';

const texts = (sql: string, dialect: string | null = 'postgres') => statements(sql, dialect).map((s) => sql.slice(s.from, s.to));

describe('statements', () => {
  it('end at a semicolon, without the space around them', () => {
    expect(texts('select 1;\n\n  select 2 ;select 3')).toEqual(['select 1', 'select 2', 'select 3']);
    expect(texts('  ;; \n ')).toEqual([]);
    expect(texts('')).toEqual([]);
  });
  it('keep a semicolon in a string, a name or a comment', () => {
    expect(texts(`select 'a;''b;', "c;d" -- e;f\n, 1; select 2`)).toEqual([`select 'a;''b;', "c;d" -- e;f\n, 1`, 'select 2']);
    expect(texts('select /* a; /* b; */ c; */ 1; select 2')).toEqual(['select /* a; /* b; */ c; */ 1', 'select 2']);
    expect(texts('select $$a;b$$, $x$ $$; $x$; select $1; select 2')).toEqual(['select $$a;b$$, $x$ $$; $x$', 'select $1', 'select 2']);
    expect(texts(String.raw`select E'a\';b'; select 'a\'; select 2`)).toEqual([String.raw`select E'a\';b'`, String.raw`select 'a\'`, 'select 2']);
  });
  it('know what is another database’s', () => {
    expect(texts('select $$a;b$$', null)).toEqual(['select $$a', 'b$$']);
    expect(texts('select /* a /* b */ 1; select 2', null)).toEqual(['select /* a /* b */ 1', 'select 2']);
  });
  it('know SQLite’s names in brackets and backquotes', () => {
    expect(texts('select [a;b], `c;``d` from t; select 2', 'sqlite')).toEqual(['select [a;b], `c;``d` from t', 'select 2']);
    expect(texts('select a[1]; select 2')).toEqual(['select a[1]', 'select 2']);
  });
  it('keep the statements inside a trigger or a function', () => {
    const trigger = "create temp trigger t after insert on a when case new.x when 1 then 1 end begin update a set b = case when 1 then 2 else 3 end; delete from c; end";
    expect(texts(`${trigger}; select 2`, 'sqlite')).toEqual([trigger, 'select 2']);
    expect(texts('begin; select 1; end; select 2', 'sqlite')).toEqual(['begin', 'select 1', 'end', 'select 2']);
    expect(texts('create table trigger_begin (a); select 1', 'sqlite')).toEqual(['create table trigger_begin (a)', 'select 1']);
    const fn = 'create function f() returns int BEGIN ATOMIC select case when true then 1 end; select t."end" from t; END';
    expect(texts(`${fn}; select 2`)).toEqual([fn, 'select 2']);
    expect(texts('begin; select atomic; end; select 2')).toEqual(['begin', 'select atomic', 'end', 'select 2']);
  });
  it('take the comment before them, and are not comments alone', () => {
    expect(texts('-- first\nselect 1;\n-- the end\n')).toEqual(['-- first\nselect 1']);
  });
  it('run to the end when something is never closed', () => {
    expect(texts("select 'a; select 2")).toEqual(["select 'a; select 2"]);
    expect(texts('select $$ a;')).toEqual(['select $$ a;']);
  });
});

describe('the one under the caret', () => {
  const sql = 'select 1;\n\nselect 2;\n  select 3';
  const at = (pos: number) => {
    const s = statementAt(sql, pos, 'postgres');
    return s && sql.slice(s.from, s.to);
  };
  it('is where the caret is, or just after', () => {
    expect(at(0)).toBe('select 1');
    expect(at(9)).toBe('select 1');
    expect(at(10)).toBe('select 1');
    expect(at(11)).toBe('select 2');
    expect(at(20)).toBe('select 2');
    expect(at(22)).toBe('select 3');
    expect(at(sql.length)).toBe('select 3');
  });
  it('is none in an empty text', () => {
    expect(statementAt(' \n-- nothing', 3, 'postgres')).toBeNull();
  });
});

describe('an error’s place', () => {
  it('is found again in the text, whatever the characters', () => {
    const sql = 'select 1,\n  é, 😀x, nope\nfrom t';
    expect(sql.slice(offsetOf(sql, 2, 10), offsetOf(sql, 2, 14))).toBe('nope');
    expect(offsetOf(sql, 9, 1)).toBe(sql.length);
  });
  it('marks the word there', () => {
    const word = (sql: string, at: number) => {
      const s = wordFrom(sql, at);
      return sql.slice(s.from, s.to);
    };
    expect(word('where o.stauts = 1', 6)).toBe('o.stauts');
    expect(word('select "a b" x', 7)).toBe('"a b"');
    expect(word('select )', 7)).toBe(')');
    expect(word('select', 6)).toBe('t');
  });
});

describe('values', () => {
  const pg = (s: string) => bind(s, 'postgres');
  it('go apart from the SQL, the same label once', () => {
    const b = pg('select * from o where c = {{ask:Customer id}} and d > {{ask:Since}} or p = {{ask: Customer id }}');
    expect(b.sql).toBe('select * from o where c = $1 and d > $2 or p = $1');
    expect(b.labels).toEqual(['Customer id', 'Since']);
    expect(b.problem).toBeNull();
    expect(pg('select 1')).toMatchObject({ sql: 'select 1', labels: [], problem: null });
  });
  it('never join the word beside them', () => {
    expect(pg('select id{{ask:a}}').sql).toBe('select id $1');
    expect(pg('select {{ask:a}}5').sql).toBe('select $1 5');
    expect(pg('select {{ask:a}}{{ask:b}}').sql).toBe('select $1 $2');
    expect(pg('select ({{ask:a}}::int)').sql).toBe('select ($1::int)');
  });
  it('a label holds no SQL', () => {
    const text = `select {{ask:It's; "a" -- b}}; select 2`;
    expect(texts(text)).toEqual([`select {{ask:It's; "a" -- b}}`, 'select 2']);
    expect(pg(texts(text)[0])).toMatchObject({ sql: 'select $1', labels: [`It's; "a" -- b`], problem: null });
  });
  it('a default is taken as it is written, and is never SQL', () => {
    for (const fallback of ['42', String.raw`C:\new\r\x41 \'`, `it's; "a" -- b /* $1 $$`, '10:30:00', '{"a":{"b":1}}', '{x', '%_*?[^a]', ' two  spaces ', '{{host', '}}', 'a `b` c', '`', '']) {
      const text = `select {{ask:Id:\`${fallback}\`}}, 1; select 2`;
      expect(texts(text), fallback).toHaveLength(2);
      expect(pg(texts(text)[0]), fallback).toMatchObject({ sql: 'select $1, 1', labels: ['Id'], fallbacks: fallback ? { Id: fallback } : {}, problem: null });
    }
    expect(pg('select {{ask:a:`1`}}, {{ask:b:`2`}}').fallbacks).toEqual({ a: '1', b: '2' });
    expect(pg('select {{ask:a}}, {{ask:a:`1`}}, {{ask:a:`2`}}')).toMatchObject({ labels: ['a'], fallbacks: { a: '1' } });
    expect(pg('select {{ask::`1`}}').problem?.text).toMatch(/needs a name/);
    expect(pg("select '{{ask:a:`x`}}'").problem?.text).toMatch(/quotes/);
  });
  it('without backticks a colon is part of the label', () => {
    expect(pg('select {{ask:From 10:30}}')).toMatchObject({ labels: ['From 10:30'], fallbacks: {}, problem: null });
    expect(pg('select {{ask:From 10:30:`11:00`}}')).toMatchObject({ labels: ['From 10:30'], fallbacks: { 'From 10:30': '11:00' } });
  });
  it('are refused in quotes, and left alone in comments', () => {
    for (const q of [`where a = '{{ask:x}}'`, `where "{{ask:x}}" = 1`, 'where a = $${{ask:x}}$$', `where a = '%{{ask:x}}%'`]) expect(pg(q).problem?.text, q).toMatch(/quotes/);
    expect(pg('select 1 -- {{ask:x}}\n/* {{secret:y}} */')).toMatchObject({ labels: [], problem: null });
    expect(pg(`select '{{1,2},{3,4}}'::int[]`).problem).toBeNull();
  });
  it('are nothing else than {{ask:…}}', () => {
    expect(pg('select {{secret:prod}}').problem).toMatchObject({ from: 7, to: 22, text: expect.stringMatching(/keychain/) });
    expect(pg(`select '{{secret:prod}}'`).problem?.text).toMatch(/keychain/);
    expect(pg('select {{host}}').problem?.text).toMatch(/\{\{host\}\}/);
    expect(pg('select {{ask: }}').problem?.text).toMatch(/needs a name/);
    expect(pg('select {{ask:a}}, $1').problem?.text).toMatch(/every value/);
    expect(pg('select $1').problem).toBeNull();
  });
  it('are looked for in a long string in no time', () => {
    const from = performance.now();
    expect(pg(`select '${'{{ask:'.repeat(100_000)}'`).problem).toBeNull();
    expect(performance.now() - from).toBeLessThan(1000);
    expect(pg("select '{{ask:a\n}} {{secret:b}} {{ask:c}}'").problem).toMatchObject({ from: 19, to: 31, text: expect.stringMatching(/keychain/) });
  });
  it('an error’s place is found again in the text', () => {
    const text = 'select {{ask:Customer id}}, x{{ask:b}}, stauts from {{ask:Customer id}}';
    const b = pg(text);
    for (const w of ['select', ', x', 'stauts', 'from']) expect(b.back(b.sql.indexOf(w)), w).toBe(text.indexOf(w));
    expect(b.back(b.sql.indexOf('$2'))).toBe(text.indexOf('{{ask:b}}'));
    expect(b.back(b.sql.indexOf('$1') + 1)).toBe(text.indexOf('{{ask:Customer'));
    expect(b.back(999)).toBe(text.length);
  });
});
