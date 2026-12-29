import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { LatestRequest, sendExpecting } from '../../src/main/latest-request';
import TunnelStateHandler from '../../src/main/tunnel-state';
import { TunnelState } from '../../src/shared/daemon-rpc-types';

describe('What the user wanted last', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const refuse = () => Promise.reject(new Error('on purpose'));
  const settle = async (result: Promise<void>) => {
    const outcome = result.then(
      () => 'done',
      () => 'failed',
    );
    await vi.runAllTimersAsync();
    return outcome;
  };

  it('should not report a failure that did not last', async () => {
    const send = vi
      .fn<() => Promise<void>>()
      .mockRejectedValueOnce(new Error())
      .mockResolvedValue();
    expect(await settle(new LatestRequest().send(send))).toBe('done');
    expect(send).toHaveBeenCalledTimes(2);
  });

  it('should report that it never worked', async () => {
    const send = vi.fn(refuse);
    expect(await settle(new LatestRequest().send(send))).toBe('failed');
    // At once, and after pauses of 0.5, 1, 2, 2, 2 and 2 seconds.
    expect(send).toHaveBeenCalledTimes(7);
  });

  it('should report a daemon that never answers', async () => {
    const send = vi.fn(() => new Promise<void>(() => {}));
    expect(await settle(new LatestRequest().send(send))).toBe('failed');
    expect(send).toHaveBeenCalledTimes(1);
  });

  it('should assume a state once for all attempts', async () => {
    const states: string[] = [];
    const update = ({ state }: TunnelState) => void states.push(state);
    const handler = new TunnelStateHandler({ handleTunnelStateUpdate: update });
    const requests = new LatestRequest();
    const send = vi.fn(refuse);
    const result = sendExpecting(requests, handler, 'connecting', send);
    result.catch(() => {});
    // Longer than an assumption lasts without an answer.
    await vi.advanceTimersByTimeAsync(9000);
    expect(states).toEqual(['connecting']);
    expect(await settle(result)).toBe('failed');
    expect(send).toHaveBeenCalledTimes(7);
    expect(states).toEqual(['connecting', 'disconnected']);
  });

  it('should go back to the last real state when a newer request fails, too', async () => {
    const handler = new TunnelStateHandler({ handleTunnelStateUpdate: () => {} });
    const requests = new LatestRequest();
    const connecting = sendExpecting(requests, handler, 'connecting', refuse);
    await vi.advanceTimersByTimeAsync(100);
    const disconnecting = sendExpecting(requests, handler, 'disconnecting', refuse);
    expect(await settle(disconnecting)).toBe('failed');
    expect(await settle(connecting)).toBe('done');
    expect(handler.tunnelState.state).toBe('disconnected');
  });

  it('should not connect any more after a logout', async () => {
    const handler = new TunnelStateHandler({ handleTunnelStateUpdate: () => {} });
    const send = vi.fn(refuse);
    let isLoggedIn = true;
    const isAllowed = () => isLoggedIn;
    const result = sendExpecting(new LatestRequest(), handler, 'connecting', send, isAllowed);
    await vi.advanceTimersByTimeAsync(100);
    isLoggedIn = false;
    expect(await settle(result)).toBe('done');
    expect(send).toHaveBeenCalledTimes(1);
    expect(handler.tunnelState.state).toBe('disconnected');
  });

  // Otherwise "connect" could come after a "disconnect" from the tray.
  it('should not send anything again after something newer', async () => {
    const requests = new LatestRequest();
    const connect = vi.fn(refuse);
    const disconnect = vi.fn(() => Promise.resolve());
    const connecting = requests.send(connect);
    await vi.advanceTimersByTimeAsync(100);
    await requests.send(disconnect);
    expect(await settle(connecting)).toBe('done');
    expect(connect).toHaveBeenCalledTimes(1);
    expect(disconnect).toHaveBeenCalledTimes(1);

    const again = requests.send(connect);
    await vi.advanceTimersByTimeAsync(100);
    requests.replace();
    expect(await settle(again)).toBe('done');
    expect(connect).toHaveBeenCalledTimes(2);
  });
});
