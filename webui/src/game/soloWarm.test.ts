import { strict as assert } from "node:assert";
import { test } from "node:test";
import { scheduleSoloWarm } from "./soloWarm.ts";

test("nothing warms before the boot source is resolved", async () => {
  const sources = Promise.withResolvers<void>();
  let warmed = 0;
  scheduleSoloWarm({ path: () => "/play/solo", sources: sources.promise, saved: () => true, warm: () => warmed++ });
  assert.equal(warmed, 0);
  sources.resolve();
  // The scheduler's `then` was registered first, so this settles after it.
  await sources.promise;
  assert.equal(warmed, 1);
});

test("no warm without a save", async () => {
  const sources = Promise.withResolvers<void>();
  let warmed = 0;
  scheduleSoloWarm({ path: () => "/play/solo", sources: sources.promise, saved: () => false, warm: () => warmed++ });
  sources.resolve();
  await sources.promise;
  assert.equal(warmed, 0);
});

test("no warm on another route", async () => {
  const sources = Promise.withResolvers<void>();
  let warmed = 0;
  scheduleSoloWarm({ path: () => "/menu", sources: sources.promise, saved: () => true, warm: () => warmed++ });
  sources.resolve();
  await sources.promise;
  assert.equal(warmed, 0);
});

test("a navigation away before the source resolves skips the warm", async () => {
  const sources = Promise.withResolvers<void>();
  let path = "/play/solo";
  let warmed = 0;
  scheduleSoloWarm({ path: () => path, sources: sources.promise, saved: () => true, warm: () => warmed++ });
  path = "/lobby";
  sources.resolve();
  await sources.promise;
  assert.equal(warmed, 0);
});
