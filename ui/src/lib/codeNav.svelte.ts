/**
 * Code navigation in this window: the source editor in use (for menus and
 * shortcuts), where you have been (Back / Forward), and the references shown
 * in the sidebar.
 */
import { layout } from './layout.svelte';
import { revealLine } from './reveal.svelte';
import { findReferences, isIndexedType, type References, type SymbolKind } from './tauri';

/** A position in a file. Lines from 1; columns in UTF-16 units. */
export interface Place {
  path: string;
  line: number;
  col?: number;
  len?: number;
}

export type EditorAction =
  | 'definition' | 'references' | 'goToLine' | 'bracket' | 'symbolsInFile' | 'find' | 'findReplace' | 'rename'
  // The toolbox (Tools menu)
  | 'inspect' | 'tools' | 'generate' | 'insertUuid' | 'insertNow' | 'toggleInvisibles' | 'regexChecker'
  | 'runInTerminal' | 'runWhere';

/** A tool of the toolbox, as the search field lists it after ">". */
export interface ToolEntry {
  label: string;
  /** Its group, and why it is offered ("detected", "pinned"). */
  description: string;
  /** Where its result goes. */
  detail: string;
  run: () => void;
}

/** A symbol of the open file, for the search field's "@" list. */
export interface FileSymbolEntry {
  name: string;
  kind: SymbolKind;
  container: string;
  line: number;
  place: Place;
}

/** What the source editor in the active pane offers to menus and shortcuts. */
export interface ActiveEditor {
  place(): Place | null;
  run(action: EditorAction): void;
  /** Lines in the document (for ":"). */
  lineCount(): number;
  /** The file's symbols (for "@"); empty when it isn't code. */
  symbols(): Promise<FileSymbolEntry[]>;
  /** The toolbox's tools as they apply here now (for ">"). */
  tools(): ToolEntry[];
  focus(): void;
}

export interface ReferencesView {
  name: string;
  /** The file asked from: its language family is searched. */
  from: string;
  status: 'loading' | 'done' | 'error';
  result: References | null;
  error?: string;
  /** The files like `from`, in words, when they aren't indexed: only `from` itself was searched. */
  unindexed?: string;
}

/** The files whose type isn't indexed, in words (".py files"), when `path` is one; else undefined. */
export async function unindexedType(path: string): Promise<string | undefined> {
  if (await isIndexedType(path).catch(() => true)) return undefined;
  const name = path.split('/').pop() ?? '';
  const dot = name.lastIndexOf('.');
  return dot > 0 ? `.${name.slice(dot + 1)} files` : 'files without an extension';
}

/** Most places Back remembers. */
const HISTORY_MAX = 100;

const samePlace = (a: Place, b: Place) => a.path === b.path && a.line === b.line;

function open(p: Place): void {
  layout.openFile(p.path);
  revealLine.request(p.path, p.line, p.col, p.len);
}

class CodeNav {
  active = $state.raw<ActiveEditor | null>(null);
  back = $state.raw<Place[]>([]);
  forward = $state.raw<Place[]>([]);
  references = $state.raw<ReferencesView | null>(null);
  /** Put a query in the window's file search; set by the window. */
  searchWorkspace: ((query: string) => void) | null = null;

  private refSeq = 0;

  /** Open `to`, remembering where the cursor was for Back. */
  jump(to: Place): void {
    const here = this.active?.place();
    if (here && !samePlace(here, to)) {
      this.back = [...this.back, here].slice(-HISTORY_MAX);
      this.forward = [];
    }
    open(to);
  }

  goBack(): void {
    const to = this.back.at(-1);
    if (!to) return;
    const here = this.active?.place();
    this.back = this.back.slice(0, -1);
    if (here) this.forward = [...this.forward, here].slice(-HISTORY_MAX);
    open(to);
  }

  goForward(): void {
    const to = this.forward.at(-1);
    if (!to) return;
    const here = this.active?.place();
    this.forward = this.forward.slice(0, -1);
    if (here) this.back = [...this.back, here].slice(-HISTORY_MAX);
    open(to);
  }

  /** Find where `name` is used and show it in the sidebar. */
  async showReferences(name: string, from: string, text?: string): Promise<void> {
    const seq = ++this.refSeq;
    this.references = { name, from, status: 'loading', result: null };
    try {
      const [result, unindexed] = await Promise.all([findReferences(name, from, text), unindexedType(from)]);
      if (seq === this.refSeq) this.references = { name, from, status: 'done', result, unindexed };
    } catch (e) {
      if (seq === this.refSeq) this.references = { name, from, status: 'error', result: null, error: String(e) };
    }
  }

  closeReferences(): void {
    this.refSeq++;
    this.references = null;
  }
}

export const codeNav = new CodeNav();
