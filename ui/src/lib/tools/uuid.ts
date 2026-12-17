/** UUIDs: what one says about itself, and new ones (v4, v7). */
import { randomBytes, toHex } from './bytes';

export interface UuidInfo {
  version: number;
  variant: string;
  /** For v1, v6 and v7: when it was made (ms since the epoch). */
  time?: number;
  nil?: boolean;
  max?: boolean;
}

const RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** Gregorian epoch (1582-10-15) to Unix epoch, in 100-ns intervals. */
const GREGORIAN_OFFSET = 122192928000000000n;

export function parseUuid(s: string): UuidInfo | null {
  const t = s.trim().replace(/^\{(.*)\}$/, '$1').replace(/^urn:uuid:/i, '');
  if (!RE.test(t)) return null;
  const hex = t.replace(/-/g, '').toLowerCase();
  if (/^0+$/.test(hex)) return { version: 0, variant: 'nil', nil: true };
  if (/^f+$/.test(hex)) return { version: 15, variant: 'max', max: true };
  const version = parseInt(hex[12], 16);
  const v = parseInt(hex[16], 16);
  const variant = v < 8 ? 'NCS (reserved)' : v < 12 ? 'RFC 9562' : v < 14 ? 'Microsoft (reserved)' : 'future (reserved)';
  const info: UuidInfo = { version, variant };
  if (variant === 'RFC 9562') {
    if (version === 7) {
      info.time = parseInt(hex.slice(0, 12), 16);
    } else if (version === 1 || version === 6) {
      // v1: time_low (8) time_mid (4) ver+time_hi (4); v6 stores it high to low.
      const ts = version === 1
        ? BigInt('0x' + hex.slice(13, 16) + hex.slice(8, 12) + hex.slice(0, 8))
        : BigInt('0x' + hex.slice(0, 8) + hex.slice(8, 12) + hex.slice(13, 16));
      info.time = Number((ts - GREGORIAN_OFFSET) / 10000n);
    }
  }
  return info;
}

function format(b: Uint8Array): string {
  const h = toHex(b);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export function uuidV4(): string {
  const b = randomBytes(16);
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  return format(b);
}

/** v7: 48 bits of Unix milliseconds, then random bits. Sorts by creation time. */
export function uuidV7(now = Date.now()): string {
  const b = randomBytes(16);
  let ms = now;
  for (let i = 5; i >= 0; i--) {
    b[i] = ms % 256;
    ms = Math.floor(ms / 256);
  }
  b[6] = (b[6] & 0x0f) | 0x70;
  b[8] = (b[8] & 0x3f) | 0x80;
  return format(b);
}

export const UUID_PATTERN = /\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b/g;
