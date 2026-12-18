import assert from "node:assert/strict";
import test from "node:test";
import type { ProfileSyncApi } from "./profileSync.ts";
import type { AuthSession, CloudProfile } from "../net/oidc.ts";
import { installReactLoader } from "../testReactLoader.ts";

installReactLoader();
const memoryStorage = new Map<string, string>();
globalThis.sessionStorage = {
  getItem: (key) => memoryStorage.get(key) ?? "",
  setItem: (key, value) => { memoryStorage.set(key, value); },
  removeItem: (key) => { memoryStorage.delete(key); },
} as Storage;

const { ProfileSync } = await import("./profileSync.ts");

function profile(name: string, coins = 0): string { return JSON.stringify({ playerName: name, playerId: "123456789", level: 1, exp: 0, coins }); }
function guest(): AuthSession { return { authenticated: false, guest: true, account: { id: "guest" }, csrfToken: "csrf" }; }
function account(cloud: string | null = null): AuthSession { return { authenticated: true, guest: false, account: { id: "account" }, csrfToken: "csrf", profile: cloud }; }
function fixture(local: string | null, remote: CloudProfile = { profile: null, revision: 0 }, session = guest()) {
  let cloud = { ...remote };
  let auth = session;
  let adopted: string | null = null;
  const calls: { op: string; profile?: string; baseRevision?: number }[] = [];
  const api: ProfileSyncApi = {
    async getSession() { calls.push({ op: "session" }); return auth; },
    async createGuest() { calls.push({ op: "create" }); return auth = guest(); },
    async getCloudProfile() { calls.push({ op: "get" }); return cloud; },
    async importCloudProfile(value) {
      calls.push({ op: "import", profile: String(value) });
      if (cloud.profile !== null && cloud.revision !== 0) throw Object.assign(new Error("conflict"), { status: 409 });
      cloud = { profile: String(value), revision: 1 };
      return { profile: cloud.profile, revision: cloud.revision };
    },
    async updateCloudProfile(value, baseRevision) {
      calls.push({ op: "put", profile: String(value), baseRevision });
      if (cloud.revision !== baseRevision) throw Object.assign(new Error("conflict"), { status: 409 });
      cloud = { profile: String(value), revision: cloud.revision + 1 };
      return { revision: cloud.revision };
    },
    async guestLogout() { return { ok: true }; },
    async logout() { return { ok: true }; },
  };
  let invalidations = 0;
  const sync = new ProfileSync({ read: () => local, adopt: (json) => { adopted = json; }, api, delay: 0, invalidateGame: () => { invalidations++; } });
  return { sync, calls, cloud: () => cloud, adopted: () => adopted, invalidations: () => invalidations, setSession: (next: AuthSession) => { auth = next; } };
}
async function run(sync: ProfileSync) {
  sync.start();
  await new Promise((resolve) => setTimeout(resolve, 5));
  await sync.idle();
}

test("new profile automatically claims a guest and imports its new save", async () => {
  const f = fixture(profile("New device"));
  await run(f.sync);
  assert.deepEqual(f.calls.map((x) => x.op), ["session", "get", "import"]);
  assert.equal(f.cloud().profile, profile("New device"));
  assert.equal(f.cloud().revision, 1);
  assert.equal(f.sync.getState().synced, true);
  assert.equal(f.adopted(), null);
});

test("every local change schedules one save; concurrent edits are single-flight", async () => {
  const f = fixture(profile("Playing"));
  await run(f.sync);
  f.sync.changed(profile("Playing", 10));
  f.sync.changed(profile("Playing", 20));
  await new Promise((resolve) => setTimeout(resolve, 5));
  await f.sync.idle();
  assert.deepEqual(f.calls.filter((x) => x.op === "put").map((x) => [x.baseRevision, x.profile]), [[1, profile("Playing", 20)]]);
  assert.equal(f.cloud().profile, profile("Playing", 20));
});

test("first binding retains the guest save when account is still empty", async () => {
  const f = fixture(profile("Guest first"), { profile: null, revision: 0 }, account());
  await run(f.sync);
  assert.equal(f.cloud().profile, profile("Guest first"));
  assert.equal(f.cloud().revision, 1);
});

test("existing nonempty account save is adopted and empty new guest never overwrites it", async () => {
  const f = fixture(profile("Empty new guest"), { profile: profile("Established account"), revision: 7 }, account());
  await run(f.sync);
  assert.equal(f.adopted(), profile("Established account"));
  assert.equal(f.cloud().profile, profile("Established account"));
  assert.equal(f.calls.some((x) => x.op === "put"), false);
  assert.equal(f.sync.getState().synced, true);
});

test("session.profile retained copy is consistent with a cloud refresh", async () => {
  const f = fixture(profile("New guest"), { profile: null, revision: 0 }, account(profile("Retained account")));
  await run(f.sync);
  assert.equal(f.adopted(), profile("Retained account"));
  assert.equal(f.cloud().revision, 0);
  await f.sync.refresh();
  assert.deepEqual(f.calls.map((x) => x.op), ["session", "get", "session", "get"]);
});

test("a second device 409 adopts the latest save and does not overwrite it", async () => {
  const f = fixture(profile("Device one"), { profile: profile("Device one"), revision: 3 });
  await run(f.sync);
  f.sync.changed(profile("Device one", 50));
  f.cloud().profile = profile("Device two");
  f.cloud().revision = 4;
  await new Promise((resolve) => setTimeout(resolve, 5));
  await f.sync.idle();
  assert.equal(f.calls.at(-1)?.op, "get");
  assert.equal(f.adopted(), profile("Device two"));
  assert.equal(f.cloud().profile, profile("Device two"));
  assert.equal(f.sync.getState().notice.length > 0, true);
});

test("network failure leaves a dirty cache and reports not synced", async () => {
  const f = fixture(profile("Offline"));
  const original = f.sync;
  await run(original);
  const put = async () => { throw Object.assign(new Error("Request failed"), { status: 403 }); };
  (f.sync as unknown as { api: ProfileSyncApi }).api.updateCloudProfile = put;
  f.sync.changed(profile("Offline", 1));
  await new Promise((resolve) => setTimeout(resolve, 5));
  await f.sync.idle();
  assert.equal(f.sync.getState().synced, false);
  assert.equal(f.sync.getState().phase, "error");
  assert.equal(f.cloud().profile, profile("Offline"));
});

test("logout unbinds without clearing the cache and initializes a new guest", async () => {
  const f = fixture(profile("Continue playing"), { profile: profile("Continue playing"), revision: 1 }, account());
  await run(f.sync);
  await f.sync.logoutAndCreateGuest();
  assert.equal(f.invalidations(), 1);
  assert.equal(f.sync.getState().session?.guest, true);
  assert.equal(f.cloud().profile, profile("Continue playing"));
  assert.equal(f.sync.getState().synced, true);
});

test("initial import 409 with an empty server keeps the guest dirty for retry", async () => {
  const f = fixture(profile("Still guest"));
  const originalImport = (f.sync as unknown as { api: ProfileSyncApi }).api.importCloudProfile;
  (f.sync as unknown as { api: ProfileSyncApi }).api.importCloudProfile = async () => { throw Object.assign(new Error("conflict"), { status: 409 }); };
  await run(f.sync);
  assert.equal(f.sync.getState().synced, false);
  assert.equal(f.adopted(), null);
  (f.sync as unknown as { api: ProfileSyncApi }).api.importCloudProfile = originalImport;
  await f.sync.refresh();
  await new Promise((resolve) => setTimeout(resolve, 5));
  await f.sync.idle();
  assert.equal(f.cloud().profile, profile("Still guest"));
});

test("a refresh requested during a write is not lost", async () => {
  const f = fixture(profile("Queue"), { profile: profile("Queue"), revision: 1 });
  await run(f.sync);
  f.sync.changed(profile("Queue", 10));
  await new Promise((resolve) => setTimeout(resolve, 1));
  const refreshed = f.sync.refresh();
  f.cloud().profile = profile("Other device");
  f.cloud().revision = 2;
  await refreshed;
  await new Promise((resolve) => setTimeout(resolve, 5));
  await f.sync.idle();
  assert.equal(f.adopted(), profile("Other device"));
  assert.equal(f.calls.filter((x) => x.op === "session").length >= 2, true);
});
