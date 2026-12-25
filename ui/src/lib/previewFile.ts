/** Whether a file can be previewed, for a menu on a file that may not be open. */
import { documents } from './documents.svelte';
import { canPreview, isJson, isJsonList } from './preview';
import { readFileContent } from './tauri';

/** As much of a file as tells a list from anything else. */
const HEAD_BYTES = 4096;

export async function canPreviewFile(path: string): Promise<boolean> {
  if (canPreview(path) || !isJson(path)) return canPreview(path);
  const doc = documents.docs[path];
  if (doc?.status === 'ready') return isJsonList(doc.text);
  return readFileContent(path, HEAD_BYTES).then((f) => isJsonList(f.text), () => false);
}
