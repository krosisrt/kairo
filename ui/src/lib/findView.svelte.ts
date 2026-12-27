/**
 * The sidebar's Find & Replace view, per window: the query and its filters,
 * the running search and what it has found. The search itself runs in the
 * backend (src/find.rs), which sends its results in batches.
 */
import { isWorkbook } from './preview';
import {
  findStart, findCancel, findReport, writeFindReport, onFindBatch, onFindDone, onFindProgress, saveFileAs, errorMessage,
  replacePlan, replacePreviewFile, pickDirectory, recipePlan, recipePreviewFile,
  type FindFile, type FindStats, type FindScope, type ReportInfo, type ReplaceArgs, type ReplaceResult, type SyntaxScope, type LogLevel,
} from './tauri';
import { searchState } from './searchState.svelte';
import { documents } from './documents.svelte';
import { applyReplace, applyEdits, applyRecipe, undoReplace, openBuffers, type AppliedReplace } from './replaceRun';
import type { RecipeStep } from './recipes';
import type { RecipeArgs } from './tauri';
import type { LineEdit } from './tauri';

export type FindScopeKind = 'open' | 'indexed' | 'folder';

const PREFS_KEY = 'kairo-find-view';

interface Prefs {
  scope: FindScopeKind;
  include: string;
  exclude: string;
  contextLines: number;
  fullLogScan: boolean;
  folder: string;
  recentFolders: string[];
  noIgnore: boolean;
  hidden: boolean;
  maxFileMb: number;
  syntax: SyntaxScope;
  logLevel: LogLevel;
}

function loadPrefs(): Partial<Prefs> {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    return raw ? (JSON.parse(raw) as Partial<Prefs>) : {};
  } catch {
    return {};
  }
}

/** "2026-11-13 14:32", local time. */
export function formatWhen(d: Date): string {
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Searched but never changed: a large file, an Excel file. */
export const isFixed = (f: { path: string; source: string }): boolean => f.source === 'log' || isWorkbook(f.path);

/** A hit's identity in the exclusion set. */
export function hitKey(path: string, line: number, col: number): string {
  return `${path}\n${line}:${col}`;
}

type Early = { kind: 'batch'; job: number; files: FindFile[] } | { kind: 'done'; job: number; stats: FindStats | null; error: string | null };

class FindView {
  /** Which sidebar view shows: the hosts, the folder tree or this one. */
  view = $state<'hosts' | 'index' | 'find'>('index');
  query = $state('');
  include = $state('');
  exclude = $state('');
  scope = $state<FindScopeKind>('indexed');
  contextLines = $state(0);
  fullLogScan = $state(false);
  /** Folder on disk (the Folder… scope) and the ones used before, newest first. */
  folder = $state('');
  recentFolders = $state<string[]>([]);
  noIgnore = $state(false);
  hidden = $state(false);
  maxFileMb = $state(500);
  /** Only hits in code, in comments and text, or in strings. */
  syntax = $state<SyntaxScope>('anywhere');
  /** Logs only: a level, and a time range ("2026-11-13T14:32"; empty = open). */
  logLevel = $state<LogLevel>('any');
  logSince = $state('');
  logUntil = $state('');
  /** While a folder search runs: how far it has got. */
  progress = $state<FindStats | null>(null);

  running = $state(false);
  files = $state.raw<FindFile[]>([]);
  stats = $state<FindStats | null>(null);
  error = $state<string | null>(null);
  /** Bumped to ask the view to focus its query field. */
  focusSeq = $state(0);

  // ── Replace ──
  showReplace = $state(false);
  replacement = $state('');
  /** Files left out of Replace All. */
  excludedFiles = $state(new Set<string>());
  /** Hits left out of Replace All, as `hitKey`s. */
  excludedHits = $state(new Set<string>());
  /** The last Replace All, for Undo. */
  lastReplace = $state<{
    journal: string | null;
    /** Open documents changed in their tabs: their text before and after. */
    buffers: { path: string; before: string; after: string }[];
    replaced: number;
    files: number;
  } | null>(null);

  private job: number | null = null;
  /** The query and scope behind the results shown, for the report. */
  private ran: { when: Date; scope: FindScopeKind } | null = null;
  /** Events that came before `findStart` returned their job's id. */
  private early: Early[] = [];
  private starting = 0;
  /** Counts runs, so a reply to an older one is recognised. */
  private runSeq = 0;

  constructor() {
    const p = loadPrefs();
    if (p.scope === 'open' || p.scope === 'indexed' || p.scope === 'folder') this.scope = p.scope;
    if (typeof p.folder === 'string') this.folder = p.folder;
    if (Array.isArray(p.recentFolders)) this.recentFolders = p.recentFolders.filter((f) => typeof f === 'string').slice(0, 8);
    if (typeof p.noIgnore === 'boolean') this.noIgnore = p.noIgnore;
    if (typeof p.hidden === 'boolean') this.hidden = p.hidden;
    if (typeof p.maxFileMb === 'number' && p.maxFileMb > 0) this.maxFileMb = p.maxFileMb;
    if (p.syntax === 'code' || p.syntax === 'comments' || p.syntax === 'strings') this.syntax = p.syntax;
    if (p.logLevel === 'debug' || p.logLevel === 'info' || p.logLevel === 'warn' || p.logLevel === 'error') this.logLevel = p.logLevel;
    if (this.scope === 'folder' && !this.folder) this.scope = 'indexed';
    if (typeof p.include === 'string') this.include = p.include;
    if (typeof p.exclude === 'string') this.exclude = p.exclude;
    if (typeof p.contextLines === 'number') this.contextLines = Math.max(0, Math.min(5, Math.round(p.contextLines)));
    if (typeof p.fullLogScan === 'boolean') this.fullLogScan = p.fullLogScan;
  }

  private savePrefs(): void {
    const p: Prefs = {
      scope: this.scope, include: this.include, exclude: this.exclude,
      contextLines: this.contextLines, fullLogScan: this.fullLogScan,
      folder: this.folder, recentFolders: this.recentFolders,
      noIgnore: this.noIgnore, hidden: this.hidden, maxFileMb: this.maxFileMb, syntax: this.syntax,
      logLevel: this.logLevel,
    };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(p)); } catch { /* not essential */ }
  }

  /** Listen for this window's results; returns the cleanup. */
  async listen(): Promise<() => void> {
    const offBatch = await onFindBatch((e) => this.take({ kind: 'batch', ...e }));
    const offDone = await onFindDone((e) => this.take({ kind: 'done', ...e }));
    const offProgress = await onFindProgress((e) => {
      if (e.job === this.job && this.running) this.progress = e.stats;
    });
    return () => { offBatch(); offDone(); offProgress(); };
  }

  private take(e: Early): void {
    if (e.job !== this.job) {
      // Possibly the search being started: keep it until its id is known.
      if (this.starting > 0) this.early.push(e);
      return;
    }
    if (e.kind === 'batch') {
      this.files = [...this.files, ...e.files];
    } else {
      this.running = false;
      this.stats = e.stats;
      if (e.error) this.error = e.error;
    }
  }

  /** Show the view (and search for `query`, when given). */
  open(query?: string): void {
    this.view = 'find';
    this.focusSeq++;
    if (query !== undefined && query.trim()) {
      this.query = query;
      void this.run();
    }
  }

  /** What a search depends on: when it changes, the results are out of date. */
  key(): string {
    return JSON.stringify([
      this.query, this.include, this.exclude, this.scope, this.contextLines, this.fullLogScan, searchState.options,
      this.folder, this.noIgnore, this.hidden, this.maxFileMb, this.syntax,
      this.logLevel, this.logSince, this.logUntil,
    ]);
  }

  /** The key of the last search started. */
  lastRunKey = '';

  /** Search again with what the fields say now. */
  async run(): Promise<void> {
    const q = this.query.trim();
    const seq = ++this.runSeq;
    this.lastRunKey = this.key();
    this.cancel();
    this.job = null;
    this.files = [];
    this.stats = null;
    this.error = null;
    this.excludedFiles = new Set();
    this.excludedHits = new Set();
    this.edits = new Map();
    this.progress = null;
    if (!q) {
      this.running = false;
      this.ran = null;
      return;
    }
    this.savePrefs();
    if (this.scope === 'folder' && !this.folder) {
      this.running = false;
      this.error = 'Choose a folder to search (Folder…)';
      return;
    }
    const scope: FindScope = this.scope === 'folder'
      ? { kind: 'folder', path: this.folder }
      : this.scope === 'open'
      ? {
          kind: 'open',
          docs: Object.values(documents.docs)
            .filter((d) => d.status === 'ready' && d.readOnly !== 'workbook')
            .map((d) => ({ path: d.path, text: d.text })),
        }
      : { kind: 'indexed' };
    this.running = true;
    this.ran = { when: new Date(), scope: this.scope };
    this.starting++;
    try {
      const job = await findStart(
        {
          query: this.query,
          options: { ...searchState.options },
          include: this.include,
          exclude: this.exclude,
          contextLines: this.contextLines,
          fullLogScan: this.fullLogScan,
          noIgnore: this.noIgnore,
          hidden: this.hidden,
          maxFileMb: this.maxFileMb,
          syntax: this.syntax,
          logLevel: this.logLevel,
          logSince: this.logSince,
          logUntil: this.logUntil,
        },
        scope,
      );
      // A newer run started meanwhile: this one's results don't belong here.
      if (seq !== this.runSeq) {
        void findCancel(job);
        return;
      }
      this.job = job;
      const mine = this.early.filter((e) => e.job === job);
      for (const e of mine) this.take(e);
    } catch (e) {
      if (seq !== this.runSeq) return;
      this.running = false;
      this.error = errorMessage(e);
    } finally {
      this.starting--;
      if (this.starting === 0) this.early = [];
    }
  }

  /** Stop the running search; what it found stays. */
  cancel(): void {
    if (this.running && this.job !== null) void findCancel(this.job);
  }

  /** Search `path` (a folder already picked, from the recent list) from now on. */
  useFolder(path: string): void {
    this.folder = path;
    this.scope = 'folder';
    this.recentFolders = [path, ...this.recentFolders.filter((f) => f !== path)].slice(0, 8);
    this.savePrefs();
  }

  /** Pick a folder on disk with the system dialog (which also lets the app read it). */
  async chooseFolder(): Promise<boolean> {
    const picked = await pickDirectory('Find in folder', this.folder || undefined);
    if (!picked) return false;
    this.useFolder(picked);
    return true;
  }

  /** Forget the results. */
  clear(): void {
    this.cancel();
    this.job = null;
    this.files = [];
    this.stats = null;
    this.error = null;
    this.running = false;
    this.ran = null;
  }

  get canReport(): boolean {
    return this.job !== null && !this.running && !!this.stats;
  }

  private info(): ReportInfo {
    const ran = this.ran ?? { when: new Date(), scope: this.scope };
    const scope = ran.scope === 'open' ? 'Open files' : ran.scope === 'folder' ? `Folder ${this.folder}` : 'Indexed folders';
    return { when: formatWhen(ran.when), scope };
  }

  // ── Replace across files ──────────────────────────────────────────────────

  toggleFile(path: string): void {
    const next = new Set(this.excludedFiles);
    if (next.has(path)) next.delete(path); else next.add(path);
    this.excludedFiles = next;
  }

  toggleHit(path: string, line: number, col: number): void {
    const k = hitKey(path, line, col);
    const next = new Set(this.excludedHits);
    if (next.has(k)) next.delete(k); else next.add(k);
    this.excludedHits = next;
  }

  /** Matches Replace All would change, as far as the listed results tell. */
  get replaceCount(): number {
    let n = 0;
    for (const f of this.files) {
      if (this.excludedFiles.has(f.path) || isFixed(f)) continue;
      n += f.total - f.hits.filter((h) => this.excludedHits.has(hitKey(f.path, h.line, h.col))).length;
    }
    return n;
  }

  get canReplace(): boolean {
    return this.canReport && (this.stats?.hits ?? 0) > 0;
  }

  private replaceArgs(): ReplaceArgs {
    return {
      job: this.job ?? 0,
      replacement: this.replacement,
      preserveCase: searchState.preserveCase,
      excludedFiles: [...this.excludedFiles],
      excludedHits: [...this.excludedHits].map((k) => {
        const [path, at] = [k.slice(0, k.lastIndexOf('\n')), k.slice(k.lastIndexOf('\n') + 1)];
        const [line, col] = at.split(':').map(Number);
        return { path, line, col };
      }),
      // Open documents are changed in their tabs, not on disk.
      buffers: openBuffers(),
    };
  }

  /** What Replace All would do, file by file. */
  plan(): Promise<ReplaceResult> {
    return replacePlan(this.replaceArgs());
  }

  /** One file before and after Replace All. */
  previewFile(path: string): Promise<{ before: string; after: string; reason: string | null }> {
    return replacePreviewFile(this.replaceArgs(), path);
  }

  /**
   * Replace All (see replaceRun). The index takes a moment to see the new
   * files: rather than list hits that are gone, the results go (Search again
   * brings what is left).
   */
  async apply(): Promise<ReplaceResult> {
    const done = await applyReplace(this.replaceArgs());
    this.lastReplace = { journal: done.journal, buffers: done.buffers, replaced: done.replaced, files: done.files };
    this.clear();
    return done.result;
  }

  // ── Recipes ──
  /** A recipe run over this view's scope and filters. */
  private recipeArgs(name: string, steps: RecipeStep[]): RecipeArgs {
    const buffers = openBuffers();
    const scope: FindScope = this.scope === 'folder'
      ? { kind: 'folder', path: this.folder }
      : this.scope === 'open' ? { kind: 'open', docs: [] } : { kind: 'indexed' };
    return {
      name, steps, scope, buffers,
      include: this.include, exclude: this.exclude,
      noIgnore: this.noIgnore, hidden: this.hidden, maxFileMb: this.maxFileMb,
    };
  }

  planRecipe(name: string, steps: RecipeStep[]): Promise<ReplaceResult> {
    return recipePlan(this.recipeArgs(name, steps));
  }

  previewRecipeFile(name: string, steps: RecipeStep[], path: string): Promise<{ before: string; after: string; reason: string | null }> {
    return recipePreviewFile(this.recipeArgs(name, steps), path);
  }

  async applyRecipe(name: string, steps: RecipeStep[]): Promise<AppliedReplace> {
    const done = await applyRecipe(this.recipeArgs(name, steps));
    this.lastReplace = { journal: done.journal, buffers: done.buffers, replaced: done.replaced, files: done.files };
    this.clear();
    return done;
  }

  // ── Editing lines in the results ──
  /** Lines edited in the results, not yet written: keyed by `path\nline`. */
  edits = $state(new Map<string, LineEdit>());

  setEdit(path: string, line: number, old: string, text: string): void {
    const k = `${path}\n${line}`;
    const next = new Map(this.edits);
    if (text === old) next.delete(k);
    else next.set(k, { path, line, old, new: text });
    this.edits = next;
  }

  discardEdits(): void {
    this.edits = new Map();
  }

  /** Write the edited lines back; then, as after Replace All, the results go. */
  async applyEdits(): Promise<AppliedReplace> {
    const done = await applyEdits([...this.edits.values()]);
    this.lastReplace = { journal: done.journal, buffers: done.buffers, replaced: done.replaced, files: done.files };
    this.edits = new Map();
    this.clear();
    return done;
  }

  /** Undo the last Replace All: files and tabs still as it left them get their text back. */
  async undoLast(): Promise<{ restored: number; skipped: number }> {
    const last = this.lastReplace;
    if (!last) return { restored: 0, skipped: 0 };
    this.lastReplace = null;
    const r = await undoReplace(last);
    this.clear();
    return r;
  }

  /** Write the results as a Markdown report; returns its path, to open. */
  async writeReport(): Promise<string | null> {
    if (!this.canReport || this.job === null) return null;
    return writeFindReport(this.job, this.info());
  }

  /** Save the results as CSV or JSON where the user picks. */
  async exportAs(format: 'csv' | 'json'): Promise<void> {
    if (!this.canReport || this.job === null) return;
    const text = await findReport(this.job, format, this.info());
    const name = this.query.trim().replace(/[^\p{L}\p{N}_.-]+/gu, '-').replace(/^-+|-+$/g, '').slice(0, 40) || 'results';
    await saveFileAs(`find-${name}.${format}`, text);
  }
}

export const findView = new FindView();
