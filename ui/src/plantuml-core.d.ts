// Ambient types for @plantuml/core (the package ships no type declarations).
declare module '@plantuml/core/plantuml.js' {
  export function renderToString(
    lines: string[],
    onSuccess: (svg: string) => void,
    onError: (message: string) => void,
  ): void;
  export function render(lines: string[], targetId: string, opts?: { dark?: boolean }): void;
}

declare module '@plantuml/core/viz-global.js?url' {
  const url: string;
  export default url;
}
