// Run with: node --test webui/src/net/api.test.ts
import { strict as assert } from "node:assert";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { installReactLoader } from "../testReactLoader.ts";
installReactLoader();

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier === "./server" && context.parentURL?.endsWith("/net/api.ts")) {
      return nextResolve(new URL("./server.ts", context.parentURL).href, context);
    }
    return nextResolve(specifier, context);
  },
});

type Listener = (event: MessageEvent) => void;

class FakeEventSource {
  static readonly CLOSED = 2;
  static instances: FakeEventSource[] = [];
  readyState = 1;
  closed = false;
  private listeners = new Map<string, Listener[]>();

  constructor(readonly url: string) {
    FakeEventSource.instances.push(this);
  }

  addEventListener(name: string, listener: Listener): void {
    this.listeners.set(name, [...(this.listeners.get(name) ?? []), listener]);
  }

  close(): void {
    this.closed = true;
    this.readyState = FakeEventSource.CLOSED;
  }

  emit(name: string, value: unknown, lastEventId: string): void {
    for (const listener of this.listeners.get(name) ?? []) {
      listener({ data: JSON.stringify(value), lastEventId } as MessageEvent);
    }
  }
}

test("a failed event is replayed after reconnecting the SSE stream", async (t) => {
  const oldEventSource = globalThis.EventSource;
  const oldSessionStorage = globalThis.sessionStorage;
  globalThis.sessionStorage = { getItem: () => "", setItem: () => {}, removeItem: () => {} } as Storage;
  globalThis.EventSource = FakeEventSource as unknown as typeof EventSource;
  t.after(() => {
    globalThis.EventSource = oldEventSource;
    globalThis.sessionStorage = oldSessionStorage;
  });

  // Dynamic import: install browser globals before api.ts evaluates its token.
  const { openStream } = await import("./api.ts");
  const seen: number[] = [];
  let fail = true;
  const stop = openStream("room", {
    room: () => {},
    match: () => {},
    event: (event) => {
      if (event.id === 1 && fail) {
        fail = false;
        throw new Error("event handler failed");
      }
      seen.push(event.id);
    },
    dissolve: () => {},
    status: () => {},
  });
  t.after(stop);

  const first = FakeEventSource.instances.at(-1)!;
  first.emit("event", { id: 0 }, "match:0");
  first.emit("event", { id: 1 }, "match:1");
  assert.equal(first.closed, true);
  await new Promise((resolve) => setImmediate(resolve));

  const second = FakeEventSource.instances.at(-1)!;
  assert.notEqual(second, first);
  assert.match(second.url, /lastEventId=match%3A0/);
  second.emit("event", { id: 1 }, "match:1");
  second.emit("event", { id: 2 }, "match:2");
  assert.deepEqual(seen, [0, 1, 2]);
});

test("invalidateGameSession really closes the current SSE without reconnecting it", async (t) => {
  const oldEventSource = globalThis.EventSource;
  const oldStorage = globalThis.sessionStorage;
  const store = new Map([["bm.token", "old"]]);
  globalThis.sessionStorage = {
    getItem: (key) => store.get(key) ?? "",
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
  } as Storage;
  globalThis.EventSource = FakeEventSource as unknown as typeof EventSource;
  t.after(() => { globalThis.EventSource = oldEventSource; globalThis.sessionStorage = oldStorage; });
  const { openStream, invalidateGameSession } = await import("./api.ts");
  const statuses: boolean[] = [];
  const stop = openStream("room", { room: () => {}, match: () => {}, event: () => {}, dissolve: () => {}, status: (ok) => statuses.push(ok) });
  t.after(stop);
  const stream = FakeEventSource.instances.at(-1)!;
  const count = FakeEventSource.instances.length;
  invalidateGameSession();
  assert.equal(stream.closed, true);
  assert.equal(store.has("bm.token"), false);
  stream.onerror?.(new Event("error"));
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.equal(FakeEventSource.instances.length, count);
  assert.deepEqual(statuses, [false]);
});

test("ensureSession exchanges a BFF ticket, and concurrent 401 retries share one refresh", async (t) => {
  const oldStorage = globalThis.sessionStorage;
  const oldFetch = globalThis.fetch;
  const store = new Map<string, string>();
  globalThis.sessionStorage = {
    getItem: (key) => store.get(key) ?? "",
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
  } as Storage;
  const calls: string[] = [];
  const authorizations: string[][] = [];
  globalThis.fetch = async (input, init) => {
    const url = String(input);
    calls.push(url);
    if (url.endsWith("/api/auth/game-ticket")) return new Response(JSON.stringify({ ticket: calls.filter((x) => x.endsWith("/api/auth/game-ticket")).length === 1 ? "signed-ticket" : "new-ticket", expiresIn: 900 }));
    if (url.endsWith("/api/session") && init?.method === "POST") {
      const body = JSON.parse(String(init.body));
      assert.ok(body.ticket === "signed-ticket" || body.ticket === "new-ticket");
      return new Response(JSON.stringify({ token: body.ticket === "signed-ticket" ? "old" : "new", accountId: "a", player: "Same", room: null, member: 0 }));
    }
    if (url.endsWith("/api/rooms")) {
      const headers = new Headers(init?.headers);
      const authorization = headers.get("authorization") ?? "";
      authorizations.push([authorization]);
      return new Response(JSON.stringify(authorization === "Bearer new" ? [] : { error: "err.unauthorized" }), { status: authorization === "Bearer new" ? 200 : 401 });
    }
    return new Response(JSON.stringify({ error: "err.unauthorized" }), { status: 401 });
  };
  t.after(() => { globalThis.fetch = oldFetch; globalThis.sessionStorage = oldStorage; });
  const { ensureSession, api } = await import(`./api.ts?identity=${Date.now()}`);
  assert.equal(await ensureSession("Same"), true, calls.join("\n"));
  assert.deepEqual(await Promise.all([api.rooms(), api.rooms()]), [{ ok: true, data: [] }, { ok: true, data: [] }]);
  assert.equal(calls.filter((url) => url.endsWith("/api/auth/game-ticket")).length, 2);
  assert.equal(calls.filter((url) => url.endsWith("/api/session")).length, 2);
  assert.deepEqual(authorizations, [["Bearer old"], ["Bearer old"], ["Bearer new"], ["Bearer new"]]);
});

test("invalidation retires an in-flight ticket and prevents old A session writes", async (t) => {
  const oldStorage = globalThis.sessionStorage;
  const oldFetch = globalThis.fetch;
  const oldEventSource = globalThis.EventSource;
  const store = new Map<string, string>();
  globalThis.sessionStorage = {
    getItem: (key) => store.get(key) ?? "",
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
  } as Storage;
  globalThis.EventSource = FakeEventSource as unknown as typeof EventSource;
  t.after(() => {
    globalThis.fetch = oldFetch;
    globalThis.sessionStorage = oldStorage;
    globalThis.EventSource = oldEventSource;
  });

  let releaseATicket!: (ticket: string) => void;
  let releaseASession!: () => void;
  const aTicket = new Promise<string>((resolve) => { releaseATicket = resolve; });
  const aSession = new Promise<void>((resolve) => { releaseASession = resolve; });
  let ticketCount = 0;
  const tickets: string[] = [];
  const sessionTickets: string[] = [];
  globalThis.fetch = async (input, init) => {
    const url = String(input);
    if (url.endsWith("/api/auth/game-ticket")) {
      const ticket = `ticket-${++ticketCount}`;
      tickets.push(ticket);
      return new Response(JSON.stringify({ ticket: ticket === "ticket-1" ? await aTicket : ticket, expiresIn: 900 }));
    }
    if (url.endsWith("/api/session") && init?.method === "POST") {
      const ticket = JSON.parse(String(init.body)).ticket;
      sessionTickets.push(ticket);
      if (ticket === "ticket-3") await aSession;
      return new Response(JSON.stringify({ token: `bearer-${ticket}`, accountId: ticket.startsWith("ticket-a") ? "a" : "b" }));
    }
    return new Response(JSON.stringify({ error: "not found" }), { status: 404 });
  };

  const { ensureSession, invalidateGameSession, openStream } = await import(`./api.ts?invalidation=${Date.now()}`);
  const pendingA = ensureSession("A");
  await new Promise((resolve) => setImmediate(resolve));
  invalidateGameSession();
  const pendingB = ensureSession("B");
  await new Promise((resolve) => setImmediate(resolve));
  releaseATicket("ticket-a");
  assert.equal(await pendingA, false);
  assert.equal(await pendingB, true);
  assert.deepEqual(tickets, ["ticket-1", "ticket-2"]);
  assert.deepEqual(sessionTickets, ["ticket-2"]);
  assert.equal(store.get("bm.token"), "bearer-ticket-2");

  // Also invalidate after the ticket await but before the old exchange ends.
  const exchangeA = ensureSession("A");
  await new Promise((resolve) => setImmediate(resolve));
  invalidateGameSession();
  const exchangeB = ensureSession("B");
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(await exchangeB, true);
  releaseASession();
  assert.equal(await exchangeA, false);
  assert.deepEqual(sessionTickets, ["ticket-2", "ticket-3", "ticket-4"]);
  assert.equal(store.get("bm.token"), "bearer-ticket-4");

  const streamStart = FakeEventSource.instances.length;
  const stop = openStream("room", { room: () => {}, match: () => {}, event: () => {}, dissolve: () => {}, status: () => {} });
  t.after(stop);
  const stream = FakeEventSource.instances.at(-1)!;
  assert.match(stream.url, /token=bearer-ticket-4/);
  stream.readyState = FakeEventSource.CLOSED;
  stream.onerror?.(new Event("error"));
  await new Promise((resolve) => setTimeout(resolve, 700));
  await new Promise((resolve) => setImmediate(resolve));
  const reconnected = FakeEventSource.instances.at(-1)!;
  assert.notEqual(reconnected, stream);
  assert.match(reconnected.url, /token=bearer-ticket-5/);
  assert.doesNotMatch(reconnected.url, /bearer-ticket-a|bearer-ticket-3/);
});

test("record and archivedRecord both refresh an old bearer and retry after 401", async (t) => {
  const store = new Map<string, string>();
  const oldStorage = globalThis.sessionStorage;
  const oldFetch = globalThis.fetch;
  globalThis.sessionStorage = {
    getItem: (key) => store.get(key) ?? "",
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
  } as Storage;
  t.after(() => { globalThis.fetch = oldFetch; globalThis.sessionStorage = oldStorage; });
  const tickets: string[] = [];
  const requests: { url: string; bearer: string; method: string }[] = [];
  globalThis.fetch = async (input, init) => {
    const url = String(input);
    if (url.endsWith("/api/auth/game-ticket")) {
      const ticket = `ticket-${tickets.length + 1}`;
      tickets.push(ticket);
      return new Response(JSON.stringify({ ticket, expiresIn: 900 }));
    }
    if (url.endsWith("/api/session") && init?.method === "POST") {
      const ticket = JSON.parse(String(init.body)).ticket;
      return new Response(JSON.stringify({ token: `bearer-${ticket.slice(-1)}`, accountId: "a" }));
    }
    const bearer = new Headers(init?.headers).get("authorization") ?? "";
    requests.push({ url, bearer, method: init?.method ?? "GET" });
    if (bearer === "Bearer bearer-1" || (url.includes("/records/") && requests.filter((r) => r.url === url).length === 1)) return new Response(JSON.stringify({ error: "err.unauthorized" }), { status: 401 });
    return new Response(new Uint8Array([7, 8]), { headers: { "content-disposition": 'filename="record.bdrec"' } });
  };
  const { ensureSession, api } = await import(`./api.ts?downloads=${Date.now()}`);
  assert.equal(await ensureSession("Same"), true);
  for (const [download, expectedUrl, oldBearer] of [
    [() => api.record("room"), "/api/rooms/room/record", "Bearer bearer-1"],
    [() => api.archivedRecord("room", "match"), "/api/rooms/room/records/match", "Bearer bearer-2"],
  ] as const) {
    const result = await download();
    assert.equal(result.ok, true);
    if (result.ok) {
      assert.deepEqual(result.bytes, new Uint8Array([7, 8]));
      assert.equal(result.filename, "record.bdrec");
    }
    assert.deepEqual(requests.filter((r) => r.url === expectedUrl).map((r) => r.bearer), [oldBearer, `Bearer bearer-${oldBearer === "Bearer bearer-1" ? "2" : "3"}`]);
  }
  assert.deepEqual(tickets, ["ticket-1", "ticket-2", "ticket-3"]);
  assert.equal(requests.every((r) => r.method === "GET"), true);
});
