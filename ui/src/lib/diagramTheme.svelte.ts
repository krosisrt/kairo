/**
 * Mermaid and PlantUML diagrams in light or dark (OCU-31; owner, 2026-12-13).
 *
 * By default a diagram follows the notes it sits on, as VS Code's previews follow its theme: the
 * notes follow the interface unless Settings › Appearance › Colours gives them one scheme for
 * every interface. Settings › Appearance sets the default (follow / light / dark); a view can
 * override it until the app quits (the sun or moon in its header), and a choice equal to the
 * default clears the override, so nothing lingers.
 */
import type { Appearance } from '@krosis/theme-kit';

export type DiagramTheme = Appearance;
export type DiagramChoice = 'follow' | DiagramTheme;

export const DIAGRAM_CHOICES: readonly DiagramChoice[] = ['follow', 'light', 'dark'];

export function isDiagramChoice(v: unknown): v is DiagramChoice {
  return typeof v === 'string' && (DIAGRAM_CHOICES as readonly string[]).includes(v);
}

/** The theme a choice draws in, given what the notes show. */
export function resolveDiagramTheme(choice: DiagramChoice, notes: Appearance): DiagramTheme {
  return choice === 'follow' ? notes : choice;
}

/**
 * The notes' appearance as last painted (lib/theme.ts): the interface's, or their own scheme's.
 * Dark until the first paint, which happens before anything is rendered.
 */
export const notesAppearance = $state<{ value: Appearance }>({ value: 'dark' });

/** Views' temporary choices, by tab id. */
const overrides = $state<Record<string, DiagramChoice>>({});

/** The choice a view uses: its own, else the default. */
export function diagramChoiceFor(tabId: string | null, fallback: DiagramChoice): DiagramChoice {
  return (tabId && overrides[tabId]) || fallback;
}

/** Is the view overriding the default? */
export function hasDiagramOverride(tabId: string | null): boolean {
  return !!tabId && tabId in overrides;
}

/** Choose for one view; the default's own value clears the override. */
export function setDiagramChoice(tabId: string, choice: DiagramChoice, fallback: DiagramChoice): void {
  if (choice === fallback) delete overrides[tabId];
  else overrides[tabId] = choice;
}

/** Drop the choices of views that are gone. */
export function forgetDiagramChoices(openTabIds: Set<string>): void {
  for (const id of Object.keys(overrides)) if (!openTabIds.has(id)) delete overrides[id];
}

export { DIAGRAM_CARD } from './diagramLooks';
