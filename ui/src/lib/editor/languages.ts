/**
 * CodeMirror language support, loaded on demand.
 *
 * Takes the language names `langDetect` resolves (extension first, content
 * sniffing second) and returns the matching grammar. Each one is a dynamic
 * import, so a language's code is only fetched the first time a file in it is
 * opened.
 */
import type { Extension } from '@codemirror/state';
import { StreamLanguage, type StreamParser } from '@codemirror/language';

const legacy = (parser: StreamParser<unknown>) => StreamLanguage.define(parser);

const LOADERS: Record<string, (fileName: string) => Promise<Extension>> = {
  javascript: async (f) => (await import('@codemirror/lang-javascript')).javascript({ jsx: /\.(jsx|mjs|cjs|js)$/i.test(f) }),
  typescript: async (f) => (await import('@codemirror/lang-javascript')).javascript({ typescript: true, jsx: /\.tsx$/i.test(f) }),
  python: async () => (await import('@codemirror/lang-python')).python(),
  rust: async () => (await import('@codemirror/lang-rust')).rust(),
  json: async () => (await import('@codemirror/lang-json')).json(),
  yaml: async () => (await import('@codemirror/lang-yaml')).yaml(),
  css: async () => (await import('@codemirror/lang-css')).css(),
  scss: async () => (await import('@codemirror/lang-sass')).sass({ indented: false }),
  html: async () => (await import('@codemirror/lang-html')).html(),
  xml: async () => (await import('@codemirror/lang-xml')).xml(),
  sql: async () => (await import('@codemirror/lang-sql')).sql(),
  c: async () => (await import('@codemirror/lang-cpp')).cpp(),
  cpp: async () => (await import('@codemirror/lang-cpp')).cpp(),
  go: async () => (await import('@codemirror/lang-go')).go(),
  java: async () => (await import('@codemirror/lang-java')).java(),
  php: async () => (await import('@codemirror/lang-php')).php({ plain: true }),
  markdown: async () => (await import('@codemirror/lang-markdown')).markdown(),
  // Languages without a Lezer grammar use CodeMirror 5's modes.
  diff: async () => legacy((await import('@codemirror/legacy-modes/mode/diff')).diff),
  toml: async () => legacy((await import('@codemirror/legacy-modes/mode/toml')).toml),
  ini: async () => legacy((await import('@codemirror/legacy-modes/mode/properties')).properties),
  bash: async () => legacy((await import('@codemirror/legacy-modes/mode/shell')).shell),
  ruby: async () => legacy((await import('@codemirror/legacy-modes/mode/ruby')).ruby),
  kotlin: async () => legacy((await import('@codemirror/legacy-modes/mode/clike')).kotlin),
  csharp: async () => legacy((await import('@codemirror/legacy-modes/mode/clike')).csharp),
  swift: async () => legacy((await import('@codemirror/legacy-modes/mode/swift')).swift),
};

/** The grammar for `lang` (a `langDetect` name), or null for plain text. */
export async function loadLanguage(lang: string | null, fileName: string): Promise<Extension | null> {
  const load = lang ? LOADERS[lang] : undefined;
  if (!load) return null;
  try {
    return await load(fileName);
  } catch (e) {
    console.error(`Could not load the ${lang} grammar:`, e);
    return null;
  }
}
