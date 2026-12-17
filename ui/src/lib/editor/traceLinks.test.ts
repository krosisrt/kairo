import { describe, expect, it } from 'vitest';
import { findTraceLinks } from './traceLinks';

const links = (s: string) => findTraceLinks(s).map((l) => ({ hint: l.hint, line: l.line, col: l.col, text: s.slice(l.from, l.to) }));

describe('findTraceLinks', () => {
  it('reads Python tracebacks', () => {
    expect(links('  File "/app/src/main.py", line 12, in run')).toEqual([
      { hint: '/app/src/main.py', line: 12, col: undefined, text: '/app/src/main.py", line 12' },
    ]);
  });

  it('reads Node, Rust and Go traces', () => {
    expect(links('    at handler (/srv/app/index.js:41:17)')[0]).toMatchObject({ hint: '/srv/app/index.js', line: 41, col: 17 });
    expect(links('    at /srv/app/index.js:41:17')[0]).toMatchObject({ hint: '/srv/app/index.js', line: 41 });
    expect(links("thread 'main' panicked at src/main.rs:10:5:")[0]).toMatchObject({ hint: 'src/main.rs', line: 10, col: 5 });
    expect(links('  --> src/lib.rs:4:9')[0]).toMatchObject({ hint: 'src/lib.rs', line: 4, col: 9 });
    expect(links('\t/home/u/go/src/app/main.go:27 +0x1d')[0]).toMatchObject({ hint: '/home/u/go/src/app/main.go', line: 27 });
  });

  it('reads Java and Kotlin frames as package paths', () => {
    expect(links('\tat com.acme.billing.Invoice$Line.total(Invoice.java:88)')).toEqual([
      { hint: 'com/acme/billing/Invoice.java', line: 88, col: undefined, text: 'Invoice.java:88)' },
    ]);
    expect(links('at MainKt.main(Main.kt:5)')[0]).toMatchObject({ hint: 'Main.kt', line: 5 });
  });

  it('reads compiler and linter messages', () => {
    expect(links('src/app.ts(12,5): error TS2322')[0]).toMatchObject({ hint: 'src/app.ts', line: 12, col: 5 });
    expect(links('app/models.py:30:1: E302 expected 2 blank lines')[0]).toMatchObject({ hint: 'app/models.py', line: 30, col: 1 });
    expect(links('~/notes/todo.md:3')[0]).toMatchObject({ hint: '~/notes/todo.md', line: 3 });
  });

  it('leaves URLs, times and versions alone', () => {
    expect(links('see http://example.com:8080/path and https://x.io:443')).toEqual([]);
    expect(links('12:30:45 started v1.2:3 on localhost:3000')).toEqual([]);
    expect(links('user@host.com:22')).toEqual([]);
  });

  it('finds several on a line, without overlaps', () => {
    const found = links('a.py:1 and b/c.rs:2:3');
    expect(found.map((f) => f.hint)).toEqual(['a.py', 'b/c.rs']);
  });
});

describe('findTraceLinks paths', () => {
  it('allows scoped package folders', () => {
    expect(findTraceLinks('at node_modules/@vite/client/dist/env.mjs:3:1')[0]).toMatchObject({
      hint: 'node_modules/@vite/client/dist/env.mjs', line: 3, col: 1,
    });
  });
});
