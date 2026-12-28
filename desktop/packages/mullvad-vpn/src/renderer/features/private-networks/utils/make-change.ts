import {
  DeleteTunnelError,
  LocalNetworkAccess,
  NewestPolicy,
  PolicyChangeError,
  Result,
  SentOver,
} from '../../../../shared/private-networks/types';
import { PreparedChange } from './prepared-change';

type SaveError = PolicyChangeError | DeleteTunnelError;

export type ChangeOutcome<P, E> =
  /** The settings are now as the user wanted. */
  | { type: 'success' }
  /** What `prepare` found, and the settings it found it in. */
  | { type: 'problem'; problem: P; policy: LocalNetworkAccess }
  /** The daemon didn't take the change. `away` when it can't be reached at all. */
  | { type: 'error'; error: Exclude<E, 'conflict'> | 'failed'; away: boolean };

const maxRepeats = 3;

/**
 * Makes one change to the settings, and makes it again in newer settings when they have moved on, or
 * once when the daemon went away before it answered. `prepare` applies the change to the settings it
 * gets. It has to say `unchanged` when they already are as the user wanted, which is how a change
 * that was saved without an answer is recognized.
 *
 * A change that the daemon refused for another reason is never repeated.
 */
export async function makeChange<P, E extends SaveError>(
  shown: LocalNetworkAccess,
  prepare: (policy: LocalNetworkAccess) => PreparedChange<P>,
  save: (policy: LocalNetworkAccess) => Promise<Result<void, E> & SentOver>,
  readPolicy: (change: SentOver) => Promise<NewestPolicy>,
): Promise<ChangeOutcome<P, E>> {
  let policy = shown;
  let conflicts = 0;
  let wasLost = false;

  for (;;) {
    const prepared = prepare(policy);
    if (prepared.type === 'unchanged') {
      return { type: 'success' };
    } else if (prepared.type === 'problem') {
      return { ...prepared, policy };
    }

    const result = await save(prepared.policy);
    if (result.type === 'success') {
      return { type: 'success' };
    } else if (!canReadAgain(result.error)) {
      return { type: 'error', error: result.error as Exclude<E, 'conflict'>, away: false };
    }

    const newest = await readPolicy({ connection: result.connection });
    if (newest.policy === undefined || newest.policy === 'unreadable') {
      return { type: 'error', error: 'failed', away: newest.policy === undefined };
    }
    policy = newest.policy;

    let canRepeat: boolean;
    if (result.error === 'conflict') {
      conflicts += 1;
      canRepeat = conflicts <= maxRepeats;
    } else {
      canRepeat = newest.reconnected && !wasLost;
      wasLost = true;
    }
    if (!canRepeat && prepare(policy).type === 'change') {
      return { type: 'error', error: 'failed', away: false };
    }
  }
}

// `failed` can also mean that the answer was lost, and only the settings tell.
function canReadAgain(error: SaveError): boolean {
  return error === 'conflict' || error === 'failed';
}
