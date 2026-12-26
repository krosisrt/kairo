/**
 * Characters that do something in place of showing something. In a text for a terminal they are
 * keys: one can end a paste early, another accepts the line. In a text shown to be agreed to, they
 * hide what it says.
 */

/** Control characters but tab and the line breaks. */
// eslint-disable-next-line no-control-regex
const CONTROLS = /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f]/g;
/** Those that turn text around or take no room. */
const HIDDEN = /[\u061c\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g;

/** `text` without the control characters: what may be typed into a terminal. */
export const typeable = (text: string): string => text.replace(CONTROLS, '');

/** Whether a name has any, tab and line breaks among them: no path to type. */
// eslint-disable-next-line no-control-regex
export const hasControls = (name: string): boolean => /[\x00-\x1f\x7f-\x9f]/.test(name);

/** `text` with each of them in sight, as `<U+001B>`. */
export const inSight = (text: string): string =>
  text.replace(CONTROLS, code).replace(HIDDEN, code);
const code = (c: string) => `<U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}>`;
