/** How each kind of code symbol is shown: a glyph, its colour, a name. */
import type { SymbolKind } from './tauri';

export interface KindStyle {
  glyph: string;
  /** A `--hl-*` palette variable, so kinds follow the syntax colours. */
  color: string;
  label: string;
}

const TYPE = 'var(--hl-type)';
const CALL = 'var(--hl-title)';
const VALUE = 'var(--hl-variable)';
const MODULE = 'var(--hl-keyword)';

export const KIND_STYLES: Record<SymbolKind, KindStyle> = {
  function:  { glyph: 'ƒ', color: CALL, label: 'function' },
  method:    { glyph: 'm', color: CALL, label: 'method' },
  class:     { glyph: 'C', color: TYPE, label: 'class' },
  dataclass: { glyph: 'D', color: TYPE, label: 'dataclass' },
  struct:    { glyph: 'S', color: TYPE, label: 'struct' },
  enum:      { glyph: 'E', color: TYPE, label: 'enum' },
  interface: { glyph: 'I', color: TYPE, label: 'interface' },
  type:      { glyph: 'T', color: TYPE, label: 'type' },
  impl:      { glyph: '{}', color: TYPE, label: 'impl' },
  module:    { glyph: 'M', color: MODULE, label: 'module' },
  macro:     { glyph: '#', color: MODULE, label: 'macro' },
  constant:  { glyph: 'K', color: 'var(--hl-number)', label: 'constant' },
  variable:  { glyph: 'v', color: VALUE, label: 'variable' },
  property:  { glyph: 'p', color: VALUE, label: 'property' },
};
