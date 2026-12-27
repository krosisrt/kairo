/** The guide's pages, with their texts: a chunk of its own, loaded when the guide is first opened or searched. */
import { isShown, scanGuide } from './scan';

const files = import.meta.glob<string>(['../../../../guide/**/*.md', '!../../../../guide/99-*.md'], { query: '?raw', import: 'default', eager: true });

export const guide = scanGuide(Object.fromEntries(
  Object.entries(files).map(([k, v]): [string, string] => [k.slice(k.indexOf('/guide/') + '/guide/'.length), v]).filter(([k]) => isShown(k)),
));
