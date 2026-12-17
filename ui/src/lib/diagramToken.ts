/**
 * Marks the diagram SVGs the app rendered itself, inside rendered markdown.
 *
 * A diagram's <style> styles that diagram and must survive sanitizing; a
 * <style> a document wrote itself (even inside its own <svg>) applies to the
 * whole window and must not. The sanitizer keeps a <style> only under an
 * element carrying this token, which is random per launch, so a document
 * cannot forge it. Kept apart from $lib/sanitize so marking costs no DOMPurify.
 */
const bytes = new Uint8Array(16);
crypto.getRandomValues(bytes);
export const DIAGRAM_TOKEN = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
export const DIAGRAM_TOKEN_ATTR = 'data-diagram-token';
