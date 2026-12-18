// The server owns the player profile; IndexedDB is only its current-device
// cache. All profile mutations enter this one debounced, single-flight queue.

import { t as tr } from "../i18n/t.ts";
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
 * A small serial state machine. A local change is dirty until its exact JSON
 * has been accepted by the server. A 409 adopts the server's latest non-empty
 * profile and reports that replacement; it never blindly imports an empty
 * guest over the account's existing save.
 */
export class ProfileSync {
  private readonly api: ProfileSyncApi;
  private readonly read: () => string | null;
  private readonly adopt: (json: string) => void;
  private readonly delay: number;
  private current: string | null;
  private server: string | null = null;
  private revision = 0;
  private session: AuthSession | null = null;
  private started = false;
  private refreshRequested = false;
  private revisionQueued = 0;
  private handledQueuedRevision = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private running: Promise<void> | null = null;
  private listeners = new Set<() => void>();
  private state: ProfileSyncState = { session: null, phase: "loading", synced: false, error: "", notice: "" };

  constructor(opts: {
    read: () => string | null;
    adopt: (json: string) => void;
    api?: ProfileSyncApi;
    delay?: number;
  }) {
    this.read = opts.read;
    this.adopt = opts.adopt;
    this.api = opts.api ?? defaultApi;
    this.delay = opts.delay ?? 400;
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
    this.revisionQueued++;
    this.current = this.read();
    this.refreshRequested = true;
    this.schedule(0);
  }

  /** Called by every store mutation, not only by the Account menu. */
  changed(json: string | null): void {
    this.current = json;
    this.revisionQueued++;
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

  /** A refresh also reads the server, which is how menu opens and reloads
   *  pick up another device's progress. No live push/websocket is implied. */
  refresh = (): Promise<void> => {
    this.start();
    if (this.timer !== undefined) clearTimeout(this.timer);
    this.timer = undefined;
    this.refreshRequested = true;
    this.revisionQueued++;
    return this.kick();
  };

  idle(): Promise<void> {
    return this.running ?? Promise.resolve();
  }

  private kick(): Promise<void> {
    if (this.running) {
      // Return a promise that includes work queued while the request runs;
      // returning the old promise here made refresh/logout settle too early.
      return this.running.then(() => this.running ?? Promise.resolve());
    }
    this.running = this.run().finally(() => {
      this.running = null;
      // A refresh or mutation arriving during an in-flight request is queued
      // rather than forgotten by the one-shot request.
      if (this.handledQueuedRevision !== this.revisionQueued && this.current !== null && !this.state.error) {
        this.schedule(0);
      } else if (this.current !== null && this.current !== this.server && !this.state.error) this.schedule(0);
    });
    return this.running;
  }

  private async run(): Promise<void> {
    if (!this.session || this.refreshRequested) this.publish({ phase: "loading", error: "" });
    else this.publish({ phase: "saving", error: "" });
    try {
      // Capture the queue marker at entry, not after every individual HTTP
      // request; a failed write must not spin on a stale `changed` marker.
      this.handledQueuedRevision = this.revisionQueued;
      if (!this.session || this.refreshRequested) await this.readServer();
      while (this.current !== null) {
        // If a menu opened after the last read, honor its refresh before a
        // write instead of using a stale baseRevision.
        if (this.refreshRequested) await this.readServer();
        if (this.server === null) {
          const csrf = this.session?.csrfToken;
          if (!csrf) throw new Error(tr("account.networkError"));
          const sent = this.current;
          const result = await this.api.importCloudProfile(sent, csrf);
          this.revision = result.revision;
          this.server = rawProfile(result.profile) ?? sent;
        } else if (this.current !== this.server) {
          const csrf = this.session?.csrfToken;
          if (!csrf) throw new Error(tr("account.networkError"));
          const sent = this.current;
          const result = await this.api.updateCloudProfile(sent, this.revision, csrf);
          this.revision = result.revision;
          this.server = sent;
        } else break;
        this.publish({ session: this.session, phase: "saving", synced: this.current === this.server, error: "" });
      }
      if (this.refreshRequested) {
        await this.readServer();
        while (this.current !== null && this.current !== this.server && !this.refreshRequested) {
          const csrf = this.session?.csrfToken;
          if (!csrf) throw new Error(tr("account.networkError"));
          const sent = this.current;
          const result = this.server === null
            ? await this.api.importCloudProfile(sent, csrf)
            : await this.api.updateCloudProfile(sent, this.revision, csrf);
          this.revision = result.revision;
          this.server = rawProfile("profile" in result ? result.profile : sent) ?? sent;
        }
      }
      this.publish({ session: this.session, phase: "saved", synced: this.current === null || this.current === this.server, error: "" });
    } catch (error) {
      if ((error as { status?: number })?.status === 409) {
        try {
          await this.adoptLatest();
          this.publish({ session: this.session, phase: "saved", synced: this.current === null || this.current === this.server, error: "" });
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
    let session = await this.api.getSession();
    if (!session.account) session = await this.api.createGuest();
    const cloud = await this.api.getCloudProfile();
    // auth_session contains the same retained account copy as /api/profile.
    // The fallback is for an existing login whose profile is absent from the
    // second response only; never confuse an old guest's cache with it.
    if (cloud.profile == null && session.authenticated && session.profile != null) {
      cloud.profile = session.profile;
      cloud.revision = 0;
    }
    this.session = session;
    const remote = rawProfile(cloud.profile);
    if (remote !== null) {
      this.revision = cloud.revision;
      // A login is an account binding, not an upload choice. The account's
      // existing non-empty save always wins. Guests can still finish their
      // pending local write using the latest revision.
      // A refresh/visit has no separate local-vs-cloud choice. If there is
      // an unsaved local edit, report that the authoritative server copy
      // replaced it rather than silently losing it during adoption.
      this.adoptRemote(remote);
    } else {
      this.revision = cloud.revision;
      this.server = null;
    }
    this.publish({ session, phase: "saving", synced: this.current === this.server, error: "" });
    // A notice is not cleared by an unrelated menu refresh. Keep it visible
    // after the 409 was adopted and the user opens the Account menu.
  }

  private async adoptLatest(): Promise<void> {
    const cloud = await this.api.getCloudProfile();
    const remote = rawProfile(cloud.profile);
    this.revision = cloud.revision;
    if (remote === null) {
      // A just-created guest can lose its initial import to a bind race. The
      // local profile is still dirty and must be retried, not discarded.
      this.server = null;
      this.publish({ synced: false });
      return;
    }
    this.adoptRemote(remote);
  }

  private adoptRemote(remote: string): void {
    const replaced = this.current !== remote;
    this.server = remote;
    this.current = remote;
    if (replaced) this.adopt(remote);
    this.publish({
      session: this.session,
      phase: "saved",
      synced: true,
      error: "",
      notice: replaced ? tr("account.adopted") : "",
    });
  }

  /** Logout unbinds the account. The current profile remains on this device
   *  and initializes the new guest; it never becomes an empty device. */
  async logoutAndCreateGuest(): Promise<void> {
    this.start();
    // `idle()` covers an in-flight write, but its finally schedules queued
    // work after resolving. Wait until that follow-up finishes as well.
    for (let i = 0; i < 100; i++) {
      await this.idle();
      if (this.timer === undefined) break;
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    const session = this.session;
    if (!session?.csrfToken) return;
    try {
      if (session.guest) await this.api.guestLogout(session.csrfToken);
      else await this.api.logout(session.csrfToken);
      this.session = await this.api.createGuest();
    } catch (error) {
      this.publish({ session: this.session, phase: "error", synced: this.current === this.server, error: syncError(error) });
      throw error;
    }
    this.server = null;
    this.revision = 0;
    this.refreshRequested = false;
    this.publish({ session: this.session, phase: "saving", synced: false, error: "", notice: tr("account.loggedOut") });
    await this.refresh();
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
export function logoutProfileSync(): Promise<void> { return profileSync.logoutAndCreateGuest(); }
