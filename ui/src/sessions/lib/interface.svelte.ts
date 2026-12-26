/**
 * The interface the terminals' colours go by (theme-kit TK3, TK3b): System, Light or Dark, the accent
 * colour, the window opacity and the text strength. They are Kairo's settings (`followInterface`),
 * which paint the window too; only what the macro bar shows is hosts.toml's `[app]`. localStorage
 * keeps a copy for the first frame.
 */
import { invoke } from '@tauri-apps/api/core';
import {
  type Appearance,
  DEFAULT_ACCENT,
  type InterfaceMode,
  type InterfaceOptions,
  type TextStrength,
  clampOpacity,
  clampStrength,
  resolveInterface,
} from '@krosis/theme-kit';
import { platform } from './platform';
import { flashSaved } from './saved.svelte';

const MODE_KEY = 'skein.theme';
const ACCENT_KEY = 'skein.accent';
const OPACITY_KEY = 'skein.opacity';
const STRENGTH_KEY = 'skein.strength';
const MACRO_BAR_KEY = 'skein.macroBarShows';

/** `[app] macro_bar` (SKEIN-39): what a macro's button shows; a macro without an icon shows its
 *  label whatever this says. */
export type MacroBarMode = 'icon' | 'both' | 'label';
export function asMacroBarMode(v: unknown): MacroBarMode {
  return v === 'icon' || v === 'label' ? v : 'both';
}
const DEFAULT_STRENGTH: TextStrength = 3;

/** Only macOS has a material behind the window (theme-kit §4d): elsewhere the window is opaque. */
export const hasMaterial = typeof navigator !== 'undefined' && platform(navigator.userAgent) === 'mac';

function cached(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function cache(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* private mode */
  }
}

function asMode(v: unknown): InterfaceMode | undefined {
  return v === 'system' || v === 'light' || v === 'dark' ? v : undefined;
}
function asHex(v: unknown): string | undefined {
  return typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v) ? v.toLowerCase() : undefined;
}

const darkQuery = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : undefined;

export const ui = $state({
  mode: asMode(cached(MODE_KEY)) ?? ('system' as InterfaceMode),
  accent: asHex(cached(ACCENT_KEY)) ?? DEFAULT_ACCENT.skein.toLowerCase(),
  /** Window opacity, 0-100 in steps of 5; 100 is opaque. */
  opacity: clampOpacity(cached(OPACITY_KEY) ?? undefined),
  strength: cached(STRENGTH_KEY) === null ? DEFAULT_STRENGTH : clampStrength(cached(STRENGTH_KEY)),
  osDark: darkQuery?.matches ?? true,
  /** What the macro bar's buttons show (`[app] macro_bar`, SKEIN-39). */
  macroBar: asMacroBarMode(cached(MACRO_BAR_KEY)) as MacroBarMode,
});

/** What theme-kit needs to work out the opacity painted (`windowOpacity`, `contentOpacity`). */
export function interfaceOptions(): InterfaceOptions {
  return { osDark: ui.osDark, opacity: ui.opacity, strength: ui.strength, material: hasMaterial };
}

/** The interface shown: the setting, with System resolved by the OS. */
export function appearance(): Appearance {
  return resolveInterface(ui.mode, ui.osDark);
}

/** The interface is the window's own (Kairo's settings): hosts.toml's is not read over it. */
let followed = false;
export function followInterface(s: { theme: InterfaceMode; accentColor: string; textStrength: number; windowOpacity: number }) {
  followed = true;
  ui.mode = s.theme;
  ui.accent = asHex(s.accentColor) ?? ui.accent;
  ui.opacity = clampOpacity(s.windowOpacity);
  ui.strength = clampStrength(s.textStrength);
}

/** Takes `[app]` as read from hosts.toml. */
export function takeApp(
  app: { appearance?: unknown; accent?: unknown; window_opacity?: unknown; text_strength?: unknown; macro_bar?: unknown } | undefined,
) {
  ui.macroBar = asMacroBarMode(app ? app.macro_bar : cached(MACRO_BAR_KEY));
  cache(MACRO_BAR_KEY, ui.macroBar);
  if (followed) return;
  // The file decides: without `appearance` it is System, also after a hand edit removed it (the
  // remembered choice only draws the first frame, and stands in while the file cannot be read).
  ui.mode = app ? (asMode(app.appearance) ?? 'system') : (asMode(cached(MODE_KEY)) ?? 'system');
  ui.accent = asHex(app?.accent) ?? DEFAULT_ACCENT.skein.toLowerCase();
  ui.opacity = clampOpacity(app?.window_opacity);
  ui.strength = app?.text_strength === undefined ? DEFAULT_STRENGTH : clampStrength(app.text_strength);
  cache(MODE_KEY, ui.mode);
  cache(ACCENT_KEY, ui.accent);
  cache(OPACITY_KEY, String(ui.opacity));
  cache(STRENGTH_KEY, String(ui.strength));
}

export async function loadInterface() {
  try {
    const v = await invoke<{ app: Parameters<typeof takeApp>[0] }>('appearance_settings');
    takeApp(v.app);
  } catch {
    /* outside Tauri, or the file cannot be read: keep the cached look */
  }
}

/**
 * Keeps `ui` current: the OS switching light and dark, and hosts.toml changing (either window,
 * or a hand edit). Returns the stop function.
 */
export function watchInterface(): () => void {
  const onOs = (e: MediaQueryListEvent) => (ui.osDark = e.matches);
  darkQuery?.addEventListener('change', onOs);
  let un: (() => void) | undefined;
  let stopped = false;
  void loadInterface();
  void import('@tauri-apps/api/event')
    .then(({ listen }) => listen('hosts-changed', () => void loadInterface()))
    .then((f) => (stopped ? f() : (un = f)))
    .catch(() => {});
  return () => {
    stopped = true;
    darkQuery?.removeEventListener('change', onOs);
    un?.();
  };
}

/** What the macro bar's buttons show (SKEIN-39); the default ("both") is not written. */
export async function setMacroBar(value: unknown) {
  const m = asMacroBarMode(value);
  ui.macroBar = m;
  cache(MACRO_BAR_KEY, m);
  await invoke('app_setting_set', { key: 'macro_bar', value: m === 'both' ? null : m });
  flashSaved();
}
