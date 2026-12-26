import '@krosis/theme-kit/interface.css';
import '@krosis/theme-kit/controls.css';
import './app.css';
import App from './App.svelte';
import { mount } from 'svelte';
import { loadSettings } from '$lib/settings';
import { applyTheme } from '$lib/theme';
import { repairPresses } from '@krosis/theme-kit';

// Set <html data-theme> before the first paint: the stylesheet's :root defaults
// are the light palette, so without this a dark-theme user sees a light flash.
const s0 = loadSettings();
applyTheme(s0);

// The first press after a native menu, which WebKit on macOS sends without its pointerdown.
repairPresses(window);

const app = mount(App, { target: document.getElementById('app')! });

// UI screenshot runs only (ci/ui-shots): a build made with VITE_UI_SHOTS=1 hands
// the WebDriver script the layout store and collects uncaught errors. In any
// other build the condition is a compile-time `undefined` and this is dropped.
if (import.meta.env.VITE_UI_SHOTS) {
  const w = window as unknown as Record<string, unknown>;
  const errors: string[] = [];
  w.__shotErrors = errors;
  window.addEventListener('error', (e) => errors.push(String(e.message)));
  window.addEventListener('unhandledrejection', (e) => errors.push(String(e.reason)));
  void Promise.all([import('$lib/layout.svelte'), import('$lib/sidebarFold'), import('$sessions/bridge.svelte'), import('$sessions/tabs.svelte')]).then(
    ([{ layout }, { allEntries }, { sessions }, { tabs }]) => {
      // The menus are native: a script can't click "Collapse All" in them.
      w.__shots = { layout, allEntries, sessions, tabs };
    },
  );
}

export default app;
