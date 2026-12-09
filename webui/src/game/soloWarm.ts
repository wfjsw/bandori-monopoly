// When to warm the solo worker after a page reload: only for `/play/solo`,
// only with a saved match, and only once the boot source is resolved. Bare of
// imports so the ordering is testable without a worker / wasm.

export function scheduleSoloWarm(opts: {
  /** The live path, read now and again when the source resolves. */
  path: () => string;
  /** `sourcesReady`: `resolveTargets` has selected the boot source. */
  sources: Promise<void>;
  /** `hasSoloSave`: the save store was hydrated. */
  saved: () => boolean;
  warm: () => void;
}): void {
  void opts.sources.then(() => {
    if (opts.path() === "/play/solo" && opts.saved()) opts.warm();
  });
}
