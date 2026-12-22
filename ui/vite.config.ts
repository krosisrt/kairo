/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'url';
import { resolve, dirname } from 'path';

const __dirname = dirname(fileURLToPath(import.meta.url));

// https://vitejs.dev/config/
export default defineConfig(async () => ({
  plugins: [svelte()],

  resolve: {
    alias: {
      $lib: resolve(__dirname, './src/lib'),
    },
  },

  // Prevent Vite from obscuring Rust compile errors.
  clearScreen: false,

  server: {
    port: 5173,
    // Fail if port is already in use (Tauri expects a fixed port).
    strictPort: true,
    watch: {
      // Don't watch the Rust source — cargo handles that.
      ignored: ['**/src-tauri/**'],
    },
  },

  // Use env variables that Tauri injects at build time.
  envPrefix: ['VITE_', 'TAURI_'],

  // Tests read stylesheets as they are: by default Vitest hands over empty ones, even with ?raw.
  test: { css: true },

  build: {
    // Tauri uses Chromium on macOS — target a modern baseline.
    target: ['es2021', 'chrome100', 'safari15'],
    // Don't minify in debug builds.
    minify: process.env.TAURI_DEBUG ? false : 'esbuild',
    sourcemap: !!process.env.TAURI_DEBUG,
    rollupOptions: {
      input: {
        main:     resolve(__dirname, 'index.html'),
        settings: resolve(__dirname, 'settings.html'),
      },
    },
  },
}));
