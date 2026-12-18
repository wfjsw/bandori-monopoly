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

test("ensureSession exchanges a BFF ticket, and a 401 refreshes the opaque bearer once", async (t) => {
  const oldStorage = globalThis.sessionStorage;
  const oldFetch = globalThis.fetch;
  const store = new Map<string, string>();
  globalThis.sessionStorage = {
    getItem: (key) => store.get(key) ?? "",
    setItem: (key, value) => { store.set(key, value); },
    removeItem: (key) => { store.delete(key); },
  } as Storage;
  const calls: string[] = [];
  let bearer = "old";
  globalThis.fetch = async (input, init) => {
    const url = String(input);
    calls.push(url);
    if (url === "/api/auth/game-ticket") return new Response(JSON.stringify({ ticket: "signed-ticket", expiresIn: 900 }));
    if (url.endsWith("/api/session") && init?.method === "POST") {
      const body = JSON.parse(String(init.body));
      assert.equal(body.ticket, "signed-ticket");
      bearer = "opaque";
      return new Response(JSON.stringify({ token: "opaque", accountId: "a", player: "Same", room: null, member: 0 }));
    }
    if (url.endsWith("/api/rooms")) {
      const headers = new Headers(init?.headers);
      return new Response(JSON.stringify(headers.get("authorization") === "Bearer opaque" ? [] : { error: "err.unauthorized" }), { status: headers.get("authorization") === "Bearer opaque" ? 200 : 401 });
    }
    return new Response(JSON.stringify({ error: "err.unauthorized" }), { status: 401 });
  };
  t.after(() => { globalThis.fetch = oldFetch; globalThis.sessionStorage = oldStorage; });
  const { ensureSession, api } = await import(`./api.ts?identity=${Date.now()}`);
  assert.equal(await ensureSession("Same"), true);
  assert.equal((await api.rooms()).ok, true);
  assert.equal(calls.filter((url) => url === "/api/auth/game-ticket").length, 1);
});
