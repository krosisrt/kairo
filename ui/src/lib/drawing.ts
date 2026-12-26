/**
 * Diagrams, drawn in a hidden window of their own (src-tauri/src/drawing.rs, src/engine/main.ts): the
 * libraries run on text from documents, so never in a page that can reach files; and a large diagram
 * does not stop the typing.
 */
import { invoke } from '@tauri-apps/api/core';
import type { DiagramTheme } from './diagramTheme.svelte';
import { errorMessage } from './tauri';

/** What the drawing window is asked for; `Job` in drawing.rs. */
export interface Job {
  lang: 'mermaid' | 'plantuml';
  source: string;
  theme: DiagramTheme;
  /** The look in that theme ($lib/diagramLooks). */
  look?: string;
  /** Mermaid only: labels as HTML; false draws them as SVG text, for a PNG ($lib/diagramPng). */
  htmlLabels: boolean;
}

/**
 * One at a time, as the window draws them: what is no longer wanted when its turn comes is not sent.
 * Typing goes on while a diagram is drawn, and a slow one would otherwise be drawn for every pause.
 */
let queue: Promise<unknown> = Promise.resolve();

/**
 * A diagram as SVG, not yet sanitised. Rejects with the engine's message. `signal`: aborted when
 * nobody waits for the drawing any more.
 */
export function drawDiagram(
  lang: Job['lang'],
  source: string,
  { theme = 'light' as DiagramTheme, look = undefined as string | undefined, htmlLabels = true, signal = undefined as AbortSignal | undefined } = {},
): Promise<string> {
  const run = queue.then(async () => {
    signal?.throwIfAborted();
    const job: Job = { lang, source, theme, look, htmlLabels };
    try {
      return await invoke<string>('draw_diagram', { job });
    } catch (e) {
      throw new Error(errorMessage(e));
    }
  });
  queue = run.catch(() => {});
  return run;
}
