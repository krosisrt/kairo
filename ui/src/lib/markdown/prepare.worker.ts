import { loadExtras, renderPieces } from './pieces';

self.onmessage = async (e: MessageEvent<{ id: number; source: string }>) => {
  const { id, source } = e.data;
  try {
    await loadExtras(source);
    self.postMessage({ id, prepared: renderPieces(source) });
  } catch (err) {
    self.postMessage({ id, error: String((err as Error)?.message ?? err) });
  }
};
