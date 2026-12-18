// Same-origin OIDC application session. The BFF owns the IdP tokens; the game
// profile remains in the local store and is never imported implicitly.

import { t as tr } from "../i18n/t.ts";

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

export function loginUrl(returnTo: string): string {
  return `/api/auth/login?return_to=${encodeURIComponent(safeLocalPath(returnTo))}`;
}

export function login(): void {
  const current = location.pathname + location.search + location.hash;
  location.assign(loginUrl(current));
}

async function requestJson<T>(path: string, init: RequestInit = {}): Promise<T> {
  const response = await fetch(path, {
    ...init,
    credentials: "same-origin",
    headers: { ...init.headers },
  });
  if (!response.ok) throw new ApiError(response.status);
  return (await response.json()) as T;
}

export async function getSession(): Promise<AuthSession> {
  const session = await requestJson<AuthSession>("/api/auth/session");
  if (typeof session.authenticated !== "boolean") throw new Error(tr("account.invalidResponse"));
  return session;
}

export async function createGameTicket(): Promise<{ ticket: string; expiresIn: number }> {
  return requestJson<{ ticket: string; expiresIn: number }>("/api/auth/game-ticket", { method: "POST" });
}

export async function createGuest(): Promise<AuthSession> {
  return requestJson<AuthSession>("/api/auth/guest", { method: "POST" });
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
  return requestJson<{ ok: boolean }>("/api/auth/guest/logout", { method: "POST", headers: { "X-CSRF-Token": csrfToken } });
}

export async function logout(csrfToken: string): Promise<{ ok: boolean }> {
  return requestJson<{ ok: boolean }>("/api/auth/logout", {
    method: "POST",
    headers: { "X-CSRF-Token": csrfToken },
  });
}
