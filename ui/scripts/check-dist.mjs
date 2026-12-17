// Every script the production build emits must parse. A minifier that breaks one (it broke
// PlantUML's engine in Kairo 0.20.0: "Undefined label 'l'", so no PlantUML diagram rendered)
// then fails the CI gate instead of the app. Run after `npm run build`.
import { readdirSync, copyFileSync, mkdtempSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const dir = fileURLToPath(new URL('../dist/assets/', import.meta.url));
const tmp = mkdtempSync(join(tmpdir(), 'check-dist-'));
// Node echoes the offending (minified, megabytes long) line: room for it, so the reason survives.
const parses = (file) => spawnSync(process.execPath, ['--check', file], { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 });

let checked = 0;
const failed = [];
try {
  for (const name of readdirSync(dir).filter((n) => n.endsWith('.js'))) {
    checked += 1;
    // A chunk is a module; a few assets are classic scripts (viz-global.js): either form passes.
    const asModule = join(tmp, `${name}.mjs`);
    const asScript = join(tmp, `${name}.cjs`);
    copyFileSync(join(dir, name), asModule);
    copyFileSync(join(dir, name), asScript);
    const m = parses(asModule);
    if (m.status === 0 || parses(asScript).status === 0) continue;
    const why = (m.stderr.match(/SyntaxError[^\n]*/) ?? ['SyntaxError'])[0];
    failed.push(`${name}: ${why}`);
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
if (!checked) {
  console.error(`No scripts in ${dir}: run npm run build first.`);
  process.exit(1);
}
if (failed.length) {
  console.error(`${failed.length} of ${checked} built scripts do not parse:\n${failed.join('\n')}`);
  process.exit(1);
}
console.log(`All ${checked} built scripts parse.`);
