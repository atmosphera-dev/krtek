import { describe, expect, it, vi } from 'vitest';

import { makeChange } from '../../../src/renderer/features/private-networks/utils/make-change';
import {
  prepareRanges,
  prepareTunnelDeletion,
  prepareTunnelSwitch,
} from '../../../src/renderer/features/private-networks/utils/prepared-change';
import { createRow } from '../../../src/renderer/features/private-networks/utils/rows';
import {
  DeleteTunnelError,
  DeleteTunnelResult,
  LocalNetworkAccess,
  NewestPolicy,
  PolicyChangeError,
  PolicyChangeResult,
  WireGuardTunnel,
} from '../../../src/shared/private-networks/types';
import { localNetworkAccess, localRule, wireGuardTunnel } from './fixtures';

const success = { type: 'success', value: undefined } as const;
const error = <E>(error: E) => ({ type: 'error', error }) as const;
const failed = { type: 'error', error: 'failed', away: false };

/** Settings that others change too, compared as a whole like the daemon does. */
class TestDaemon {
  public saves: LocalNetworkAccess[] = [];
  public reads = 0;
  /** What happens instead of saving, one for each save. */
  public trouble: Array<(policy: LocalNetworkAccess) => PolicyChangeError | void> = [];
  public reconnected = false;
  public isAway = false;
  private revision = 0;

  public constructor(public policy: LocalNetworkAccess) {}

  /** A change from somewhere else. */
  public change(change: Partial<LocalNetworkAccess>) {
    this.revision += 1;
    this.policy = { ...this.policy, ...change, snapshot: `${this.revision}` };
  }

  public changeTunnel(change: Partial<WireGuardTunnel>) {
    this.change({ tunnels: [{ ...this.policy.tunnels[0], ...change }] });
  }

  public save = (policy: LocalNetworkAccess): Promise<PolicyChangeResult> => {
    this.saves.push(policy);
    const problem = this.trouble.shift()?.(policy);
    if (problem) {
      return Promise.resolve(error(problem));
    } else if (policy.snapshot !== this.policy.snapshot) {
      return Promise.resolve(error('conflict'));
    }
    this.change(policy);
    return Promise.resolve(success);
  };

  public readPolicy = (): Promise<NewestPolicy> => {
    this.reads += 1;
    return Promise.resolve(
      this.isAway ? { reconnected: false } : { policy: this.policy, reconnected: this.reconnected },
    );
  };
}

const tunnel = wireGuardTunnel();
const shown = localNetworkAccess({ tunnels: [tunnel] });
const turnOff = (policy: LocalNetworkAccess) =>
  prepareTunnelSwitch(policy, tunnel, { enabled: false });
const editRanges = (policy: LocalNetworkAccess) =>
  prepareRanges(policy, tunnel, [createRow('10.9.0.0/16')]);

const make = (daemon: TestDaemon, prepare = turnOff) =>
  makeChange(shown, prepare, daemon.save, daemon.readPolicy);

describe('A change that meets another one', () => {
  it('should be saved once when nothing else happens', async () => {
    const daemon = new TestDaemon(shown);
    expect(await make(daemon)).toEqual({ type: 'success' });
    expect(daemon.policy.tunnels[0].enabled).toBe(false);
    expect([daemon.saves.length, daemon.reads]).toEqual([1, 0]);
  });

  it('should be made again in the newest settings and keep the other change', async () => {
    const daemon = new TestDaemon(shown);
    daemon.change({ rules: [localRule()], tunnels: [{ ...tunnel, routeThroughMullvad: true }] });
    expect(await make(daemon)).toEqual({ type: 'success' });
    expect(daemon.policy).toMatchObject({
      rules: [localRule()],
      tunnels: [{ enabled: false, routeThroughMullvad: true }],
    });
    expect(daemon.saves).toHaveLength(2);
  });

  it('should be repeated up to three times', async () => {
    const meddle = (daemon: TestDaemon) => () => daemon.change({ enabled: !daemon.policy.enabled });
    const patient = new TestDaemon(shown);
    patient.trouble = Array(3).fill(meddle(patient));
    expect(await make(patient)).toEqual({ type: 'success' });
    expect(patient.saves).toHaveLength(4);

    const busy = new TestDaemon(shown);
    busy.trouble = Array(10).fill(meddle(busy));
    // Nobody changed the switch, so this is not a conflict for the user.
    expect(await make(busy)).toEqual(failed);
    expect(busy.saves).toHaveLength(4);
  });

  it('should name a conflict that only the last of them brings', async () => {
    const daemon = new TestDaemon(shown);
    const meddle = () => daemon.change({ enabled: !daemon.policy.enabled });
    const collide = () => daemon.changeTunnel({ routedPrefixes: ['10.7.0.0/16'] });
    daemon.trouble = [meddle, meddle, meddle, collide];
    expect(await make(daemon, editRanges)).toEqual({
      type: 'problem',
      problem: 'conflict',
      policy: daemon.policy,
    });
    expect(daemon.saves).toHaveLength(4);
  });

  it('should stop when the same thing was changed, and name the settings', async () => {
    const daemon = new TestDaemon(shown);
    daemon.changeTunnel({ routedPrefixes: ['10.7.0.0/16'] });
    expect(await make(daemon, editRanges)).toEqual({
      type: 'problem',
      problem: 'conflict',
      policy: daemon.policy,
    });
    expect(daemon.policy.tunnels[0].routedPrefixes).toEqual(['10.7.0.0/16']);
  });

  it('should keep the message of two changes that are not allowed together', async () => {
    const daemon = new TestDaemon(shown);
    daemon.change({ rules: [localRule({ cidrs: ['10.9.0.0/16'] })] });
    expect(await make(daemon, editRanges)).toMatchObject({
      type: 'problem',
      problem: 'range-is-local',
    });
    expect(daemon.saves).toHaveLength(1);
  });

  it('should succeed when somebody else did the same', async () => {
    const daemon = new TestDaemon(shown);
    daemon.changeTunnel({ enabled: false });
    expect(await make(daemon)).toEqual({ type: 'success' });
    expect(daemon.saves).toHaveLength(1);
  });
});

describe('A change that the daemon refuses', () => {
  it('should not be repeated', async () => {
    for (const reason of ['invalid', 'unsupported'] as const) {
      const daemon = new TestDaemon(shown);
      daemon.trouble = [() => reason];
      expect(await make(daemon)).toEqual({ type: 'error', error: reason, away: false });
      expect([daemon.saves.length, daemon.reads]).toEqual([1, 0]);
    }
  });

  it('should not be repeated when it could not be stored', async () => {
    const daemon = new TestDaemon(shown);
    daemon.trouble = [() => 'failed'];
    expect(await make(daemon)).toEqual(failed);
    expect(daemon.saves).toHaveLength(1);
  });

  it('should not go on with settings that can not be read', async () => {
    const daemon = new TestDaemon(shown);
    daemon.trouble = [() => 'conflict'];
    const readPolicy = () => Promise.resolve({ policy: 'unreadable', reconnected: true } as const);
    expect(await makeChange(shown, turnOff, daemon.save, readPolicy)).toEqual(failed);
    expect(daemon.saves).toHaveLength(1);
  });
});

describe('A change while the daemon goes away', () => {
  const lose = () => 'failed' as const;

  it('should have worked when it is in the settings afterwards', async () => {
    const daemon = new TestDaemon(shown);
    daemon.reconnected = true;
    daemon.trouble = [
      (policy) => {
        daemon.change(policy);
        return 'failed';
      },
    ];
    expect(await make(daemon, editRanges)).toEqual({ type: 'success' });
    expect(daemon.saves).toHaveLength(1);
  });

  it('should be made again once when it is not', async () => {
    const daemon = new TestDaemon(shown);
    daemon.reconnected = true;
    daemon.trouble = [lose];
    expect(await make(daemon)).toEqual({ type: 'success' });
    expect(daemon.policy.tunnels[0].enabled).toBe(false);
    expect(daemon.saves).toHaveLength(2);

    const unlucky = new TestDaemon(shown);
    unlucky.reconnected = true;
    unlucky.trouble = Array(10).fill(lose);
    expect(await make(unlucky)).toEqual(failed);
    expect(unlucky.saves).toHaveLength(2);
  });

  it('should ask for the settings with the connection that it was sent over', async () => {
    const readPolicy = vi.fn(() => Promise.resolve({ reconnected: false }));
    const save = () => Promise.resolve({ ...error('failed' as const), connection: 7 });
    await makeChange(shown, turnOff, save, readPolicy);
    expect(readPolicy).toHaveBeenCalledWith({ connection: 7 });
  });

  it('should fail when it stays away', async () => {
    const daemon = new TestDaemon(shown);
    daemon.isAway = true;
    daemon.trouble = [lose];
    expect(await make(daemon)).toEqual({ type: 'error', error: 'failed', away: true });
    expect(daemon.saves).toHaveLength(1);
  });
});

describe('Deleting the tunnel', () => {
  const remove = (daemon: TestDaemon, trouble: Array<DeleteTunnelError | undefined> = []) => {
    const deleteTunnel = ({ snapshot }: LocalNetworkAccess): Promise<DeleteTunnelResult> => {
      const problem = trouble.shift();
      return problem
        ? Promise.resolve(error(problem))
        : (daemon.save({ ...daemon.policy, snapshot, tunnels: [] }) as Promise<DeleteTunnelResult>);
    };
    return makeChange(
      shown,
      (policy) => prepareTunnelDeletion(policy, tunnel),
      deleteTunnel,
      daemon.readPolicy,
    );
  };

  it('should not be stopped by another change of it', async () => {
    const daemon = new TestDaemon(shown);
    daemon.changeTunnel({ enabled: false, routedPrefixes: ['10.7.0.0/16'] });
    expect(await remove(daemon)).toEqual({ type: 'success' });
    expect(daemon.policy.tunnels).toEqual([]);
  });

  it('should leave another tunnel alone, also one with the same ID', async () => {
    const others = [
      { ...tunnel, id: '00000000-0000-0000-0000-000000000009' },
      { ...tunnel, importId: 'second-import' },
    ];
    for (const other of others) {
      const daemon = new TestDaemon(shown);
      daemon.change({ tunnels: [other] });
      expect(await remove(daemon)).toMatchObject({ type: 'problem', problem: 'conflict' });
      expect(daemon.policy.tunnels).toEqual([other]);
    }
  });

  it('should have worked when only the keys are left', async () => {
    const daemon = new TestDaemon(shown);
    daemon.change({ tunnels: [] });
    expect(await remove(daemon, ['failed'])).toEqual({ type: 'success' });
  });

  it('should tell that split DNS uses it', async () => {
    const daemon = new TestDaemon(shown);
    expect(await remove(daemon, ['in-use-by-split-dns'])).toMatchObject({
      type: 'error',
      error: 'in-use-by-split-dns',
    });
    expect(daemon.reads).toBe(0);
  });
});
