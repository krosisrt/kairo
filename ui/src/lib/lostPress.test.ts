// @vitest-environment jsdom
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { repairPresses } from './lostPress';

// Vitest's jsdom has none.
vi.stubGlobal('PointerEvent', class extends MouseEvent {
  readonly pointerId: number;
  readonly pointerType: string;
  readonly isPrimary: boolean;
  constructor(type: string, init: PointerEventInit = {}) {
    super(type, init);
    this.pointerId = init.pointerId ?? 0;
    this.pointerType = init.pointerType ?? '';
    this.isPrimary = init.isPrimary ?? false;
  }
});

let seen: [string, number, boolean][] = [];
let stop = () => {};
let cell: HTMLElement;

beforeEach(() => {
  seen = [];
  document.body.innerHTML = '<div><span></span></div>';
  cell = document.querySelector('span')!;
  document.querySelector('div')!.addEventListener('pointerdown', (e) => seen.push([e.pointerType, e.clientX, e.shiftKey]));
  stop = repairPresses(window);
});
afterEach(() => stop());

const at = { bubbles: true, clientX: 40, shiftKey: true };
const pointer = () => cell.dispatchEvent(new PointerEvent('pointerdown', { ...at, pointerId: 1, pointerType: 'mouse' }));
const mouse = () => cell.dispatchEvent(new MouseEvent('mousedown', at));

test('a whole press is left alone', () => {
  pointer(); mouse();
  pointer(); mouse();
  expect(seen).toEqual([['mouse', 40, true], ['mouse', 40, true]]);
});

test('a press without its pointerdown gets one, once', () => {
  pointer(); mouse(); // the right-click that opens the menu
  mouse();
  expect(seen).toHaveLength(2);
  expect(seen[1]).toEqual(['mouse', 40, true]);
  pointer(); mouse();
  expect(seen).toHaveLength(3);
});
