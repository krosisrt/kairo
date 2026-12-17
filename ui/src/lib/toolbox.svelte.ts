/**
 * What the toolbox needs from the window around the editor: opening the
 * compare view, changing a setting, and a selection kept for Compare.
 * Set by App; read by the Toolbox component in each editor panel.
 */
import type { CompareSource } from './compare';
import type { AppSettings } from './settings';
import { DEFAULT_PASSPHRASE, DEFAULT_PASSWORD, type NowFormat, type PassphraseOptions, type PasswordOptions, type TokenFormat } from './tools/generate';

export interface KeptSelection {
  label: string;
  text: string;
}

class ToolHost {
  /** Open the compare view on two texts. */
  compare: ((a: CompareSource, b: CompareSource) => void) | null = null;
  /** Change settings from the main window (value hints, pinned tools). */
  updateSettings: ((patch: Partial<AppSettings>) => void) | null = null;
  /** The first side of Compare Selection, while the second is being chosen. */
  kept = $state<KeptSelection | null>(null);
}

export const toolHost = new ToolHost();

// ── Generator options, remembered per tool (a convenience: losing them costs nothing) ──

export type GeneratorTab = 'password' | 'passphrase' | 'token' | 'uuid' | 'now';

export interface GeneratorPrefs {
  tab: GeneratorTab;
  password: PasswordOptions;
  passphrase: PassphraseOptions;
  token: { bytes: number; format: TokenFormat };
  uuid: { version: 4 | 7; upper: boolean };
  now: { format: NowFormat };
}

const PREFS_KEY = 'kairo-toolbox-generator';

export const DEFAULT_GENERATOR: GeneratorPrefs = {
  tab: 'password',
  password: DEFAULT_PASSWORD,
  passphrase: DEFAULT_PASSPHRASE,
  token: { bytes: 32, format: 'hex' },
  uuid: { version: 4, upper: false },
  now: { format: 'isoUtc' },
};

export function loadGeneratorPrefs(): GeneratorPrefs {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) {
      const p = JSON.parse(raw) as Partial<GeneratorPrefs>;
      return {
        tab: p.tab ?? DEFAULT_GENERATOR.tab,
        password: { ...DEFAULT_GENERATOR.password, ...p.password },
        passphrase: { ...DEFAULT_GENERATOR.passphrase, ...p.passphrase },
        token: { ...DEFAULT_GENERATOR.token, ...p.token },
        uuid: { ...DEFAULT_GENERATOR.uuid, ...p.uuid },
        now: { ...DEFAULT_GENERATOR.now, ...p.now },
      };
    }
  } catch {
    // fall through to the defaults
  }
  return structuredClone(DEFAULT_GENERATOR);
}

export function saveGeneratorPrefs(p: GeneratorPrefs): void {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(p));
  } catch {
    // not kept: no harm
  }
}
