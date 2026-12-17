/**
 * Fonts shipped inside the app (owner, 2026-12-12): Cascadia Code and Cascadia
 * Mono (Microsoft, SIL OFL 1.1). The list and the loader are theme-kit's, the
 * same in Skein; the files are Kairo's own, in `public/fonts/cascadia/`.
 *
 * A choice only, not a default: a font's files are loaded when it is the
 * stored text or code font, never before. Kairo's system code stack names
 * "Cascadia Code" as a fallback, so registering it up front would change what
 * "System monospace" draws on a Mac without SF Mono.
 */

import { useBundledFont } from '@krosis/theme-kit';

export { BUNDLED_FONTS, bundledFont, withBundled } from '@krosis/theme-kit';

/**
 * Make a bundled font drawable when it is the one chosen. The editor measures
 * its text, so once the faces are in a `resize` event tells it to measure again.
 */
export async function useFont(family: string | undefined | null): Promise<void> {
  if (await useBundledFont(family, '/fonts/')) window.dispatchEvent(new Event('resize'));
}
