// REST client and SSE stream for the Rust server (docs/SERVER.md).

import type { Msg } from "../i18n/msg";
import type { BotMentality, ClockSettings, Command, MatchEvent, MatchView, RoomInfo, ScoreWeights } from "../core/types";
import { gameUrl, serverBase, subscribeServer } from "./server";
import { kv } from "../core/kv.ts";
import { createGameTicket } from "./oidc.ts";

/** Last tab-independent session per server (recovered when a tab closes). */
const sessions = kv("session");

/** One game server's advertised rule build (`GET /api/builds`). */
export interface BuildView {
  id: string;
  name: string;
  description: string;
  rulesetSha256: string | null;
  cards: number;
  default: boolean;
}

/** One seat in an archived match (`GET /api/rooms/{id}/records`). */
export interface ArchivedSeat {
  member: number;
  player: string;
  bot: boolean;
  persona: string;
  rank: number;
  score: number;
}

/** A finished match's durable archive entry (`docs/SERVER.md` §Match records). */
export interface ArchivedMatch {
  id: string;
  room: string;
  created: string;
  ended: boolean;
  reason: string;
  rounds: number;
  total_ticks: string;
  seats: ArchivedSeat[];
  members: number[];
}

/**
 * Game-server sessions are per server: the same browser may hold a different
 * token (and a different seat) on each one. The classic origin keeps the bare
 * `bm.token` key; every other server gets its own suffixed key.
 */
function tokenKey(): string {
  const b = serverBase();
  return b ? `bm.token:${b}` : "bm.token";
}

let token = globalThis.sessionStorage?.getItem(tokenKey()) ?? "";
let ticketGeneration = 0;
let ticketFlight: Promise<{ ticket: string; generation: number }> | null = null;
let refreshFlight: Promise<boolean> | null = null;
const invalidationListeners = new Set<() => void>();
let tokenServer = serverBase();

/** Re-read the tab's token after the stored server has hydrated (boot). */
export function initToken(): void {
  tokenServer = serverBase();
  token = sessionStorage.getItem(tokenKey()) ?? "";
}
subscribeServer(() => {
  if (serverBase() === tokenServer) return;
  // A switch must not carry the old server's token anywhere -- not in memory,
  // not as a request header. `ensureSession` mints (or recovers) one on the
  // new server.
  tokenServer = serverBase();
  token = "";
  ticketGeneration++;
});

/** Catch a server switch that happened without the subscribe callback (tests,
 *  or a storage write from elsewhere) before a call reads `token`. */
function syncToken(): void {
  if (serverBase() !== tokenServer) {
    tokenServer = serverBase();
    token = "";
    ticketGeneration++;
  }
}

async function gameTicket(): Promise<{ ticket: string; generation: number }> {
  if (!ticketFlight) {
    const generation = ++ticketGeneration;
    const inner = createGameTicket().then((r) => ({ ticket: r.ticket, generation }));
    const flight = inner.finally(() => {
      // An old flight may finish after invalidation and a new flight started.
      if (ticketFlight === flight) ticketFlight = null;
    });
    ticketFlight = flight;
  }
  return ticketFlight;
}

/** A new opaque bearer for the current BFF account. This also handles a 401
 * after a cookie-login/change: a new ticket can never be a profile cookie. */
async function refreshSession(player: string, character = "", cnId = ""): Promise<boolean> {
  if (!refreshFlight) {
    const inner = (async () => {
      const { ticket, generation } = await gameTicket();
      const r = await call<{ token: string; accountId: string }>("POST", "/api/session", { player, persona: character, cnId, ticket });
      // Logout while the exchange was in flight must not restore the old
      // account's bearer. Its seat remains owned by that account.
      if (!r.ok || !r.data || generation !== ticketGeneration) return false;
      token = r.data.token;
      const key = tokenKey();
      sessionStorage.setItem(key, token);
      sessions.set(key, token);
      return true;
    })();
    const flight = inner.finally(() => { if (refreshFlight === flight) refreshFlight = null; });
    refreshFlight = flight;
  }
  return refreshFlight;
}

export interface Result<T> {
  ok: boolean;
  data?: T;
  /** Server message (localizable), or a transport-level one from `msg`. */
  error?: Msg;
  reason?: string;
  status?: number;
}

/** Client-side transport errors, as messages (game namespace). */
const msg = (k: string, a?: Msg["a"]): Msg => (a ? { k, a } : { k });

let currentPlayer = "";
let currentCharacter = "";
let currentCnId = "";
async function call<T>(method: "GET" | "POST", path: string, body?: unknown): Promise<Result<T>> {
  syncToken();
  const result = await callOnce<T>(method, path, body);
  if (result.ok || path === "/api/session" || !currentPlayer || result.status !== 401) return result;
  // HTTP status is authoritative: the server error is often the string
  // "err.unauthorized", not a Msg object. Retry the request exactly once.
  return (await refreshSession(currentPlayer, currentCharacter, currentCnId)) ? callOnce<T>(method, path, body) : result;
}

async function callOnce<T>(method: "GET" | "POST", path: string, body?: unknown): Promise<Result<T>> {
  try {
    const r = await fetch(gameUrl(path), {
      method,
      credentials: "same-origin",
      headers: { ...(token ? { Authorization: `Bearer ${token}` } : {}), ...(body !== undefined ? { "Content-Type": "application/json" } : {}) },
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const data = await r.json().catch(() => null);
    if (!r.ok) return { ok: false, error: data?.error ?? msg("err.http", { status: { i: r.status } }), reason: data?.reason ?? undefined, status: r.status };
    return { ok: true, data: data as T };
  } catch {
    return { ok: false, error: msg("err.offline") };
  }
}

/** Make sure this tab has a server session for the current verified account.
 * Display names are deliberately not used to decide whether a bearer is valid.
 * The server reuses the current account's opaque session, so tabs/devices
 * share one seat and old guest bearers remain valid through account binding.
 */
export async function ensureSession(player: string, character = "", cnId = ""): Promise<boolean> {
  syncToken();
  currentPlayer = player;
  currentCharacter = character;
  currentCnId = cnId;
  const { ticket, generation } = await gameTicket();
  if (generation !== ticketGeneration) return false;
  const r = await call<{ token: string; accountId: string }>("POST", "/api/session", { player, persona: character, cnId, ticket });
  if (!r.ok || !r.data || generation !== ticketGeneration) return false;
  token = r.data.token;
  const key = tokenKey();
  sessionStorage.setItem(key, token);
  sessions.set(key, token);
  return true;
}

/** Clear the account-bound bearer after logout without changing the seat.
 * The old account retains its seat; the newly created guest gets a new one.
 */
export function invalidateGameSession(): void {
  token = "";
  currentPlayer = "";
  currentCharacter = "";
  currentCnId = "";
  sessionStorage.removeItem(tokenKey());
  sessions.set(tokenKey(), "");
  ticketGeneration++;
  // Never share a ticket minted for the invalidated identity with the next
  // guest. The flight's conditional cleanup keeps this new flight intact.
  ticketFlight = null;
  refreshFlight = null;
  invalidationListeners.forEach((listener) => listener());
}

/** Logout closes this tab's SSE without leaving the old account's room seat. */
function onGameSessionInvalidated(listener: () => void): () => void {
  invalidationListeners.add(listener);
  return () => { invalidationListeners.delete(listener); };
}

type BinaryResult = { ok: true; bytes: Uint8Array; filename: string } | { ok: false; error: Msg; status: number };
async function recordDownload(path: string, fallback: string): Promise<BinaryResult> {
  syncToken();
  const download = async (): Promise<BinaryResult> => {
    try {
      const r = await fetch(gameUrl(path), {
        credentials: "same-origin",
        headers: token ? { Authorization: `Bearer ${token}` } : {},
      });
      if (!r.ok) {
        const data = await r.json().catch(() => null);
        return { ok: false, error: data?.error ?? msg("err.http", { status: { i: r.status } }), status: r.status };
      }
      const disp = r.headers.get("content-disposition") ?? "";
      const named = /filename="([^"]+)"/.exec(disp)?.[1];
      return { ok: true, bytes: new Uint8Array(await r.arrayBuffer()), filename: named || fallback };
    } catch {
      return { ok: false, error: msg("err.offline"), status: 0 };
    }
  };
  const result = await download();
  if (result.ok || result.status !== 401 || !currentPlayer) return result;
  return (await refreshSession(currentPlayer, currentCharacter, currentCnId)) ? download() : result;
}

export const api = {
  health: () => call<{ version: string; rooms: number; builds?: number }>("GET", "/api/health"),
  session: () => call<{ room: string | null; member: number }>("GET", "/api/session"),
  /** The rule builds this server offers. Older servers 404 the route. */
  builds: () => call<BuildView[]>("GET", "/api/builds"),
  rooms: () => call<RoomInfo[]>("GET", "/api/rooms"),
  createRoom: (o: { name: string; ranked: boolean; maxPlayers: number; password: string; weights?: ScoreWeights; clock?: ClockSettings; build?: string }) => call<{ room: RoomInfo; you: number }>("POST", "/api/rooms", o),
  /**
   * Join (or rejoin) a room. `spectate` takes a watcher's place instead of a
   * seat: allowed while the room is playing or full, still gated by the
   * password. The reply's `you` is the room member id (a spectator id is never
   * a seat id).
   */
  join: (id: string, password = "", spectate = false) =>
    call<{ room: RoomInfo; you: number }>("POST", `/api/rooms/${id}/join`, { password, version: "9", spectate }),
  ready: (id: string, on: boolean) => call<RoomInfo>("POST", `/api/rooms/${id}/ready`, { on }),
  bot: (id: string, op: "add" | "remove", member = 0, mentality: BotMentality = "standard") =>
    call<RoomInfo>("POST", `/api/rooms/${id}/bots`, { op, member, mentality }),
  weights: (id: string, w: ScoreWeights) => call<RoomInfo>("POST", `/api/rooms/${id}/weights`, w),
  setClock: (id: string, c: ClockSettings) => call<RoomInfo>("POST", `/api/rooms/${id}/clock`, c),
  start: (id: string, force: boolean) => call<RoomInfo>("POST", `/api/rooms/${id}/start`, { force }),
  /** This seat's commit-reveal nonce (32 random bytes, hex) -- `docs/FAIRNESS.md`. */
  nonce: (id: string, nonce: string) => call<RoomInfo>("POST", `/api/rooms/${id}/nonce`, { nonce }),
  leave: (id: string) => call<unknown>("POST", `/api/rooms/${id}/leave`, {}),
  roomState: (id: string) => call<{ room: RoomInfo; you: number; game: MatchView | null }>("GET", `/api/rooms/${id}/state`),
  /**
   * The match's retained events after `since`, oldest first -- the log's
   * history seed. The engine keeps a tail, so `0` is "as far back as it still
   * has". Public to anyone in the room, spectators included.
   */
  events: (id: string, since = 0) => call<MatchEvent[]>("GET", `/api/rooms/${id}/events?since=${since}`),
  act: (id: string, cmd: Command) => call<unknown>("POST", `/api/rooms/${id}/act`, cmd),
  /**
   * The acting seat's animation queue drained for state version `seq`.
   * Releases the turn-clock hold (a 10s cap starts the clock anyway).
   * Ignored by the server when stale; never sent in replay / solo.
   */
  animDone: (id: string, seq: number) => call<{ ok: true; released: boolean }>("POST", `/api/rooms/${id}/anim-done`, { seq }),
  /**
   * This seat has the rolled turn order on screen. The order phase ends once
   * every seat with a client has acked; a 4s cap covers the rest. Ignored
   * when stale; never sent in replay / solo.
   */
  orderReady: (id: string) => call<{ ok: true; ready: boolean }>("POST", `/api/rooms/${id}/order-ready`, {}),
  /**
   * The last finished match's `.bdrec` (docs/SERVER.md). The full record
   * reveals every hand, so the server answers 409 `err.record.live` while the
   * room is playing, 403 `err.record.forbidden` to anyone who was not in it,
   * and 404 `err.record.none` when there is nothing sealed yet. The body is a
   * zstd-framed `.bdrec` (`Content-Type: application/zstd`); older stores may
   * answer plain JSON. The engine's `from_record_bytes` sniffs the magic.
   */
  record: (id: string) => recordDownload(`/api/rooms/${id}/record`, `bdrec-${id}.bdrec`),
  /**
   * The room's durable archive of finished matches, newest first, narrowed to
   * the caller's own seats (`docs/SERVER.md` §Match records). Metadata only;
   * `archivedRecord` fetches one.
   */
  records: (id: string) => call<{ records: ArchivedMatch[] }>("GET", `/api/rooms/${id}/records`),
  /** One archived match's `.bdrec`, same body/headers as `record`. */
  archivedRecord: (id: string, match: string) => recordDownload(`/api/rooms/${id}/records/${match}`, `bdrec-${id}-${match}.bdrec`),
  /**
   * One NTP-style clock sample (`docs/SERVER.md` §Turn clock). `t1` is the
   * caller's `performance.now()` at send; the server stamps `t2` at receive
   * and `t3` just before replying, on the same monotonic clock the turn
   * deadlines use.
   */
  clock: (t1: number) => call<{ t1: number; t2: number; t3: number }>("POST", "/api/clock", { t1 }),
};

export interface StreamHandlers {
  room(r: RoomInfo): void;
  match(v: MatchView): void;
  event(e: MatchEvent): void;
  dissolve(reason: Msg): void;
  status(connected: boolean): void;
}

/**
 * The room's SSE stream. The browser reconnects by itself after a dropped
 * connection, but gives up for good when the reconnect gets an HTTP error --
 * which is exactly what a server restart looks like behind a proxy (502 while
 * it boots). So once the source is `CLOSED` we reopen it ourselves, with
 * backoff, resuming from the last event id seen.
 */
export function openStream(roomId: string, h: StreamHandlers): () => void {
  syncToken();
  let es: EventSource | null = null;
  let stopped = false;
  let lastId = "";
  let retry = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const reopen = (delay: number) => {
    if (stopped) return;
    clearTimeout(timer);
    timer = setTimeout(connect, delay);
  };
  const connect = () => {
    if (stopped) return;
    if (retry > 0 && currentPlayer) {
      retry = 0;
      void refreshSession(currentPlayer, currentCharacter, currentCnId).then(() => {
        if (!stopped) connect();
      });
      return;
    }
    const q = `token=${encodeURIComponent(token)}` + (lastId ? `&lastEventId=${encodeURIComponent(lastId)}` : "");
    const src = new EventSource(gameUrl(`/api/rooms/${roomId}/stream?${q}`));
    es = src;
    const on = <T>(name: string, f: (v: T) => void) =>
      src.addEventListener(name, (e) => {
        const m = e as MessageEvent;
        try {
          f(JSON.parse(m.data));
          // Advance the resume cursor only after the handler accepted the
          // event. A failed walk continuation must be replayed on reconnect.
          if (m.lastEventId) lastId = m.lastEventId;
        } catch (err) {
          console.error(name, err);
          h.status(false);
          // EventSource would otherwise continue with the next event and
          // skip the failed one. Close it now so the cursor is retried.
          src.close();
          reopen(0);
        }
      });
    on<RoomInfo>("room", h.room);
    on<MatchView>("match", h.match);
    on<MatchEvent>("event", h.event);
    on<{ reason: Msg }>("dissolve", (d) => {
      stopped = true;
      h.dissolve(d.reason);
      src.close();
    });
    src.onopen = () => {
      retry = 0;
      h.status(true);
    };
    src.onerror = () => {
      h.status(false);
      if (stopped || src.readyState !== EventSource.CLOSED) return;
      reopen(Math.min(5000, 500 * 2 ** retry++));
    };
  };
  const invalidate = onGameSessionInvalidated(() => {
    stopped = true;
    clearTimeout(timer);
    es?.close();
  });
  connect();
  return () => {
    stopped = true;
    clearTimeout(timer);
    es?.close();
    invalidate();
  };
}
