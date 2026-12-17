/**
 * The interface, shared by both windows (theme-kit DESIGN §4b, TK4a).
 *
 * theme-kit owns the values: `applyInterface` sets `<html data-theme>`, the
 * surfaces (each one solid colour at the window opacity), the text ramp and
 * the borders; `applyAccent` the accent, what is drawn on it and its line
 * form. The stylesheets key off `data-theme` rather than
 * `prefers-color-scheme`, because a media query can't be overridden by a user
 * setting. "System" is resolved here and kept in sync with the OS.
 *
 * The notes content (the editor and the preview: colours, code colours and
 * fonts) is painted here too, from lib/notesTheme: it depends on the interface
 * shown, so the two are always painted together.
 */

import {
  type Appearance,
  type InterfaceMode,
  type InterfaceOptions,
  applyAccent,
  applyInterface,
  resolveInterface,
} from '@krosis/theme-kit';
import { useFont } from './bundledFonts';
import { type NotesSettings, OWN_SURFACE_PROPS, notesPaint } from './notesTheme';
import { notesAppearance } from './diagramTheme.svelte';
import type { Scheme } from '@krosis/theme-kit';

export type ThemeMode = InterfaceMode;

/** What both windows paint from: four keys of the settings, and the notes'. */
export interface InterfaceSettings extends NotesSettings {
  theme: ThemeMode;
  accentColor: string;
  textStrength: number;
  /** 0-100; 100 is opaque. */
  windowOpacity: number;
  /** The user's own schemes, by id (lib/customSchemes); none on the first frame. */
  customSchemes?: Readonly<Record<string, Scheme>>;
}

/**
 * Only macOS has a material behind the window (theme-kit DESIGN §4d):
 * elsewhere the window is opaque whatever the setting says.
 */
export const hasMaterial =
  typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform || navigator.userAgent);

export function prefersDark(): boolean {
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ?? false;
}

/** Turn the user's choice into the theme actually being displayed. */
export function resolveTheme(mode: ThemeMode): Appearance {
  return resolveInterface(mode, prefersDark());
}

/** What theme-kit needs to work out the opacity painted. */
export function interfaceOptions(s: Pick<InterfaceSettings, 'textStrength' | 'windowOpacity'>): InterfaceOptions {
  return { osDark: prefersDark(), opacity: s.windowOpacity, strength: s.textStrength, material: hasMaterial };
}

/**
 * The notes content: its custom properties and the `data-notes-*` attributes
 * the stylesheets key off. Properties a scheme background alone sets are
 * removed when the notes go back on the window, so nothing stale is left.
 */
function paintNotes(el: HTMLElement, s: InterfaceSettings, mode: Appearance): void {
  const { props, data } = notesPaint(s, mode, interfaceOptions(s), s.accentColor, s.customSchemes);
  for (const name of [...OWN_SURFACE_PROPS, '--content-selection-text']) {
    if (!(name in props)) el.style.removeProperty(name);
  }
  for (const [k, v] of Object.entries(props)) el.style.setProperty(k, v);
  Object.assign(el.dataset, data);
  // Diagrams follow what the notes show (OCU-31).
  notesAppearance.value = props['--content-color-scheme'] === 'light' ? 'light' : 'dark';
  // A font shipped with the app is loaded when it is the one chosen.
  void useFont(s.notesFont);
  void useFont(s.codeFont);
}

/**
 * Paint the interface on the document and keep following the OS. Returns a
 * cleanup that detaches the OS listener: call it before painting again.
 */
export function applyTheme(s: InterfaceSettings): () => void {
  const el = document.documentElement;

  const paint = () => {
    const resolved = resolveTheme(s.theme);
    applyInterface(el, resolved, interfaceOptions(s));
    applyAccent(el, s.accentColor, resolved);
    paintNotes(el, s, resolved);
  };

  paint();

  // Listen even for a pinned Light/Dark: the OS flipping doesn't change which
  // theme we show, but it does change whether we still match it, and so
  // whether the material can be left showing (theme-kit paints opaque
  // otherwise).
  const mq = window.matchMedia('(prefers-color-scheme: dark)');
  mq.addEventListener('change', paint);
  return () => mq.removeEventListener('change', paint);
}
