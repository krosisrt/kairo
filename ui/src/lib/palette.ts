/** Kairo color palette — 40 tint colors, grouped by hue family.
 *  Used for custom highlight rules, tag badges, future UI accents, etc.
 *  Each entry has a hex value and a short human-readable name.
 */
export interface PaletteColor {
  hex:  string;
  name: string;
}

// Grouped by hue family, 4 shades each in a fixed order:
//   vivid/base · medium · light/pastel · dark/deep
// The picker renders 8 swatches per row, so each row shows two families.
// The last row holds the muted neutrals (greys + earths) used for low-signal
// log levels like DEBUG and TRACE.
export const PALETTE: PaletteColor[] = [
  // ── Reds ──────────────────────────────────────
  { hex: '#FF3B30', name: 'Red'          },
  { hex: '#FF6B6B', name: 'Coral Red'    },
  { hex: '#FFB3B3', name: 'Blush'        },
  { hex: '#8B0000', name: 'Dark Red'     },
  // ── Oranges ───────────────────────────────────
  { hex: '#FF9500', name: 'Orange'       },
  { hex: '#FF6348', name: 'Tomato'       },
  { hex: '#FFD0A0', name: 'Peach'        },
  { hex: '#B05000', name: 'Burnt Orange' },
  // ── Yellows ───────────────────────────────────
  { hex: '#FFCC00', name: 'Yellow'       },
  { hex: '#F9CA24', name: 'Sunflower'    },
  { hex: '#FFF3A3', name: 'Cream'        },
  { hex: '#8A7200', name: 'Dark Gold'    },
  // ── Greens ────────────────────────────────────
  { hex: '#34C759', name: 'Green'        },
  { hex: '#7BED9F', name: 'Mint'         },
  { hex: '#C3F5D1', name: 'Pale Green'   },
  { hex: '#1A6B35', name: 'Forest'       },
  // ── Teals ─────────────────────────────────────
  { hex: '#00C7BE', name: 'Teal'         },
  { hex: '#55EFC4', name: 'Aquamarine'   },
  { hex: '#B2F0E8', name: 'Ice'          },
  { hex: '#006B65', name: 'Deep Teal'    },
  // ── Blues ─────────────────────────────────────
  { hex: '#007AFF', name: 'Blue'         },
  { hex: '#54A0FF', name: 'Sky Blue'     },
  { hex: '#B8D8FF', name: 'Pale Blue'    },
  { hex: '#003A80', name: 'Navy'         },
  // ── Purples ───────────────────────────────────
  { hex: '#5856D6', name: 'Indigo'       },
  { hex: '#A29BFE', name: 'Lavender'     },
  { hex: '#DAD7FF', name: 'Pale Violet'  },
  { hex: '#2C2880', name: 'Deep Indigo'  },
  // ── Pinks ─────────────────────────────────────
  { hex: '#FF2D55', name: 'Hot Pink'     },
  { hex: '#F06292', name: 'Pink'         },
  { hex: '#FFB8CC', name: 'Pale Pink'    },
  { hex: '#8B0032', name: 'Deep Rose'    },
  // ── Greys ─────────────────────────────────────
  { hex: '#8395A7', name: 'Gray'         },
  { hex: '#636E72', name: 'Slate'        },
  { hex: '#B2BEC3', name: 'Silver'       },
  { hex: '#2D3436', name: 'Charcoal'     },
  // ── Earths ────────────────────────────────────
  { hex: '#A0785A', name: 'Bronze'       },
  { hex: '#8D6E63', name: 'Taupe'        },
  { hex: '#D7CCC8', name: 'Sandstone'    },
  { hex: '#4E342E', name: 'Espresso'     },
];

/** Lookup a palette entry by hex (case-insensitive). */
export function paletteByHex(hex: string): PaletteColor | undefined {
  return PALETTE.find(c => c.hex.toLowerCase() === hex.toLowerCase());
}
