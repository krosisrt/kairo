/** A host's settings in words, as its details name them: for a sentence that lists them. */
export const WORDS: Record<string, string> = {
  theme: 'terminal colours', terminal: 'terminal colours', font: 'font', font_size: 'font size', tab_color: 'tab colour',
  highlight_sets: 'rule sets', triggers: 'highlight triggers', log: 'logging', confirm_paste: 'the question before a multi-line paste',
  reconnect: 'reconnecting', keepalive: 'keep-alive', startup: 'startup commands', notices: 'notices', notice_after_s: 'when a notice comes',
  notice_quiet_s: 'when a tab counts as quiet', prompt: 'prompt pattern', macros: 'macros', ssh_options: 'ssh options', tags: 'tags',
  prompts: 'login questions', run_without_asking: 'the question before another app runs text', folder_setup: 'the Files panel’s offer',
  terminal_tint: 'folder tint', warn: 'warning in the title bar',
  icon: 'icon', icon_color: 'icon colour', text_color: 'name colour', title: 'name in the list',
};

/** Each once, in order; one without words by its key. */
export const settingWords = (keys: readonly string[]): string[] => [...new Set(keys.map((k) => WORDS[k] ?? k.replaceAll('_', ' ')))];
