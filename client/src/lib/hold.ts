import type { Holding } from "./api";

/** When a hold runs out, as the notice says it: `until` the time it does, `null` for never. A hold whose time has come is taken out by the desk the next moment. */
export function untilText(until: number | null, now: number): string {
  if (until === null) {
    return "再開を押すまで";
  }
  const left = until - now;
  return left > 0 ? `あと ${Math.ceil(left / 60)} 分で再開` : "まもなく再開";
}

/** What the notice says of each who holds the queue, in their order. */
export function holders(
  holding: Holding,
  now: number,
): { by: string; reason: string; until: string }[] {
  return holding.holds.map((one) => ({
    by: one.by,
    reason: one.reason,
    until: untilText(one.until_unix, now),
  }));
}
