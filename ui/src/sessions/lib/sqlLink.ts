/**
 * The saved query the editor's text came from (SKEIN-68), as part of the editor's history: Undo
 * after a load brings back the old text and whose it was. Text that takes the place of the whole
 * query is not that query any more, so ⌘S asks for a new name instead of overwriting its file (the
 * Mac look of 973cd7f did overwrite one).
 */
import { invertedEffects } from '@codemirror/commands';
import { EditorState, StateEffect, StateField, type Extension } from '@codemirror/state';

export interface Link {
  /** The query's file, and the text that file had. */
  file: string;
  was: string;
}

export const setLink = StateEffect.define<Link | null>();
export const linkField = StateField.define<Link | null>({
  create: () => null,
  update(l, tr) {
    for (const e of tr.effects) if (e.is(setLink)) l = e.value;
    return l;
  },
});

export const linked: Extension = [
  linkField,
  invertedEffects.of((tr) => (tr.effects.some((e) => e.is(setLink)) ? [setLink.of(tr.startState.field(linkField))] : [])),
  EditorState.transactionExtender.of((tr) => {
    if (!tr.docChanged || !tr.startState.field(linkField) || tr.effects.some((e) => e.is(setLink))) return null;
    let whole = false;
    tr.changes.iterChanges((from, to) => (whole ||= from === 0 && to === tr.startState.doc.length));
    return whole ? { effects: setLink.of(null) } : null;
  }),
];
