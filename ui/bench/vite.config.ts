/**
 * The results grid's bench (SKEIN-68), a page of its own, never part of the app:
 *   vite build -c bench/vite.config.ts   → ui/bench/dist
 * webkitgtk.py and wkwebview.swift open it in the web view Skein has on each system.
 */
import { defineConfig } from 'vite';
import { svelte, vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'url';

export default defineConfig({
  root: fileURLToPath(new URL('.', import.meta.url)),
  base: './',
  plugins: [svelte({ configFile: false, preprocess: vitePreprocess() })],
  resolve: { alias: { $sessions: fileURLToPath(new URL('../src/sessions/lib', import.meta.url)) } },
  build: { target: ['es2021', 'chrome100', 'safari16'], outDir: 'dist', emptyOutDir: true },
});
