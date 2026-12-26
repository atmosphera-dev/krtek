import { describe, expect, it, vi } from 'vitest';

import { parseWindowState } from '../../src/main/window-state';
import {
  defaultWindowSize,
  fitWindowBounds,
  fitWindowSize,
  minWindowSize,
  reactionToChange,
} from '../../src/shared/window-size';

vi.mock('electron', () => ({ app: { getPath: () => '' } }));

const workArea = { x: 100, y: 50, width: 1200, height: 800 };

describe('Window size', () => {
  it('should open at 800 x 640 and never be smaller than 640 x 480', () => {
    expect(defaultWindowSize).toEqual({ width: 800, height: 640 });
    expect(minWindowSize).toEqual({ width: 640, height: 480 });
  });

  it('should keep a size that fits', () => {
    expect(fitWindowSize({ width: 900, height: 700 }, workArea)).toEqual({
      width: 900,
      height: 700,
    });
  });

  it('should shrink to the screen but not below the smallest window', () => {
    expect(fitWindowSize({ width: 2000, height: 1500 }, workArea)).toEqual({
      width: 1200,
      height: 800,
    });
    expect(fitWindowSize(defaultWindowSize, { width: 600, height: 400 })).toEqual(minWindowSize);
  });

  it('should bring a window back onto the screen', () => {
    const size = { width: 800, height: 640 };

    expect(fitWindowBounds({ x: 300, y: 100, ...size }, workArea)).toEqual({
      x: 300,
      y: 100,
      ...size,
    });
    expect(fitWindowBounds({ x: 5000, y: 5000, ...size }, workArea)).toEqual({
      x: 500,
      y: 210,
      ...size,
    });
    expect(fitWindowBounds({ x: -400, y: 0, ...size }, workArea)).toEqual({
      x: 100,
      y: 50,
      ...size,
    });
  });
});

describe('Window state', () => {
  it('should only save what the user changes', () => {
    // The system places a window before it is shown, and decides about its title bar.
    expect(reactionToChange(false, false)).toBe('ignore');
    expect(reactionToChange(false, true)).toBe('ignore');
    expect(reactionToChange(true, true)).toBe('restore');
    expect(reactionToChange(true, false)).toBe('save');
  });

  it('should read back what was saved', () => {
    const state = { width: 900, height: 700, position: { x: 10, y: -20 } };
    expect(parseWindowState(JSON.stringify(state))).toEqual(state);
  });

  it('should use the default size for anything that is not a size', () => {
    for (const contents of ['', '{', 'null', '[]', '{}', '{"width":"900","height":700}']) {
      expect(parseWindowState(contents), contents).toEqual(defaultWindowSize);
    }
  });

  it('should ignore a position that is not usable', () => {
    expect(parseWindowState('{"width":900,"height":700,"position":{"x":1.5,"y":2}}')).toEqual({
      width: 900,
      height: 700,
    });
  });

  it('should not go below the smallest window', () => {
    expect(parseWindowState('{"width":320,"height":568}')).toEqual({ width: 640, height: 568 });
  });
});
