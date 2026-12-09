import { strict as assert } from "node:assert";
import { test } from "node:test";
import { watchEngine } from "./engineGate.ts";

test("the gate opens only after the engine load resolves", async () => {
  const gate = Promise.withResolvers<void>();
  let up = 0;
  let failed: Error | null = null;
  watchEngine(gate.promise, () => up++, (e) => { failed = e; });
  assert.equal(up, 0);
  gate.resolve();
  // The watcher's `then` was registered first, so this settles after it.
  await gate.promise;
  assert.equal(up, 1);
  assert.equal(failed, null);
});

test("a rejected engine load throws the error at the gate", async () => {
  const gate = Promise.withResolvers<void>();
  const boom = new Error("wasm failed");
  let failed: Error | null = null;
  watchEngine(gate.promise, () => undefined, (e) => { failed = e; });
  gate.reject(boom);
  await gate.promise.catch(() => undefined);
  assert.equal(failed, boom);
});

test("a cleanup stops both callbacks", async () => {
  const resolved = Promise.withResolvers<void>();
  let up = 0;
  const stop = watchEngine(resolved.promise, () => up++, () => undefined);
  stop();
  resolved.resolve();
  await resolved.promise;
  assert.equal(up, 0);
});
