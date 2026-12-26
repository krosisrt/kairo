/**
 * What goes to a session, in the order it was asked for, one thing in flight at a time: keystrokes,
 * pastes, a macro's text and its secrets. A secret comes from the keychain, which may ask the user
 * first: what is typed or sent meanwhile waits behind it, so that the password reaches the question
 * it is for and nothing typed lands in between. A stop calls it off.
 */
export interface SessionInput {
  write: (data: string) => Promise<void>;
  /** From the keychain straight to the session; the page never sees it. */
  secret: (name: string, ticket: number) => Promise<void>;
  /** The secret of that ticket is no longer wanted: if it was not sent yet, it never is. */
  callOff: (ticket: number) => Promise<void>;
}

interface Text {
  text: string;
  sent: Promise<void>;
  done: () => void;
}
interface Secret {
  name: string;
  signal: AbortSignal;
  done: () => void;
  fail: (e: unknown) => void;
}

export class InputQueue {
  private waiting: (Text | Secret)[] = [];
  private busy = false;

  constructor(private to: SessionInput) {}

  /** Resolves once it was handed over (or the session has ended). */
  send(data: string): Promise<void> {
    const last = this.waiting.at(-1);
    if (last && 'text' in last) {
      last.text += data;
      return last.sent;
    }
    let done = () => {};
    const sent = new Promise<void>((resolve) => (done = resolve));
    this.waiting.push({ text: data, sent, done });
    void this.run();
    return sent;
  }

  /** Rejects when it was not sent, `signal` having stopped it among the reasons. */
  secret(name: string, signal: AbortSignal): Promise<void> {
    return new Promise((done, fail) => {
      this.waiting.push({ name, signal, done, fail });
      void this.run();
    });
  }

  /** The session has ended: nothing of it goes to the next one. */
  clear() {
    for (const w of this.waiting.splice(0)) {
      if ('text' in w) w.done();
      else w.fail(new Error('the session has ended'));
    }
  }

  private async run() {
    if (this.busy) return;
    this.busy = true;
    for (let next = this.waiting.shift(); next; next = this.waiting.shift()) {
      if ('text' in next) {
        if (next.text) await this.to.write(next.text).catch((e) => console.error('session_write failed:', e));
        next.done();
      } else await this.hand(next);
    }
    this.busy = false;
  }

  private async hand({ name, signal, done, fail }: Secret) {
    const stopped = () => new Error('stopped');
    if (signal.aborted) return fail(stopped());
    const ticket = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
    let stop = () => {};
    const stopAsked = new Promise<never>((_, reject) => (stop = () => reject(stopped())));
    signal.addEventListener('abort', stop);
    try {
      await Promise.race([this.to.secret(name, ticket), stopAsked]);
      done();
    } catch (e) {
      // Before anything else goes to the session.
      if (signal.aborted) await this.to.callOff(ticket).catch(() => {});
      fail(e);
    } finally {
      signal.removeEventListener('abort', stop);
    }
  }
}
