import { describe, expect, it } from 'vitest';

import { hasBackButton, isBackKey } from '../../src/renderer/features/shell/utils';
import { RoutePath } from '../../src/shared/routes';

const key = {
  key: 'Escape',
  modifier: false,
  isComposing: false,
  defaultPrevented: false,
  dialogOpen: false,
};

describe('Shell navigation', () => {
  it('should have a back button everywhere but on the first screens', () => {
    for (const route of Object.values(RoutePath)) {
      const first = route === RoutePath.main || route === RoutePath.launch;
      expect(hasBackButton(route), route).toBe(!first);
    }
  });

  it('should go back with Escape', () => {
    expect(isBackKey(key)).toBe(true);
  });

  it('should leave Escape to dialogs, input methods and fields that use it', () => {
    expect(isBackKey({ ...key, dialogOpen: true })).toBe(false);
    expect(isBackKey({ ...key, isComposing: true })).toBe(false);
    expect(isBackKey({ ...key, defaultPrevented: true })).toBe(false);
  });

  it('should go back with the shortcuts that exist already', () => {
    expect(isBackKey({ ...key, key: 'ArrowLeft', modifier: true })).toBe(true);
    expect(isBackKey({ ...key, key: '[', modifier: true })).toBe(true);
    expect(isBackKey({ ...key, key: 'ArrowLeft' })).toBe(false);
    expect(isBackKey({ ...key, key: 'a', modifier: true })).toBe(false);
  });
});
