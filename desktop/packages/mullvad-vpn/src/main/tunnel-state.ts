import { connectEnabled, disconnectEnabled, reconnectEnabled } from '../shared/connect-helper';
import { ILocation, TunnelState } from '../shared/daemon-rpc-types';
import { Scheduler } from '../shared/scheduler';

export interface TunnelStateProvider {
  getTunnelState(): TunnelState;
}

export interface TunnelStateHandlerDelegate {
  handleTunnelStateUpdate(tunnelState: TunnelState): void;
}

export default class TunnelStateHandler {
  // The current tunnel state
  private tunnelStateValue: TunnelState = { state: 'disconnected', lockedDown: false };
  // When pressing connect/disconnect/reconnect the app assumes what the next state will be before
  // it get's the new state from the daemon. The latest state from the daemon is saved as fallback
  // if the assumed state isn't reached.
  private tunnelStateFallback?: TunnelState;
  // Tells the latest assumption from earlier ones.
  private expectation = 0;
  // Scheduler for discarding the assumed next state.
  private tunnelStateFallbackScheduler = new Scheduler();

  private lastKnownDisconnectedLocation: Partial<ILocation> | undefined;

  public constructor(private delegate: TunnelStateHandlerDelegate) {}

  public get tunnelState() {
    return this.tunnelStateValue;
  }

  public resetFallback() {
    this.tunnelStateFallbackScheduler.cancel();
    this.tunnelStateFallback = undefined;
  }

  // This function sets a new tunnel state as an assumed next state and saves the current state as
  // fallback. The fallback is used if the assumed next state isn't reached.
  // The timeout is needed to move out of the "predicted" state in case an actual state is never
  // emitted.
  public expectNextTunnelState(state: 'connecting' | 'disconnecting') {
    this.assume(state);
    this.scheduleFallback();
  }

  /**
   * The same for a request. The state is assumed for as long as that takes, and its failure takes it
   * back at once.
   */
  public async expectAfter(
    state: 'connecting' | 'disconnecting',
    request: () => Promise<void>,
  ): Promise<void> {
    this.assume(state);
    const { expectation } = this;
    try {
      await request();
      if (this.tunnelStateFallback && expectation === this.expectation) {
        this.scheduleFallback();
      }
    } catch (error) {
      const before = this.tunnelStateFallback;
      if (before && expectation === this.expectation) {
        this.resetFallback();
        this.setTunnelState(before);
      }
      throw error;
    }
  }

  public handleNewTunnelState(newState: TunnelState) {
    // Remove fallback state since we know the real state now
    if (this.tunnelStateFallback) {
      this.tunnelStateFallbackScheduler.cancel();
      this.tunnelStateFallback = undefined;
    }

    if (newState.state === 'disconnecting' && newState.details === 'reconnect') {
      // The reconnecting state should appear the same as the connecting state.
      this.setTunnelState({ state: 'connecting', featureIndicators: undefined });
    } else {
      if (newState.state === 'disconnected' && newState.location !== undefined) {
        this.lastKnownDisconnectedLocation = newState.location;
      }

      if (
        newState.state === 'disconnecting' ||
        (newState.state === 'disconnected' && newState.location === undefined)
      ) {
        newState.location = this.lastKnownDisconnectedLocation;
      }

      this.setTunnelState(newState);
    }
  }

  public allowConnect(connectToDaemon: boolean, isLoggedIn: boolean) {
    return connectEnabled(connectToDaemon, isLoggedIn, this.tunnelState.state);
  }

  public allowReconnect(connectToDaemon: boolean, isLoggedIn: boolean) {
    return reconnectEnabled(connectToDaemon, isLoggedIn, this.tunnelState.state);
  }

  public allowDisconnect(connectToDaemon: boolean) {
    return disconnectEnabled(connectToDaemon, this.tunnelState.state);
  }

  private assume(state: 'connecting' | 'disconnecting') {
    this.expectation += 1;
    this.tunnelStateFallbackScheduler.cancel();
    // If something was assumed already, the last real state is still the one to go back to.
    this.tunnelStateFallback ??= this.tunnelState;

    this.setTunnelState(
      state === 'disconnecting'
        ? { state, details: 'nothing' as const, location: this.lastKnownDisconnectedLocation }
        : { state, featureIndicators: undefined },
    );
  }

  private scheduleFallback() {
    this.tunnelStateFallbackScheduler.schedule(() => {
      if (this.tunnelStateFallback) {
        this.setTunnelState(this.tunnelStateFallback);
        this.tunnelStateFallback = undefined;
      }
    }, 3000);
  }

  private setTunnelState(newState: TunnelState) {
    this.tunnelStateValue = newState;
    this.delegate.handleTunnelStateUpdate(newState);
  }
}
