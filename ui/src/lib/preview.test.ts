import { describe, expect, it } from 'vitest';
import { canPreview, editsInPreview, isJsonLines, isWorkbook, previewKind } from './preview';

describe('previewKind', () => {
  it('knows every rendered type, whatever the case of its extension', () => {
    expect(['a.md', 'A.MD', 'b.mmd', 'b.mermaid', 'c.puml', 'c.plantuml', 'c.iuml', 'c.pu', 'c.wsd', 'd.csv', 'd.TSV', 'e.xlsx', 'e.XLSM'].map((n) => previewKind(`/x/${n}`)))
      .toEqual(['markdown', 'markdown', 'mermaid', 'mermaid', 'plantuml', 'plantuml', 'plantuml', 'plantuml', 'plantuml', 'table', 'table', 'table', 'table']);
  });
  it('an Excel file is always its table, so none is offered', () => {
    expect([isWorkbook('/x/a.XLSX'), isWorkbook('/x/a.csv'), canPreview('/x/a.xlsx'), editsInPreview('a.xlsx')]).toEqual([true, false, false, false]);
  });
  it('is null for the rest', () => {
    for (const p of ['/x/a.json', '/x/csv', '/x.md/readme', '/x/a.constructor', '', null, undefined]) expect(canPreview(p)).toBe(false);
  });
  it('takes a .json for a table only when its text is a list of objects', () => {
    const kind = (text?: string) => previewKind('/x/a.json', text);
    expect(['[{"a":1}]', '\ufeff [\n  {', '[ {'].map(kind)).toEqual(['table', 'table', 'table']);
    expect([undefined, '', '[]', '[1, {}]', '{"a": [{}]}', 'null'].map(kind)).toEqual([null, null, null, null, null, null]);
    expect(previewKind('/x/a.txt', '[{')).toBeNull();
    expect([previewKind('a.jsonl'), previewKind('a.ndjson'), isJsonLines('a.JSONL'), isJsonLines('a.json')]).toEqual(['table', 'table', true, false]);
  });
  it('only a CSV is edited in its preview', () => {
    expect([editsInPreview('a.csv'), editsInPreview('a.md'), editsInPreview('a.jsonl')]).toEqual([true, false, false]);
  });
});
