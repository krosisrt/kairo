/** The Regex Checker's JavaScript engine, off the main thread (see engine.ts). */
import { runJs, type JsRequest } from './jsRun';

self.onmessage = (e: MessageEvent<JsRequest>) => {
  (self as unknown as Worker).postMessage(runJs(e.data));
};
