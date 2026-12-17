import { mount } from 'svelte';
import SettingsApp from './SettingsApp.svelte';
import '@krosis/theme-kit/interface.css';
import '@krosis/theme-kit/controls.css';
import '../app.css';
import { loadSettings } from '$lib/settings';
import { applyTheme } from '$lib/theme';

// Same pre-paint theme application as the main window (see main.ts).
const s0 = loadSettings();
applyTheme(s0);

mount(SettingsApp, { target: document.getElementById('settings-root')! });
