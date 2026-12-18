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
const { loginAfterProfileFlush } = await import("../scenes/menu/Account.tsx");

type Deferred<T> = { promise: Promise<T>; resolve: (value: T) => void; reject: (reason: unknown) => void };
function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}
function profile(coins = 0, name = "Race"): string {
  return JSON.stringify({ playerName: name, playerId: "123456789", level: 1, exp: 0, coins });
}
function guest(): AuthSession { return { authenticated: false, guest: true, account: { id: "guest" }, csrfToken: "csrf" }; }
function account(): AuthSession { return { authenticated: true, guest: false, account: { id: "account" }, csrfToken: "csrf" }; }

function fixture(localValue = profile(), remoteValue: string | null = localValue, revision = 1, auth = guest()) {
  let local = localValue;
  let cloud: CloudProfile = { profile: remoteValue, revision };
  const adopted: string[] = [];
  const calls: { op: string; profile?: string; baseRevision?: number }[] = [];
  const api: ProfileSyncApi = {
    async getSession() { calls.push({ op: "session" }); return auth; },
    async createGuest() { calls.push({ op: "create" }); return auth = guest(); },
    async getCloudProfile() { calls.push({ op: "get" }); return { ...cloud }; },
    async importCloudProfile(value) {
      const sent = String(value);
      calls.push({ op: "import", profile: sent });
      if (cloud.profile !== null && cloud.revision !== 0) throw Object.assign(new Error("conflict"), { status: 409 });
      cloud = { profile: sent, revision: cloud.revision + 1 };
      return { profile: sent, revision: cloud.revision };
    },
    async updateCloudProfile(value, baseRevision) {
      const sent = String(value);
      calls.push({ op: "put", profile: sent, baseRevision });
      if (cloud.revision !== baseRevision) throw Object.assign(new Error("conflict"), { status: 409 });
      cloud = { profile: sent, revision: cloud.revision + 1 };
      return { revision: cloud.revision };
    },
    async guestLogout() { calls.push({ op: "logout" }); return { ok: true }; },
    async logout() { calls.push({ op: "logout" }); return { ok: true }; },
  };
  const sync = new ProfileSync({
    read: () => local,
    adopt: (json) => {
      adopted.push(json);
      local = json;
      // Match the real store: adoption updates read() and calls changed().
      sync.changed(json);
    },
    api,
    delay: 0,
  });
  const change = (json: string) => { local = json; sync.changed(json); };
  return {
    sync, api, calls, adopted, change,
    local: () => local,
    cloud: () => cloud,
    setCloud: (value: string | null, nextRevision: number) => { cloud = { profile: value, revision: nextRevision }; },
    setSession: (next: AuthSession) => { auth = next; },
  };
}
function holdPut(f: ReturnType<typeof fixture>) {
  const original = f.api.updateCloudProfile;
  const gate = deferred<void>();
  const called = deferred<void>();
  f.api.updateCloudProfile = async (value, revision, csrf) => {
    called.resolve();
    await gate.promise;
    return original(value, revision, csrf);
  };
  return { gate, called };
}
async function tick() { await new Promise((resolve) => setTimeout(resolve, 1)); }

test("refresh during read preserves a dirty edit made after the read began", async () => {
  const f = fixture();
  const get = deferred<CloudProfile>();
  const called = deferred<void>();
  f.api.getCloudProfile = () => { called.resolve(); return get.promise; };
  const refreshed = f.sync.refresh();
  await called.promise;
  f.change(profile(1));
  get.resolve({ profile: profile(0), revision: 1 });
  await refreshed;
  await f.sync.idle();
  assert.equal(f.local(), profile(1));
  assert.equal(f.cloud().profile, profile(1));
  assert.deepEqual(f.calls.filter((x) => x.op === "put").map((x) => x.profile), [profile(1)]);
});

test("a complex stale-read/PUT/edit/refresh sequence never loses the newest edit", async () => {
  const f = fixture();
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(1));
  await put.called.promise;
  f.change(profile(2));
  const refreshed = f.sync.refresh();
  // Resolve the old PUT first, then return an older server snapshot to refresh.
  put.gate.resolve();
  f.setCloud(profile(0), 1);
  await refreshed;
  await f.sync.idle();
  assert.equal(f.local(), profile(2));
  assert.equal(f.cloud().profile, profile(2));
  assert.deepEqual(f.calls.filter((x) => x.op === "put").map((x) => x.profile), [profile(1), profile(2)]);
});

test("refresh during a PUT adopts only a genuinely newer other-device revision", async () => {
  const f = fixture();
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(1));
  await put.called.promise;
  const refreshed = f.sync.refresh();
  put.gate.resolve();
  await tick();
  f.setCloud(profile(99, "Other device"), 3);
  await refreshed;
  await f.sync.idle();
  assert.equal(f.local(), profile(99, "Other device"));
  assert.equal(f.cloud().profile, profile(99, "Other device"));
  assert.equal(f.calls.filter((x) => x.op === "put").length, 1);
  assert.equal(f.adopted.at(-1), profile(99, "Other device"));
});

test("multiple refreshes coalesce without regressing local or other-device state", async () => {
  const f = fixture();
  await f.sync.refresh();
  const gates: Deferred<CloudProfile>[] = [];
  const called = deferred<void>();
  f.api.getCloudProfile = () => { const gate = deferred<CloudProfile>(); gates.push(gate); called.resolve(); return gate.promise; };
  const first = f.sync.refresh();
  await called.promise;
  const second = f.sync.refresh();
  const third = f.sync.refresh();
  gates[0].resolve({ profile: profile(0), revision: 1 });
  await tick();
  await tick();
  f.change(profile(4));
  gates[1]?.resolve({ profile: profile(0), revision: 1 });
  await Promise.all([first, second, third]);
  assert.equal(gates.length, 2);
  assert.equal(f.local(), profile(4));
  assert.equal(f.cloud().profile, profile(4));
});

test("logout queued behind a PUT carries the newest local edit into the new guest", async () => {
  const f = fixture(profile(), profile(), 4, account());
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(7));
  await put.called.promise;
  const loggedOut = f.sync.logoutAndCreateGuest();
  f.change(profile(8));
  put.gate.resolve();
  await tick();
  // The new guest import is held too: a menu refresh during logout must not
  // roll the retained local value back to the just-unbound account snapshot.
  const imported = deferred<{ profile: unknown; revision: number }>();
  const importCalled = deferred<void>();
  const originalImport = f.api.importCloudProfile;
  f.api.importCloudProfile = async (value, csrf) => { importCalled.resolve(); await imported.promise; return originalImport(value, csrf); };
  f.setCloud(null, 0);
  await importCalled.promise;
  f.setCloud(profile(8), 6);
  imported.resolve({ profile: profile(8), revision: 6 });
  await loggedOut;
  await f.sync.idle();
  assert.equal(f.sync.getState().session?.guest, true);
  assert.equal(f.local(), profile(8));
  assert.equal(f.cloud().profile, profile(8));
  assert.equal(f.calls.filter((x) => x.op === "import").at(-1)?.profile, profile(8));
});

test("a failed PUT requeues the exact newer snapshot without a loop", async () => {
  const f = fixture();
  await f.sync.refresh();
  const gate = deferred<void>();
  const called = deferred<void>();
  f.api.updateCloudProfile = async () => {
    called.resolve();
    await gate.promise;
    throw Object.assign(new Error("offline"), { status: 403 });
  };
  f.change(profile(1));
  await called.promise;
  f.change(profile(2));
  gate.resolve();
  await f.sync.idle();
  assert.equal(f.sync.getState().phase, "error");
  assert.equal(f.local(), profile(2));
  f.api.updateCloudProfile = async (value, revision, csrf) => {
    const sent = String(value);
    f.calls.push({ op: "put", profile: sent, baseRevision: revision });
    f.setCloud(sent, revision + 1);
    return { revision: revision + 1 };
  };
  await f.sync.refresh();
  await f.sync.idle();
  assert.equal(f.cloud().profile, profile(2));
  assert.equal(f.calls.filter((x) => x.op === "put").at(-1)?.profile, profile(2));
  assert.equal(f.sync.getState().synced, true);
});

test("first account binding prefers its existing save even over a dirty new guest", async () => {
  const f = fixture(profile(2, "New guest"), null, 0, account());
  f.change(profile(3, "Dirty guest"));
  f.setCloud(profile(50, "Established account"), 8);
  await f.sync.refresh();
  assert.equal(f.local(), profile(50, "Established account"));
  assert.equal(f.cloud().profile, profile(50, "Established account"));
  assert.equal(f.calls.some((x) => x.op === "put" || x.op === "import"), false);
});

test("refresh after logout imports the retained edit into the new guest instead of restoring the old account", async () => {
  const f = fixture(profile(), profile(), 4, account());
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(7));
  await put.called.promise;
  const loggedOut = f.sync.logoutAndCreateGuest();
  f.change(profile(8));
  put.gate.resolve();
  await loggedOut;
  f.setCloud(null, 0);
  await f.sync.refresh();
  await f.sync.idle();
  assert.equal(f.local(), profile(8));
  assert.equal(f.cloud().profile, profile(8));
  assert.equal(f.calls.filter((x) => x.op === "import").at(-1)?.profile, profile(8));
});

test("a newer local edit after a 409 still saves after adopting the other device", async () => {
  const f = fixture();
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(1));
  await put.called.promise;
  f.setCloud(profile(9, "Other device"), 2);
  f.change(profile(2));
  put.gate.resolve();
  await f.sync.idle();
  assert.equal(f.local(), profile(2));
  assert.equal(f.cloud().profile, profile(2));
  assert.equal(f.calls.filter((x) => x.op === "put").at(-1)?.profile, profile(2));
});

test("flush waits for the actual debounce and pending guest PUT", async () => {
  const f = fixture();
  await f.sync.refresh();
  const put = holdPut(f);
  f.change(profile(42));
  const events: string[] = [];
  const originalPut = f.api.updateCloudProfile;
  f.api.updateCloudProfile = async (value, revision, csrf) => {
    events.push("put");
    return originalPut(value, revision, csrf);
  };
  const flushed = loginAfterProfileFlush(() => f.sync.flush(), () => events.push("login"));
  let completed = false;
  void flushed.then(() => { completed = true; });
  await tick();
  assert.equal(completed, false);
  assert.equal(f.calls.some((x) => x.op === "put"), false);
  await put.called.promise;
  await tick();
  assert.equal(completed, false);
  put.gate.resolve();
  await flushed;
  assert.equal(completed, true);
  assert.equal(f.calls.filter((x) => x.op === "put").at(-1)?.profile, profile(42));
  assert.deepEqual(events, ["put", "login"]);
});

test("flush rejects a failed write so login can remain retryable", async () => {
  const f = fixture();
  await f.sync.refresh();
  f.api.updateCloudProfile = async () => { throw new Error("offline"); };
  f.change(profile(43));
  await assert.rejects(f.sync.flush(), /offline/);
  assert.equal(f.sync.getState().phase, "error");
  assert.equal(f.local(), profile(43));
});

test("three concurrent logout callers share one flight and one guest creation", async () => {
  const f = fixture(profile(), profile(), 1, account());
  await f.sync.refresh();
  const gate = deferred<void>();
  const logoutCalled = deferred<void>();
  const originalLogout = f.api.logout;
  f.api.logout = async (csrf) => { logoutCalled.resolve(); await gate.promise; return originalLogout(csrf); };
  const first = f.sync.logoutAndCreateGuest();
  const second = f.sync.logoutAndCreateGuest();
  const third = f.sync.logoutAndCreateGuest();
  assert.equal(first, second);
  assert.equal(second, third);
  await logoutCalled.promise;
  await tick();
  assert.equal(f.calls.some((x) => x.op === "create"), false);
  gate.resolve();
  await Promise.all([first, second, third]);
  await f.sync.idle();
  assert.deepEqual(f.calls.filter((x) => x.op === "logout" || x.op === "create").map((x) => x.op), ["logout", "create"]);
});

test("logout failure rejects and the next call really retries logout and create", async () => {
  const f = fixture(profile(), profile(), 1, account());
  await f.sync.refresh();
  const originalLogout = f.api.logout;
  f.api.logout = async () => { f.calls.push({ op: "logout" }); throw new Error("offline"); };
  await assert.rejects(f.sync.logoutAndCreateGuest(), /offline/);
  assert.equal(f.sync.getState().phase, "error");
  assert.equal(f.sync.getState().session?.account?.id, "account");
  assert.equal(f.local(), profile());
  f.api.logout = originalLogout;
  await f.sync.logoutAndCreateGuest();
  await f.sync.idle();
  assert.deepEqual(f.calls.filter((x) => x.op === "logout" || x.op === "create").map((x) => x.op), ["logout", "logout", "create"]);
  assert.equal(f.sync.getState().session?.guest, true);
  assert.equal(f.local(), profile());
});
