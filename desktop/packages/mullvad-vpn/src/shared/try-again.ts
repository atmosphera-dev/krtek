/** Doubles from `first` on, without end. */
export function* growingPauses(first: number, longest: number): Generator<number, never> {
  for (let pause = first; ; pause = Math.min(2 * pause, longest)) {
    yield Math.min(pause, longest);
  }
}

/**
 * Makes an attempt, and another one after each pause while there was no result. An attempt that
 * fails counts as one without a result. Resolves to undefined after the last pause, or as soon as
 * nobody wants the result any more.
 */
export async function tryAgain<T>(
  attempt: () => Promise<T | undefined>,
  pauses: Iterable<number>,
  isWanted: () => boolean,
): Promise<T | undefined> {
  const following = pauses[Symbol.iterator]();
  while (isWanted()) {
    const result = await attempt().catch(() => undefined);
    if (result !== undefined) {
      return result;
    }
    const pause = following.next();
    if (pause.done) {
      return undefined;
    }
    await new Promise((resolve) => setTimeout(resolve, pause.value));
  }
  return undefined;
}
