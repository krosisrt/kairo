/**
 * The first press after a native context menu (OCU-67). The menu takes the release of the click that
 * opened it, so WebKit on macOS still counts that button as held and sends the next press as
 * `mousedown` alone, without its `pointerdown`: the first click on a table's cell did nothing. A
 * press is always `pointerdown`, then `mousedown`; when the first is missing it is sent here.
 */
export function repairPresses(w: Window): () => void {
  let pointer = { pointerId: 1, pointerType: 'mouse', isPrimary: true };
  let sent = false;
  const down = (e: PointerEvent) => {
    sent = true;
    pointer = { pointerId: e.pointerId, pointerType: e.pointerType, isPrimary: e.isPrimary };
  };
  const mouse = (e: MouseEvent) => {
    if (!sent) {
      e.target?.dispatchEvent(new PointerEvent('pointerdown', {
        ...pointer,
        bubbles: true, cancelable: true, composed: true, detail: e.detail,
        button: e.button, buttons: e.buttons,
        clientX: e.clientX, clientY: e.clientY, screenX: e.screenX, screenY: e.screenY,
        shiftKey: e.shiftKey, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey,
      }));
    }
    sent = false;
  };
  w.addEventListener('pointerdown', down, true);
  w.addEventListener('mousedown', mouse, true);
  return () => {
    w.removeEventListener('pointerdown', down, true);
    w.removeEventListener('mousedown', mouse, true);
  };
}
