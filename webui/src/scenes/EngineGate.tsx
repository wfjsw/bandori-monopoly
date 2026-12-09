// Holds a screen back until the page's wasm engine is up. Screens that only
// draw (`D`) or are driven by the engine worker render without it; anything
// that calls `rules.*` (profile maths, deck lists, bot names) goes behind this.

import { type ReactNode, useEffect, useState } from "react";
import { dataIsReady, dataReady, engineIsReady, engineReady } from "../core/data";
import { MatchLoading } from "../ui/MatchLoading";
import { watchEngine } from "./engineGate";

/**
 * `only` grows a gate from one promise; the rejection is usually the only
 * awaited outcome, so throw from the state initializer for the CrashBoundary.
 */
function useGate(only: Promise<void>, isUp: () => boolean): boolean {
  const [up, setUp] = useState(isUp);
  useEffect(() => {
    if (up) return;
    return watchEngine(only, () => setUp(true), (e) => setUp(() => {
      throw e;
    }));
  }, [up, only]);
  return up;
}

export function useEngineReady(): boolean {
  return useGate(engineReady, engineIsReady);
}

export function EngineGate({ children }: { children: ReactNode }) {
  return useEngineReady() ? <>{children}</> : <MatchLoading />;
}

/**
 * The worker-driven board: it needs `D` for its tiles / names, but not
 * `rules.*`, so it may render while the page engine is still booting. A load
 * failure before `D` rejects `dataReady` and still reaches the error panel.
 */
export function DataGate({ children }: { children: ReactNode }) {
  return useGate(dataReady, dataIsReady) ? <>{children}</> : <MatchLoading />;
}
