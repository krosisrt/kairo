/** What the Help button of each page of Settings opens. By the page's id (settings/SettingsApp.svelte). */
export const SETTINGS_TOPICS: Record<string, string> = {
  general: 'settings.overview',
  appearance: 'settings.appearance',
  files: 'settings.file-types',
  labels: 'window.labels',
  highlights: 'logs.highlighting',
  tools: 'tools.overview',
  shortcuts: 'settings.shortcuts',
  terminal: 'terminals.look',
  connections: 'hosts.ssh-config',
  macros: 'macros.overview',
  secrets: 'macros.secrets',
  about: 'guide.index',
};
