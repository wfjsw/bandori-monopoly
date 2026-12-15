// The one client-side mirror of "the board is still presenting a commit".
//
// The Animator owns the real predicate (`presenting` in `scenes/board/anim`);
// Board publishes it here so surfaces outside the Board tree (the prompt
// sheet's timer) freeze on the same signal instead of each re-deriving it from
// the animator / state pair. The clock display inside the Board reads the
// animator directly -- both ends of the contract resolve to this one boolean,
// which is what keeps the display and the `anim_done` ack gate from disagreeing
// about whether the player may act yet.

import { useSyncExternalStore } from "react";

let presenting = false;
const subs = new Set<() => void>();

/** Publish the current presentation state (Board). */
export function setPresenting(v: boolean): void {
  if (v === presenting) return;
  presenting = v;
  for (const fn of subs) fn();
}

function subscribe(fn: () => void): () => void {
  subs.add(fn);
  return () => subs.delete(fn);
}

/** Reactive read for components outside the board. */
export function usePresenting(): boolean {
  return useSyncExternalStore(subscribe, () => presenting, () => presenting);
}

/**
 * Whether this render owes the server an anim-done ack for `seq`: online, a
 * seat (not a spectator), nothing left to present, the latest view actually
 * presented, the frame actually holding the clock, and not already acked. The
 * release frame bumps `seq` without a hold, which is why the `clockPaused`
 * gate stays here. `viewCurrent` also prevents an old effect from acking a
 * newer view before the board has presented it.
 */
export function ackDue(o: {
  online: boolean; spectator: boolean; presenting: boolean; viewCurrent?: boolean;
  clockPaused: boolean; seq: number; acked: number;
}): boolean {
  if (!o.online || o.spectator || o.presenting || o.viewCurrent === false || !o.clockPaused) return false;
  return o.acked !== o.seq;
}
