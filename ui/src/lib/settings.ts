/**
 * AppSettings — canonical type, defaults, and localStorage helpers.
 * Both the main window and the settings window import from here.
 */
import { cleanPins } from './pins';
import { labelShowFrom, type LabelShow } from './labels';
import { TAB_PRESETS, tabPresetsFrom } from './tabWidth.svelte';
import { DEFAULT_RECENT_FOLDERS, recentCountFrom, recentFoldersFrom } from './recent';
import { DEFAULT_DIAGRAM_LOOKS, diagramLooksFrom, type DiagramLooks } from './diagramLooks';

import { DEFAULT_ACCENT, DEFAULT_OPACITY, clampOpacity, clampStrength, opacityFromMaterial } from '@krosis/theme-kit';
import { type NotesColors, defaultNotesColors, fontFrom, notesColorsFrom } from './notesTheme';

/** What "Auto-save every" offers; 0 is never. */
export const AUTO_SAVE_MINUTES: readonly number[] = [0, 1, 2, 5, 10, 15, 30];

export interface HighlightRule {
  id:      string;   // uuid-style, e.g. crypto.randomUUID()
  regex:   string;   // JS regex string (no delimiters)
  color:   string;   // hex from PALETTE
  enabled: boolean;
  /** What the rule is for, shown instead of the pattern ("ISO timestamp"). */
  name?:   string;
  /** A line it should colour: the settings show it, and test the pattern on it. */
  sample?: string;
}

export interface ExtensionHighlightGroup {
  extension: string;        // e.g. "ts", "rs", "md" (no leading dot)
  rules: HighlightRule[];
}

export interface AppSettings {
  // ── Sidebar ──────────────────────────────────────────────
  sidebarMinWidth:     number;  // px, 180 to 360
  sidebarDefaultWidth: number;  // px, default 260
  sidebarMaxWidth:     number;  // px, 180 to 360
  treeSort:    'name' | 'size' | 'type' | 'modified';  // file tree sort field
  treeSortDir: 'asc' | 'desc';                         // sort direction
  /** The Recent section: the newest files, by creation date (OCU-62; lib/recent.ts). */
  showRecent: boolean;
  /** How many it lists. */
  recentCount: number;
  /** Where it looks, with what is in them; `~` is the home folder. */
  recentFolders: string[];
  /** Files in git repositories too: a checkout makes them all new. */
  recentRepos: boolean;
  /** How much of a label's colour is shown (lib/labels.ts). */
  labelColour: LabelShow;
  toolbarPosition: 'top' | 'bottom';                   // content toolbar position
  /**
   * Collapse the document toolbar behind a ⋯ button once its buttons would take
   * more than this share (%) of the header they share with the breadcrumb path.
   * Higher = collapses less often. Default 25.
   */
  toolbarCollapseThreshold: number;

  // ── Content view ──────────────────────────────────────────
  fontSize:   number;   // px, default 13
  lineHeight: number;   // unitless, default 1.6
  tabSize:    number;   // spaces, default 4
  /** The widths the document toolbar offers (lib/tabWidth.svelte.ts). */
  tabPresets: number[];

  // ── Appearance ────────────────────────────────────────────
  /**
   * Window opacity, 0-100 in steps of 5 (theme-kit T10). Below 100 the frosted
   * desktop shows through the window (macOS vibrancy); 100 is opaque and turns
   * the vibrancy off. Replaces `windowMaterial` ("translucent" = 30, "matte" =
   * 100), migrated once in loadSettings.
   */
  windowOpacity:     number;
  /** App accent colour (--accent): active pane, active buttons, drop targets… */
  accentColor:       string;  // hex from PALETTE, default Slate '#636E72'
  /** 'system' follows the OS appearance and keeps tracking it live. */
  theme:             'system' | 'light' | 'dark';
  /**
   * How dark the base text goes in light mode / how light in dark mode.
   * 1–5, default 3. Discrete colour steps, not transparency: theme-kit's
   * TEXT_RAMP. 1 is the readable floor, not "invisible".
   */
  textStrength:      number;

  // ── Notes content (theme-kit T11, T7; lib/notesTheme.ts) ───
  /** The colour scheme of the editor and the preview, as Skein's terminal has one. */
  notesColors: NotesColors;
  /** The text font of rendered notes: a family name, or "system". */
  notesFont:   string;
  /** The font of the editor and of code blocks: a family name, or "system" (SF Mono first). */
  codeFont:    string;
  /**
   * Mermaid and PlantUML diagrams: follow the notes' light or dark, or always one of them
   * (lib/diagramTheme.svelte.ts). A view can override it until the app quits.
   */
  diagramTheme: 'follow' | 'light' | 'dark';
  /** The theme each engine draws in, light and dark (lib/diagramLooks.ts). */
  diagramLooks: DiagramLooks;

  // ── Editor ────────────────────────────────────────────────
  autoSaveOnBlur:       boolean;  // save on focus loss, default false
  autoSaveMinutes:      number;   // save every so many minutes (AUTO_SAVE_MINUTES), 0: never
  codeFolding:          boolean;  // fold gutter and fold keys in the editor
  newDocPath:           string;   // directory for new docs ('' → first indexed folder)
  newDocNameTemplate:   string;   // e.g. 'note_{ts}', '{date}_{time}'

  // ── Highlights ────────────────────────────────────────────
  syntaxHighlight:    boolean;
  rainbowCsv:         boolean;
  indentRainbow:      boolean;
  onTheFlyHighlight:  boolean;

  // ── Custom highlights ─────────────────────────────────────
  globalHighlights:    HighlightRule[];
  /** The rules colour the text always; these are the other places. */
  rulesInTables:       boolean;
  rulesInPreview:      boolean;
  /** Built-in rules the user removed, by id: they do not come back. */
  removedHighlights:   string[];
  extensionHighlights: ExtensionHighlightGroup[];

  /**
   * Toolbox value hints: a ghost label after epochs, durations and byte
   * counts ("14:42:07", "1.84 s"). Off, in log files only, or everywhere.
   */
  valueHints: 'off' | 'logs' | 'everywhere';
  /** Show spaces, tabs, line endings (LF / CRLF / CR) and zero-width or control characters in the editor. */
  showInvisibles: boolean;
  /** Toolbox tools shown as buttons in the document toolbar, by id. */
  pinnedTools: string[];
  /** The sidebar's Pinned section: files, in the user's order (TK11; lib/pins.ts). */
  pinnedPaths: string[];
  /** The Regex Checker's flavours, as last chosen. */
  regexFlavours: string[];
  /** The Regex Checker: a chosen path per language (perl), overriding the search. */
  regexPaths: Record<string, string>;

  // ── Run Selection in Terminal ─────────────────────────────
  /** Where it runs: app (a terminal of this window) | terminal | iterm | ghostty | wezterm | kitty. */
  runIn: string;
  /** A new tab of a window already open, where the terminal can (iTerm2, WezTerm). */
  runInTab: boolean;
  /** Where the shell starts: the file's indexed folder, or its own folder. */
  runStartIn: 'workspace' | 'file';
  /** Ask before running more than one line. */
  runConfirmMultiline: boolean;
}

export const DEFAULT_HIGHLIGHT_RULES: HighlightRule[] = [
  // ── Log levels ────────────────────────────────────────────────────────────
  { id: 'preset-error',    name: 'Errors',   sample: 'ERROR db: connection refused · FATAL out of memory',
    regex: '\\b(ERROR|FATAL|CRITICAL)\\b',  color: '#FF3B30', enabled: true  },
  { id: 'preset-warn',     name: 'Warnings', sample: 'WARN disk 91% full · retry=false',
    regex: '\\b(WARN(?:ING)?|false)\\b',   color: '#FF9500', enabled: true  },
  { id: 'preset-info',     name: 'Info',     sample: 'INFO server listening on :8080',
    regex: '\\bINFO\\b',                    color: '#007AFF', enabled: true  },
  { id: 'preset-debug',    name: 'Debug',    sample: 'DEBUG cache miss for key user:42',
    regex: '\\bDEBUG\\b',                   color: '#636E72', enabled: true  },
  { id: 'preset-trace',    name: 'Trace',    sample: 'TRACE entering handle_request()',
    regex: '\\bTRACE\\b',                   color: '#B2BEC3', enabled: true  },
  { id: 'preset-success',  name: 'Success',  sample: 'deploy SUCCESS · health OK · enabled=true',
    regex: '\\b(SUCCESS|OK|PASS(?:ED)?|true)\\b', color: '#34C759', enabled: true  },
  // Counterpart to the success rule — rules compile with the `i` flag, so this
  // also catches "Failure", "failed", etc.
  { id: 'preset-failure',  name: 'Failures', sample: '3 tests failed · build FAILURE · status KO',
    regex: '\\b(FAIL(?:ED|URE|S)?|KO)\\b', color: '#FF3B30', enabled: true  },
  // ── Timestamps ────────────────────────────────────────────────────────────
  // ISO-8601: 2024-03-09T14:32:01.123Z  /  2024-03-09 14:32:01+02:00
  { id: 'preset-ts-iso',   name: 'ISO timestamp', sample: '2026-11-13T10:00:21.467Z request served',
    regex: '\\d{4}-\\d{2}-\\d{2}[T ]\\d{2}:\\d{2}:\\d{2}(?:\\.\\d+)?(?:Z|[+-]\\d{2}:?\\d{2})?',
    color: '#55EFC4', enabled: true },
  // Apache/CLF: 24/Sep/2025:11:36:29 +0000
  { id: 'preset-ts-clf',   name: 'Web server date', sample: '10.0.0.7 - - [24/Sep/2025:11:36:29 +0000] "GET / HTTP/1.1"',
    regex: '\\d{1,2}/[A-Za-z]{3}/\\d{4}:\\d{2}:\\d{2}:\\d{2}(?:\\s[+-]\\d{4})?',
    color: '#55EFC4', enabled: true },
  // Bracketed time: [14:32:01]  [14:32:01.456]  [14:32:01 +0000]
  { id: 'preset-ts-bracket', name: 'Bracketed time', sample: '[14:32:01.456] worker started',
    regex: '\\[\\d{2}:\\d{2}:\\d{2}(?:[.,]\\d+)?(?:\\s[+-]\\d{4})?\\]',
    color: '#55EFC4', enabled: true },
  // Slash dates: 2025/09/24  09/24/2025  24/09/2025
  { id: 'preset-ts-slash', name: 'Slash date', sample: 'invoice due 2025/09/24 (was 09/24/2025)',
    regex: '\\b(?:\\d{4}/\\d{2}/\\d{2}|\\d{2}/\\d{2}/\\d{4})\\b',
    color: '#55EFC4', enabled: true },
  // ── Angle-bracket tokens ──────────────────────────────────────────────────
  // <tag>, </tag>, <tag attr="…">, SGML/XML elements, log tokens like <INFO>
  { id: 'preset-angle-brackets', name: 'Tags in angle brackets', sample: '<request id="7"> sent to <worker-2>',
    regex: '<[^<>\\n]+>',
    color: '#A29BFE', enabled: true },
  // ── IP addresses ─────────────────────────────────────────────────────────
  // IPv4: 192.168.1.1  (strict 0-255 per octet)
  { id: 'preset-ipv4',     name: 'IPv4 address', sample: 'connection from 192.168.1.20 to 10.0.0.56',
    regex: '\\b(?:(?:25[0-5]|2[0-4]\\d|1\\d{2}|[1-9]\\d|\\d)\\.){3}(?:25[0-5]|2[0-4]\\d|1\\d{2}|[1-9]\\d|\\d)\\b',
    color: '#54A0FF', enabled: true },
  // IPv6: full (2001:db8::1), compressed (::1), fe80:: link-local
  { id: 'preset-ipv6',     name: 'IPv6 address', sample: 'bound to 2001:db8::4a and ::1',
    regex: '(?:[0-9a-fA-F]{1,4}:){1,7}[0-9a-fA-F]{1,4}|(?:[0-9a-fA-F]{1,4}:)*::(?:[0-9a-fA-F]{1,4}:)*[0-9a-fA-F]{1,4}|::1',
    color: '#54A0FF', enabled: true },
  // ── Added 0.13: examples of other common log tokens ──────────────────────
  // Web addresses: http(s) and ws(s) URLs up to the next space or quote.
  { id: 'preset-url',      name: 'Web address', sample: 'fetching https://example.com/api/v1/items?page=2',
    regex: '\\b(?:https?|wss?)://[^\\s"\'<>]+',
    color: '#5856D6', enabled: true },
  // UUIDs: request and trace ids.
  { id: 'preset-uuid',     name: 'UUID', sample: 'trace 3f2b8c1e-9d4a-4f6b-b2e7-0c5a9e1d7f34 started',
    regex: '\\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\\b',
    color: '#A0785A', enabled: true },
  // Durations: 188 ms, 2.5s, 40µs, 3 min.
  { id: 'preset-duration', name: 'Duration', sample: 'request served in 188 ms (db 2.5s, cache 40µs)',
    regex: '\\b\\d+(?:\\.\\d+)?\\s?(?:ns|µs|us|ms|s|sec|min)\\b',
    color: '#F06292', enabled: true },
  // HTTP error statuses after a request line or "status" (only the code is coloured).
  { id: 'preset-http-error', name: 'HTTP error status', sample: '"GET /login HTTP/1.1" 503 · status=404',
    regex: '(?<=HTTP/\\d(?:\\.\\d)?"\\s|status[=: ]\\s?)[45]\\d{2}\\b',
    color: '#FF6348', enabled: true },
];

/** The preset a stored rule came from, if any (by id). */
export function presetFor(id: string): HighlightRule | undefined {
  return DEFAULT_HIGHLIGHT_RULES.find((r) => r.id === id);
}

/** The narrowest and the widest the sidebar gets (Sidebar.svelte's own limits). */
export const SIDEBAR_WIDTH = { min: 180, max: 360 };

export const DEFAULT_SETTINGS: AppSettings = {
  sidebarMinWidth:     SIDEBAR_WIDTH.min,
  sidebarDefaultWidth: 260,
  sidebarMaxWidth:     SIDEBAR_WIDTH.max,
  treeSort:    'name',
  treeSortDir: 'asc',
  showRecent:    false,
  recentCount:   8,
  recentFolders: [...DEFAULT_RECENT_FOLDERS],
  recentRepos:   false,
  labelColour: 'page',
  toolbarPosition: 'top',
  toolbarCollapseThreshold: 25,

  windowOpacity:     DEFAULT_OPACITY,
  accentColor:       DEFAULT_ACCENT.skein,   // Slate, in both apps (owner, 2026-12-12)
  theme:             'system',
  textStrength:      3,

  notesColors: defaultNotesColors(),
  notesFont:   'system',
  codeFont:    'system',
  diagramTheme: 'follow',
  diagramLooks: { ...DEFAULT_DIAGRAM_LOOKS },

  fontSize:   13,
  lineHeight: 1.6,
  tabSize:    4,
  tabPresets: [...TAB_PRESETS],

  autoSaveOnBlur:     false,
  autoSaveMinutes:    0,
  codeFolding:        true,
  newDocPath:         '',
  newDocNameTemplate: 'note_{YYYY}{MM}{DD}',

  syntaxHighlight:    true,
  rainbowCsv:         true,
  indentRainbow:      false,
  onTheFlyHighlight:  true,

  globalHighlights:    DEFAULT_HIGHLIGHT_RULES,
  rulesInTables:       true,
  rulesInPreview:      false,
  removedHighlights:   [],
  extensionHighlights: [],

  valueHints:  'off',
  showInvisibles: false,
  pinnedTools: [],
  pinnedPaths: [],
  regexFlavours: [],
  regexPaths: {},
  runIn: 'app',
  runInTab: true,
  runStartIn: 'workspace',
  runConfirmMultiline: true,
};

const STORAGE_KEY = 'oculus-settings';

const HEX_COLOR = /^#[0-9a-f]{6}$/i;
const FALLBACK_RULE_COLOR = '#8E8E93';

/** Widths the sidebar can have. Kairo took any number once, and showed another width. */
function sanitizeSidebar(s: AppSettings): AppSettings {
  const px = (n: number, or: number) => Math.min(SIDEBAR_WIDTH.max, Math.max(SIDEBAR_WIDTH.min, Number.isFinite(n) ? n : or));
  const [min, max] = [px(s.sidebarMinWidth, SIDEBAR_WIDTH.min), px(s.sidebarMaxWidth, SIDEBAR_WIDTH.max)];
  return { ...s, sidebarMinWidth: min, sidebarMaxWidth: Math.max(min, max), sidebarDefaultWidth: Math.min(Math.max(min, max), Math.max(min, px(s.sidebarDefaultWidth, DEFAULT_SETTINGS.sidebarDefaultWidth))) };
}

/** The rules that colour a file, its ending's own first: they win. */
export function rulesFor(s: Pick<AppSettings, 'globalHighlights' | 'extensionHighlights'>, fileName: string): HighlightRule[] {
  const ext = fileName.split('.').pop()?.toLowerCase() ?? '';
  const own = s.extensionHighlights.filter((g) => g.extension.trim().toLowerCase().replace(/^\./, '') === ext).flatMap((g) => g.rules);
  return [...own, ...s.globalHighlights].filter((r) => r.enabled && r.regex);
}

/**
 * Colours are interpolated into inline `style` attributes, so anything other
 * than a plain #rrggbb from storage (hand-edited, or planted) is replaced.
 */
function sanitizeColors(s: AppSettings): AppSettings {
  const fix = (r: HighlightRule) => (HEX_COLOR.test(r.color ?? '') ? r : { ...r, color: FALLBACK_RULE_COLOR });
  return {
    ...s,
    accentColor: HEX_COLOR.test(s.accentColor ?? '') ? s.accentColor : DEFAULT_SETTINGS.accentColor,
    globalHighlights: (s.globalHighlights ?? []).map(fix),
    extensionHighlights: (s.extensionHighlights ?? []).map((g) => ({ ...g, rules: (g.rules ?? []).map(fix) })),
  };
}

export function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const stored = JSON.parse(raw) as Partial<AppSettings>;
      // Always ensure all preset rules are present — merge any that are missing
      // by preset id so user-added rules are preserved alongside them.
      const existing = stored.globalHighlights ?? [];
      const existingIds = new Set(existing.map((r) => r.id));
      const missingPresets = DEFAULT_HIGHLIGHT_RULES.filter((r) => !existingIds.has(r.id) && !(Array.isArray(stored.removedHighlights) && stored.removedHighlights.includes(r.id)));
      if (missingPresets.length) {
        stored.globalHighlights = [...missingPresets, ...existing];
      }
      // Migration: the IP presets shipped with #74B9FF, which was never in the
      // palette, so the picker couldn't mark it as selected. Move them to the
      // near-identical palette swatch (Sky Blue). Only touches those presets
      // still holding the old default, never a colour the user chose.
      for (const r of stored.globalHighlights ?? []) {
        if ((r.id === 'preset-ipv4' || r.id === 'preset-ipv6')
            && r.color?.toLowerCase() === '#74b9ff') {
          r.color = '#54A0FF';
        }
      }
      // Presets saved before rules had names: take the name and sample from
      // the preset, never overwriting ones the user set.
      for (const r of stored.globalHighlights ?? []) {
        const p = presetFor(r.id);
        if (p) { r.name ??= p.name; r.sample ??= p.sample; }
      }
      // windowMaterial became windowOpacity (theme-kit DESIGN §4): each user
      // keeps their material, "translucent" as 30 and "matte" as 100.
      const old = stored as Record<string, unknown>;
      if (old.windowOpacity === undefined && old.windowMaterial !== undefined) {
        stored.windowOpacity = opacityFromMaterial(old.windowMaterial);
      }
      delete old.windowMaterial;
      // Never read; superseded by windowMaterial, itself by windowOpacity.
      delete (stored as Record<string, unknown>).backgroundOpacity;
      delete (stored as Record<string, unknown>).backgroundBlur;
      delete (stored as Record<string, unknown>).editorEngine; // the classic editor is gone
      const merged = sanitizeSidebar(sanitizeColors({ ...DEFAULT_SETTINGS, ...stored }));
      if (!Array.isArray(merged.removedHighlights)) merged.removedHighlights = [];
      if (!['off', 'logs', 'everywhere'].includes(merged.valueHints)) merged.valueHints = 'off';
      if (!Array.isArray(merged.pinnedTools)) merged.pinnedTools = [];
      merged.pinnedPaths = cleanPins(merged.pinnedPaths);
      merged.labelColour = labelShowFrom(merged.labelColour);
      merged.tabPresets = tabPresetsFrom(stored.tabPresets);
      if (!AUTO_SAVE_MINUTES.includes(merged.autoSaveMinutes)) merged.autoSaveMinutes = 0;
      merged.recentCount = recentCountFrom(merged.recentCount);
      merged.recentFolders = recentFoldersFrom(stored.recentFolders);
      merged.pinnedTools = merged.pinnedTools.filter((id) => typeof id === 'string').slice(0, 12);
      if (!Array.isArray(merged.regexFlavours)) merged.regexFlavours = [];
      if (!merged.regexPaths || typeof merged.regexPaths !== 'object') merged.regexPaths = {};
      merged.windowOpacity = clampOpacity(merged.windowOpacity);
      merged.textStrength = clampStrength(merged.textStrength);
      // Absent before 0.18: the defaults (Graphite, as Skein). Hand-edited values are cleaned.
      merged.notesColors = notesColorsFrom(stored.notesColors);
      merged.notesFont = fontFrom(stored.notesFont);
      merged.codeFont = fontFrom(stored.codeFont);
      // Before the app had terminals: `runTerminal`, saved as "terminal" whether chosen or not. Any
      // other was chosen, and stays; "skein" is this app now.
      const before = (stored as Record<string, unknown>).runTerminal;
      delete (merged as unknown as Record<string, unknown>).runTerminal;
      if (stored.runIn === undefined && typeof before === 'string' && before !== 'terminal') merged.runIn = before;
      if (!['app', 'terminal', 'iterm', 'ghostty', 'wezterm', 'kitty'].includes(merged.runIn)) merged.runIn = 'app';
      if (merged.runStartIn !== 'file') merged.runStartIn = 'workspace';
      if (!['follow', 'light', 'dark'].includes(merged.diagramTheme)) merged.diagramTheme = 'follow';
      merged.diagramLooks = diagramLooksFrom(stored.diagramLooks);
      return merged;
    }
  } catch { /* malformed — fall through */ }
  return { ...DEFAULT_SETTINGS, notesColors: defaultNotesColors(), diagramLooks: { ...DEFAULT_DIAGRAM_LOOKS } };
}

export function saveSettings(s: AppSettings): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(s));
}
