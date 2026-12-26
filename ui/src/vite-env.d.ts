/// <reference types="svelte" />
/// <reference types="vite/client" />

// One Lucide icon's element list (lib/icons.ts and sessions/lib/Icon.svelte import single icons by path,
// so the main bundle does not take the whole set that sessions/lib/lucide.svelte.ts loads on demand).
declare module 'lucide/dist/esm/icons/*.mjs' {
  const node: [tag: string, attrs: Record<string, string | number>][];
  export default node;
}
