/**
 * How wide a tab is in one document (the toolbar's Tab width; owner, 2026-12-29): the view's own choice until its tab
 * closes or the app quits, else Settings › General. The widths to choose from are set there too. As a view's diagrams
 * in light or dark (diagramTheme.svelte.ts).
 */
export const TAB_PRESETS: readonly number[] = [2, 4, 6, 8];
/** The widest one to choose. */
export const TAB_WIDTH_MAX = 16;

const fits = (n: unknown): n is number => Number.isInteger(n) && (n as number) >= 1 && (n as number) <= TAB_WIDTH_MAX;

/** The widths to choose from, in order, each once; the usual ones when nothing of it is good. */
export function tabPresetsFrom(v: unknown): number[] {
  const good = Array.isArray(v) ? [...new Set(v.filter(fits))].sort((a, b) => a - b).slice(0, 10) : [];
  return good.length ? good : [...TAB_PRESETS];
}

/** The same, as typed: "2, 4 8". */
export const tabPresetsTyped = (text: string): number[] => tabPresetsFrom((text.match(/\d+/g) ?? []).map(Number));

/** Views' own widths, by tab id. */
const own = $state<Record<string, number>>({});

/** The width a view uses: its own, else the default. */
export const tabWidthFor = (tabId: string | null, fallback: number): number => (tabId && own[tabId]) || fallback;

/** Is it the view's own? */
export const hasTabWidth = (tabId: string | null): boolean => !!tabId && tabId in own;

/** Choose for one view; the default's own value clears it. */
export function setTabWidth(tabId: string, width: number, fallback: number): void {
  if (width === fallback) delete own[tabId];
  else own[tabId] = width;
}

/** Drop the widths of views that are gone. */
export function forgetTabWidths(openTabIds: Set<string>): void {
  for (const id of Object.keys(own)) if (!openTabIds.has(id)) delete own[id];
}
