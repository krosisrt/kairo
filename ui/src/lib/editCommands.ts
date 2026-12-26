/**
 * Undo, Cut, Paste… from the page's own menu (Linux, OCU-65), on whatever has the focus: a
 * document's text (CodeMirror) or a plain field. macOS's menu bar does this natively.
 */
import { readText } from '@tauri-apps/plugin-clipboard-manager';

export type EditCommand = 'undo' | 'redo' | 'cut' | 'copy' | 'paste' | 'selectAll';
export const EDIT_COMMANDS: readonly string[] = ['undo', 'redo', 'cut', 'copy', 'paste', 'selectAll'];

/** CodeMirror keeps its own history and selection: it is given the key it knows. */
const KEYS: Partial<Record<EditCommand, KeyboardEventInit>> = {
  undo: { key: 'z', code: 'KeyZ', ctrlKey: true },
  redo: { key: 'Z', code: 'KeyZ', ctrlKey: true, shiftKey: true },
  selectAll: { key: 'a', code: 'KeyA', ctrlKey: true },
};

export async function editCommand(cmd: EditCommand, target: Element | null = document.activeElement): Promise<void> {
  if (!target) return;
  const editor = !!target.closest('.cm-editor');
  // A preview has the keyboard: what is selected is in its frame.
  const doc = target instanceof HTMLIFrameElement ? target.contentDocument ?? document : document;
  if (cmd === 'paste') {
    // A page may not read the clipboard by itself: the plugin does.
    const text = await readText().catch(() => '');
    if (!text) return;
    if (editor) {
      const data = new DataTransfer();
      data.setData('text/plain', text);
      target.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
    } else document.execCommand('insertText', false, text);
    return;
  }
  const key = KEYS[cmd];
  if (editor && key) target.dispatchEvent(new KeyboardEvent('keydown', { ...key, bubbles: true, cancelable: true }));
  else doc.execCommand(cmd);
}
