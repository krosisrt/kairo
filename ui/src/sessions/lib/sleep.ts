/**
 * A terminal nobody sees gives back what drawing takes: 12 MB of graphics memory each on macOS (OCU-137), and WebKit
 * keeps 16 WebGL contexts at most. Only after a while, so that going back and forth between tabs draws nothing anew.
 */
export const SLEEP_AFTER_MS = 30_000;

/** The check in the real app does not wait that long (ci/app/memory.mjs); a released build has no such hook. */
export function sleepAfter(): number {
  const asked = import.meta.env.VITE_UI_SHOTS ? (window as { __sleepAfter?: number }).__sleepAfter : undefined;
  return asked ?? SLEEP_AFTER_MS;
}

/** Call before the drawing ends, and the result after: the graphics memory goes at once, not when WebKit gets to it. */
export function graphicsOf(host: Element | undefined): () => void {
  const all = [...(host?.querySelectorAll('canvas') ?? [])].map((canvas) => ({ canvas, gl: canvas.getContext('webgl2') }));
  return () => {
    for (const { canvas, gl } of all) {
      canvas.width = canvas.height = 0; // what it shows is kept apart from the context
      gl?.getExtension('WEBGL_lose_context')?.loseContext();
    }
  };
}
