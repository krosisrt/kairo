/**
 * In-app dialogs (window.prompt / window.confirm are blocked by WKWebView).
 *
 * Any module can ask a question and await the answer; `Dialog.svelte`, mounted
 * once by App, renders whichever request is current. Requests made while one
 * is open wait their turn.
 */

export interface DialogButton {
  label: string;
  value: string;
  /** Chosen by Enter. Defaults to the first button that isn't `cancel`. */
  primary?: boolean;
  /** Drawn in the destructive colour. */
  danger?: boolean;
  /** Chosen by Escape or a click outside. */
  cancel?: boolean;
}

export interface DialogRequest {
  message: string;
  detail?: string;
  buttons: DialogButton[];
  /** Present for a prompt: the text field's initial value. */
  input?: string;
  resolve: (r: { value: string; input?: string }) => void;
}

class DialogStore {
  current = $state<DialogRequest | null>(null);
  private queue: DialogRequest[] = [];

  private open(req: Omit<DialogRequest, 'resolve'>): Promise<{ value: string; input?: string }> {
    return new Promise((resolve) => {
      const r = { ...req, resolve };
      if (this.current) this.queue.push(r);
      else this.current = r;
    });
  }

  /** Settle the current dialog with the given button value. */
  answer(value: string, input?: string): void {
    const cur = this.current;
    if (!cur) return;
    this.current = this.queue.shift() ?? null;
    cur.resolve({ value, input });
  }

  /** Settle the current dialog as cancelled (Escape / click outside). */
  dismiss(): void {
    const cur = this.current;
    if (!cur) return;
    const cancel = cur.buttons.find((b) => b.cancel) ?? cur.buttons[cur.buttons.length - 1];
    this.answer(cancel.value);
  }

  /** Ask a question with arbitrary buttons; resolves to the chosen button's value. */
  async choose(message: string, buttons: DialogButton[], detail?: string): Promise<string> {
    return (await this.open({ message, detail, buttons })).value;
  }

  async confirm(message: string, opts: { okLabel?: string; danger?: boolean; detail?: string } = {}): Promise<boolean> {
    const value = await this.choose(message, [
      { label: 'Cancel', value: 'cancel', cancel: true },
      { label: opts.okLabel ?? 'OK', value: 'ok', primary: true, danger: opts.danger },
    ], opts.detail);
    return value === 'ok';
  }

  async prompt(message: string, defaultValue = ''): Promise<string | null> {
    const r = await this.open({
      message,
      input: defaultValue,
      buttons: [
        { label: 'Cancel', value: 'cancel', cancel: true },
        { label: 'OK', value: 'ok', primary: true },
      ],
    });
    return r.value === 'ok' ? (r.input ?? '') : null;
  }

  async alert(message: string, detail?: string): Promise<void> {
    await this.choose(message, [{ label: 'OK', value: 'ok', primary: true, cancel: true }], detail);
  }
}

export const dialog = new DialogStore();
