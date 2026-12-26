import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

export default {
  // Preprocess — enables TypeScript in <script lang="ts">
  preprocess: vitePreprocess(),
  // Svelte 5.63 calls class:, use: and {@const} outdated. They still work and are not rewritten
  // now; 150 such lines would hide a warning that matters.
  onwarn: (warning, handle) => {
    if (!warning.code.endsWith('_deprecated')) handle(warning);
  },
};
