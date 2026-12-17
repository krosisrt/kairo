// The PlantUML render check's page (OCU-42; render-check/, scripts/render-plantuml.mjs): built with
// the app's own settings (alias, target, minifier), so a build that breaks the engine breaks here.
// Not part of the app's build.
import { defineConfig } from 'vite';
import { fileURLToPath } from 'url';
import { resolve, dirname } from 'path';

const __dirname = dirname(fileURLToPath(import.meta.url));

export default defineConfig({
  root: resolve(__dirname, 'render-check'),
  base: './',
  resolve: { alias: { $lib: resolve(__dirname, './src/lib') } },
  build: {
    outDir: resolve(__dirname, 'dist-render-check'),
    emptyOutDir: true,
    target: ['es2021', 'chrome100', 'safari15'],
    minify: 'esbuild',
  },
});
