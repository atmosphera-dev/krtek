import { daemonReturnTimeout } from '../shared/private-networks/types';
import { growingPauses, tryAgain } from '../shared/try-again';
import TunnelStateHandler from './tunnel-state';

const FIRST_PAUSE = 500;
const LONGEST_PAUSE = 2000;

/**
 * Sends what the user wanted last, wherever that was clicked. The daemon may be restarting, so it is
 * sent again and again for ten seconds if it has to be, but never after something newer.
 */
export class LatestRequest {
  private latest = 0;

  /**
   * Rejects if it never worked. A daemon that hangs may still do it later. Resolves if something
   * newer was wanted, whose own result counts then.
   */
  public async send(request: () => Promise<void>): Promise<void> {
    const current = this.replace();
    let isOver = false;
    let timer: NodeJS.Timeout;
    const limit = new Promise<undefined>((resolve) => {
      timer = setTimeout(() => {
        isOver = true;
        resolve(undefined);
      }, daemonReturnTimeout);
    });
    const isWanted = () => !isOver && current === this.latest;
    const attempt = () => request().then(() => true);
    const sent = await Promise.race([
      tryAgain(attempt, growingPauses(FIRST_PAUSE, LONGEST_PAUSE), isWanted),
      limit,
    ]);
    clearTimeout(timer!);
    if (!sent && current === this.latest) {
      throw new Error('The daemon does not answer');
    }
  }

  /** Something else is wanted now, which is not sent from here. */
  public replace(): number {
    this.latest += 1;
    return this.latest;
  }
}

/**
 * Assumes the next state once for all attempts, or it would go back and forth. Nothing more is sent
 * once `isAllowed` is false, for example after a logout.
 */
export function sendExpecting(
  requests: LatestRequest,
  tunnelState: TunnelStateHandler,
  state: 'connecting' | 'disconnecting',
  request: () => Promise<void>,
  isAllowed: () => boolean = () => true,
): Promise<void> {
  const send = async () => {
    if (isAllowed()) {
      await request();
    }
  };
  return tunnelState.expectAfter(state, () => requests.send(send));
}
