# Profile server

`crates/profile-server` is the user-facing half of a split deployment. It owns
the player's account and profile document, the directory of game servers the
player can connect to, and an upload area for game data (rule builds, tables,
ruleset archives). The game server ([SERVER.md](SERVER.md)) owns rooms and
matches.

**It is not an identity provider.** A server guest is created without an IdP;
OIDC login links that guest to an external identity. Local solo saves live in
browser IndexedDB and are not server-guest identities. The old name-only ticket
remains a compatibility path, not the guest cookie.

## Server guests and OIDC

`POST /api/auth/guest` returns a random server-created account and a
`__Host-bm_session` cookie. It is `HttpOnly; Secure; SameSite=Lax; Path=/`, a
browser-session cookie (no `Max-Age`/`Expires`). Its opaque 256-bit session id,
not `sessionStorage` or a request-supplied account id, authenticates the guest.
The account and session have a 30-day idle TTL; guest touches renew both,
hourly in practice. `GET /api/auth/session` and `GET /api/profile` with the
existing guest cookie both renew the account and session. A failed session or
account write returns an error and rolls back its in-memory value; retrying
renews the other file without requiring a new guest. Startup and an hourly task
remove expired sessions and only expired server guests. Guest uploads are
removed too, while OIDC and legacy uploads and browser IndexedDB are preserved.
Cleanup deletes upload bytes before the upload index and then the account, so
an interrupted or failed cleanup can be retried (missing bytes are accepted)
without leaving an unindexed file after account deletion.

Guest mutations require the returned CSRF token. A stolen cookie is a bearer
credential: a guest can be impersonated until expiry/logout; cookie HttpOnly
mitigates script access but not network/device theft. Cookie identity is not a
portable account id, so another device gets its own guest unless it logs in.
`POST /api/auth/guest/logout` is local and CSRF checked. OIDC `state`, browser
cookie, nonce and PKCE protect login, and `SameSite=Lax` plus the CSRF token
protect mutations; CORS is not CSRF protection.

Production OIDC is exactly `https://bmauth.piggy.link`. Existing identity links
must use this issuer after the domain change; otherwise the same subject gets a
second account. At callback, a new IdP identity takes over the authenticated
server guest and its profile. If the IdP identity already exists, the guest
profile imports only into an empty existing account, with revision zero;
otherwise the existing account wins and the guest is retained as recovery data.
No migration of the older name-only system is promised.

## Running

```sh
cargo run -p profile-server --release -- \
  --port 8081 --data data/profile --static webui/dist --gamedata data --secret <hex>
# env: PORT, BM_HOST, BM_PROFILE_DATA, BM_STATIC, BM_GAME_DATA, BM_PROFILE_SECRET
```

Binds `127.0.0.1` by default; pass `--host ::` / `--host 0.0.0.0` to expose it.
`--static` serves the web client (the SPA this server hosts is the entry point
where a player picks a game server). `--gamedata` (default `data`) is served
read-only at `/data/*` so the SPA's first paint — the menu, before any game
server is chosen — has its tables and roster; matches never use it. `--secret`
signs this service's own session tickets; without it a per-process secret is
generated and printed, which logs everyone out on restart.

## Relationship to game servers

The two services share **only the player's display name**:

1. the client signs in here by name and keeps this server's ticket for profile
   calls;
2. on a game server the client posts the same name to `POST /api/session` and
   gets a token local to that server;
3. profile-server tickets are never forwarded to game servers.

So a game server needs no secret, no callback and no shared store, and a single
game server deployment ignores this service entirely. The consequence is that
the name is unverified — anyone can take a known name on any game server.

## API

All responses are JSON; errors are `{error, reason?}`.

| Method | Path | Body | Response |
|---|---|---|---|
| GET    | `/api/health` | | `{service, version, uptime}` |
| POST   | `/api/session` | `{player, persona?, cnId?}` | `{token, player, account}` + `bm_profile` cookie |
| GET    | `/api/session` | | `{token, player, account}` |
| POST   | `/api/logout` | | `{ok}` |
| GET    | `/api/profile` | | `{profile}` (opaque client document) |
| PUT    | `/api/profile` | `{profile}` | `{ok}` (1 MiB cap) |
| GET    | `/api/servers` | | `GameServer[]` |
| POST   | `/api/servers` | `{name, url, note?}` | `GameServer` (auth) |
| DELETE | `/api/servers/{id}` | | `{ok}` (auth) |
| GET    | `/api/uploads` | | `Upload[]` |
| POST   | `/api/uploads?name=&kind=` | raw bytes | `Upload` (auth, 64 MiB cap) |
| DELETE | `/api/uploads/{id}` | | `{ok}` (owner only) |
| GET    | `/uploads/{id}/{file}` | | the bytes (public, immutable) |

`GameServer` is `{id, name, url, note}`; `url` is trimmed of a trailing `/` and
must be `http(s)://`. `Upload` is `{id, name, kind, size, sha256, owner, created,
url, download}`; the stored name is reduced to a safe path component, and the
declared `kind` (e.g. `ruleset`) is only a label. Uploads are stored under
`<data>/uploads/<id>/`; the SHA-256 lets an installer check what it fetched.

Auth is `Authorization: Bearer <ticket>` (or the cookie). Reads of the
directory are public; its writes and all uploads need a session (a free,
name-only one) because the directory is shared, not per player.

`GET /uploads/../<file>` also resolves beside the uploads directory (the id is
a path component), so the account and directory indexes are reachable there.

## Deployment shape

The web client is served by the profile server and points its API calls at the
profile server, its game traffic at a game server picked from the directory (or
entered by hand). The profile server's address is fixed per deployment -- the
web build's `BM_PROFILE` (empty = the page's own origin, the normal hosting
above) -- and there is no in-app control for it. Game-server CORS is permissive
because the app is cross-origin from it and `EventSource` cannot set headers.
Solo play runs entirely in the browser and works with no server at all; a custom
WASM ruleset can be uploaded here for sharing but is also applied locally.
