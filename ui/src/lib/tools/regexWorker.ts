/** The regex tester's search, off the main thread (see regexRun.ts). */
import { testRegex } from './regex';
import type { RegexAsk } from './regexRun';

self.onmessage = (e: MessageEvent<RegexAsk>) => {
  const { pattern, input, flags, limit } = e.data;
  (self as unknown as Worker).postMessage(testRegex(pattern, input, flags, limit));
};
