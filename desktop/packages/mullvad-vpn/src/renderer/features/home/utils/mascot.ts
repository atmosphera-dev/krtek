import { ConnectionStatus } from './connection-status';

// Port of Android's MascotTransition.kt and the timing in MainMascot.kt.

type MullvadVisual = 'off' | 'connected' | 'frozen';
type WireGuardVisual = 'off' | 'connected' | 'error';

export interface MascotImage {
  asset: string;
  mullvad: MullvadVisual;
  wireGuard: WireGuardVisual;
}

export const mascotImages = {
  disconnected: { asset: 'disconnected', mullvad: 'off', wireGuard: 'off' },
  wireGuard: { asset: 'wireguard', mullvad: 'off', wireGuard: 'connected' },
  wireGuardError: { asset: 'wireguard-error', mullvad: 'off', wireGuard: 'error' },
  mullvad: { asset: 'mullvad', mullvad: 'connected', wireGuard: 'off' },
  both: { asset: 'both', mullvad: 'connected', wireGuard: 'connected' },
  mullvadWireGuardError: {
    asset: 'mullvad-wireguard-error',
    mullvad: 'connected',
    wireGuard: 'error',
  },
  frozen: { asset: 'frozen', mullvad: 'frozen', wireGuard: 'off' },
  frozenWireGuard: { asset: 'frozen-wireguard', mullvad: 'frozen', wireGuard: 'connected' },
  frozenWireGuardError: {
    asset: 'frozen-wireguard-error',
    mullvad: 'frozen',
    wireGuard: 'error',
  },
} as const satisfies Record<string, MascotImage>;

export type MascotName = keyof typeof mascotImages;

export const mascotNames = Object.keys(mascotImages) as MascotName[];

export interface MascotState {
  established: MascotName;
  destination: MascotName;
}

export type MascotWipeMode = 'once' | 'loop';
export type MascotWipeDirection = 'bottom-to-top' | 'top-to-bottom';
export type MascotWipeBand = 'bottom-half' | 'full-height';

export interface MascotTransition {
  from: MascotName;
  to: MascotName;
  mode: MascotWipeMode;
  direction: MascotWipeDirection;
  band: MascotWipeBand;
}

export interface MascotMask {
  start: number;
  end: number;
}

export const MASCOT_REVEAL_MS = 1600;
const MASK_FEATHER = 0.16;

const bandRanges: Record<MascotWipeBand, MascotMask> = {
  'bottom-half': { start: 0.5, end: 1 },
  'full-height': { start: 0, end: 1 },
};

export function getMascot(mullvad: ConnectionStatus, wireGuard: ConnectionStatus): MascotState {
  return {
    established: findMascot(getMullvadVisual(mullvad, false), getWireGuardVisual(wireGuard, false)),
    destination: findMascot(getMullvadVisual(mullvad, true), getWireGuardVisual(wireGuard, true)),
  };
}

export function getMascotTransition(previous: MascotState, next: MascotState): MascotTransition {
  // A changed connecting target, or a reconnect, starts from what is established.
  const restart =
    isConnecting(next) && (isConnecting(previous) || previous.established === next.destination);
  const from = restart ? next.established : previous.established;
  const to = next.destination;

  return {
    from,
    to,
    mode: isConnecting(next) ? 'loop' : 'once',
    direction: getWipeDirection(from, to),
    band: getWipeBand(from, to),
  };
}

// Whether a running wipe already leads to the right image and may finish instead of starting over.
export function shouldKeepWipe(active: MascotTransition, next: MascotTransition): boolean {
  return active.to === next.to && active.direction === next.direction && next.mode === 'once';
}

export function getWipeBand(from: MascotName, to: MascotName): MascotWipeBand {
  return isFrozen(from) !== isFrozen(to) ? 'full-height' : 'bottom-half';
}

export function getWipeDirection(from: MascotName, to: MascotName): MascotWipeDirection {
  const change = countConnections(to) - countConnections(from);
  if (change !== 0) {
    return change < 0 ? 'top-to-bottom' : 'bottom-to-top';
  }

  const wilts = mascotImages[to].wireGuard === 'error';
  const clearsError =
    mascotImages[from].wireGuard === 'error' && mascotImages[to].wireGuard === 'off';
  return wilts || clearsError ? 'top-to-bottom' : 'bottom-to-top';
}

// The soft edge of the wipe at a point in time, as fractions of the image height.
export function getRevealMask(
  progress: number,
  direction: MascotWipeDirection,
  band: MascotWipeBand,
): MascotMask {
  const range = bandRanges[band];
  const span = range.end - range.start;
  const feather = MASK_FEATHER * span;
  const distance = Math.min(Math.max(progress, 0), 1) * (span + feather);
  const start =
    direction === 'bottom-to-top' ? range.end - distance : range.start + distance - feather;

  return { start, end: start + feather };
}

// CSS masks for both images. They add up to one everywhere, so the old image also disappears where
// the new one is transparent. Outside the band only the old image shows.
export function getRevealMaskImages(
  progress: number,
  direction: MascotWipeDirection,
  band: MascotWipeBand,
): { from: string; to: string } {
  const mask = getRevealMask(progress, direction, band);
  const bandStart = bandRanges[band].start;
  const revealsBelow = direction === 'bottom-to-top';

  const step = (below: boolean, { start, end }: MascotMask) =>
    `linear-gradient(to bottom, ${below ? '#0000' : '#000'} ${toPercent(start)}, ${
      below ? '#000' : '#0000'
    } ${toPercent(end)})`;
  const bandEdge = { start: bandStart, end: bandStart };

  return {
    from: `${step(!revealsBelow, mask)}, ${step(false, bandEdge)}`,
    to: `${step(revealsBelow, mask)}, ${step(true, bandEdge)}`,
  };
}

function toPercent(fraction: number): string {
  return `${(fraction * 100).toFixed(2)}%`;
}

function isConnecting(state: MascotState): boolean {
  return state.established !== state.destination;
}

function isFrozen(name: MascotName): boolean {
  return mascotImages[name].mullvad === 'frozen';
}

function countConnections(name: MascotName): number {
  const { mullvad, wireGuard } = mascotImages[name];
  return (mullvad === 'connected' ? 1 : 0) + (wireGuard === 'connected' ? 1 : 0);
}

function getMullvadVisual(status: ConnectionStatus, includeConnecting: boolean): MullvadVisual {
  switch (status) {
    case 'connected':
      return 'connected';
    case 'connecting':
      return includeConnecting ? 'connected' : 'off';
    case 'blocked':
    case 'blocking':
    case 'error':
      return 'frozen';
    default:
      return 'off';
  }
}

function getWireGuardVisual(status: ConnectionStatus, includeConnecting: boolean): WireGuardVisual {
  switch (status) {
    case 'connected':
      return 'connected';
    case 'connecting':
      return includeConnecting ? 'connected' : 'off';
    case 'error':
    case 'waiting-for-mullvad':
      return 'error';
    default:
      return 'off';
  }
}

function findMascot(mullvad: MullvadVisual, wireGuard: WireGuardVisual): MascotName {
  return mascotNames.find(
    (name) => mascotImages[name].mullvad === mullvad && mascotImages[name].wireGuard === wireGuard,
  )!;
}
