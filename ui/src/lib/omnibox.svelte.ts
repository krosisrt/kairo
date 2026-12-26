/**
 * Opening the title-bar search field from elsewhere: ⇧⌘P, ⌥⌘T, ⇧⌘O and ⌃G
 * open it with their prefix typed (">", "#", "@", ":"), in place of the boxes
 * they used to open in the middle of the window. App answers the request.
 */
class OmniboxRequests {
  /** The latest request; a new `seq` asks again. */
  request = $state.raw<{ prefix: string; seq: number } | null>(null);
  private seq = 0;

  open(prefix = ''): void {
    this.request = { prefix, seq: ++this.seq };
  }
}

export const omnibox = new OmniboxRequests();
