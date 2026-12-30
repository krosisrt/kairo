import type { LiveSession, TabSession } from '$sessions/tabInfo';
import type { FileLabels, LabelsState, Tint } from './labels';
import type { KeyMap } from './customKeys.svelte';
import type { SheetData } from './table/sheet';
import type { IndexUsage, UsageRow } from './indexUsage';
import { getVersion } from '@tauri-apps/api/app';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { SearchOptions } from './searchQuery';

// ---------------------------------------------------------------------------
// Types (mirror the Rust DTOs)
// ---------------------------------------------------------------------------

export interface SearchResult {
  path: string;
  /** The line holding the first hit, shortened around it; empty for name matches. */
  snippet: string;
  score: number;
  /** Serialised Rust enum variant. */
  source: 'Fts' | 'Stream' | 'Path';
  /** 1-based line of the hit (from the start of what was read, for a log's tail). */
  line: number | null;
  /** Hits within `snippet`: [start, end) string indices. */
  highlights: [number, number][];
}

export interface SearchOutcome {
  results: SearchResult[];
  /** More files matched than are listed. */
  truncated: boolean;
  /** Large files that were not read, or not as much of them as usual. */
  unread: number;
}

export interface FileEntry {
  path: string;
  name: string;
  file_kind: string;
  size: number;
  mtime: number;
}

export interface FolderEntry {
  path: string;
  name: string;
  /** Still there: a folder that is gone shows in the title bar's amber chip (OCU-50). */
  exists: boolean;
}

export interface AppConfig {
  log_threshold_mb: number;
  stream_tail_mb: number;
  ignore_patterns: string[];
  allowed_extensions: string[];
  index_extensionless: boolean;
  show_hidden: boolean;
  /** Look for a new version at launch and once a day (macOS; OCU-56). */
  check_updates: boolean;
  /** The keys changed in Settings › Shortcuts, by item (lib/customKeys.svelte.ts). */
  shortcuts: KeyMap;
}

// ---------------------------------------------------------------------------
// Folder commands
// ---------------------------------------------------------------------------

export const getFolders = (): Promise<FolderEntry[]> =>
  invoke('get_folders');

export const indexFolder = (path: string): Promise<void> =>
  invoke('index_folder', { path });

export const removeFolder = (path: string): Promise<void> =>
  invoke('remove_folder', { path });

/** Scan every indexed folder now; `index_updated` follows, changes or not. */
export const reindexAll = (): Promise<void> =>
  invoke('reindex_all');

/** Persist the user-arranged folder order (full list, first to last). */
export const setFolderOrder = (paths: string[]): Promise<void> =>
  invoke('set_folder_order', { paths });

// ---------------------------------------------------------------------------
// File commands
// ---------------------------------------------------------------------------

/** The backend's file list, as columns (see `FileColumns` in commands.rs). */
export interface FileColumns {
  paths: string[];
  kinds: number[];
  kind_names: string[];
  sizes: number[];
  mtimes: number[];
  truncated: boolean;
}

/** Rows from the column form; `name` is the path's last segment. */
export function fileRows(c: FileColumns): FileEntry[] {
  const out = new Array<FileEntry>(c.paths.length);
  for (let i = 0; i < c.paths.length; i++) {
    const path = c.paths[i];
    out[i] = {
      path,
      name: path.slice(path.lastIndexOf('/') + 1),
      file_kind: c.kind_names[c.kinds[i]] ?? 'unknown',
      size: c.sizes[i],
      mtime: c.mtimes[i],
    };
  }
  return out;
}

/**
 * Every indexed file (under `folderPrefix`, when given). Bounded only by a
 * 500k safety cap; `truncated` reports hitting it.
 */
export const getFiles = async (folderPrefix?: string): Promise<{ files: FileEntry[]; truncated: boolean }> => {
  const c = await invoke<FileColumns>('get_files', { folderPrefix: folderPrefix ?? null });
  return { files: fileRows(c), truncated: c.truncated };
};

/** A file of the sidebar's Recent section (src/recent.rs); `created` in ms. */
export interface RecentFile {
  path: string;
  file_kind: string;
  created: number;
}

/** The newest indexed files in `folders` (`~` is the home folder), by creation date.
 *  `empty`: the folders that hold no indexed file. */
export const recentFiles = (
  folders: string[], includeRepos: boolean, limit: number,
): Promise<{ files: RecentFile[]; empty: string[] }> =>
  invoke('recent_files', { folders, includeRepos, limit });

export const searchFiles = (query: string, options: SearchOptions): Promise<SearchOutcome> =>
  invoke('search_files', { query, options });

// ── Find All (see src/find.rs) ──────────────────────────────────────────────

export interface FindRequest {
  query: string;
  options: SearchOptions;
  /** Comma-separated patterns: `*.yml`, `deploy/**`. Empty = every file. */
  include: string;
  exclude: string;
  /** 0–5. */
  contextLines: number;
  /** Read large files whole, not only their tail. */
  fullLogScan: boolean;
  /** Folder on disk: also what `.gitignore` / `.ignore` leave out. */
  noIgnore: boolean;
  /** Folder on disk: also hidden files and folders. */
  hidden: boolean;
  /** Folder on disk: skip files larger than this (MB). */
  maxFileMb: number;
  /** Only hits in code, in comments (and prose), or in strings. */
  syntax: SyntaxScope;
  /** Logs only: lines at this level or above. */
  logLevel: LogLevel;
  /** Logs only: from / until this time ("2026-11-13T14:32"); empty = open. */
  logSince: string;
  logUntil: string;
}

export type LogLevel = 'any' | 'debug' | 'info' | 'warn' | 'error';

export type SyntaxScope = 'anywhere' | 'code' | 'comments' | 'strings';

export interface FindHit {
  /** From 1. */
  line: number;
  /** From 0, string index within the whole line. */
  col: number;
  len: number;
  /** The line, cut around the hit when long. */
  text: string;
  /** The hit within `text`: [start, end). */
  mark: [number, number];
  /** `text` is a cut of a long line (so it can't be edited in the results). */
  cut: boolean;
  before: string[];
  after: string[];
}

export interface FindFile {
  path: string;
  source: 'index' | 'log' | 'open' | 'disk';
  /** Hits kept (at most 500 per file, 20,000 in all). */
  hits: FindHit[];
  /** Hits found, kept or not. */
  total: number;
  /** Why the file was only partly searched (a large log's tail). */
  partial: string | null;
}

export interface FindStats {
  filesSearched: number;
  filesMatched: number;
  hits: number;
  truncated: boolean;
  cancelled: boolean;
  elapsedMs: number;
  /** Folder on disk: files left out as binary or too large. */
  skipped: number;
  /** Folder on disk: bytes read so far. */
  bytesRead: number;
  /** Files left out because their code and comments can't be told apart (with a syntax scope). */
  noSyntax: number;
  /** Files left out because they aren't logs (with a log filter). */
  notLogs: number;
}

export type FindScope =
  | { kind: 'indexed' }
  | { kind: 'open'; docs: { path: string; text: string }[] }
  | { kind: 'folder'; path: string };

export interface ReportInfo {
  /** When it ran, as the user reads time. */
  when: string;
  scope: string;
}

/** Start a Find All; results arrive through `onFindBatch` / `onFindDone`. */
export const findStart = (request: FindRequest, scope: FindScope): Promise<number> =>
  invoke('find_start', { request, scope });

export const findCancel = (job: number): Promise<void> => invoke('find_cancel', { job });

export const findReport = (job: number, format: 'md' | 'csv' | 'json', info: ReportInfo): Promise<string> =>
  invoke('find_report', { job, format, info });

/** Writes the Markdown report to the reports folder; returns its path. */
export const writeFindReport = (job: number, info: ReportInfo): Promise<string> =>
  invoke('write_find_report', { job, info });

// ── Replace across files (see src/replace.rs, src/journal.rs) ──────────────

export interface ReplaceArgs {
  /** The Find All whose hits are replaced. */
  job: number;
  replacement: string;
  preserveCase: boolean;
  excludedFiles: string[];
  excludedHits: { path: string; line: number; col: number }[];
  /** The window's open documents: changed in their tabs, never on disk. */
  buffers: { path: string; text: string }[];
}

export interface FileOutcome {
  path: string;
  outcome: 'write' | 'buffer' | 'skip' | 'excluded';
  count: number;
  reason: string | null;
  /** After applying, for 'buffer': the document's new text. */
  text: string | null;
}

export interface ReplaceResult {
  files: FileOutcome[];
  replaced: number;
  /** The journal batch, when files were written (undo with `replaceUndo`). */
  journal: string | null;
  /** A folder outside the indexed ones that Replace All may not change yet. */
  approval: string | null;
}

/** Ask (in a native dialog) to let Replace All change files in a picked folder. */
export const allowReplaceIn = (folder: string): Promise<boolean> => invoke('allow_replace_in', { folder });

export interface ReplaceBatch {
  id: string;
  whenMs: number;
  query: string;
  replacement: string;
  files: number;
  replaced: number;
  undone: boolean;
}

/** What Replace All would do, file by file; nothing changes. */
export const replacePlan = (args: ReplaceArgs): Promise<ReplaceResult> => invoke('replace_plan', { args });

export const replaceApply = (args: ReplaceArgs): Promise<ReplaceResult> => invoke('replace_apply', { args });

export const replacePreviewFile = (args: ReplaceArgs, path: string): Promise<{ before: string; after: string; reason: string | null }> =>
  invoke('replace_preview_file', { args, path });

export const replaceUndo = (journal: string): Promise<{ files: { path: string; restored: boolean; reason: string | null }[]; restored: number }> =>
  invoke('replace_undo', { journal });

export const replaceHistory = (): Promise<ReplaceBatch[]> => invoke('replace_history');

/** A line edited in Find All's results: written back only if it still reads `old`. */
export interface LineEdit {
  path: string;
  line: number;
  old: string;
  new: string;
}

export const applyLineEdits = (edits: LineEdit[], buffers: { path: string; text: string }[]): Promise<ReplaceResult> =>
  invoke('apply_line_edits', { edits, buffers });

// ── Replace recipes (see src/recipe.rs) ──

export interface RecipeArgs {
  name: string;
  steps: { find: string; replace: string; regex: boolean; matchCase: boolean; wholeWord: boolean }[];
  scope: FindScope;
  include: string;
  exclude: string;
  noIgnore: boolean;
  hidden: boolean;
  maxFileMb: number;
  /** The window's open documents: changed in their tabs, never on disk. */
  buffers: { path: string; text: string }[];
}

export const recipePlan = (args: RecipeArgs): Promise<ReplaceResult> => invoke('recipe_plan', { args });
export const recipeApply = (args: RecipeArgs): Promise<ReplaceResult> => invoke('recipe_apply', { args });
export const recipePreviewFile = (args: RecipeArgs, path: string): Promise<{ before: string; after: string; reason: string | null }> =>
  invoke('recipe_preview_file', { args, path });

/** Where `name` is used as code (from `path`'s open text), ready to rename with replacePlan / replaceApply. */
export const renamePrepare = (name: string, path: string, text: string): Promise<{ job: number; files: number; total: number }> =>
  invoke('rename_prepare', { name, path, text });

export const onFindBatch = async (handler: (e: { job: number; files: FindFile[] }) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<{ job: number; files: FindFile[] }>('find-batch', (e) => handler(e.payload));
};

export const onFindProgress = async (handler: (e: { job: number; stats: FindStats | null }) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<{ job: number; stats: FindStats | null }>('find-progress', (e) => handler(e.payload));
};

export const onFindDone = async (
  handler: (e: { job: number; stats: FindStats | null; error: string | null }) => void,
): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<{ job: number; stats: FindStats | null; error: string | null }>(
    'find-done', (e) => handler(e.payload),
  );
};

// ── Code symbols (see src/symbols in Rust) ─────────────────────────────────

export type SymbolKind =
  | 'function' | 'method' | 'class' | 'dataclass' | 'struct' | 'enum' | 'interface' | 'type'
  | 'module' | 'macro' | 'impl' | 'constant' | 'variable' | 'property';

/** A definition in a document's outline. Lines count from 1; `col` is in UTF-16 units. */
export interface CodeSymbol {
  name: string;
  kind: SymbolKind;
  /** Where the name is. */
  line: number;
  col: number;
  /** The whole definition. */
  startLine: number;
  endLine: number;
  container: string | null;
  depth: number;
}

/** A definition found in the index (or the live document). */
export interface Definition {
  path: string;
  name: string;
  kind: SymbolKind;
  line: number;
  col: number;
  endLine: number;
  container: string | null;
}

export interface Occurrence {
  line: number;
  /** Where the name is in its line, in UTF-16 units. */
  col: number;
  len: number;
  /** The line, cut around the name if it is very long. */
  lineText: string;
  /** Where the name is in `lineText`. */
  textCol: number;
  isDefinition: boolean;
}

export interface References {
  files: { path: string; occurrences: Occurrence[] }[];
  total: number;
  /** Stopped at the cap (2,000). */
  truncated: boolean;
}

/** The outline of `text`; `path` only tells the language. */
export const fileSymbols = (path: string, text: string): Promise<CodeSymbol[]> =>
  invoke('file_symbols', { path, text });

/** Where `name` is defined; `text` is the unsaved document at `path`, if any. */
export const findDefinitions = (name: string, path: string, text?: string): Promise<Definition[]> =>
  invoke('find_definitions', { name, path, text: text ?? null });

/** Where `name` occurs as code, in files of `path`'s language family. */
export const findReferences = (name: string, path: string, text?: string): Promise<References> =>
  invoke('find_references', { name, path, text: text ?? null });

/** A file a path in a stack trace may mean. */
export interface PathCandidate {
  path: string;
  /** In an indexed or granted folder: opens without asking. */
  inside: boolean;
}

/** The files a path in a trace may mean, best first; `from` is the document it's in. */
export const resolvePathHint = (hint: string, from: string | null): Promise<PathCandidate[]> =>
  invoke('resolve_path_hint', { hint, from });

/** Ask (natively) to open a file outside the indexed folders; true if allowed. */
export const confirmOutsideFile = (path: string): Promise<boolean> =>
  invoke('confirm_outside_file', { path });

/** Whether files like `path` are indexed (else definitions and references cover only the open one). */
export const isIndexedType = (path: string): Promise<boolean> =>
  invoke('is_indexed_type', { path });

/** Definitions whose name contains `query` (⌥⌘T). */
export const workspaceSymbols = (query: string): Promise<Definition[]> =>
  invoke('workspace_symbols', { query });

/** A document as read for the editor (see `read_file_content` in Rust). */
export interface FileContent {
  text: string;
  /** Only the start of a larger file was read. */
  truncated: boolean;
  /** Not valid UTF-8; undecodable bytes were replaced. */
  lossy: boolean;
  size: number;
  /** Modification time (ms), echoed back on save to detect external changes. */
  mtime: number | null;
  /** Kairo may read it but not write it: another app handed it over to view (OCU-37). */
  read_only: boolean;
}

/** `limit`: at most this many bytes, from the start. */
export const readFileContent = (path: string, limit?: number): Promise<FileContent> =>
  invoke('read_file_content', { path, limit });

export interface SheetInfo { name: string; hidden: boolean }

/** An Excel file's sheets (see src/workbook.rs); `readSheet` reads one. */
export const openWorkbook = (path: string): Promise<{ sheets: SheetInfo[]; size: number; mtime: number | null }> =>
  invoke('open_workbook', { path });
export const readSheet = (path: string, sheet: string): Promise<SheetData> => invoke('read_sheet', { path, sheet });
/** Where a search hit's line is in an Excel file: the sheet, and the row's number (null: the sheet's name). */
export const workbookPlace = (path: string, line: number): Promise<[string, number | null] | null> =>
  invoke('workbook_place', { path, line });

/** What a Follow read found (see `follow_read` in Rust; OCU-32). */
export interface FollowRead {
  /** What was appended since `from`; or (`reset`) the file to show, from `start`. */
  text: string;
  /** Where `text` begins in the file (bytes): more than 0 when only the end of a large file shows. */
  start: number;
  /** Where the next read starts (bytes). */
  next: number;
  size: number;
  mtime: number | null;
  /** The file's identity, so a file replaced under the same name is noticed. */
  id: number | null;
  /** `text` replaces the document: the first read, or the file was cut or replaced. */
  reset: boolean;
  /** More is waiting than one read takes: read again at once. */
  more: boolean;
  lossy: boolean;
  /** The file's lines before `start` (a reset only): the text's first line is line `lines_before + 1` (OCU-40). */
  lines_before: number;
}

/**
 * Follow a growing file (like `tail -f`): without `from`, the file to show (its end when large);
 * with `from` (and the `id` read last), only what was appended since.
 */
export const followRead = (path: string, from: number | null = null, id: number | null = null): Promise<FollowRead> =>
  invoke('follow_read', { path, from, id });

/** An image a rendered document shows (raw bytes; see $lib/localImages). */
export const readImage = (path: string): Promise<ArrayBuffer> =>
  invoke('read_image', { path });

/** Current mtimes (ms) of open files; null where a file is gone or out of reach. */
export const fileMtimes = (paths: string[]): Promise<(number | null)[]> =>
  invoke('file_mtimes', { paths });

export interface Saved {
  path: string;
  mtime: number | null;
}

/** What a failed save rejects with. */
export type SaveError =
  | { kind: 'conflict'; diskMtime: number | null }
  | { kind: 'failed'; message: string };

export function isSaveConflict(e: unknown): boolean {
  return typeof e === 'object' && e !== null && (e as SaveError).kind === 'conflict';
}

export function errorMessage(e: unknown): string {
  if (typeof e === 'object' && e !== null && (e as SaveError).kind === 'failed') {
    return (e as { message: string }).message;
  }
  return String(e);
}

/**
 * Save `content` to `path`. With `expectedMtime`, rejects with a conflict if
 * the file changed on disk since it was loaded or last saved.
 */
export const saveFile = (path: string, content: string, expectedMtime: number | null = null): Promise<Saved> =>
  invoke('save_file_content', { path, content, expectedMtime });

// ---------------------------------------------------------------------------
// Document info
// ---------------------------------------------------------------------------

export interface FileInfo {
  path: string;
  name: string;
  extension: string;
  size: number;
  created: number | null;
  modified: number | null;
  accessed: number | null;
  /** Unix-style permissions, e.g. "-rw-r--r-- (644)". */
  permissions: string;
  /** Owning uid/gid on Unix; null elsewhere. */
  owner: string | null;
  is_binary: boolean;
  file_kind: string;
  indexed: boolean;
  md5: string | null;
  sha256: string | null;
  line_count: number | null;
  word_count: number | null;
  char_count: number | null;
  line_ending: string | null;
}

export const getFileInfo = (path: string): Promise<FileInfo> =>
  invoke('get_file_info', { path });

// ---------------------------------------------------------------------------
// Diff / compare
// ---------------------------------------------------------------------------

export interface DiffRow {
  /** `skip`: equal lines left out, said in `left`. */
  tag: 'equal' | 'insert' | 'delete' | 'replace' | 'skip';
  left_no: number | null;
  right_no: number | null;
  left: string | null;
  right: string | null;
}

export interface DiffResult {
  rows: DiffRow[];
  /** There is more than `rows`. */
  truncated: boolean;
  /** Lines only on the right, and only on the left, in the whole texts. */
  added: number;
  removed: number;
  a_lines: number;
  b_lines: number;
}

/** Diff two texts held by the UI (buffers, a saved version, the clipboard). */
export const diffTexts = (a: string, b: string): Promise<DiffResult> =>
  invoke('diff_texts', { a, b });

export const revealInFinder = (path: string): Promise<void> =>
  invoke('reveal_in_finder', { path });

export const openWithDefaultApp = (path: string): Promise<void> =>
  invoke('open_with_default_app', { path });

/** Ask where to save with the native dialog, then write. Null when cancelled. */
export const saveFileAs = (defaultPath: string, content: string): Promise<Saved | null> =>
  invoke('save_file_as', { defaultPath, content });

/** saveFileAs for binary content (an exported PNG): the bytes go as the raw request body. */
export const saveBytesAs = (defaultPath: string, bytes: Uint8Array): Promise<Saved | null> =>
  invoke('save_bytes_as', bytes, { headers: { 'x-default-path': encodeURIComponent(defaultPath) } });

/** Pick a folder with the native dialog; it becomes usable by the app. */
export const pickDirectory = (title?: string, defaultPath?: string): Promise<string | null> =>
  invoke('pick_directory', { title: title ?? null, defaultPath: defaultPath ?? null });

/** An image picked in the native dialog (Add Markdown › Image…), granted for reading; null if cancelled. */
export const pickImage = (defaultPath?: string): Promise<string | null> =>
  invoke('pick_image', { defaultPath: defaultPath ?? null });

/**
 * Hand the backend the paths this window already had open before file access
 * was checked (restored tabs, the new-document folder). Only honoured once.
 */
export const importLegacyGrants = (paths: string[]): Promise<void> =>
  invoke('import_legacy_grants', { paths });

/** Open an http(s) or mailto link in the default app. */
export const openExternal = (url: string): Promise<void> =>
  invoke('open_external', { url });

/** Turn the native vibrancy behind every window off (matte) or on. */
export const setWindowMaterial = (matte: boolean): Promise<void> =>
  invoke('set_window_material', { matte });

/**
 * Tell the system which appearance the app shows ('system' = its own), so the
 * native parts match: the window frame, menus, pop-ups and the material.
 */
export const setAppTheme = (theme: 'system' | 'light' | 'dark'): Promise<void> =>
  invoke('set_app_theme', { theme: theme === 'system' ? null : theme });

/** The installed font families (the settings' font pickers): WebKit cannot list them. */
export const fontsList = (): Promise<{ family: string; monospace: boolean }[]> =>
  invoke('fonts_list');

/** The user's own colour schemes: each file of the schemes folder, as text (theme-kit T4). */
export const schemesList = (): Promise<{ id: string; text: string }[]> => invoke('schemes_list');
export const schemeSave = (id: string, text: string): Promise<void> => invoke('scheme_save', { id, text });
export const schemeDelete = (id: string): Promise<void> => invoke('scheme_delete', { id });
/** Import: the user picks a file; its name and text, or null when cancelled. */
export const schemePickFile = (): Promise<{ name: string; text: string } | null> => invoke('scheme_pick_file');
/** The user's themes (theme-kit TK12): each file of the themes folder, as text. */
export const themesList = (): Promise<{ id: string; text: string }[]> => invoke('themes_list');
export const themeSave = (id: string, text: string): Promise<void> => invoke('theme_save', { id, text });
export const themeDelete = (id: string): Promise<void> => invoke('theme_delete', { id });
/** Import…: the Open panel; the file's name and text, or null if cancelled. */
export const themePickFile = (): Promise<{ name: string; text: string } | null> => invoke('theme_pick_file');
/** Export…: the Save panel; false if cancelled. */
export const themeExport = (id: string, text: string): Promise<boolean> => invoke('theme_export', { id, text });
/** Your schemes › Export…: the Save panel for a scheme's text; false when cancelled (OCU-36). */
export const schemeExport = (id: string, text: string): Promise<boolean> => invoke('scheme_export', { id, text });
/** Emitted (by the settings window) when the schemes folder changed. */
export const SCHEMES_CHANGED = 'schemes-changed';
export const onSchemesChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen(SCHEMES_CHANGED, handler);

/** Where Settings opens: a section, and in Files a folder's size in the index. */
export interface SettingsPlace {
  section: string;
  /** Scroll to Index usage. */
  usage?: boolean;
  folder?: string;
}

export const openSettingsWindow = (show?: SettingsPlace): Promise<void> =>
  invoke('open_settings_window', { show: show ?? null });

/** Settings, already open, is asked for another place. */
export const onSettingsShow = (handler: (place: SettingsPlace) => void): Promise<UnlistenFn> =>
  listen<SettingsPlace>('settings-show', (e) => handler(e.payload));

/** What to do with the unsaved documents of every window. */
export type QuitAnswer = 'save' | 'discard';

/** What a window would lose if it closed now: names of documents to ask about, titles of connected
 *  terminals and of the databases with a change that waits for Commit. */
export interface WindowWork {
  files: string[];
  terminals: string[];
  changes: string[];
}

/** `quit-requested`: what all windows still to come would lose, and the answer if one was given already. */
export interface QuitAsk extends WindowWork {
  /** Transfers under way, `big.bin to web1`: quitting stops them. */
  transfers: string[];
  restart: boolean;
  answer: QuitAnswer | null;
}

/** This window agrees to Quit: its documents are saved or given up. The other windows go by the same answer. */
export const confirmQuit = (answer: QuitAnswer): Promise<void> =>
  invoke('confirm_quit', { answer });

/** Tell the backend what this window would lose, for the one question of a Quit. */
export const windowWork = (work: WindowWork): Promise<void> =>
  invoke('window_work', { work });

/** The transfers that end if this window closes now: none while another window is open. */
export const transfersEnding = (): Promise<string[]> =>
  invoke('transfers_ending');

/** What was just dropped on this window is to be opened: its files may be read once this returns, its
 *  folders are added after (`onFoldersDropped`). Not called for an upload to a host. */
export const takeDrop = (): Promise<void> =>
  invoke('take_drop');

/** This window's user cancelled the Quit. */
export const cancelQuit = (): Promise<void> =>
  invoke('cancel_quit');

/** Quit, from the page's menu (Linux): one question first, if a window has something to lose. */
export const quitApp = (): Promise<void> => invoke('quit_app');

/** A tab on its way to another window: the one message for every kind (`OpenTab` in windows.rs). */
export type HandedTab =
  | { kind: 'file'; path: string; mode: 'source' | 'preview' }
  /** `live`: a connected session handed over with its screen; without it, the session opens again. */
  | { kind: 'session'; session: TabSession; live?: LiveSession | null };

/** Open a new window, empty or holding one tab. */
export const openMainWindow = (open?: HandedTab): Promise<void> =>
  invoke('open_main_window', { open: open ?? null });

/**
 * A tab of this window let go at the client point (x, y), outside the page: the
 * backend moves it into the document window under that point ("moved"), or opens
 * it in a new window there ("opened"). See `drop_tab` in windows.rs.
 */
export const dropTabOutside = (
  tab: HandedTab,
  x: number,
  y: number,
): Promise<'moved' | 'opened'> => invoke('drop_tab_outside', { tab, x, y });

export const renameFsItem = (oldPath: string, newPath: string): Promise<void> =>
  invoke('rename_fs_item', { oldPath, newPath });

export const copyFile = (srcPath: string, dstPath: string): Promise<void> =>
  invoke('copy_file', { srcPath, dstPath });

export const deleteFsItem = (path: string): Promise<void> =>
  invoke('delete_fs_item', { path });

// ---------------------------------------------------------------------------
// Labels (lib/labels.svelte.ts holds a window's copy; `labels_changed` tells every window)
// ---------------------------------------------------------------------------

export const labelsState = (): Promise<LabelsState> => invoke('labels_state');
/** Returns the new label's id. */
export const labelCreate = (name: string, colour: string, tint: Tint): Promise<number> => invoke('label_create', { name, colour, tint });
export const labelUpdate = (id: number, change: { name?: string; colour?: string; tint?: Tint }): Promise<void> => invoke('label_update', { id, ...change });
export const labelOrder = (ids: number[]): Promise<void> => invoke('label_order', { ids });
export const labelDelete = (id: number): Promise<void> => invoke('label_delete', { id });
export const labelFiles = (paths: string[], label: number, on: boolean): Promise<void> => invoke('label_files', { paths, label, on });
/** The labelled files that are not at their place now. */
export const labelsMissing = (): Promise<FileLabels[]> => invoke('labels_missing');
/** Asks where such a file is now; false: nothing was picked. */
export const labelFileFind = (path: string): Promise<boolean> => invoke('label_file_find', { path });
export const labelFileForget = (path: string): Promise<void> => invoke('label_file_forget', { path });

export const createNewFile = (path: string): Promise<void> =>
  invoke('create_new_file', { path });

// ---------------------------------------------------------------------------
// Config commands
// ---------------------------------------------------------------------------

export const getConfig = (): Promise<AppConfig> =>
  invoke('get_config');

/** Replace what is left out of the index (globs, or `re:` and a regular expression), and rescan. */
export const setIgnorePatterns = (patterns: string[]): Promise<AppConfig> =>
  invoke('set_ignore_patterns', { patterns });

/** What takes the space in the index. */
export const indexUsage = (): Promise<IndexUsage> => invoke('index_usage');
/** The folders in one folder (null: the indexed folders), by size in the index. */
export const indexUsageFolder = (parent: string | null): Promise<UsageRow[]> =>
  invoke('index_usage_folder', { parent });
/** What a pattern would leave out; rejects with the reason if it can't be used. */
export const exclusionPreview = (pattern: string): Promise<UsageRow> =>
  invoke('exclusion_preview', { pattern });

/// Replace the indexed-extension allowlist. Triggers a full index rebuild.
export const setAllowedExtensions = (extensions: string[]): Promise<AppConfig> =>
  invoke('set_allowed_extensions', { extensions });

/// Toggle indexing of extensionless files. Triggers a full index rebuild.
export const setIndexExtensionless = (value: boolean): Promise<AppConfig> =>
  invoke('set_index_extensionless', { value });

/// Show or hide hidden files (and `.env` files even where `.gitignore` lists
/// them). Rescans the indexed folders; also View › Show Hidden Files.
export const setShowHidden = (value: boolean): Promise<AppConfig> =>
  invoke('set_show_hidden', { value });

/// Settings › General › Updates: look for a new version at launch and once a day.
export const setCheckUpdates = (value: boolean): Promise<AppConfig> =>
  invoke('set_check_updates', { value });

// ── Updates (src-tauri/src/updates.rs, OCU-56) ───────────────────────────────

/** A new version of Kairo, from its GitHub releases. */
export interface UpdateInfo {
  version: string;
  /** The version running now. */
  current: string;
  /** The release notes, plain text (empty when there are none). */
  notes: string;
  /** The day it was published, `YYYY-MM-DD`. */
  date: string | null;
  /** Linux: the system installs it once Kairo is closed (src-tauri/src/apt.rs). */
  waits?: boolean;
}

/** How much of an update has come, in bytes; `total` is null when the server did not say. */
export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

/** Look for a new version now; null when this one is the latest. */
export const updateCheck = (): Promise<UpdateInfo | null> => invoke('update_check');

/**
 * The version running: the bundle's (tauri.conf.json), the one the updater compares. version.ts
 * and `get_app_version` say the same in a release, not in a test build made with `--config`.
 */
export const appVersion = (): Promise<string> => getVersion();

/**
 * Download and install the update the last check found. This window hears `update-progress`
 * while it downloads and `update-installing` once it has; resolves once it is installed.
 */
export const updateInstall = (): Promise<void> => invoke('update_install');

/** Restart into the update just installed, asking each window about unsaved changes as Quit does. */
export const updateRestart = (): Promise<void> => invoke('update_restart');

/** Linux: whether the system looks after Kairo's updates, and the version waiting (apt.rs). */
export interface SystemUpdates {
  managed: boolean;
  update: UpdateInfo | null;
}
export const updateSystem = (): Promise<SystemUpdates> => invoke('update_system');

/** The `kairo` command of a Mac app: whether it is there, is of another copy (`old`) or is another
 *  program's. Null where Kairo doesn't write it: on Linux the package does. */
export const shellCommand = (what: 'status' | 'install' | 'remove'): Promise<{ state: 'none' | 'installed' | 'old' | 'other'; path: string } | null> =>
  invoke(`shell_command_${what}`);

/** The daily check found a new version (sent to every window). */
export const onUpdateAvailable = (handler: (u: UpdateInfo) => void): Promise<UnlistenFn> =>
  listen<UpdateInfo>('update-available', (e) => handler(e.payload));

/** A window kept its unsaved changes, so the restart into the update did not happen. */
export const onRestartCancelled = (handler: () => void): Promise<UnlistenFn> =>
  listen('restart-cancelled', () => handler());

/// A terminal Run Selection in Terminal can use, and whether it is installed.
export interface TerminalInfo {
  id: string;
  name: string;
  installed: boolean;
  /** Can open a tab in a window already open. */
  tabs: boolean;
}

export const listTerminals = (): Promise<TerminalInfo[]> => invoke('list_terminals');

/** A terminal of this app: a new tab ("new"), here or on a host, or an open session by its id. */
export interface RunPlace {
  tab: string;
  host?: string | null;
}

/// Run text in a terminal of this app, or in a new window or tab of another one.
/// False: the user said no in the sheet that asks first (src-tauri/src/terminal.rs).
export const runInTerminal = (req: {
  text: string;
  path: string | null;
  terminal: string;
  tab: boolean;
  start_in: 'workspace' | 'file';
  /** This app only (terminal "app"); a new local tab when absent. */
  place?: RunPlace | null;
}): Promise<boolean> => invoke('run_in_terminal', { req });

/** Settings › Shortcuts: all the changed keys, at once. Every window hears of it, and the menu bar follows. */
export const setShortcuts = (shortcuts: KeyMap): Promise<AppConfig> => invoke('set_shortcuts', { shortcuts });
export const SHORTCUTS_CHANGED = 'shortcuts-changed';

/// Sent to every window when Show Hidden Files changes, from either place.
export const SHOW_HIDDEN_CHANGED = 'show-hidden-changed';

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

export const onIndexUpdated = (handler: () => void): Promise<UnlistenFn> =>
  listen('index_updated', handler);

/** What the indexer changed after files changed on disk (watcher, file operations). */
export interface IndexChanged {
  upserted: FileEntry[];
  removed: string[];
}

export const onIndexChanged = (handler: (c: IndexChanged) => void): Promise<UnlistenFn> =>
  listen<IndexChanged>('index_changed', (e) => handler(e.payload));

export interface FileSavedEvent {
  path: string;
  mtime: number | null;
  /** Label of the window that saved. */
  window: string;
}

/** Fired after any window saves a file. */
export const onFileSaved = (handler: (e: FileSavedEvent) => void): Promise<UnlistenFn> =>
  listen<FileSavedEvent>('file_saved', (e) => handler(e.payload));

// Events meant for one window are listened to on that window: a plain
// `listen` hears every window's events.

/** The user chose Quit: ask or do as answered, then call `confirmQuit` or `cancelQuit`. */
export const onQuitRequested = async (handler: (ask: QuitAsk) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<QuitAsk>('quit-requested', (e) => handler(e.payload));
};

/** File › New Document, aimed at this window. */
export const onMenuNewDocument = async (handler: () => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen('menu-new-document', handler);
};

/** Kairo › Check for Updates…, aimed at this window. */
export const onMenuCheckUpdates = async (handler: () => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen('menu-check-updates', () => handler());
};

/** The update this window installs: how much has come. */
export const onUpdateProgress = async (handler: (p: UpdateProgress) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<UpdateProgress>('update-progress', (e) => handler(e.payload));
};

/** The update this window installs has come whole and is being installed. */
export const onUpdateInstalling = async (handler: () => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen('update-installing', () => handler());
};

/** A Go menu item (Back, Go to Definition, …) chosen for this window. */
export const onMenuGo = async (handler: (action: string) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<string>('menu-go', (e) => handler(e.payload));
};

/** Settings › About asks this window for a topic of the guide. */
export const onOpenGuide = async (handler: (topic: string) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<string>('open-guide', (e) => handler(e.payload));
};

/** The guide at a topic, in the document window in use (or the last one, back again). */
export const showGuide = (topic: string): Promise<void> => invoke('open_guide', { topic });

/** A tab dropped on this window from another one, at (x, y) in this window's client coordinates. */
export interface ReceivedTab {
  tab: HandedTab;
  x: number;
  y: number;
}

/** Another window's tab was dropped here (see `drop_tab` in windows.rs). */
export const onTabReceived = async (handler: (r: ReceivedTab) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<ReceivedTab>('tab-received', (e) => handler(e.payload));
};

/**
 * Files another app handed Kairo for this window (Finder's Open With, Skein's Open Logs in Kairo;
 * opened.rs). Each is taken once: the backend keeps them until the page asks.
 */
export const takeHandedFiles = (): Promise<string[]> => invoke('take_handed_files');

/** More files wait for this window (see `takeHandedFiles`). */
export const onFilesHanded = async (handler: () => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen('files-handed', () => handler());
};

/** A folder in a drag over, or a drop onto, this window (see `handle_drops` in windows.rs). */
export interface DroppedFolder {
  /** As the drag carries it: matches the paths of the webview's own drag events. */
  path: string;
  /** How the sidebar's tree names it. */
  canonical: string;
  name: string;
  /** The indexed folder already holding it: revealed, not added. */
  inside: string | null;
  /** Why adding it failed (drops only). */
  error: string | null;
}

/** A drag entered this window; these of its paths are folders. */
export const onDragFolders = async (handler: (f: DroppedFolder[]) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<DroppedFolder[]>('drag-folders', (e) => handler(e.payload));
};

/** Folders dropped on this window, after the backend added them (or found them indexed). */
export const onFoldersDropped = async (handler: (f: DroppedFolder[]) => void): Promise<UnlistenFn> => {
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  return getCurrentWebviewWindow().listen<DroppedFolder[]>('folders-dropped', (e) => handler(e.payload));
};

export interface IndexProgress {
  folder: string;
  done: number;
  total: number;
}

/** Fired per write batch during a folder scan, throttled to whole percents. */
export const onIndexProgress = (handler: (p: IndexProgress) => void): Promise<UnlistenFn> =>
  listen<IndexProgress>('index_progress', (e) => handler(e.payload));

/**
 * Settings sync between the two windows. `storage` events don't cross separate
 * WKWebViews, so the settings window broadcasts on save and the main window
 * re-reads localStorage when it hears it.
 */
export const SETTINGS_CHANGED = 'settings_changed';

export const onSettingsChanged = (handler: () => void): Promise<UnlistenFn> =>
  listen(SETTINGS_CHANGED, handler);

// ── Backups of unsaved edits (src-tauri/src/backups.rs) ──────────────────────
/** One document's unsaved text, kept by the backend until it is saved or given up. */
export interface BackupRecord {
  path: string;
  text: string;
  /** The file's mtime the edits were made over (null: untitled, or the file is gone). */
  mtime: number | null;
  untitled: { name: string; note: string; dir: string | null } | null;
  /** When it was taken (ms); set by the backend. */
  saved_at?: number;
}

export const backupWrite = (backup: BackupRecord): Promise<void> => invoke('backup_write', { backup });
export const backupDrop = (path: string): Promise<void> => invoke('backup_drop', { path });
export const backupDropAll = (): Promise<void> => invoke('backup_drop_all');
export const backupList = (): Promise<BackupRecord[]> => invoke('backup_list');

/** Whether a tunnel that starts with the app is not started yet (its login is asked by the sessions' layer). */
export async function tunnelsWaiting(): Promise<boolean> {
  const { tunnels } = await invoke<{ tunnels: { at_start?: boolean; state: string }[] }>('tunnels_list');
  return tunnels.some((t) => t.at_start && t.state === 'stopped');
}
