// Run with: node --test webui/src/net/api.test.ts
import { strict as assert } from "node:assert";
import { registerHooks } from "node:module";
import { test } from "node:test";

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
