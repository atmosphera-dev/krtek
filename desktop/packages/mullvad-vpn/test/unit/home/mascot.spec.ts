import { describe, expect, it } from 'vitest';

import {
  ConnectionStatus,
  getMascot,
  getMascotTransition,
  getRevealMask,
  getRevealMaskImages,
  getWipeBand,
  getWipeDirection,
  MascotMask,
  MascotName,
  mascotNames,
  shouldKeepWipe,
} from '../../../src/renderer/features/home/utils';

const frozen: MascotName[] = ['frozen', 'frozenWireGuard', 'frozenWireGuardError'];

const statuses: ConnectionStatus[] = [
  'connected',
  'connecting',
  'disconnected',
  'disconnecting',
  'blocking',
  'blocked',
  'error',
  'waiting-for-mullvad',
  'waiting-for-network',
  'paused',
  'unprotected',
];

const settled = (name: MascotName) => ({ established: name, destination: name });

function expectMask(actual: MascotMask, start: number, end: number) {
  expect(actual.start).toBeCloseTo(start, 5);
  expect(actual.end).toBeCloseTo(end, 5);
}

// The cases are those of Android's MainMascotTest.kt.
describe('Mascot', () => {
  it('should pick the established and destination artwork for every state', () => {
    const off: MascotName[] = ['disconnected', 'wireGuard', 'wireGuardError'];
    const connected: MascotName[] = ['mullvad', 'both', 'mullvadWireGuardError'];
    const mullvadRows: Record<ConnectionStatus, [MascotName[], MascotName[]]> = {
      disconnected: [off, off],
      disconnecting: [off, off],
      'waiting-for-mullvad': [off, off],
      'waiting-for-network': [off, off],
      paused: [off, off],
      unprotected: [off, off],
      connecting: [off, connected],
      connected: [connected, connected],
      blocked: [frozen, frozen],
      blocking: [frozen, frozen],
      error: [frozen, frozen],
    };
    const wireGuardColumns: Record<ConnectionStatus, [number, number]> = {
      disconnected: [0, 0],
      disconnecting: [0, 0],
      blocking: [0, 0],
      blocked: [0, 0],
      connecting: [0, 1],
      connected: [1, 1],
      error: [2, 2],
      'waiting-for-mullvad': [2, 2],
      'waiting-for-network': [0, 0],
      paused: [0, 0],
      unprotected: [0, 0],
    };

    for (const mullvad of statuses) {
      for (const wireGuard of statuses) {
        const [established, destination] = mullvadRows[mullvad];
        const [from, to] = wireGuardColumns[wireGuard];
        expect(getMascot(mullvad, wireGuard), `${mullvad} / ${wireGuard}`).toEqual({
          established: established[from],
          destination: destination[to],
        });
      }
    }
  });

  it('should wipe dead flowers in and out from above within the bottom half', () => {
    const disconnected = getMascot('disconnected', 'disconnected');
    const waiting = getMascot('disconnected', 'waiting-for-mullvad');

    expect(getMascotTransition(disconnected, waiting)).toEqual({
      from: 'disconnected',
      to: 'wireGuardError',
      mode: 'once',
      direction: 'top-to-bottom',
      band: 'bottom-half',
    });
    expect(getMascotTransition(waiting, disconnected)).toEqual({
      from: 'wireGuardError',
      to: 'disconnected',
      mode: 'once',
      direction: 'top-to-bottom',
      band: 'bottom-half',
    });
  });

  it('should wipe into and out of frozen artwork', () => {
    const blocked = getMascot('blocked', 'disconnected');
    const disconnected = getMascot('disconnected', 'disconnected');
    const connected = getMascot('connected', 'disconnected');
    const connecting = getMascot('connecting', 'disconnected');
    const band = 'full-height';

    expect(getMascotTransition(connected, blocked)).toEqual({
      from: 'mullvad',
      to: 'frozen',
      mode: 'once',
      direction: 'top-to-bottom',
      band,
    });
    expect(getMascotTransition(blocked, connecting)).toEqual({
      from: 'frozen',
      to: 'mullvad',
      mode: 'loop',
      direction: 'bottom-to-top',
      band,
    });
    expect(getMascotTransition(blocked, disconnected)).toEqual({
      from: 'frozen',
      to: 'disconnected',
      mode: 'once',
      direction: 'bottom-to-top',
      band,
    });
    expect(getMascotTransition(disconnected, blocked)).toEqual({
      from: 'disconnected',
      to: 'frozen',
      mode: 'once',
      direction: 'bottom-to-top',
      band,
    });
  });

  it('should finish a running wipe that already leads to the right image', () => {
    const connecting = getMascot('connecting', 'disconnected');
    const active = getMascotTransition(getMascot('blocked', 'disconnected'), connecting);
    const settle = getMascotTransition(connecting, getMascot('connected', 'disconnected'));

    expect(active.band).toBe('full-height');
    expect(settle.band).toBe('bottom-half');
    expect(shouldKeepWipe(active, settle)).toBe(true);
  });

  it('should restart when the destination or direction changes', () => {
    const connecting = getMascot('connecting', 'disconnected');
    const active = getMascotTransition(getMascot('blocked', 'disconnected'), connecting);
    const retarget = getMascotTransition(connecting, getMascot('connecting', 'connecting'));
    const settle = getMascotTransition(connecting, getMascot('connected', 'disconnected'));

    expect(retarget.to).toBe('both');
    expect(shouldKeepWipe(active, retarget)).toBe(false);
    expect(shouldKeepWipe(active, { ...settle, direction: 'top-to-bottom' })).toBe(false);
  });

  it('should wipe once between settled images, and the full height only across frozen', () => {
    for (const from of mascotNames) {
      for (const to of mascotNames) {
        const transition = getMascotTransition(settled(from), settled(to));
        const crossesFrozen = frozen.includes(from) !== frozen.includes(to);

        expect(transition.from).toBe(from);
        expect(transition.to).toBe(to);
        expect(transition.mode).toBe('once');
        expect(getWipeBand(from, to)).toBe(crossesFrozen ? 'full-height' : 'bottom-half');
      }
    }
  });

  it('should wipe down when dropping a connection or wilting flowers', () => {
    const wilt: MascotName[] = ['wireGuardError', 'frozenWireGuardError'];
    const loseOne: MascotName[] = [...wilt, 'disconnected', 'frozen', 'mullvadWireGuardError'];
    const clearError: MascotName[] = [...wilt, 'disconnected', 'frozen'];
    const downwardTargets: Record<MascotName, MascotName[]> = {
      disconnected: wilt,
      wireGuard: loseOne,
      wireGuardError: clearError,
      mullvad: loseOne,
      both: mascotNames.filter((name) => name !== 'both'),
      mullvadWireGuardError: [...loseOne, 'mullvad'],
      frozen: wilt,
      frozenWireGuard: loseOne,
      frozenWireGuardError: clearError,
    };

    for (const from of mascotNames) {
      for (const to of mascotNames) {
        const expected = downwardTargets[from].includes(to) ? 'top-to-bottom' : 'bottom-to-top';
        expect(getWipeDirection(from, to), `${from} to ${to}`).toBe(expected);
      }
    }
  });

  it('should loop while connecting and finish once into the same image', () => {
    const pending = getMascot('connecting', 'connected');
    const base = {
      from: 'wireGuard',
      to: 'both',
      direction: 'bottom-to-top',
      band: 'bottom-half',
    };

    expect(getMascotTransition(settled('wireGuard'), pending)).toEqual({ ...base, mode: 'loop' });
    expect(getMascotTransition(pending, settled('both'))).toEqual({ ...base, mode: 'once' });
  });

  it('should start from what is established on reconnect or a changed target', () => {
    const pending = { established: 'mullvad', destination: 'both' } as const;
    const expected = {
      from: 'mullvad',
      to: 'both',
      mode: 'loop',
      direction: 'bottom-to-top',
      band: 'bottom-half',
    };

    expect(getMascotTransition(settled('both'), pending)).toEqual(expected);
    expect(
      getMascotTransition({ established: 'disconnected', destination: 'both' }, pending),
    ).toEqual(expected);
  });

  it('should show the actual artwork when connecting is cancelled', () => {
    const transition = getMascotTransition(
      { established: 'mullvad', destination: 'both' },
      settled('mullvad'),
    );
    expect(transition.from).toBe('mullvad');
    expect(transition.to).toBe('mullvad');
    expect(transition.mode).toBe('once');
  });

  it('should move the soft edge over the whole band', () => {
    expectMask(getRevealMask(0, 'bottom-to-top', 'full-height'), 1, 1.16);
    expectMask(getRevealMask(0.5, 'bottom-to-top', 'full-height'), 0.42, 0.58);
    expectMask(getRevealMask(1, 'bottom-to-top', 'full-height'), -0.16, 0);
    expectMask(getRevealMask(0, 'top-to-bottom', 'full-height'), -0.16, 0);
    expectMask(getRevealMask(1, 'top-to-bottom', 'full-height'), 1, 1.16);
    expectMask(getRevealMask(0, 'bottom-to-top', 'bottom-half'), 1, 1.08);
    expectMask(getRevealMask(0.5, 'bottom-to-top', 'bottom-half'), 0.71, 0.79);
    expectMask(getRevealMask(1, 'top-to-bottom', 'bottom-half'), 1, 1.08);
    expect(getRevealMask(-1, 'bottom-to-top', 'full-height')).toEqual(
      getRevealMask(0, 'bottom-to-top', 'full-height'),
    );
    expect(getRevealMask(2, 'bottom-to-top', 'full-height')).toEqual(
      getRevealMask(1, 'bottom-to-top', 'full-height'),
    );
  });

  it('should mask both images with opposite gradients', () => {
    const { from, to } = getRevealMaskImages(0.5, 'bottom-to-top', 'bottom-half');

    expect(to).toBe(
      'linear-gradient(to bottom, #0000 71.00%, #000 79.00%), ' +
        'linear-gradient(to bottom, #0000 50.00%, #000 50.00%)',
    );
    expect(from).toBe(
      'linear-gradient(to bottom, #000 71.00%, #0000 79.00%), ' +
        'linear-gradient(to bottom, #000 50.00%, #0000 50.00%)',
    );
  });
});
