import '../react-environment';

import { act, createElement } from 'react';
import { createRoot, Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { useLeaveSaved } from '../../../src/renderer/lib/krtek/editor/use-leave-saved';
import { leaveGuard } from '../../../src/renderer/lib/krtek/leave-guard';
import { createContainer } from '../react-environment';

describe('Leaving a page after saving', () => {
  let root: Root;
  let leaveSaved: ReturnType<typeof useLeaveSaved>;

  const Page = () => {
    leaveSaved = useLeaveSaved();
    return null;
  };

  beforeEach(() => {
    root = createRoot(createContainer());
    act(() => root.render(createElement(Page)));
  });

  afterEach(() => {
    act(() => root.unmount());
    leaveGuard.release();
  });

  it('should leave without asking', () => {
    const ask = vi.fn();
    const leave = vi.fn();
    leaveGuard.protect(ask);

    leaveSaved(leave);
    expect(leave).toHaveBeenCalledOnce();

    leaveGuard.leave(leave);
    expect(leave).toHaveBeenCalledTimes(2);
    expect(ask).not.toHaveBeenCalled();
  });

  it('should not touch another page after this one was closed', () => {
    act(() => root.render(null));
    const ask = vi.fn();
    const leave = vi.fn();
    leaveGuard.protect(ask);

    leaveSaved(leave);
    expect(leave).not.toHaveBeenCalled();

    // The other page still asks.
    leaveGuard.leave(leave);
    expect(ask).toHaveBeenCalledOnce();
    expect(leave).not.toHaveBeenCalled();
  });
});
