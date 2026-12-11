export interface NetworkConnection {
  saveData?: boolean;
  effectiveType?: string;
}

/** Background art is optional; route-level preload still runs on navigation. */
export function shouldWarmAll(connection: NetworkConnection | undefined): boolean {
  return !connection?.saveData && connection?.effectiveType !== "slow-2g" && connection?.effectiveType !== "2g";
}
