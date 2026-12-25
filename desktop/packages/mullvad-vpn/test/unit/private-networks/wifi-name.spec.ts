import { describe, expect, it } from 'vitest';

import {
  isWellFormed,
  wifiNameBytes,
  wifiNameExactText,
  wifiNameFromBytes,
  wifiNameFromHex,
  wifiNameFromText,
  wifiNameText,
} from '../../../src/shared/private-networks/wifi-name';

describe('Wi-Fi names', () => {
  it('should keep the exact bytes', () => {
    const name = wifiNameFromBytes(Uint8Array.of(0, 255, 65, 32))!;
    expect(name).toBe('00ff4120');
    expect([...wifiNameBytes(name)]).toEqual([0, 255, 65, 32]);
    expect(wifiNameFromHex('00FF4120')).toBe(name);
  });

  it('should reject names that are too short or too long', () => {
    expect(wifiNameFromBytes(new Uint8Array(0))).toBeUndefined();
    expect(wifiNameFromBytes(new Uint8Array(33))).toBeUndefined();
    expect(wifiNameFromBytes(new Uint8Array(32))).toHaveLength(64);
    expect(wifiNameFromText('')).toBeUndefined();
    expect(wifiNameFromText('船'.repeat(11))).toBeUndefined();
    for (const hex of ['', 'f', 'xyz', '4g', '00'.repeat(33)]) {
      expect(wifiNameFromHex(hex), hex).toBeUndefined();
    }
  });

  it('should show text as text and anything else as hex', () => {
    expect(wifiNameText(wifiNameFromText('Ł船 ')!)).toBe('Ł船 ');
    expect(wifiNameFromText('Ł船 ')).not.toBe(wifiNameFromText('Ł船'));
    expect(wifiNameText('00ff4120')).toBe('00ff4120');
    expect(wifiNameExactText('00ff4120')).toBeUndefined();
    expect(wifiNameText(wifiNameFromText('👨‍👩‍👧')!)).toBe('👨‍👩‍👧');
  });

  it('should show a name that could mislead without its control characters', () => {
    const name = wifiNameFromText('a\n\u202eb\u0000')!;
    expect(wifiNameText(name)).toBe('a\ufffd\ufffdb\ufffd');
    expect(wifiNameExactText(name)).toBe('a\n\u202eb\u0000');
    // A byte order mark is part of the name.
    expect(wifiNameExactText('efbbbf41')).toBe('\ufeffA');
  });

  it('should not accept half a character', () => {
    expect(isWellFormed('a\ud800')).toBe(false);
    expect(isWellFormed('😀')).toBe(true);
    expect(wifiNameFromText('\ud800')).toBeUndefined();
  });
});
