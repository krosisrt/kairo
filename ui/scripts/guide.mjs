// guide.mjs [--check]: writes the parts of guide/ that repeat the code (ui/src/lib/guide/generated.ts) again.
// --check writes nothing and exits 1 when one is old. Needs Node 24, and no packages.
import { registerHooks } from 'node:module';
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

// The app's modules are read as they are, without Vite: names without .ts, JSON, and the user's own keys, which are none here.
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === './customKeys.svelte') return { url: 'data:text/javascript,export const own = { map: {} };', shortCircuit: true };
    if (specifier.startsWith('.') && context.parentURL) {
      const url = new URL(specifier, context.parentURL);
      if (url.protocol === 'file:' && !existsSync(url)) return next(`${specifier}.ts`, context);
      if (specifier.endsWith('.json')) return { url: url.href, format: 'module', shortCircuit: true };
    }
    return next(specifier, context);
  },
  load(url, context, next) {
    if (!url.endsWith('.json')) return next(url, context);
    return { format: 'module', source: `export default ${readFileSync(fileURLToPath(url), 'utf8')}`, shortCircuit: true };
  },
});

const { withGenerated } = await import('../src/lib/guide/generated.ts');
const guide = fileURLToPath(new URL('../../guide/', import.meta.url));
let old = 0;
for (const file of readdirSync(guide, { recursive: true }).filter((f) => f.endsWith('.md') && !f.startsWith('99-'))) {
  const text = readFileSync(join(guide, file), 'utf8');
  const now = withGenerated(text);
  if (now === text) continue;
  old++;
  if (!process.argv.includes('--check')) writeFileSync(join(guide, file), now);
  console.log(process.argv.includes('--check') ? `${file} is old` : `${file} written`);
}
if (!old) console.log('all as the code has it');
process.exit(old && process.argv.includes('--check') ? 1 : 0);
