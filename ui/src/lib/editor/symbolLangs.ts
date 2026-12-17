/**
 * Which documents the symbol service (src/symbols in Rust) understands: the
 * same extensions and names as `Lang::from_path`, and a shebang for scripts
 * without an extension. Keep the two in step.
 */

const EXTENSIONS = new Set([
  'py', 'pyi', 'pyw',
  'js', 'mjs', 'cjs', 'jsx',
  'ts', 'mts', 'cts', 'tsx',
  'rs', 'go', 'java',
  'c', 'h', 'hh', 'hpp', 'hxx', 'cc', 'cpp', 'cxx', 'c++', 'ino',
  'rb', 'rake', 'gemspec',
  'php', 'phtml',
  'sh', 'bash', 'zsh', 'ksh',
]);

const NAMES = new Set(['Rakefile', 'Gemfile', 'Guardfile', 'Podfile', 'Vagrantfile', 'Fastfile']);

const SHEBANG = /^#!\S*?(?:\/env(?:\s+-\S+)*\s+)?\/?(?:\S*\/)?(python|node|deno|bun|ruby|php|sh|bash|zsh|ksh|dash)[\d.]*(?:\s|$)/;

/** Whether go to definition, references and the outline work for this document. */
export function hasSymbols(path: string, text?: string): boolean {
  const name = path.split('/').pop() ?? '';
  if (NAMES.has(name)) return true;
  const dot = name.lastIndexOf('.');
  if (dot > 0 && EXTENSIONS.has(name.slice(dot + 1).toLowerCase())) return true;
  return !!text && text.startsWith('#!') && SHEBANG.test(text.slice(0, 200));
}
