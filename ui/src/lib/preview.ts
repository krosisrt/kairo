/**
 * The files that have a rendered view, and which: the one list the toolbar, the sidebar's and the
 * tabs' menus and the view itself ask, so that every type is offered the same way (OCU-67).
 */
export type PreviewKind = 'markdown' | 'mermaid' | 'plantuml' | 'table';

const KINDS: Record<string, PreviewKind> = {
  md: 'markdown',
  mmd: 'mermaid', mermaid: 'mermaid',
  puml: 'plantuml', plantuml: 'plantuml', iuml: 'plantuml', pu: 'plantuml', wsd: 'plantuml',
  csv: 'table', tsv: 'table',
  jsonl: 'table', ndjson: 'table',
  xlsx: 'table', xlsm: 'table',
};

const extOf = (path: string | null | undefined): string => {
  const name = path?.split('/').pop() ?? '';
  const dot = name.lastIndexOf('.');
  return dot < 0 ? '' : name.slice(dot + 1).toLowerCase();
};

/**
 * How a file is rendered, by its extension; null for one shown only as text. A .json file is a
 * table when it holds a list of objects, which only its text (as much as is known) can say.
 */
export function previewKind(path: string | null | undefined, text?: string): PreviewKind | null {
  const ext = extOf(path);
  if (Object.hasOwn(KINDS, ext)) return KINDS[ext];
  return ext === 'json' && text !== undefined && isJsonList(text) ? 'table' : null;
}

/**
 * An Excel file: it has no text, so its table is the file as it opens, not a preview beside it
 * (the layout makes every tab of one a rendered view, and no menu offers "Open Preview").
 */
export const isWorkbook = (path: string | null | undefined): boolean => ['xlsx', 'xlsm'].includes(extOf(path));

export const isJson = (path: string | null | undefined): boolean => extOf(path) === 'json';
/** JSON Lines: an entry on each line. */
export const isJsonLines = (path: string | null | undefined): boolean => ['jsonl', 'ndjson'].includes(extOf(path));
/** Whether a text starts as a list of objects. Its start is enough: this is asked at every keystroke. */
export const isJsonList = (text: string): boolean => /^\ufeff?\s*\[\s*\{/.test(text);

/** Whether a rendered view is offered beside the text. */
export const canPreview = (path: string | null | undefined, text?: string): boolean =>
  !isWorkbook(path) && previewKind(path, text) !== null;

/** A preview the document can be changed in, so its tab says when it is unsaved. */
export const editsInPreview = (path: string | null | undefined): boolean => ['csv', 'tsv'].includes(extOf(path));
