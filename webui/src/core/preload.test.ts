import { strict as assert } from "node:assert";
import { test } from "node:test";
import { shouldWarmAll } from "./connection.ts";

test("background preload stays on for ordinary and unknown connections", () => {
  assert.equal(shouldWarmAll(undefined), true);
  assert.equal(shouldWarmAll({ effectiveType: "4g" }), true);
});

test("Save-Data and 2G skip optional background preload", () => {
  assert.equal(shouldWarmAll({ saveData: true, effectiveType: "4g" }), false);
  assert.equal(shouldWarmAll({ effectiveType: "2g" }), false);
  assert.equal(shouldWarmAll({ effectiveType: "slow-2g" }), false);
});
