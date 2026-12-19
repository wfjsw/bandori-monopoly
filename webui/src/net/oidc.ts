// Same-origin OIDC application session. The BFF owns the IdP tokens; the game
// profile remains in the local store and is never imported implicitly.

import { t as tr } from "../i18n/t.ts";
import { profileBase } from "./profile.ts";

export interface AccountView {
  id?: string;
  name?: string;
  displayName?: string;
  playerName?: string;
  email?: string;
}

export interface AuthSession {
  authenticated: boolean;
  guest?: boolean;
  account?: AccountView;
  /** Opaque server-side session; preferred over a cross-origin cookie. */
  token?: string;
  csrfToken?: string;
  profile?: unknown;
}

export interface CloudProfile {
  profile: unknown;
  revision: number;
  accountId?: string;
}

export interface ImportProfileResult {
  profile: unknown;
  revision: number;
  conflict?: boolean;
}

export class ApiError extends Error {
  readonly status: number;

  constructor(status: number) {
    super(tr("account.requestError", { status }));
    this.name = "ApiError";
    this.status = status;
  }
}

/** A path only: never allow a login return to become an external redirect. */
export function safeLocalPath(value: string): string {
  const path = value.trim();
  if (!path.startsWith("/") || path.startsWith("//") || path.includes("\\")) return "/";
  try {
    const url = new URL(path, "http://local.invalid");
    return url.origin === "http://local.invalid" ? url.pathname + url.search + url.hash : "/";
  } catch {
    return "/";
  }
}

/** Drop reserved `session_id` parameters from a local return path. */
export function stripSessionIdPath(path: string): string {
  const local = safeLocalPath(path);
  try {
    const url = new URL(local, "http://local.invalid");
    if (!url.searchParams.has("session_id")) return local;
    url.searchParams.delete("session_id");
    return url.pathname + url.search + url.hash;
  } catch {
    return "/";
  }
}

export function loginUrl(returnTo: string): string {
  const params = new URLSearchParams({ return_to: stripSessionIdPath(returnTo) });
  if (typeof location !== "undefined" && location.origin && location.origin !== "null") {
    // Server validates this against its exact BM_APP_ORIGIN allowlist so a
    // Pages preview returns to its own origin; absent keeps the first origin.
    params.set("app_origin", location.origin);
  }
  return `${profileBase()}/api/auth/login?${params.toString()}`;
}

export function login(): void {
  const current = location.pathname + location.search + location.hash;
  location.assign(loginUrl(current));
}

export const PROFILE_SESSION_PREFIX = "bm.profileSession:";

export function profileSessionKey(): string {
  return PROFILE_SESSION_PREFIX + (profileBase() || "local");
}

/** Opaque session token shared with upload/profile helpers. */
export function profileToken(): string {
  try {
    return localStorage.getItem(profileSessionKey()) || "";
  } catch {
    return "";
  }
}

function saveToken(value: string): void {
  try {
    if (value) localStorage.setItem(profileSessionKey(), value);
  } catch {
    // Storage can be unavailable (private mode / blocked cookies).
  }
}

function clearToken(): void {
  try {
    localStorage.removeItem(profileSessionKey());
  } catch {
    // Nothing to clear when storage is unavailable.
  }
}

/** Remove the one-time query token from the URL without reloading. */
export function consumeSessionId(): void {
  if (typeof location === "undefined") return;
  const url = new URL(location.href);
  const values = url.searchParams.getAll("session_id").map((value) => value.trim()).filter(Boolean);
  // The server appends its own session_id after stripping any existing ones.
  // Taking the last non-empty value stays correct for older bundles that
  // appended a second token, while every occurrence is deleted below.
  const value = values.at(-1) ?? "";
  if (!url.searchParams.has("session_id")) return;
  if (value) saveToken(value);
  url.searchParams.delete("session_id");
  if (typeof history !== "undefined" && typeof history.replaceState === "function") {
    history.replaceState(null, "", url.pathname + url.search + url.hash);
  }
}

async function requestJson<T>(path: string, init: RequestInit = {}): Promise<T> {
  const bearer = profileToken();
  const response = await fetch(`${profileBase()}${path}`, {
    ...init,
    credentials: "include",
    headers: { ...(bearer ? { Authorization: `Bearer ${bearer}` } : {}), ...init.headers },
  });
  if (!response.ok) throw new ApiError(response.status);
  return (await response.json()) as T;
}

export async function getSession(): Promise<AuthSession> {
  consumeSessionId();
  const session = await requestJson<AuthSession>("/api/auth/session");
  if (session.token) saveToken(session.token);
  if (typeof session.authenticated !== "boolean") throw new Error(tr("account.invalidResponse"));
  return session;
}

export async function createGameTicket(): Promise<{ ticket: string; expiresIn: number }> {
  return requestJson<{ ticket: string; expiresIn: number }>("/api/auth/game-ticket", { method: "POST" });
}

export async function createGuest(): Promise<AuthSession> {
  const session = await requestJson<AuthSession>("/api/auth/guest", { method: "POST" });
  if (session.token) saveToken(session.token);
  return session;
}

export async function getCloudProfile(): Promise<CloudProfile> {
  return requestJson<CloudProfile>("/api/profile");
}

export async function importCloudProfile(profile: unknown, csrfToken: string): Promise<ImportProfileResult> {
  return requestJson<ImportProfileResult>("/api/auth/profile/import", {
    method: "POST",
    headers: { "X-CSRF-Token": csrfToken, "Content-Type": "application/json" },
    body: JSON.stringify({ profile: typeof profile === "string" ? profile : JSON.stringify(profile) }),
  });
}

export async function updateCloudProfile(profile: unknown, baseRevision: number, csrfToken: string): Promise<{ revision: number }> {
  return requestJson<{ revision: number }>("/api/profile", {
    method: "PUT",
    headers: { "X-CSRF-Token": csrfToken, "Content-Type": "application/json" },
    body: JSON.stringify({ profile: typeof profile === "string" ? profile : JSON.stringify(profile), baseRevision }),
  });
}

export async function guestLogout(csrfToken: string): Promise<{ ok: boolean }> {
  const result = await requestJson<{ ok: boolean }>("/api/auth/guest/logout", { method: "POST", headers: { "X-CSRF-Token": csrfToken } });
  clearToken();
  return result;
}

export async function logout(csrfToken: string): Promise<{ ok: boolean }> {
  const result = await requestJson<{ ok: boolean }>("/api/auth/logout", {
    method: "POST",
    headers: { "X-CSRF-Token": csrfToken },
  });
  clearToken();
  return result;
}
