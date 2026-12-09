// The promise side of `EngineGate`, kept free of JSX for its test.
//
// The rejection is delivered in a microtask, outside React's error handling;
// the gate turns it into a state initializer throw so the CrashBoundary sees
// it. Neither callback runs after cleanup.

export function watchEngine(
  p: Promise<void>,
  ready: () => void,
  fail: (e: Error) => void,
): () => void {
  let alive = true;
  void p.then(
    () => alive && ready(),
    (e: Error) => alive && fail(e),
  );
  return () => {
    alive = false;
  };
}
