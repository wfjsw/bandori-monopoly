// The server owns the player profile; IndexedDB is only its current-device
// cache. All profile mutations enter this one debounced, single-flight queue.

import { t as tr } from "../i18n/t.ts";
import { invalidateGameSession } from "../net/api.ts";
import { toast } from "../ui/Toast";
import {
  createGuest, getCloudProfile, getSession, guestLogout, importCloudProfile,
  logout, updateCloudProfile, type AuthSession, type CloudProfile,
} from "../net/oidc";

export type SyncPhase = "loading" | "saving" | "saved" | "error";

export interface ProfileSyncState {
  session: AuthSession | null;
  phase: SyncPhase;
  /** True only after the server accepted the current cache, or it was adopted. */
  synced: boolean;
  error: string;
  notice: string;
}

export interface ProfileSyncApi {
  getSession(): Promise<AuthSession>;
  createGuest(): Promise<AuthSession>;
  getCloudProfile(): Promise<CloudProfile>;
  importCloudProfile(profile: unknown, csrfToken: string): Promise<{ profile: unknown; revision: number }>;
  updateCloudProfile(profile: unknown, baseRevision: number, csrfToken: string): Promise<{ revision: number }>;
  guestLogout(csrfToken: string): Promise<{ ok: boolean }>;
  logout(csrfToken: string): Promise<{ ok: boolean }>;
}

const defaultApi: ProfileSyncApi = {
  getSession, createGuest, getCloudProfile, importCloudProfile,
  updateCloudProfile, guestLogout, logout,
};

function rawProfile(value: unknown): string | null {
  return value == null ? null : typeof value === "string" ? value : JSON.stringify(value);
}

function syncError(error: unknown): string {
  return error instanceof Error ? error.message : tr("account.networkError");
}

/**
 * `current` is the store snapshot. `dirty` is explicit local lineage: adopting
 * a server value does not mark a local edit dirty. `lastConfirmedServer` and
 * `revision` describe the same server generation. Every refresh captures its
 * local generation before awaiting I/O, so an old response can never roll back
 * an edit which happened while that response was in flight.
 */
export class ProfileSync {
  private readonly api: ProfileSyncApi;
  private readonly read: () => string | null;
  private readonly adopt: (json: string) => void;
  private readonly delay: number;
  private current: string | null;
  private dirty = false;
  private lastConfirmedServer: string | null = null;
  private revision = 0;
  private session: AuthSession | null = null;
  private started = false;
  private refreshRequested = false;
  private readonly invalidateGame: () => void;
  private localGeneration = 0;
  private refreshGeneration = 0;
  private queueVersion = 0;
  private handledQueueVersion = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private running: Promise<void> | null = null;
  private chain: Promise<void> = Promise.resolve();
  private logoutRequested = false;
  private logoutFlight: {
    promise: Promise<void>;
    resolve: () => void;
    reject: (error: unknown) => void;
  } | null = null;
  private listeners = new Set<() => void>();
  private state: ProfileSyncState = { session: null, phase: "loading", synced: false, error: "", notice: "" };

  constructor(opts: {
    read: () => string | null;
    adopt: (json: string) => void;
    api?: ProfileSyncApi;
    delay?: number;
    invalidateGame?: () => void;
  }) {
    this.read = opts.read;
    this.adopt = opts.adopt;
    this.api = opts.api ?? defaultApi;
    this.delay = opts.delay ?? 400;
    this.invalidateGame = opts.invalidateGame ?? invalidateGameSession;
    this.current = opts.read();
  }

  getState = (): ProfileSyncState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  private publish(patch: Partial<ProfileSyncState>): void {
    const previous = this.state;
    this.state = { ...previous, ...patch };
    this.listeners.forEach((listener) => listener());
    if (this.state.notice && this.state.notice !== previous.notice) toast(this.state.notice);
    if (this.state.error && this.state.error !== previous.error) toast(this.state.error, "error");
  }

  start(): void {
    if (this.started) return;
    this.started = true;
    this.current = this.read();
    this.refreshRequested = true;
    void this.kick();
  }

  /** Called by every store mutation, not only by the Account menu. */
  changed(json: string | null): void {
    this.current = json;
    this.dirty = true;
    this.localGeneration++;
    this.queueVersion++;
    if (!this.started) return;
    this.publish({ synced: false, error: "" });
    this.schedule(this.delay);
  }

  private schedule(delay: number): void {
    if (!this.started || this.current === null) return;
    if (this.timer !== undefined) clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      this.timer = undefined;
      void this.kick();
    }, delay);
  }

  /** Menu opens/reloads read the server; no live push/websocket is implied. */
  refresh = (): Promise<void> => {
    this.start();
    this.refreshRequested = true;
    this.refreshGeneration++;
    this.queueVersion++;
    if (!this.running) {
      if (this.timer !== undefined) clearTimeout(this.timer);
      this.timer = undefined;
    }
    return this.kick();
  };

  /** Wait for work already queued, including a debounce timer. */
  async idle(): Promise<void> {
    let previous: Promise<void>;
    do {
      previous = this.chain;
      await previous;
      if (this.timer !== undefined) await new Promise((resolve) => setTimeout(resolve, 0));
    } while (previous !== this.chain || this.running || this.timer !== undefined);
  }

  /** Resolve the real debounce and all queued writes; surface unsaved errors. */
  async flush(): Promise<void> {
    await this.idle();
    if (this.state.phase === "error") throw new Error(this.state.error || tr("account.networkError"));
  }

  /** A single promise chain represents the current run plus all follow-ups. */
  private kick(): Promise<void> {
    if (!this.running) {
      const running = this.run().finally(() => {
        if (this.running === running) this.running = null;
        if (this.handledQueueVersion !== this.queueVersion && (this.dirty || this.refreshRequested || this.logoutRequested) && this.current !== null && !this.state.error) {
          this.schedule(0);
          // Include work queued by the timer in callers of the previous kick.
          this.chain = this.chain.then(() => this.running ?? new Promise<void>((resolve) => {
            const check = (): void => { if (this.running) void this.running.then(check); else if (this.timer === undefined) resolve(); else setTimeout(check, 0); };
            check();
          }));
        }
      });
      this.running = running;
    }
    this.chain = this.chain.then(() => this.running ?? Promise.resolve());
    return this.chain;
  }

  /** The only save path: optional refresh, one write, then repeat if queued. */
  private async run(): Promise<void> {
    this.handledQueueVersion = this.queueVersion;
    const handledRefresh = this.refreshGeneration;
    this.publish({ phase: this.refreshRequested || !this.session ? "loading" : "saving", error: "" });
    let writeGeneration: number | null = null;
    try {
      if (!this.session || this.refreshRequested) await this.readServer();
      if (this.logoutRequested) await this.finishLogout();
      if (this.refreshRequested && this.refreshGeneration !== handledRefresh) await this.readServer();

      if (this.current !== null && this.dirty && !this.refreshRequested && !this.logoutRequested) {
        const csrf = this.session?.csrfToken;
        if (!csrf) throw new Error(tr("account.networkError"));
        const sent = this.current;
        const sentGeneration = this.localGeneration;
        writeGeneration = sentGeneration;
        if (this.lastConfirmedServer === null) {
          const result = await this.api.importCloudProfile(sent, csrf);
          this.lastConfirmedServer = rawProfile(result.profile) ?? sent;
          this.revision = result.revision;
        } else {
          const result = await this.api.updateCloudProfile(sent, this.revision, csrf);
          this.lastConfirmedServer = sent;
          this.revision = result.revision;
        }
        // A later edit remains dirty even if it happens to equal the sent JSON.
        if (this.localGeneration === sentGeneration) this.dirty = false;
      }
      this.publish({ session: this.session, phase: "saved", synced: !this.dirty && !this.refreshRequested && !this.logoutRequested, error: "" });
    } catch (error) {
      if ((error as { status?: number })?.status === 409) {
        try {
          await this.adoptLatest(writeGeneration);
          this.publish({ session: this.session, phase: "saved", synced: !this.dirty && !this.refreshRequested, error: "" });
        } catch (latestError) {
          this.publish({ session: this.session, phase: "error", synced: false, error: syncError(latestError) });
        }
      } else {
        // Keep the dirty local cache. Never present a failed PUT as saved.
        this.publish({ session: this.session, phase: "error", synced: false, error: syncError(error) });
      }
    }
  }

  private async readServer(): Promise<void> {
    this.refreshRequested = false;
    const startedGeneration = this.localGeneration;
    const startedDirty = this.dirty;
    let session = await this.api.getSession();
    if (!session.account) session = await this.api.createGuest();
    const cloud = await this.api.getCloudProfile();
    // auth_session contains the same retained account copy as /api/profile.
    if (cloud.profile == null && session.authenticated && session.profile != null) {
      cloud.profile = session.profile;
      cloud.revision = 0;
    }
    const previousIdentity = this.session?.account?.id;
    const identityChanged = previousIdentity !== session.account?.id;
    const accountBinding = this.session === null ? session.authenticated : identityChanged;
    this.session = session;
    const remote = rawProfile(cloud.profile);
    const confirmedRevision = this.revision;
    const newerRemote = this.lastConfirmedServer !== null && cloud.revision > confirmedRevision;
    this.revision = cloud.revision;
    if (remote === null) {
      // A null account profile means no server save yet. An ordinary guest
      // refresh must not resurrect a stale null over a confirmed local save.
      if (identityChanged || this.lastConfirmedServer === null) this.lastConfirmedServer = null;
      if (identityChanged) this.dirty = this.current !== null;
    } else {
      this.lastConfirmedServer = remote;
      const preserveDirty = startedDirty || this.localGeneration !== startedGeneration;
      // Account binding always prefers the account's existing save, even when
      // the device has a dirty new guest. Same-account refreshes preserve local
      // dirty work unless the server revision has genuinely advanced.
      const currentOrNewer = cloud.revision >= confirmedRevision || this.lastConfirmedServer === null;
      if (accountBinding) this.adoptRemote(remote);
      else if ((!preserveDirty && currentOrNewer) || newerRemote) this.adoptRemote(remote, preserveDirty);
    }
    this.publish({ session, phase: "saving", synced: !this.dirty, error: "" });
  }

  private async adoptLatest(writeGeneration: number | null): Promise<void> {
    const cloud = await this.api.getCloudProfile();
    const remote = rawProfile(cloud.profile);
    this.revision = cloud.revision;
    if (remote === null) {
      this.lastConfirmedServer = null;
      this.dirty = this.current !== null;
      this.publish({ synced: false });
      return;
    }
    this.lastConfirmedServer = remote;
    if (writeGeneration !== null && this.localGeneration > writeGeneration) {
      // A newer edit made while the failed request was in flight wins locally;
      // retry it against the just-fetched revision instead of replacing it.
      this.dirty = true;
    } else {
      this.adoptRemote(remote);
    }
  }

  private adoptRemote(remote: string, preserveDirty = false): void {
    const replaced = this.current !== remote;
    this.current = remote;
    // Store adoption calls changed(); that localGeneration is adoption, not a
    // pending overwrite. Refreshing `read()` also keeps the fixture faithful.
    this.adopt(remote);
    this.current = this.read();
    this.dirty = preserveDirty;
    this.publish({
      session: this.session,
      phase: "saved",
      synced: !preserveDirty,
      error: "",
      notice: replaced ? tr("account.adopted") : this.state.notice,
    });
  }

  /** Logout is queued behind the exact PUT snapshot already in flight. */
  logoutAndCreateGuest(): Promise<void> {
    if (this.logoutFlight) return this.logoutFlight.promise;
    this.start();
    let resolve!: () => void;
    let reject!: (error: unknown) => void;
    const promise = new Promise<void>((yes, no) => { resolve = yes; reject = no; });
    const flight = { promise, resolve, reject };
    this.logoutFlight = flight;
    this.logoutRequested = true;
    this.queueVersion++;
    if (!this.running) {
      if (this.timer !== undefined) clearTimeout(this.timer);
      this.timer = undefined;
    }
    void this.kick().then(() => {
      // `run` reports API failures in state; convert them back to a rejected
      // logout operation only after the entire queued follow-up has settled.
      if (this.state.phase === "error") reject(new Error(this.state.error || tr("account.networkError")));
      else resolve();
    }, reject).finally(() => {
      if (this.logoutFlight === flight) this.logoutFlight = null;
    });
    return promise;
  }

  private async finishLogout(): Promise<void> {
    const session = this.session;
    if (!session?.csrfToken) throw new Error(tr("account.networkError"));
    if (session.guest) await this.api.guestLogout(session.csrfToken);
    else await this.api.logout(session.csrfToken);
    // Clear only the old tab's bearer and SSE. The server retains its seat;
    // no new guest inheritance or global bearer revocation is implied.
    this.invalidateGame();
    this.session = await this.api.createGuest();
    this.lastConfirmedServer = null;
    this.revision = 0;
    this.dirty = this.current !== null;
    this.refreshRequested = false;
    this.logoutRequested = false;
    this.publish({ session: this.session, phase: "saving", synced: false, error: "", notice: tr("account.loggedOut") });
  }
}

let readCurrentProfile: (() => string | null) | undefined;
let adoptCurrentProfile: ((json: string) => void) | undefined;

export const profileSync = new ProfileSync({
  read: () => {
    // Avoid a store -> profileSync -> store import cycle. This callback is
    // replaced by store.ts below, so no read happens before it is installed.
    return readCurrentProfile?.() ?? null;
  },
  adopt: (json) => adoptCurrentProfile?.(json),
});

export function bindProfileStore(read: () => string | null, adopt: (json: string) => void): void {
  readCurrentProfile = read;
  adoptCurrentProfile = adopt;
}

export function startProfileSync(): void { profileSync.start(); }
export function refreshProfileSync(): Promise<void> { return profileSync.refresh(); }
export function flushProfileSync(): Promise<void> { return profileSync.flush(); }
export function logoutProfileSync(): Promise<void> { return profileSync.logoutAndCreateGuest(); }
