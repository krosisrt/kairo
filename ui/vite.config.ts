/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'url';
import { resolve, dirname } from 'path';
import { patchWebglAlpha } from './webgl-alpha';

const __dirname = dirname(fileURLToPath(import.meta.url));

// https://vitejs.dev/config/
export default defineConfig(async () => ({
  plugins: [patchWebglAlpha(), svelte()],

  resolve: {
    alias: {
      $lib: resolve(__dirname, './src/lib'),
      // The sessions (docs/one-app/PLAN.md §2.1).
      $sessions: resolve(__dirname, './src/sessions/lib'),
    },
  },

  // Prevent Vite from obscuring Rust compile errors.
  clearScreen: false,

  server: {
    port: 5173,
    // Fail if port is already in use (Tauri expects a fixed port).
    strictPort: true,
    // The guide's pages are above ui/.
    fs: { allow: [resolve(__dirname, '..')] },
    watch: {
      // Don't watch the Rust source — cargo handles that.
      ignored: ['**/src-tauri/**'],
    },
  },

  // Use env variables that Tauri injects at build time.
  envPrefix: ['VITE_', 'TAURI_'],

  // Tests read stylesheets as they are: by default Vitest hands over empty ones, even with ?raw.
  // Node 25 and later have a localStorage of their own, empty without a file: it would hide jsdom's.
  test: { css: true, execArgv: ['--no-experimental-webstorage'] },

  // Modules, so that a worker fetches the parts it needs (lib/markdown/extras) as the page does.
  worker: { format: 'es' },

  build: {
    // macOS 13, the oldest supported, has WebKit 16; Linux has a newer WebKitGTK.
    target: ['es2021', 'chrome100', 'safari16'],
    // Don't minify in debug builds.
    minify: !process.env.TAURI_DEBUG,
    sourcemap: !!process.env.TAURI_DEBUG,
    rolldownOptions: {
      input: {
        main:     resolve(__dirname, 'index.html'),
        settings: resolve(__dirname, 'settings.html'),
        // The hidden window that draws diagrams (src-tauri/src/drawing.rs).
        engine:   resolve(__dirname, 'engine.html'),
      },
    },
  },
}));
