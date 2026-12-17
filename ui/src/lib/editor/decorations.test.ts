import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { decorations, findHits, NO_DECORATIONS } from './decorations';
import { buildMatcher, DEFAULT_SEARCH_OPTIONS } from '../searchQuery';

function full(state: EditorState) {
  const m = buildMatcher('err "time out" ab', DEFAULT_SEARCH_OPTIONS);
  const fresh = EditorState.create({ doc: state.doc.toString(), extensions: [decorations({ ...NO_DECORATIONS, matcher: m })] });
  return fresh.field(findHits);
}

describe('find hits after edits', () => {
  it('match a full search, edit after edit', () => {
    const matcher = buildMatcher('err "time out" ab', DEFAULT_SEARCH_OPTIONS);
    const lines = Array.from({ length: 200 }, (_, i) => (i % 3 ? `line ${i} error ab time out` : `plain ${i}`));
    let state = EditorState.create({ doc: lines.join('\n'), extensions: [decorations({ ...NO_DECORATIONS, matcher })] });
    let seed = 7;
    const rand = (n: number) => { seed = (seed * 48271) % 2147483647; return seed % n; };
    const inserts = ['err', 'x', '\n', 'time out ', 'ab', ' ', 'rr'];
    for (let k = 0; k < 300; k++) {
      const len = state.doc.length;
      const from = rand(len + 1);
      const to = Math.min(len, from + rand(6));
      state = state.update({ changes: { from, to, insert: inserts[rand(inserts.length)] } }).state;
      expect(state.field(findHits)).toEqual(full(state));
    }
  });

  it('multiple changes in one transaction', () => {
    const matcher = buildMatcher('err', DEFAULT_SEARCH_OPTIONS);
    let state = EditorState.create({ doc: 'err a\nb err\nc\nerr', extensions: [decorations({ ...NO_DECORATIONS, matcher })] });
    state = state.update({ changes: [{ from: 0, insert: 'x' }, { from: 14, insert: 'err ' }] }).state;
    const fresh = EditorState.create({ doc: state.doc.toString(), extensions: [decorations({ ...NO_DECORATIONS, matcher })] });
    expect(state.field(findHits)).toEqual(fresh.field(findHits));
  });
});
