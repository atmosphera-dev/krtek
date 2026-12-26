import { WifiName } from './types';

const MAX_BYTES = 32;

// Control characters, line separators and text direction overrides.
const UNSAFE_CHARACTERS = /[\p{Cc}\u2028\u2029\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu;

export function wifiNameFromBytes(bytes: Uint8Array): WifiName | undefined {
  return bytes.length >= 1 && bytes.length <= MAX_BYTES
    ? Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')
    : undefined;
}

export function wifiNameFromHex(text: string): WifiName | undefined {
  const isName = /^([0-9a-fA-F]{2})+$/.test(text) && text.length <= 2 * MAX_BYTES;
  return isName ? text.toLowerCase() : undefined;
}

export function wifiNameBytes(name: WifiName): Uint8Array {
  return Uint8Array.from(name.match(/../g) ?? [], (byte) => parseInt(byte, 16));
}

/** The exact text the user typed, spaces included. */
export function wifiNameFromText(text: string): WifiName | undefined {
  return isWellFormed(text) ? wifiNameFromBytes(new TextEncoder().encode(text)) : undefined;
}

/**
 * What to show for a name: its text, or the hex bytes when it isn't text. Control and direction
 * characters are replaced, so that a network can't disguise itself or break a row.
 */
export function wifiNameText(name: WifiName): string {
  return (wifiNameExactText(name) ?? name).replace(UNSAFE_CHARACTERS, '\ufffd');
}

/** The text of a name if typing that text gives exactly the same name. */
export function wifiNameExactText(name: WifiName): string | undefined {
  try {
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(wifiNameBytes(name));
  } catch {
    return undefined;
  }
}

/** False for text with half a character in it, which can't be encoded. */
export function isWellFormed(text: string): boolean {
  return !/\p{Surrogate}/u.test(text);
}
