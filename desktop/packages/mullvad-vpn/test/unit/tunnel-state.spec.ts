import { describe, expect, it, vi } from 'vitest';

import TunnelStateHandler from '../../src/main/tunnel-state';
import { TunnelState } from '../../src/shared/daemon-rpc-types';

const connected: TunnelState = { state: 'connected' } as TunnelState;
const connecting: TunnelState = { state: 'connecting' } as TunnelState;
const disconnected: TunnelState = { state: 'disconnected' } as TunnelState;
const disconnecting: TunnelState = { state: 'disconnecting' } as TunnelState;
const error: TunnelState = { state: 'error' } as TunnelState;

describe('Tunnel state', () => {
  it('Should allow all updates', () => {
    const stateUpdateSpy = vi.fn();

    const handleTunnelStateUpdate = (tunnelState: TunnelState) => stateUpdateSpy(tunnelState.state);
    const tunnelStateHandler = new TunnelStateHandler({ handleTunnelStateUpdate });

    tunnelStateHandler.handleNewTunnelState(disconnecting);
    tunnelStateHandler.handleNewTunnelState(connecting);
    tunnelStateHandler.handleNewTunnelState(error);
    tunnelStateHandler.handleNewTunnelState(disconnected);
    tunnelStateHandler.handleNewTunnelState(connected);

    expect(stateUpdateSpy).toHaveBeenCalledTimes(5);
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(1, 'disconnecting');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(2, 'connecting');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(3, 'error');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(4, 'disconnected');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(5, 'connected');
    expect(tunnelStateHandler.tunnelState.state).toEqual('connected');
  });

  it('Should accept any real state while expecting a predicted state', () => {
    const stateUpdateSpy = vi.fn();
    const handleTunnelStateUpdate = (tunnelState: TunnelState) => stateUpdateSpy(tunnelState.state);
    const tunnelStateHandler = new TunnelStateHandler({ handleTunnelStateUpdate });

    tunnelStateHandler.handleNewTunnelState(error);
    tunnelStateHandler.expectNextTunnelState('disconnecting');
    tunnelStateHandler.handleNewTunnelState(disconnected);

    expect(stateUpdateSpy).toHaveBeenCalledTimes(3);
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(2, 'disconnecting');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(3, 'disconnected');
    expect(tunnelStateHandler.tunnelState.state).toEqual('disconnected');
  });

  it('Should take the predicted state back when the request fails', async () => {
    const stateUpdateSpy = vi.fn();
    const handleTunnelStateUpdate = (tunnelState: TunnelState) => stateUpdateSpy(tunnelState.state);
    const tunnelStateHandler = new TunnelStateHandler({ handleTunnelStateUpdate });
    const refuse = () => Promise.reject(new Error('on purpose'));

    tunnelStateHandler.handleNewTunnelState(disconnected);
    await expect(tunnelStateHandler.expectAfter('connecting', refuse)).rejects.toThrow();
    expect(stateUpdateSpy.mock.calls.flat()).toEqual([
      'disconnected',
      'connecting',
      'disconnected',
    ]);
    // So the next try is not taken for one that is under way.
    expect(tunnelStateHandler.allowConnect(true, true)).toBe(true);

    // A real state that came meanwhile stays.
    const refuseLate = () => {
      tunnelStateHandler.handleNewTunnelState(error);
      return refuse();
    };
    await expect(tunnelStateHandler.expectAfter('connecting', refuseLate)).rejects.toThrow();
    expect(tunnelStateHandler.tunnelState.state).toEqual('error');

    // And so does the one of a newer request.
    const refuseAfterNewer = () => {
      tunnelStateHandler.expectNextTunnelState('disconnecting');
      return refuse();
    };
    await expect(tunnelStateHandler.expectAfter('connecting', refuseAfterNewer)).rejects.toThrow();
    expect(tunnelStateHandler.tunnelState.state).toEqual('disconnecting');
    tunnelStateHandler.resetFallback();
  });

  it('Should time out and use last known state', () => {
    vi.useFakeTimers();
    const stateUpdateSpy = vi.fn();
    const handleTunnelStateUpdate = (tunnelState: TunnelState) => stateUpdateSpy(tunnelState.state);
    const tunnelStateHandler = new TunnelStateHandler({ handleTunnelStateUpdate });

    tunnelStateHandler.handleNewTunnelState(disconnected);
    tunnelStateHandler.expectNextTunnelState('connecting');

    expect(stateUpdateSpy).toHaveBeenCalledTimes(2);
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(1, 'disconnected');
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(2, 'connecting');
    expect(tunnelStateHandler.tunnelState.state).toEqual('connecting');

    vi.advanceTimersByTime(3000);

    expect(stateUpdateSpy).toHaveBeenCalledTimes(3);
    expect(stateUpdateSpy).toHaveBeenNthCalledWith(3, 'disconnected');
    expect(tunnelStateHandler.tunnelState.state).toEqual('disconnected');

    vi.useRealTimers();
  });
});
