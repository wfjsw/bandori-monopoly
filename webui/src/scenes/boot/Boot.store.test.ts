// Run with: node --experimental-transform-types --test src/scenes/boot/Boot.store.test.ts
import { strict as assert } from "node:assert";
import { test } from "node:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { installReactLoader } from "../../testReactLoader.ts";

installReactLoader();
const { initSync } = await import("../../wasm/glue.js");
initSync({ module: readFileSync(new URL("../../wasm/glue_bg.wasm", import.meta.url)) });
const glue = await import("../../wasm/glue.js");
const files: Record<string, string> = {};
for (const name of JSON.parse(glue.data_files()) as string[]) {
  const path = join(process.cwd(), "..", "data", name);
  if (existsSync(path)) files[name] = readFileSync(path, "utf8");
}
glue.load_data(JSON.stringify(files));
const { kv } = await import("../../core/kv.ts");
const store = await import("../../core/store.ts");
const { firstLaunchStage } = await import("./Boot.tsx");

const account = kv("account");
const reset = () => {
  account.remove("profile");
  account.remove("firstLaunchChoice");
  store.deleteProfile();
};

test("real store: an old profile with no key is ready, not pending", () => {
  reset();
  store.createProfile("Upgrade");
  assert.equal(store.hasPendingFirstLaunchChoice(), false);
  assert.equal(store.hasFirstLaunchChoice(), false);
  assert.equal(firstLaunchStage(store.hasProfile(), store.hasPendingFirstLaunchChoice(), false), "ready");
  store.markFirstLaunchLegacyChoice();
  assert.equal(account.get("firstLaunchChoice"), "legacy");
});

test("real store: new profile pending survives refresh and logout", () => {
  reset();
  store.createProfileFirstLaunch("New guest");
  assert.equal(account.get("firstLaunchChoice"), "pending");
  assert.equal(firstLaunchStage(store.hasProfile(), store.hasPendingFirstLaunchChoice(), false), "welcome");
  store.loadProfile();
  assert.equal(firstLaunchStage(store.hasProfile(), store.hasPendingFirstLaunchChoice(), false), "welcome");
});

test("real store: done and legacy survive logout; guest recreation is not pending", () => {
  reset();
  store.createProfileFirstLaunch("Chosen");
  store.markFirstLaunchChoice();
  assert.equal(account.get("firstLaunchChoice"), "done");
  // Logout retains the profile and creates a new server guest, not a new local profile.
  assert.equal(firstLaunchStage(store.hasProfile(), store.hasPendingFirstLaunchChoice(), false), "ready");
  store.markFirstLaunchLegacyChoice();
  store.loadProfile();
  assert.equal(account.get("firstLaunchChoice"), "legacy");
  assert.equal(firstLaunchStage(store.hasProfile(), store.hasPendingFirstLaunchChoice(), false), "ready");
});

test("real store: duplicate first-launch creation keeps one profile and pending choice", () => {
  reset();
  const first = store.createProfileFirstLaunch("Once");
  const second = store.hasProfile() ? store.getProfile() : store.createProfileFirstLaunch("Twice");
  assert.deepEqual(second, first);
  assert.equal(account.get("firstLaunchChoice"), "pending");
  store.markFirstLaunchChoice();
  store.markFirstLaunchChoice();
  assert.equal(account.get("firstLaunchChoice"), "done");
});
