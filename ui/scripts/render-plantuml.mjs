// OCU-42: renders every PlantUML template of the Add menu with the bundled engine in a real WebKit
// (Playwright's), light and dark, and fails naming each template the engine refuses or draws as an
// error. Run after `vite build --config vite.render-check.config.ts`; playwright is installed by
// the CI step (its Playwright image has the browsers).
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { webkit } from 'playwright';

const root = fileURLToPath(new URL('../dist-render-check/', import.meta.url));
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm' };
const server = createServer((req, res) => {
  const path = normalize(new URL(req.url, 'http://x').pathname).replace(/^(\.\.[/\\])+/, '');
  const file = path === '/' ? 'index.html' : path;
  try {
    const body = readFileSync(join(root, file));
    res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' }).end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${server.address().port}/`;

const browser = await webkit.launch();
const page = await browser.newPage();
const problems = [];
page.on('pageerror', (e) => problems.push(`page error: ${e}`));
page.on('requestfailed', (r) => problems.push(`request failed: ${r.url()}`));
await page.goto(base);
await page.waitForFunction(() => window.__RENDER_CHECK__?.done, null, { timeout: 180_000 });
const check = await page.evaluate(() => window.__RENDER_CHECK__);
await browser.close();
server.close();

if (check.error) problems.push(`the check itself failed: ${check.error}`);
let failed = 0;
for (const r of check.results) {
  if (!r.ok) failed++;
  console.log(`${r.ok ? 'ok  ' : 'FAIL'} ${r.label} (${r.id}, ${r.theme})${r.ok ? ` ${r.bytes} bytes` : `: ${r.error}`}`);
}
for (const p of problems) console.log(`FAIL ${p}`);
const templates = new Set(check.results.map((r) => r.id)).size;
console.log(`${templates} templates, ${check.results.length} renders, ${failed} failed`);
if (failed || problems.length || !templates) process.exit(1);
