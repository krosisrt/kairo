import '@krosis/theme-kit/interface.css';
import '@krosis/theme-kit/controls.css';
import '../src/sessions/app.css';
import { mount } from 'svelte';
import Bench from './Bench.svelte';

mount(Bench, { target: document.getElementById('app')! });
