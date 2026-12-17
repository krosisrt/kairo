/**
 * Open Regex Checker tabs. A checker is a tab whose path is
 * `kairo:regex/<n>/Regex Checker`; its state lives here while the tab is
 * open (not across relaunches, like untitled documents).
 */
import { layout } from '../layout.svelte';
import { DEFAULT_FLAVOURS, type Flags, type FlavourId } from './flavours';

export const REGEX_PREFIX = 'kairo:regex/';
export const isRegexChecker = (path: string | null | undefined): boolean => !!path && path.startsWith(REGEX_PREFIX);

export type CheckerView = 'results' | 'differences' | 'explain' | 'replace' | 'code';

export interface CheckerSession {
  pattern: string;
  flags: Flags;
  /**
   * What to test on: the editor tab used last (follows as you switch tabs),
   * one document (its live text), or text typed here.
   */
  source: { kind: 'follow' } | { kind: 'doc'; path: string } | { kind: 'text' };
  text: string;
  /** The last document tested on, to go back to from typed text. */
  lastDoc: string | null;
  replace: string;
  view: CheckerView;
  flavours: FlavourId[];
}

let seq = 0;

class Checkers {
  sessions = $state<Record<string, CheckerSession>>({});
  /** The document tab used last in this window (not a checker or other tool tab). */
  lastEditor = $state<string | null>(null);

  forget(open: Set<string>): void {
    for (const p of Object.keys(this.sessions)) if (!open.has(p)) delete this.sessions[p];
  }
}

export const checkers = new Checkers();

export interface OpenOptions {
  pattern?: string;
  /** The document to test on; typed text otherwise. */
  sourcePath?: string | null;
  flags?: Partial<Flags>;
  flavours?: FlavourId[];
}

/** Open a checker in the column beside the active one. */
export function openRegexChecker(o: OpenOptions = {}): string {
  seq += 1;
  const path = `${REGEX_PREFIX}${seq}/Regex Checker`;
  checkers.sessions[path] = {
    pattern: o.pattern ?? '',
    flags: { i: false, m: true, s: false, x: false, u: false, ...o.flags },
    // Follow the active tab by default; it starts on the document the checker was opened from.
    source: o.sourcePath ? { kind: 'follow' } : { kind: 'text' },
    text: o.sourcePath ? '' : 'login ok user_id=4821\nsession user_id=4821\ndenied user_id=77 at 2026-11-13\n',
    lastDoc: o.sourcePath ?? null,
    replace: '',
    view: 'results',
    flavours: o.flavours?.length ? o.flavours : DEFAULT_FLAVOURS,
  };
  if (o.sourcePath) noteActive(o.sourcePath);
  layout.openBeside(path);
  return path;
}

/** The active tab changed: remember it if it's a document (App calls this). */
export function noteActive(path: string | null | undefined): void {
  if (path && !path.startsWith('kairo:')) checkers.lastEditor = path;
}

/** The document a checker tests on now, if any. */
export function sourceOf(s: CheckerSession): string | null {
  if (s.source.kind === 'doc') return s.source.path;
  if (s.source.kind === 'follow') return checkers.lastEditor;
  return null;
}

/** Test a checker on one document (a file dropped on it, a pick from the menu). */
export function testOn(checkerPath: string, docPath: string): void {
  const s = checkers.sessions[checkerPath];
  if (!s) return;
  s.source = { kind: 'doc', path: docPath };
  s.lastDoc = docPath;
}
