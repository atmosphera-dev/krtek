import { describe, expect, it, vi } from 'vitest';

import NotificationController from '../../src/main/notification-controller';
import { TunnelState } from '../../src/shared/daemon-rpc-types';
import { AuthFailedError, ErrorStateCause } from '../../src/shared/daemon-rpc-types';
import { FirewallPolicyErrorType } from '../../src/shared/daemon-rpc-types';
import {
  getLockdownModeText,
  UnsupportedVersionNotificationProvider,
  UpdateAvailableNotificationProvider,
} from '../../src/shared/notifications';
import { LocalNetworkStatus } from '../../src/shared/private-networks/types';

function createController(createNotification?: () => object) {
  class TestNotificationController extends NotificationController {
    // @ts-expect-error Way too many methods to mock.
    private createElectronNotification() {
      if (createNotification) {
        return createNotification();
      }
      return {
        show: () => {
          /* no-op */
        },
        close: () => {
          /* no-op */
        },
        on: () => {
          /* no-op */
        },
        removeAllListeners: () => {
          /* no-op */
        },
      };
    }
  }

  return new TestNotificationController({
    openApp: vi.fn(),
    openLink: vi.fn().mockReturnValue(Promise.resolve()),
    openRoute: vi.fn(),
    showNotificationIcon: vi.fn(),
  });
}

describe('Lockdown mode notice', () => {
  it('should only name what the user can do', () => {
    expect(getLockdownModeText(false)).toBe(
      'Turn on Mullvad, or turn off <a>Lockdown mode</a>, to unblock the internet.',
    );
    expect(getLockdownModeText(true)).toBe(
      'Turn off <a>Lockdown mode</a>, or log in and turn on Mullvad, to unblock the internet.',
    );
  });
});

describe('System notifications', () => {
  it('should evaluate unspupported version notification to show', () => {
    const controller1 = createController();
    const controller2 = createController();
    const notification = new UnsupportedVersionNotificationProvider({
      supported: false,
      consistent: true,
      suggestedIsBeta: false,
    });

    expect(notification.mayDisplay()).toBe(true);

    const systemNotification = notification.getSystemNotification();
    const result1 = controller1.notify(systemNotification, false, true);
    const result2 = controller2.notify(systemNotification, false, false);

    expect(result1).toBe(true);
    expect(result2).toBe(true);
  });

  it('should evaluate update available notification to show', () => {
    const controller1 = createController();
    const controller2 = createController();
    const notification = new UpdateAvailableNotificationProvider({
      suggestedUpgrade: {
        changelog: [],
        version: '2100.1',
      },
      suggestedIsBeta: false,
    });

    expect(notification.mayDisplay()).toBe(true);

    const systemNotification = notification.getSystemNotification();
    const result1 = controller1.notify(systemNotification, false, true);
    const result2 = controller2.notify(systemNotification, false, false);

    expect(result1).toBe(true);
    expect(result2).toBe(true);
  });

  it('should show unsupported version notification only once', () => {
    const controller = createController();
    const notification = new UnsupportedVersionNotificationProvider({
      supported: false,
      consistent: true,
      suggestedIsBeta: false,
    });

    const systemNotification = notification.getSystemNotification();
    const result1 = controller.notify(systemNotification, false, true);
    const result2 = controller.notify(systemNotification, false, true);

    expect(result1).toBe(true);
    expect(result2).toBe(false);
  });

  it('should not show notification when window is open', () => {
    const controller = createController();
    const notification = new UnsupportedVersionNotificationProvider({
      supported: false,
      consistent: true,
      suggestedIsBeta: false,
    });

    const systemNotification = notification.getSystemNotification();
    const result = controller.notify(systemNotification, true, true);

    expect(result).toBe(false);
  });

  it('should show an error once while the daemon goes on trying', () => {
    const controller = createController();
    const notify = (state: TunnelState) =>
      controller.notifyTunnelState(state, false, false, true, true);
    const error = (blockingError?: { type: FirewallPolicyErrorType.generic }): TunnelState => ({
      state: 'error',
      details: { cause: ErrorStateCause.setDnsError, blockingError },
    });
    const again: TunnelState[] = [
      { state: 'connecting' },
      { state: 'disconnecting', details: 'block' },
      error(),
    ];
    const close = vi.spyOn(controller, 'closeNotificationsInCategory');
    expect(notify(error())).toBe(true);
    expect(again.map(notify)).toEqual([false, false, false]);
    // A "disconnect" that the daemon didn't get. The error is still there, so its notification is too.
    expect(notify({ state: 'disconnecting', details: 'nothing' })).toBe(false);
    expect(notify(error())).toBe(false);
    expect(close).toHaveBeenCalledTimes(1);
    // Now nothing is blocked any more.
    expect(notify(error({ type: FirewallPolicyErrorType.generic }))).toBe(true);
    expect(notify({ state: 'disconnected', lockedDown: false })).toBe(true);
    expect(notify(error())).toBe(true);
    // As when the computer sleeps, which closes the notification.
    controller.forgetTunnelState();
    expect(notify(error())).toBe(true);
    // The same cause can need something else from the user.
    const refused = (authFailedError: AuthFailedError): TunnelState => ({
      state: 'error',
      details: { cause: ErrorStateCause.authFailed, authFailedError },
    });
    expect(notify(refused(AuthFailedError.tooManyConnections))).toBe(true);
    expect(notify(refused(AuthFailedError.tooManyConnections))).toBe(false);
    expect(notify(refused(AuthFailedError.expiredAccount))).toBe(true);
  });

  it('should only show one notification when two consecutive connected events arrive', () => {
    const controller = createController();

    const connectedState: TunnelState = {
      state: 'connected',
      details: {
        endpoint: {
          address: '1.2.3.4:1234',
          protocol: 'udp',
          quantumResistant: false,
          daita: false,
        },
      },
    };

    const result1 = controller.notifyTunnelState(connectedState, false, false, true, true);
    const result2 = controller.notifyTunnelState(connectedState, false, false, true, true);

    expect(result1).toBe(true); // first transition: notify
    expect(result2).toBe(false); // still connected: suppress
  });

  it('should only show one notification when two consecutive disconnected events arrive', () => {
    const controller = createController();

    const disconnectedState: TunnelState = { state: 'disconnected', lockedDown: false };

    const result1 = controller.notifyTunnelState(disconnectedState, false, false, true, true);
    const result2 = controller.notifyTunnelState(disconnectedState, false, false, true, true);

    expect(result1).toBe(true);
    expect(result2).toBe(false);
  });

  it('should notify again after reconnecting', () => {
    const controller = createController();

    const connectedState: TunnelState = {
      state: 'connected',
      details: {
        endpoint: {
          address: '1.2.3.4:1234',
          protocol: 'udp',
          quantumResistant: false,
          daita: false,
        },
      },
    };
    const connectingState: TunnelState = { state: 'connecting', featureIndicators: undefined };

    controller.notifyTunnelState(connectedState, false, false, true, true);
    controller.notifyTunnelState(connectingState, false, false, true, true); // leaves connected
    const result = controller.notifyTunnelState(connectedState, false, false, true, true);

    expect(result).toBe(true); // new connection: notify again
  });

  it('should notify once for each time that ranges are not protected', () => {
    const notification = {
      show: vi.fn(),
      close: vi.fn(),
      on: vi.fn(),
      removeAllListeners: vi.fn(),
    };
    const controller = createController(() => notification);
    const held: LocalNetworkStatus = {
      revision: 1,
      observerAvailable: true,
      forwarding: 'active',
      connectedWifi: { type: 'unknown', reason: 'not-on-wifi' },
      rules: [],
    };
    const unprotected: LocalNetworkStatus = { ...held, unprotected: 'interrupted' };
    const update = (status?: LocalNetworkStatus, isWindowVisible = false, isEnabled = true) =>
      controller.notifyRangesUnprotected(status, isWindowVisible, isEnabled);

    expect(update(undefined)).toBe(false);
    expect(update(held)).toBe(false);
    expect(update(unprotected)).toBe(true);
    // Other details change, and the service is gone for a while.
    expect(update({ ...unprotected, revision: 2 })).toBe(false);
    expect(update(undefined)).toBe(false);
    expect(update(unprotected)).toBe(false);
    expect(notification.show).toHaveBeenCalledTimes(1);
    expect(notification.close).not.toHaveBeenCalled();

    expect(update(held)).toBe(false);
    expect(notification.close).toHaveBeenCalledTimes(1);

    // It is a critical one, which the setting does not turn off.
    expect(update(unprotected, false, false)).toBe(true);
    update(held);
    // The window says it already.
    expect(update(unprotected, true)).toBe(false);
    expect(notification.show).toHaveBeenCalledTimes(2);
  });

  it('Tunnel state notifications should respect notification setting', () => {
    const controller = createController();

    const disconnectedState: TunnelState = { state: 'disconnected', lockedDown: false };
    const connectingState: TunnelState = { state: 'connecting', featureIndicators: undefined };
    const result1 = controller.notifyTunnelState(disconnectedState, false, false, true, true);
    const result2 = controller.notifyTunnelState(disconnectedState, false, false, false, true);
    const result3 = controller.notifyTunnelState(connectingState, false, false, true, true);
    const result4 = controller.notifyTunnelState(connectingState, false, false, false, true);

    expect(result1).toBe(true);
    expect(result2).toBe(false);
    expect(result3).toBe(true);
    expect(result4).toBe(false);

    const blockingErrorState: TunnelState = {
      state: 'error',
      details: {
        cause: ErrorStateCause.isOffline,
      },
    };
    const result5 = controller.notifyTunnelState(blockingErrorState, false, false, false, true);
    expect(result5).toBe(false);

    const nonBlockingErrorState: TunnelState = {
      state: 'error',
      details: {
        cause: ErrorStateCause.isOffline,
        blockingError: {
          type: FirewallPolicyErrorType.generic,
        },
      },
    };
    const result6 = controller.notifyTunnelState(nonBlockingErrorState, false, false, false, true);
    expect(result6).toBe(true);
  });
});
