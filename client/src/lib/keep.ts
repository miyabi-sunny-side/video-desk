// Changes the page makes at once and the server keeps afterwards. Nothing here touches the
// page or the network: what is sent, and what follows, is handed in.

/** Changes that are on their way to the server, the newest one for each thing. */
export interface Keeper<V> {
  /** Asks for `value` to be kept for the thing `key` names. A change of that thing that still waits is given up for it. */
  put(key: string, value: V): void;
  /** Whether a change of `key` is still to be kept. */
  has(key: string): boolean;
  /** Whether nothing is to be kept any more. */
  idle(): boolean;
}

/**
 * Keeps changes one at a time, so that they reach the server in the order they were made.
 * `send` takes a change there. `settled` is told how the newest change of a thing ended,
 * once nothing newer waits for that thing, and is waited for before the next change goes.
 */
export function keeper<V>(
  send: (key: string, value: V) => Promise<unknown>,
  settled: (key: string, value: V, kept: boolean) => Promise<void> | void,
): Keeper<V> {
  const waiting = new Map<string, V>();
  let busy = false;

  async function work() {
    try {
      for (;;) {
        const next = waiting.entries().next();
        if (next.done) {
          return;
        }
        const [key, value] = next.value;
        const kept = await send(key, value).then(
          () => true,
          () => false,
        );
        if (waiting.get(key) !== value) {
          // a newer change of the same thing was asked for meanwhile: that one counts
          continue;
        }
        waiting.delete(key);
        await settled(key, value, kept);
      }
    } finally {
      // in the same breath as finding nothing left: a change made right after starts anew
      busy = false;
    }
  }

  return {
    put(key, value) {
      waiting.set(key, value);
      if (!busy) {
        busy = true;
        void work();
      }
    },
    has: (key) => waiting.has(key),
    idle: () => waiting.size === 0,
  };
}
