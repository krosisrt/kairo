import { history, redo, undo } from '@codemirror/commands';
import { EditorState, type TransactionSpec } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { linked, linkField, setLink } from './sqlLink';

describe('whose text it is', () => {
  let state: EditorState;
  const link = { file: 'orders', was: 'select 1' };
  const go = (t: TransactionSpec) => (state = state.update(t).state);
  const now = () => [state.doc.toString(), state.field(linkField)?.file ?? null];
  const start = () => {
    state = EditorState.create({ doc: 'mine', extensions: [history({ newGroupDelay: 0 }), linked] });
    go({ changes: { from: 0, to: 4, insert: 'select 1' }, effects: setLink.of(link) });
  };
  const step = (what: typeof undo) => what({ state, dispatch: (tr) => (state = tr.state) });

  it('is the query’s after a load, and after an edit of it', () => {
    start();
    expect(now()).toEqual(['select 1', 'orders']);
    go({ changes: { from: 7, to: 8, insert: '2' } });
    expect(now()).toEqual(['select 2', 'orders']);
  });
  it('is the old text’s again after Undo', () => {
    start();
    step(undo);
    expect(now()).toEqual(['mine', null]);
    step(redo);
    expect(now()).toEqual(['select 1', 'orders']);
  });
  it('is nobody’s once all of it was replaced or deleted, until Undo', () => {
    for (const insert of ['drop everything', '']) {
      start();
      go({ changes: { from: 0, to: 8, insert } });
      expect(now()).toEqual([insert, null]);
      step(undo);
      expect(now()).toEqual(['select 1', 'orders']);
    }
  });
});
