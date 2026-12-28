/**
 * How tables point to each other (OCU-94): the core's answer (`src/db/browse.rs`), as a
 * PlantUML diagram and in words. The screen is RelationsView.svelte.
 */
import type { ObjectKind } from './browse';

export interface RelatedColumn {
  name: string;
  typeName: string;
  /** In the primary key. */
  key: boolean;
  /** In a foreign key, drawn here or not. */
  foreign: boolean;
}
export interface Related {
  schema: string;
  name: string;
  kind: ObjectKind;
  columns: RelatedColumn[];
}
/** A foreign key; `from` and `to` are places in `tables`. */
export interface Link {
  name: string;
  from: number;
  to: number;
  fromColumns: string[];
  toColumns: string[];
  /** At most one row of `from` for each of `to`. */
  unique: boolean;
  /** A row of `from` may point to nothing. */
  optional: boolean;
}
export interface Relations {
  tables: Related[];
  links: Link[];
  /** How many tables have a relation: more than `tables` in a large schema. */
  found: number;
  /** The schema's tables with none. */
  alone: number;
}

/** A longer text takes too long to draw. */
const MAX_TEXT = 48_000;
/** Characters shown of one name. PostgreSQL's have 63 bytes at most; SQLite's have no end. */
const MAX_NAME = 80;
/** Columns shown of one table, fewer when the text would be too long. */
const MOST = [40, 20, 10, 5, 2];

/**
 * A name as text of a diagram: whatever the database allows in it, none of it is taken for PlantUML's
 * own signs. `<U+0028>` is PlantUML's way to write a character by its number.
 */
export const label = (text: string): string =>
  text.replace(/\s+/g, ' ').replace(/[^\p{L}\p{N}\p{M}_ ]/gu, (c) => `<U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}>`);

/** A name as it is drawn: its start, when it is very long. */
const short = (name: string) => label(name.length > MAX_NAME ? `${[...name.slice(0, 2 * MAX_NAME)].slice(0, MAX_NAME).join('')}…` : name);

/** A table's name, with its schema when that is another. */
export const relatedName = (t: Pick<Related, 'schema' | 'name'>, schema: string) => (t.schema === schema ? t.name : `${t.schema}.${t.name}`);

/** The columns drawn of a table: those of the keys, or all of them. Of more than `most`, the keys' stay. */
function shownColumns(r: Relations, table: number, all: boolean, most: number): { columns: RelatedColumn[]; more: number } {
  // What a foreign key points to need not be the primary key.
  const pointed = new Set(r.links.filter((l) => l.to === table).flatMap((l) => l.toColumns.map(lower)));
  const inKey = (c: RelatedColumn) => c.key || c.foreign || pointed.has(lower(c.name));
  const columns = r.tables[table].columns.filter((c) => all || inKey(c));
  let keys = most;
  let others = most - columns.filter(inKey).length;
  const kept = columns.length <= most ? columns : columns.filter((c) => (inKey(c) ? keys-- > 0 : others-- > 0));
  return { columns: kept, more: columns.length - kept.length };
}
const lower = (s: string) => s.toLowerCase();

/**
 * The diagram as PlantUML, which can join a column to a column; Mermaid joins tables only (owner,
 * 2026-12-28). `all`: every column, else those of the keys. `ground`: the colour behind it. Null: it is
 * too much to draw, whatever is left out.
 */
export function diagramText(r: Relations, schema: string, all: boolean, ground?: string): string | null {
  for (const most of MOST) {
    const text = written(r, schema, all, most, ground);
    if (text !== null && text.length <= MAX_TEXT) return text;
  }
  return null;
}

function written(r: Relations, schema: string, all: boolean, most: number, ground?: string): string | null {
  // A line of the text for each: no fewer columns make them fewer.
  if (r.links.length > MAX_TEXT / 10) return null;
  const out = ['@startuml', ...(ground ? [`skinparam backgroundColor ${ground}`] : []), 'left to right direction', 'hide circle', 'hide methods', 'hide empty members'];
  // A line from a table to itself would end on top of its rows: it goes to the box and says the columns.
  const joined = r.links.filter((l) => l.from !== l.to);
  const ends = r.tables.map((t, i) => {
    const { columns, more } = shownColumns(r, i, all, most);
    const rows = columns.map((c) => {
      const keys = [c.key && 'PK', c.foreign && 'FK'].filter(Boolean).join(',');
      // SQLite takes a column without a type.
      return `${short(c.name)}${c.typeName && ` : ${short(c.typeName)}`}${keys && ` <<${keys}>>`}`;
    });
    // PlantUML looks for a link's column as a word anywhere in a row, its type too, and takes the first
    // row that has it. A name that is not one word, or is in another row, gets a mark nobody sees.
    const words = rows.map((row) => new Set(lower(row).split(/[^\p{L}\p{N}\p{M}_]+/u)));
    const linked = new Set(joined.flatMap((l) => [...(l.from === i ? l.fromColumns : []), ...(l.to === i ? l.toColumns : [])]).map(lower));
    const marks: string[] = [];
    const byWord = columns.map((c, k) => {
      if (!linked.has(lower(c.name))) return '';
      if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(c.name) && c.name.length <= MAX_NAME && words.every((w, other) => other === k || !w.has(lower(c.name)))) return c.name;
      let mark = `key${k + 1}`;
      while (words.some((w) => w.has(mark))) mark += '_';
      marks[k] = mark;
      return mark;
    });
    if (more) rows.push(`${more} more`);
    // A mark has a width: with one in a table every row has one, so the names stay in line. No column's
    // name is looked up as a number.
    if (marks.length) rows.forEach((row, k) => (rows[k] = `<size:1><color:#00000000>${marks[k] ?? '0000'}</color></size>${row}`));
    // A name that ends with an escape would be read as a type's parameter: no character's width after it.
    out.push(`entity "${short(relatedName(t, schema))}\u200b" as t${i} {`, ...rows.map((row) => `  {field} ${row}`), '}');
    return new Map(columns.map((c, k) => [lower(c.name), byWord[k]]));
  });
  const end = (table: number, column: string) => {
    const word = ends[table].get(lower(column));
    return `t${table}${word ? `::${word}` : ''}`;
  };
  // The table pointed to first, so it stands at the left. A key of several columns has a line for each.
  for (const l of r.links) {
    const line = `${l.optional ? '|o' : '||'}--${l.unique ? 'o|' : 'o{'}`;
    const names = (columns: string[]) => columns.map(short).join(', ');
    if (l.from === l.to) out.push(`t${l.to} ${line} t${l.from} : ${names(l.fromColumns)} <U+2192> ${names(l.toColumns)}`);
    else l.fromColumns.forEach((column, k) => out.push(`${end(l.to, l.toColumns[k] ?? '')} ${line} ${end(l.from, column)}`));
  }
  out.push('@enduml');
  return out.join('\n') + '\n';
}

/** The table a part of the drawing is of, by the name its box has in the text. */
export function tableAt(name: string | null | undefined): number | null {
  const m = /^t(\d+)$/.exec(name ?? '');
  return m && Number(m[1]);
}

const tables = (n: number) => `${n.toLocaleString('en-US')} ${n === 1 ? 'table' : 'tables'}`;

/** What the drawing shows, short, and what it leaves out. */
export function relationsText(r: Relations): { short: string; long: string } {
  const cut = r.found > r.tables.length;
  const short = cut ? `${r.tables.length} of ${tables(r.found)}` : tables(r.tables.length);
  const long = [
    cut && `The ${r.tables.length} tables with the most relations, of ${r.found.toLocaleString('en-US')}: choose a table to see what is around it.`,
    r.alone > 0 && `${tables(r.alone)} without relations ${r.alone === 1 ? 'is' : 'are'} not in the drawing.`,
  ].filter(Boolean);
  return { short, long: long.join(' ') };
}

/** Text that Markdown shows as it is: a name of the database is no link, picture or HTML in the note. */
const plain = (text: string) =>
  text.replace(/\s+/g, ' ').replace(/[!-/:-@[-`{-~]/g, (c, at: number, all: string) => (/[-_]/.test(c) && /[\p{L}\p{N}]/u.test(all[at - 1] ?? '') && /[\p{L}\p{N}]/u.test(all[at + 1] ?? '') ? c : `\\${c}`));

/** A name for the diagram's file, of its title: as `db_export` makes one. */
export const relationsFile = (title: string, format: string): string => `${[...title.replace(/[/\\:\p{C}]/gu, '-')].slice(0, 80).join('')}.${format}`;

/** A note with the diagram in it: a preview draws it, and it stays text. */
export function relationsNote(title: string, r: Relations, text: string): string {
  const { long } = relationsText(r);
  return `# ${plain(title)}\n\n${long ? `${long}\n\n` : ''}\`\`\`plantuml\n${text}\`\`\`\n`;
}

/** An SVG's own size, from its viewBox. */
export function drawnSize(svg: string): { w: number; h: number } | null {
  const m = /<svg\b[^>]*?viewBox="\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)/i.exec(svg);
  return m && Number(m[1]) > 0 && Number(m[2]) > 0 ? { w: Number(m[1]), h: Number(m[2]) } : null;
}
