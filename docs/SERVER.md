# Server & protocol (P5)

`crates/server` — axum + tokio. Commands are HTTP; updates are Server-Sent Events.

The game server is one half of a split deployment: the **profile server**
(`crates/profile-server`, [PROFILE.md](PROFILE.md)) owns accounts, profile sync,
the game-server directory and game-data uploads. The two share only the
player's display name — no token, no shared secret. A game server also runs
alone; the client simply opens a session on whichever server it is pointed at.

```sh
cargo run -p server --release -- --port 8080 --data data --static webui/dist
# env: PORT, BM_HOST, BM_DATA, BM_STATIC, BM_RULES, BM_BUILDS
# binds 127.0.0.1 by default (the dev server proxies to it); `--host ::` listens
# on IPv6 + IPv4, `--host 0.0.0.0` on IPv4 only -- needed when this process
# itself serves `--static` to the network.
# optional rule builds (see "Rule builds"): --builds DIR / BM_BUILDS
# optional advanced-bot decisions (docs/BOT.md B5) -- see "Enabling it in a deploy":
#   --bot-service <path> / BM_BOT_SERVICE, --bot-threads N / BOT_THREADS,
#   --bot-search-threads N / BOT_SEARCH_THREADS
```

Serves `/api/*`, the game data at `/data/*` (e.g. `/data/board.json`), and the web
client from the static directory if it exists. The client routes with the History
API (`/menu`, `/lobby`, `/room/<id>`, `/play/solo`, `/play/<roomId>`), so any page
path that is not a file is answered with `index.html`; missing files still 404.

## Web client

`webui/` — rsbuild + React + TypeScript, one CSS module per component
(`src/styles/base.css` holds only the theme variables and reset). The UI is laid
out on a fixed 1600 × 900 stage scaled to the window, like the original.

```sh
node tools/build-ruleset.mjs      # card modules + precompiled conds -> dist/cards, webui/public/assets/rules
node tools/build-glue.mjs         # wasm glue -> webui/src/wasm/ (profile from NODE_ENV, see "In-game console")
cd webui && npm run dev           # :5173, proxies /api and /data to :8080 (predev: debug glue)
cd webui && npm run build         # dist/, served by --static (prebuild: live2d + release glue)
```

`npm run build` compiles the Live2D models first when the local-only
`tools/live2d/build.mjs` is present (`prebuild`; the Live2D tooling and its
docs are not versioned); a model whose assets are
already up to date is skipped. It also builds the wasm glue in **release**
(the `prebuild` lifecycle always is), so a deployed site carries no console
cheats; `npm run dev` builds the debug glue instead. See "In-game console".

### Production build and deployment

For a complete build, rather than assembling the browser artifacts by hand:

```sh
node tools/build-production.mjs       # --skip-server skips native release binaries
```

The script runs the ruleset, web glue and bot glue builds, then the WebUI,
imports missing archive bytes/reference records from the primary worktree,
seals and verifies the engine archive, and finally release-builds `server`,
`bot-service` and `rules-worker`. All outputs belong to the invoking worktree;
do not run it in a checkout being served for development.

`tools/deploy-production.sh` is the separate deployment step. Run it from a
dedicated deploy worktree, not the primary checkout. By default it hard-resets
that disposable branch onto local `master` (preserving the append-only engine
archive), builds, copies the backend/static assets, stops and starts
`monopoly.service`, and verifies the health endpoint, engine identity and
worker stamp. It does **not** push `master` or merge the deploy branch.
`--prepare-only` stops before the build; `--no-merge` deploys the current tree
without resetting. The default bmdev backend is `127.0.0.1:8081`, and nginx
serves the static WebUI. The card, browser-glue, bot-glue and archived engine
identities must remain consistent; see [REPLAY.md](REPLAY.md) §9 and
[CARD-DEVELOPMENT.md](CARD-DEVELOPMENT.md) for the rule development path.

### Deploy gate

The client's card rules are only live if the **whole** chain runs: the modules
and their compiled guard conditions reach the browser glue (`docs/GUARDS.md`
§8.2). Run these before a deploy; any failure blocks it.

```sh
node tools/build-ruleset.mjs
node tools/build-glue.mjs
node --test webui/src/game/ruleset.test.ts      # real ruleset into the real glue (CONDS gate)
node --test webui/src/game/autopilot.test.ts webui/src/game/record.test.ts webui/src/game/engineBundle.test.ts
node --test webui/src/game/botBudget.test.ts webui/src/game/botDrive.test.ts webui/src/game/botPool.test.ts
# ...and `node tools/build-bot-glue.mjs` first: the advanced-bot worker bundle
# (docs/BOT.md B6). Lazy-loaded; the deploy ships it beside
# webui/public/assets/engine/bot-worker.js. The archive / replay path does not
# need it (replays never run the bot).
cargo test -p game-rules -p rules-cond -j 2
cargo test -p server -p profile-server
cd webui && npx tsc --noEmit
```

`ruleset.test.ts` is the one that would have caught G4's breakage: it loads
`webui/public/assets/rules` (or `dist/cards`) through the same
`loadRulesetInto` sequence the page uses and asserts zero load errors, that a
card with a `condition` evaluates, and that a missing precompiled blob fails loudly
instead of treating the condition as true. `cargo test -p game-rules` pins the
shipped `conds-*.bin` against a fresh host compile of every `condition`.

Localization is documented in [I18N.md](I18N.md): the server sends message
keys (`Msg`), the client renders them per player.

Refresh recovery: a solo match is snapshotted about once a second and on page
hide into IndexedDB (gzip-framed, under the `bm` database), and resumed by
`/play/solo`; an online player is re-attached with the tab's session token
(`sessionStorage`) and `GET /api/rooms/{id}/state`, within the presence timeout.

### 托管 / 混沌 (auto-play)

Inside a match -- solo or online -- the TopBar carries an auto mode selector
(`webui/src/ui/AutoToggle.tsx`): **off** (手动) → **托管** (the bot policy) →
**混沌** (the chaos policy) → off. Either auto mode hands the seat to a
browser-side autopilot (`webui/src/game/autopilot.ts`) and locks every input
button: the board's roll / end / skill / build / mortgage / redeem, the hand's
play and discard, the popups' buy / build / mortgage / redeem / skill / settle /
leave, prompt answers, tile-pick clicks, and the ban / pick / deck controls.
Inspecting a deed, the log, the draw pile and the skill text stays available,
and the prompt modal is not opened at all so the board stays watchable. The
selector itself remains clickable to change mode or take the controls back.

The takeover runs **solely in the browser**: the client computes every choice
from what it can see (the match view, its own hand, its prompts) and sends it
through the ordinary `POST /api/rooms/{id}/act` / solo `act` path, exactly as a
button press would. The server's engine is never asked to drive the seat -- no
new act flips `players[i].ai`, and `member_left` is not reused -- so the server
is unchanged and the player's seat is still theirs.

**There is one policy, and it is `bot-core`'s.** Every 托管 decision comes
from the same `policy::act_for_view` the server's bot driver runs for a bot
seat, through the seat-view worker's `act` op on a determinized fork
(`docs/BOT-DRIVE.md`). The takeover sends the command through the ordinary
`act` path. The TS table in `autopilot.ts` only runs on the surfaces the
worker does not drive (setup, vote, discard) and when the worker fails.

**托管 (`bot`)** therefore inherits the standard bot policy exactly --
redeem, the 70% card odds, roll, the buy / build reserves, the discard, the
settle offers' own tests, and the prompt answers. Ban / pick choose a random
free character; the deck phase submits the character's preset; a live vote is
answered yes so the table is never left hanging -- setup and votes are
engine-side (`MatchPlayer::auto_setup`, `Match::auto_vote`).

**混沌 (`chaos`)** is legal but maximally disruptive -- it prefers whatever
makes more things happen. Play every legal card (100%, no cap) and fire every
usable character / band skill; prompts pick uniformly among the non-default
options, a random target for tile prompts (never "none" while a target exists),
a random valid subset for mortgage / pick; buy, build and accept forced
purchases whenever they keep the reserve; redeem what it can afford; bid at
auctions with random raises; random votes; a random free character and a random
legal deck. An offered [反击] is the one gate left: it declares on only
`CHAOS_COUNTER_CHANCE = 0.3` of the offers it gets (a random offered card) and
passes the rest. Money still gets a floor so the seat does not die instantly:
every voluntary spend must leave `CHAOS_RESERVE = 1 000` (buy, build, redeem,
auction bids, optional paid prompt choices). Card plays are unrestricted -- the
view carries no visible card cost to check against the reserve. End turn only
when nothing else is legal.

Pacing matches the engine's bot clock in both modes: one command at a time,
after a 0.4–1.0 s human beat, never while one is in flight. The policy returns
an ordered candidate list; a refused command is logged, marked tried for the
current state, and the next candidate is attempted -- so a speculative try that
bounces moves on instead of looping. Online it always moves well inside the
turn timer.

Limitations: auto-play is client-only, so other players do not see the
`board.afk` tag on the seat. It reads `aiPlayable` like a standard bot and so
skips a card a bot would skip; a chaos takeover does not, matching the engine.
The command is computed against the *frame* the page holds, so a pressed
command can be a beat stale if another seat acted meanwhile; the driver keeps
its ordered candidates and moves on when the server refuses one.

`advanced` is also available for solo and advanced browser takeover: the page
loads the `bot-glue` worker built by `tools/build-bot-glue.mjs`. Online advanced
bots use the separate `bot-service` process configured below. Browser bots
link native rules for simulation speed; the sandboxed match engine remains
authoritative.

For card and rule changes, start with [CARD-DEVELOPMENT.md](CARD-DEVELOPMENT.md).

### Bot mentality (engine bots)

The auto-play takeover above is a *human* seat driven by the browser. A **bot**
member is driven the same way -- `view` -> policy -> `act` -- by the server
probe (or the page, in solo), and it carries a `BotMentality` on the seat
(`standard` / `chaos` / `advanced`, see
[ENGINE.md](ENGINE.md#bot-ai-mentalities) and [BOT.md](BOT.md)). `POST
/api/rooms/{id}/bots` takes `mentality` on `op: "add"` (default `standard`);
it is stored on the room member, shown as a tag in the lobby, and copied onto
the seat when the match starts. Solo's setup screen offers `standard` /
`chaos` / `advanced` (one for all bots, with a per-bot override); advanced
seats use the browser `bot-glue` worker (BOT.md B6).

The first two are meant to play alike: a chaos bot and a chaos-托管 human
follow the same policy over the same options, differing only in what they can
see.

**`advanced`** uses the browser `bot-glue` worker in solo and the server-side
search bot (BOT.md B5, `crates/bot-service`) online.

### Enabling it in a deploy

The server **spawns `bot-service` as a child** — one process, its own CPU
budget, the match workers and the 20 Hz tick untouched. Build both bins, then
point the server at the service binary:

```sh
# one-time (release):
cargo build -p bot-service --release
cargo build -p server --release

# run (the server starts the child itself):
./target/release/server --host :: --port 18080 --data data --static webui/dist \
  --bot-service ./target/release/bot-service \
  --bot-threads 4 --bot-search-threads 4 \
  --rules dist/cards
```

| flag | env | default | meaning |
|---|---|---|---|
| `--bot-service <path>` | `BM_BOT_SERVICE` | *(none)* | the `bot-service` binary to spawn; absent = advanced bots play as standard (logged once at startup) |
| `--bot-model <path>` | `BM_BOT_MODEL` | `<data>/bot-models/hybrid-linear.json` | optional candidate model for the hybrid `model_search` path; empty disables model |
| `--bot-model-weight N` | `BM_BOT_MODEL_WEIGHT` | 0.5 | model-prior weight in `model_search` |
| `--bot-playbook <path>` | `BM_BOT_PLAYBOOK` | `<data>/playbooks.json` | persona/action prior file; empty disables playbook |
| `--bot-high-value-only 0/1` | `BM_BOT_HIGH_VALUE_ONLY` | 1 | gate expensive searches to high-value decisions |
| `--bot-threads N` | `BOT_THREADS` | 4 | request workers **inside** the child (`bot-service --threads`) |
| `--bot-search-threads N` | `BOT_SEARCH_THREADS` | = `--bot-threads` | root-parallel searches **per decision** (`bot-service --search-threads`); 1 is the conservative choice on a shared box |
| `--data` | `BM_DATA` | `data` | forwarded to the child (`bot-service --data`) |
| `--rules` | `BM_RULES` | `dist/cards` | forwarded to the child (`bot-service --rules`) |

`bot-service`'s own flags (for running it standalone, or for A/B) are
documented in `docs/BOT.md` §3.5: `--threads` / `--search-threads` /
`--data` / `--rules` / `--bias-weight` / `--eval-weight` / `--horizon` /
`--legacy` / `--no-reuse` / `--no-ponder`. The server only forwards
`--data` / `--rules` / `--threads` / `--search-threads`; anything else is a
standalone concern.

**Budgets.** Per decision the server sends `budget_ms = min(1000 ms, prompt
 time left − 200 ms)`, or 800 ms on the turn surface (no prompt clock). The
request also carries `deadline_ms`; `bot-service` takes the effective search
budget as the smallest of the request budget, `deadline_ms − 100 ms`, and the
public prompt clock minus 100 ms. A zero prompt clock means that the clock is
not running. The outer deadline is `budget + 1.5 s` capped at 3 s
(`server::botsvc::ask_timeout`) — sized so a real-ruleset search iteration
(0.4–1.3 s at 1–4 search threads) that finishes *after* the budget still
lands inside the deadline. Do not shrink the margin below one iteration
overrun: that is exactly what makes the server fall back to the heuristic
routinely (`docs/BOT.md` §5 B7).

Free time and recovery time are budgeted separately. The engine's `bonus_time`
is the free pool and drains first for human/pool-clocked seats; `base_time` is
the recovery pool. A decision may use all remaining free time, but only
`min(base_time / 4, 1000 ms)` of its remaining recovery time. Both the
effective search budget and the outer `decision_timeout` are capped by that
combined allowance. Advanced bot and machine-held seats currently do not
drain their engine pools in the turn or prompt tick, so this is a scheduling
allowance rather than proof that recovery time was consumed; their
`prompt.time_left` is a soft prompt window, not a separate free-time figure.
Human/pool-clocked seats still drain bonus before base in the engine.
When another seat's prompt is open, `MatchState` publishes the acting seat's
pools, so the prompt window remains the cap instead of attributing those pools
to the wrong seat.
`strength` applies the same free/recovery and prompt-window caps and reports
`service_timeouts`; its direct `handle` path leaves the worker running after
the caller's timeout, matching the service's in-flight request behavior.
The search deadline is also passed into `MatchSim`, so tree descent and
rollout stop at the deadline and use the current fork's value instead of
waiting for all 4000 ticks. The additional `deadline_ms` and prompt-clock caps
can be redundant with the server's normal `budget_ms`; the rollout deadline is
what bounds a single iteration's tail.

The real-clock acceptance is `server/examples/clock_budget.rs`. It drives a
real Casual `Match` through `BotService::in_process_with_options`, performs
ponder-then-decide, and checks both the service allowance and actual engine
pool transitions. Run it with:

```sh
cargo run -p server --release --example clock_budget \
  > target/scratch/production/clock-budget.json
```

`strength` reports `by_policy.clock` with the actual service `budget_ms`,
`free_ms`, and `recovery_ms` response samples, their means and ranges. These
are separate from `service_timeouts` and from the engine's pool drains.
`clock_budget` also covers the `turn=-1` soft-prompt-window case, the tiny
recovery allowance, and the fact that a bot seat may be refilled without its
pool being drained.

**Ponder.** While an advanced seat is idle (another seat's turn or prompt)
the server sends that seat's view as `bot-service`'s `op: "ponder"` —
non-blocking, one in flight per seat, rate-limited to the 200 ms idle probe
cadence, cancelled when the seat's own decision arrives. The service caches
the result by information-set key and a later `decide` for the same key
answers from that cache. `bot-service --no-ponder` turns the whole path off.

* **Every** bot seat is driven this way (`docs/BOT-DRIVE.md`) — the engine
  auto-plays none of them. One seat's view is requested when that seat must
  act, an open prompt or its turn decision, and the answer is applied through
  the ordinary `POST …/act` path.
  * `advanced` seat: the service searches (`op: "decide"`).
  * `standard` / `chaos` seat, or any seat without a service: the server's own
    `bot-core` policy answers (`op: "act"` on the service, `heuristic: true`,
    no search — a search would be pure latency for a one-shot policy).
* On timeout, crash or a bad reply the same local policy answers that
  decision and the match keeps moving — a match never stalls on the service.
  The engine's turn clock is the last-resort takeover. A wedged child costs at
  most one probe per seat and never the tick.
* Setup (ban / pick / deck) stays engine-side and runs the standard policy.
* The service sees exactly one seat's view — the same frame the client gets.
  It only proposes answers; the sandboxed engine stays authoritative.

## Rule builds

A server can offer several rulesets side by side. `--builds DIR` points at a
`builds.json` manifest:

```json
[
  { "id": "live", "name": "现行规则", "rules": "dist/cards", "data": "data", "default": true },
  { "id": "draft", "name": "草案", "rules": "dist/cards-draft" }
]
```

* `id` — ASCII letters/digits/`-`/`_`, unique, at most 256 builds. `name` falls
  back to `id`; `description` is free text.
* `rules` — ruleset directory holding `index.json`, the wasm modules and their
  `conds-*.bin` (relative to the manifest unless absolute).
* `data` — game tables directory; absent = the server's `--data`.
* `default` — the build a room/record names when none is given. Exactly one
  entry should set it; without a manifest the single `--rules` set is `default`.

`--builds DIR` also accepts an engine-archive store. If `DIR/builds.json` is
absent, `DIR/index.json` is read as the archive manifest: `current` is the
default build and every stored, loadable bundle is a selectable build. Entries
whose bytes have not been materialized yet, or whose modules are incompatible
with the current server ABI, are skipped. Archive modules are resolved
from the store's shared `modules/` pool, both by the worker and by
`/builds/{id}/rules/...`; `archive-engine.mjs` keeps `index.json` in the store
for this purpose. Thus an empty client build selection follows `current`, while
an explicit bundle id stays pinned to that archived ruleset.

Each build loads its own roster and tables, and gets its own worker pool
(started on the build's first room, so an unused build costs no processes).
Matches on different builds never share engine identity (the fairness
commitment pins the build's ruleset hash). `GET /api/builds` advertises them; a room names one at
creation and keeps it for its life. The ruleset and tables are served read-only
at `/builds/{id}/rules/...` and `/builds/{id}/data/...`; the web client loads
the chosen build from there. A room record naming a build this process does not
have resolves to the default.

Selecting this page's own origin as the game server (with no build) uses the
bundled `/assets/rules` + `/data` set directly: that origin served this client,
so its bundle matches what it plays, and no `/builds/...` probe is made. Only a
build, or another origin, reads `/builds/{id}/...`.

The web client switches server / build / custom solo ruleset in place: it
fetches the whole new source (rules and tables) before replacing anything, then
remounts the scenes on the new data without a page reload. If the load fails it
restores the previous choice and reloads that source; only a failed restore
falls back to a full page reload. A custom solo ruleset is one wasm module, so
it must carry no uncompiled `condition` conditions (the browser glue is
`runtime-only`, `docs/GUARDS.md` §8.3). A live session is bound to the source it
started on (SSE stream, REST base, engine ruleset), so a successful switch
drops it: a solo match keeps its save and resumes on the new source, and a room
re-attaches through the server session. A failed switch restores the old source,
so its session survives.

## Auth

`POST /api/session {player, persona?, cnId?}` returns `{token}` and sets an
`HttpOnly` cookie `bm_session`. Send the token as `Authorization: Bearer
<token>`; the browser's `EventSource` (which can't set headers) uses the cookie
automatically. `?token=` also works, for tools.

The token is **local to this server** and its store; it is not a profile-server
ticket and nothing from the profile server is forwarded here. The name is the
identity — the client posts it on every game server it connects to. There is no
password: a name opens (or resumes) a session on whichever server is addressed.
Putting a real IdP in front is future work.

## Endpoints

| Method | Path | Body | Response |
|---|---|---|---|
| GET  | `/api/health` | | `{game, version, rooms, builds}` |
| POST | `/api/session` | `{player, persona?, cnId?}` | `{token, player}` |
| GET  | `/api/session` | | `{token, player, room, member}` |
| GET  | `/api/builds` | | `[{id, name, description, rulesetSha256, cards, default}]` |
| GET  | `/builds/{id}/rules/{*file}` | | a build's ruleset module / `index.json` / conds |
| GET  | `/builds/{id}/data/{*file}` | | a build's game tables |
| GET  | `/api/rooms` | | `RoomInfo[]` |
| POST | `/api/rooms` | `{name, ranked, maxPlayers, password, weights?, clock?, build?}` | `{room, you}` |
| POST | `/api/rooms/{id}/join` | `{password, version?, spectate?}` | `{room, you}` |
| POST | `/api/rooms/{id}/ready` | `{on}` | `RoomInfo` |
| POST | `/api/rooms/{id}/bots` | `{op: "add" \| "remove", member?, mentality?}` | `RoomInfo` (host) |
| POST | `/api/rooms/{id}/weights` | `{money, property, houses}` | `RoomInfo` (host) |
| POST | `/api/rooms/{id}/clock` | `ClockSettings` (`baseTime`, `bonusTime`, `baseRefill`, `banSeconds`, `pickSeconds`, `deckSeconds`, `bankruptAuctionTime`) | `RoomInfo` (host) |
| POST | `/api/rooms/{id}/start` | `{force}` | `RoomInfo` (host) -- publishes the fairness `commit` and opens the nonce window (`docs/FAIRNESS.md`) |
| POST | `/api/rooms/{id}/nonce` | `{nonce}` (32 bytes hex) | `RoomInfo` -- this human's entropy contribution; a missing nonce is simply absent |
| POST | `/api/rooms/{id}/leave` | | `{ok}` |
| GET  | `/api/rooms/{id}/state` | | `{room, you, match}` |
| GET  | `/api/rooms/{id}/events?since=N` | | `MatchEvent[]` after `N`, oldest first -- the log's history seed; the engine keeps a tail, so `0` is "as far back as it still has" (seats and spectators) |
| POST | `/api/rooms/{id}/act` | `NetMessage` | `{ok}` |
| GET  | `/api/rooms/{id}/record` | | the last finished match's `.bdrec` (see below) |
| GET  | `/api/rooms/{id}/records` | | the room's archived matches, newest first, narrowed to the caller (see below) |
| GET  | `/api/rooms/{id}/records/{match}` | | one archived `.bdrec`, participants only |
| GET  | `/api/rooms/{id}/stream` | | SSE |
| POST | `/api/clock` | `{t1}` | `{t1, t2, t3}` -- NTP-style sample (see §Turn clock) |

Errors: `{error, reason}`. `error` is the player-facing message from the original
game; `reason` is set for join rejections: `password` (403), `full`, `playing`,
`version` (409).

### Turn clock

The engine owns the countdown. Each seat has a **time pool** = `baseTime` +
`bonusTime` (恢复时间 + 免费时间), consumed for ordinary turn waiting *and*
ordinary prompts. Drain order is **bonus first, then base**. Solo never
expires. Ban / pick / deck and the bankruptcy leftover auction keep their own
fixed windows and never touch a seat pool.

**Match settings** (host-editable before start, `POST /api/rooms/{id}/clock`,
also `clock` on `POST /api/rooms`):

| field | default | meaning |
|---|---|---|
| `baseTime` | 15 | initial per-seat 恢复时间 pool (s); also the per-turn refill cap |
| `bonusTime` | 0 | initial per-seat 免费时间 pool (s) |
| `baseRefill` | 15 | per-turn base refill (s); `turnBaseTime` hook default |
| `banSeconds` | 20 | Ranked ban window (s) |
| `pickSeconds` | 25 | pick window (s) |
| `deckSeconds` | 45 | deck-build window (s) |
| `bankruptAuctionTime` | 10 | bankruptcy leftover-auction window (s), dedicated |

Sanitized server-side to 0..=300 s (`ClockSettings::sanitized`). Bonus refill
stays 10 s/turn (`turnBonusTime`, cap [`BONUS_MAX` = 30]; the cap lifts to the
initial `bonusTime` when that is deliberately larger). At each turn start the
acting seat's base is refilled by `baseRefill` (or a `turnBaseTime` hook /
`BASE_TIME_SET` prop) and its bonus by 10 (or `turnBonusTime` /
`BONUS_TIME_SET`). Ordinary prompts drain the *prompted* seat's own pool;
when it runs out the existing default-answer / timeout behaviour applies.

The **server** publishes an absolute deadline so a client
that is still animating late events does not lose clock time to the lag:

* Every `match` frame carries `clock: { baseDeadlineMs, bonusDeadlineMs }`
  when a human seat's clock is running, plus `serverTimeMs`. Both are
  milliseconds on the server's **monotonic** clock (process start = 0), never
  wall time -- a host clock step cannot slide a live countdown. **Bonus
  drains first:** `bonusDeadlineMs = now + bonus` (when 免费时间 empties),
  `baseDeadlineMs = now + bonus + base` (when the whole clock is gone).
* `clock` is absent while the clock is held for an animation ack
  (`state.clockPaused`), on a machine seat, in solo, or outside the play
  phase. The client then shows the clock held at full (or no clock at all).
* Clients convert with an NTP-style offset over `performance.now()` only
  (`webui/src/game/clockSync.ts`): `POST /api/clock {t1}` echoes `t2`
  (receive) and `t3` (send) on the same monotonic clock. Offset =
  `((T2-T1)+(T3-T4))/2`; keep the lowest-RTT sample; burst at connect and
  refresh periodically / on reconnect / on `visibilitychange` to visible.
  Remaining = `deadline - (performance.now() + offset)`, repainted on each
  whole-second boundary.
* **Anim gate (one owner).** The engine has exactly one stop switch for the
  clock and automatic play progression: `ClockHold`, closed only by
  `Match::arm_clock` after a play commit. Every live human seat (not only the
  actor or a prompted voter) owes the same `seq` ACK, so all connected boards
  present the same commit before the next automatic tick. While held, `wait`,
  `tick_vote`, `tick_play`, prompt windows, pool drain and bot `drive` are
  frozen. It opens when the last named seat acks -- or after 10 s of ticks
  (hidden tab / disconnected actor). Closing the last SSE stream marks that
  member `presentation_away` and releases their current hold without changing
  the AI takeover timer; later commits skip that member until `member_back`
  re-arms the current hold. Bots and Solo never close it. Every clock
  consumer asks one predicate (`clock_running` / `clock_running_for` /
  `clock_paused_any`); no drain site inspects the `Option` itself, so drain and
  publication cannot disagree. A human pool also gets a bounded 1 s input
  grace after exhaustion; a successful online action carries `clientSentAt`,
  and the server derives up to 1 s of network credit into the same commit.
* **Client contract.** The board's `Animator` owns the matching client-side
  predicate `presenting` (queue / running animation / a card face still up
  after its queue item returned / a walk still being published between engine
  segments). It drives both the frozen clock display
  and the ack gate: the client posts `POST /api/rooms/{id}/anim-done {seq}` once
  per state version only when `presenting` is false, so a walk split across
  segments never releases the hold in the gap -- and only when the frame says
  `clockPaused`, since every other seq change has no hold to release (the
  release itself bumps `seq`, so acking it would make every connected session
  echo one no-op). Spectators do not ack. A POST that is not delivered (offline
  / 5xx) is retried once a second while that same held frame is still the drawn
  one; a newer seq releases the hold anyway, so a late retry is harmless.
  `game/presentation.ts` mirrors
  the flag for the prompt sheet's timer. The shown state lags the paused
  commit, so its `clock` deadlines are stale while presenting and must not be
  interpolated -- every timer displays the engine's frozen value instead.
  Because the newest frame is drawn while the ring still sits on the presented
  seat, the display also holds itself monotonic: within one turn it only moves
  down, and a value may exceed the shown one only when that seat's pool of the
  same kind actually grew (an effect granted time) -- the bonus → base handover
  is not a reset. The ring's full mark is the turn's biggest pool of that kind,
  never the latest frame's pool (`board/turnClock.ts`).
A releasing ack is recorded as `Input::AnimDone` so replays reproduce the
  same pauses (`docs/REPLAY.md`); an ack that releases nothing is answered
  `released: false` and writes no state and no log line.

### Order roll (`/order-ready`)

The match opens on the 1d20 turn order (`G-FLOW-13`). Each seat's client
posts `POST /api/rooms/{id}/order-ready` once it has the settled faces on
screen; the phase ends as soon as every seat with a client has acked, so it
does not sit out a fixed pause. A 4 s cap of ticks still ends it for a seat
that never acks (hidden / closed tab, dropped connection), and bots /
taken-over seats never need one. The ack is recorded as `Input::OrderReady`
so a replay reproduces the shortened phase; a repeat or stale ack is accepted
but changes nothing (`{ok, ready}` says whether it registered).

### Match commands (`/act`)

The body is the original `NetMessage` shape; only the fields the command uses matter.

| `act` | fields | when |
|---|---|---|
| `ban` | `character` (empty = no ban) | Ranked ban phase, your turn |
| `pick` | `character` | pick phase, your turn |
| `deck` | `cards` (10 ids) | deck phase |
| `roll` | | your turn, before moving |
| `buy` / `build` | `value` = tile (optional check) | after moving onto that tile |
| `mortgage` / `redeem` | `value` = tile | your turn (rules as in the original) |
| `play` | `card` | your turn, before moving |
| `discard` | `card` | hand over the limit |
| `end` | | your turn, after moving |
| `answer` | `prompt` = prompt id; `value`, or `cards` for `mortgage` / `pick` prompts; auction: `value` = bid, `-1` = pass | a prompt is waiting for you |
| `vote` | `value` 1 = yes, 0 = no | start or answer the end-match vote |
| `leave` | | forfeit |
| `debug` | `debug` = money / tp / give / draw / state; `value`; `target` = player index (-1 = sender); `card` for give; `character` = state key | **debug builds only**, no pending routine or movement; a release server rejects it as `err.unknown_act` |

### In-game console

Press the backquote / tilde key (`\`` / `~` / `～`) to toggle the console;
Escape closes it. Opening it keeps the game running. The shortcut does not
interrupt typing in other inputs or IME composition. The console stays above
scene transitions and popups and is also available during boot and replays.

Enter `help` for all commands. `status`, `players`, `hand`, `inspect`, `cards`
and `tiles` inspect the current screen's match and data. `act {"act":"diceRollBefore"}`
sends an ordinary engine command; `auto off` returns the seat from autopilot
before manual commands. Replays allow inspection only. Up/Down recalls the
last 100 commands; Tab completes an unambiguous command name.

Cheats use zero-based player indices (omit the index for yourself):

```text
money 50000          # set your money
tp 10                # move without passing or landing effects
give "Ringing Bloom" # add a card by unique exact name or ID
draw 2               # draw from your deck
state fire 2         # set an existing counter, respecting its declared cap
inspect player       # list your state keys and bounds
```

Money is limited to 0–100,000,000; draw/give counts to 1–100. Cheats reject
invalid seats/cards/keys, inactive players, setup/end phases and pending
prompts. They run through `RecordedMatch::act`, so saves, live views and
replays retain the changes. A successful cheat sets `MatchState.debugOpen`
(shown as `cheated` in `status`) and emits a localized match-log entry -- a
match whose state carries the flag (in the save and therefore in the record's
checkpoints) is the record's mark that a cheat was used.

**Cheats are compiled only into debug builds.** The handler
(`game-core/src/engine/debug.rs`) is gated on `cfg(debug_assertions)`, so:

* a `--release` server / binary and the production browser glue carry no cheat
  code at all -- a `debug` act is refused as an unknown command (`err.unknown_act`);
* a release server also refuses `debug` acts at the HTTP boundary
  (`crates/server/src/api.rs`) so a forged message reaches neither its engine
  nor the record log (which keeps even refused inputs). A debug-built server
  forwards them instead: cheats run online in debug builds (Solo / Casual /
  Ranked alike) and the engine marks the match (`MatchState.debugOpen`) so the
  record shows the cheat use;
* the browser console only offers the cheat commands when the loaded engine
  reports `cheats_enabled()` (a `wasm-bindgen` export that answers
  `cfg!(debug_assertions)`), and rejects them otherwise with "cheats are not
  available in this build";

The glue build profile follows `NODE_ENV`, the same switch the web bundle's
dead-code elimination uses (`tools/build-glue.mjs`,
`tools/build-bot-glue.mjs`):

| Path | Profile | Cheats |
|---|---|---|
| `NODE_ENV=production node tools/build-glue.mjs` | `--release` | no |
| `npm run build` (deploy; its `prebuild` runs build-glue) | `--release` | no |
| `npm run dev` (its `predev` runs build-glue), `NODE_ENV` unset / `development` | debug | yes |
| `tools/rebuild-engine.mjs` (archive rebuild) | forced `--release` | no |

A debug wasm is much larger and slower than the release one -- never ship it.
`tools/archive-engine.mjs` enforces that: it refuses to freeze a browser engine
whose `cheats_enabled()` is true or whose `engine_id.json` says `profile:
"debug"`, so a debug build can never become a deployed replay bundle.

The console captures browser logs, uncaught errors, rejected promises and
live match events. Filter by source, warnings/errors or text, toggle scrolling,
clear the display or export a `.log` file. Card activations also post a
machine-readable `[card]` debug line (card, trigger kind, seat, field instance,
target, negation, results) above the prose copy. The in-memory log is
unbounded and neither entries nor text are truncated; the output pane windows
its rows at render, so a long session keeps searching and exporting without
mounting the whole list. Neither logs nor history write to the profile or
match save.

Ctrl-F (Command-F) opens an in-pane find over the **whole** log -- the browser's
native find only sees the rows in the window. The same find serves the match
record on the board (the phone card tab switches back to the log to show it).
It matches case-insensitively, marks every hit on rendered rows, jumps the
window to each one as Enter / Shift-Enter cycles, and closes with Escape
without closing the console or changing the record's filter. Small controls
carry their own `aria-label` for the count and the previous / next / close
buttons.

Run the console unit tests with `npm --prefix webui run test:console` (Node 24+).
The keyboard, command validation and browser log capture tests use Node's
built-in test runner. Engine cheat persistence and replay checks run with
`cargo test -p game-core --test debug` (debug build); the compiled-out path is
pinned by the same test under `cargo test --release -p game-core --test debug`.

## SSE stream

| `event:` | `id:` | `data:` |
|---|---|---|
| `hello` | | `{you, room}` |
| `room` | | `RoomInfo`, whenever it changes |
| `event` | `<matchId>:<eventId>` | `MatchEvent` (one per log line / animation step) |
| `match` | | `{state, hand, handNotes, you, player_id, tileQuotes}`, whenever the state changes |
| `dissolve` | | `{reason}` — the room is gone |

* `hand` / `handNotes` are only ever your own; `state.players[*].hand` is just a count.
* A **spectator**'s `match` frame is the public view: `playerId` is `-1` (no
  seat), `you` is the spectator's room member id, and `hand` / `handNotes` /
  `draw` are empty. The per-viewer extras (`aiAnswer` / `playable` / `estCost` /
  `skills`) are absent on the online path for everyone; a spectator has no
  seat to derive them from either. `tileQuotes` is the seat-independent
  reading. See §Spectating.
* Only `event` frames carry ids. On reconnect the browser sends the last one as
  `Last-Event-ID` and the stream resumes right after it. A new match (new `matchId`)
  starts from its first event.
* `state.prompt` describes the prompt in progress (`id`, `kind`, `players`, `answers`
  with `-1` = still waiting, `timeLeft`, auction `bid` / `bidder`).
* Keep-alive comments every 30 s by default (`--sse-keepalive` / `BM_SSE_KEEPALIVE`).

## Spectating

`POST /api/rooms/{id}/join` with `spectate: true` makes the caller a **watcher**:
no seat, no secrets, no input.

* **When.** A spectator may join a room that is already `playing`, or one that
  is `full`. The room password still applies (`err.join.password`); so does the
  protocol version. Rejoin by session token always returns the existing
  membership, seat or spectator.
* **Wire.** `RoomInfo.spectators: RoomSpectator[]`
  (`{id, player, persona, cnId}`) rides alongside `members` and is omitted
  while empty. Spectator ids come from the same counter as seats, so a
  spectator id is never a seat id. `GET …/state` and the SSE `match` frame use
  the unseated view above (`playerId: -1`).
* **What they cannot do.** `act` / `anim-done` / `order-ready` / `ready` / `start` / `bots` /
  `weights` / `clock` / `nonce` are seat-only and answer `err.not_a_player`.
  The engine would also refuse an unseated member (`err.not_in_match`).
  `GET …/record` stays 403 `err.record.forbidden` -- the sealed record reveals
  every hand and the deck order.
* **Seats.** Spectators are excluded from `maxPlayers`, from the match's
  participants at `start`, and from the fair nonce window. There is no cap
  on how many may watch a room.
* **Presence.** A spectator is never marked `away` and never hands a seat to
  the AI. A stale one is simply removed from the room. Leaving never forfeits
  (`act: "leave"` is skipped for them).
* **Lifetime.** A room dissolves when no **human seats** remain
  (`humans() == 0` -- a bot-only roster does not keep a room alive), even if
  spectators are still watching. They receive `dissolve` like everyone else.
* **Taking a seat.** `join` with `spectate: false` upgrades a spectator in
  place (same member id, same token) once a seat is free. The password and
  version were already checked when they joined to watch.

## Match records

The server records every online match as an input log beside the match blob
(`docs/REPLAY.md` §4): `Init::Seed` (members, seed, weights), every ordered
public call (`act` with its Ok/Err bit, tick runs, `quick_start`, `finish`,
`member_left`, `member_back`), and a state-hash checkpoint at each turn
boundary. When the match ends the log is sealed into a `RecordFile` -- seats
from the final view, `final_hash` an FNV-1a-64 of the final `Match::save()` --
and stored **zstd-compressed** as `record:{room}:last`; the log is then
cleared. Seal-time compression is enough: the in-progress log stays one JSON
line per entry. The same seal also writes the durable archive copy
(`docs/REPLAY.md` §1): one `.bdrec` plus a `.json` sidecar under
`<records>/<room>/<match>`. The store copy below is a cache; the archive is
never expired.

**`GET /api/rooms/{id}/record`** serves that `.bdrec` -- the store's last copy,
or, once it has expired or been replaced, the newest archived match the caller
sat in:

| Case | Answer |
|---|---|
| the room is still playing | `409` `err.record.live` |
| nothing sealed yet / archived | `404` `err.record.none` |
| the caller was not in the match | `403` `err.record.forbidden` |
| otherwise | `200`, the record as `application/zstd`, `X-Match-Id` naming it |

**`GET /api/rooms/{id}/records`** lists the room's archived matches, newest
first, narrowed to the caller's own seats: `{ "records": [ { id, created,
ended, reason, rounds, totalTicks, seats, members } ] }`. **`GET
/api/rooms/{id}/records/{match}`** downloads one of them with the same headers
as above. Both answer `403 err.record.forbidden` when the archive names no seat
of the caller, and the named download is `404 err.record.none` for an unknown
id.

Participation is resolved through the room's member → session-token map: the
caller's token names a member id, and that id must be one of the seats the
record was sealed for. A participant who has since left the room (and would
rejoin under a fresh member id) is therefore outside the set -- deliberately
narrow, since the full record reveals every hand and the deck order.

* **The body is the sealed bytes as stored**: a zstd-framed `.bdrec`
  (`Content-Type: application/zstd`), with
  `Content-Disposition: attachment; filename="bdrec-<room>-<yyyymmdd-hhmm>.bdrec"`.
  Deliberately **no** `Content-Encoding: zstd` -- a browser would transparently
  decode that, and inconsistently; the client decompresses in wasm
  (`ReplayMatch::from_record_bytes`), which sniffs the magic and also accepts
  gzip and plain JSON. A record stored before compression is plain JSON and is
  served as-is as `application/json`.
* **Storage.** `StoredRecord` holds the bytes. Redis writes them with a
  binary-safe `SET` under `bm:rec:<room>` (the member list rides a companion
  `bm:rec:<room>:members` key, same TTL) and reads them back with `GET`; the
  in-memory store keeps the bytes in its 64-entry LRU. A value written before
  compression (one JSON envelope) is still read and served.
* **TTL 24 h on the cache only.** `record:{room}:last` is written with a 24 h
  expiry (Redis `SET EX`; the in-memory store bounds itself to a 64-entry LRU
  instead of a clock). The in-progress log gets the same expiry so a box that
  dies mid-match does not leak a list. The archive beside it has no TTL: a
  deployment prunes `<records>` itself.
* **Archive directory.** `--records DIR` / `BM_RECORDS` (default `records`
  beside the data directory, outside the served `/data`) is the durable store
  for every sealed match; every process of one deployment must name the same
  shared directory. Writes are atomic
  (temp file + rename), so a crash leaves at worst an unlisted orphan, never a
  half record. Archive failures are logged and do not fail the seal -- the
  store copy still serves the match; `/records` is simply missing it.
* **`gaps`.** The open tick run and the record-log counters live in the store
  (`RecordMeta`), written under the match lock, so a process that dies mid-match
  (or a second server taking over) continues the same log. `header.gaps = true`
  only when something was actually lost: a store write failed, or a holder died
  between the blob put and its log append (the `dirty` flag). A gapped record
  still plays; it is just not checkpoint-verifiable.
* **Tick quantization.** The match clock is a fixed-step accumulator **per
  room**, held only while this process owns the room's tick lease (below):
  `k = floor(acc / 0.05).min(10)` whole quanta per ticker wake-up, each worth
  `0.05 * time_scale` of game time. The record seals that quantum into
  `header.step`, so a replay feeds the engine the identical `tick(dt)` f32s.

## Several servers, one store

Every piece of game-relevant state lives behind `CrossState` (sessions, room
records, match blobs, record logs, the fair slot, presence, the coordination
keys). Two server processes pointed at one Redis can serve the same match --
players of one room may be connected to different servers -- and either can
restart at any point. Redis is the only shared state; the engine workers are
stateless (`Match` blob in, blob out).

What is process-local, and why that is fine:

* **SSE cursors and the local broadcast fan-out** -- per-connection caches.
  Pumps also re-poll the store every ~2 s, so a missed note is latency.
* **Bot ponder trees / the decision cache** -- performance only.
* **The turn-clock's monotonic origin** (`server_time_ms`) -- per process. A
  client that lands on another process re-syncs via `POST /api/clock`; the
  engine's own `base_time` / `bonus_time` are in the match blob and do not
  care.
* **The bot ponder slot** (`Drive::pondering`) -- one speculative search per
  seat per process; a second process speculating on the same seat wastes work
  but cannot corrupt anything.

Coordination keys (all TTL'd, so a dead holder frees itself):

| key | TTL | who takes it |
|---|---|---|
| `room:{id}` | 10 s | one room mutation (re-reads the record inside) |
| `match:{room}` | 10 s | one match op: get-blob → worker → put-blob → log |
| `tick:{room}` | 3 s | the room's ticker lease (renewed each beat) |
| `botclaim:{room}:{member}` | 15 s | one advanced-bot probe |
| `botwait:{room}:{member}` | 50–200 ms | the post-probe cooldown |
| `roomcode:{id}` | 10 s | a room id at creation (`SET NX`) |
| `presence:{room}:{member}:{stream}` | 60 s / timeout | one live SSE stream, refreshed by its pump |
| `presence:{room}:{member}:idle` | 30 s lobby / 300 s match | join + post-stream silence grace |

## Presence

An open stream counts as connected. Each live SSE stream owns a store key
(`presence:{room}:{member}:{stream}`) that its pump refreshes every loop; an
`idle` key covers "joined but no stream yet" and the grace after the last
stream closes. A player with **no live key** for the silence grace is stale:

* in a match: the AI takes the player (`members[].away = true`); reopening the
  stream hands it back. The match grace is `presence_timeout` (300 s) so a
  refresh or dropped connection can reconnect;
* in the lobby (not `playing`): removed from the room. The lobby grace is
  shorter (30 s, `PRESENCE_LOBBY_TIMEOUT`, capped by `presence_timeout`) so a
  closed host/member tab does not leave the room listed for minutes. If the
  host leaves, hosting passes to the next human; the last human dissolved the
  room and it leaves `/api/rooms`;
* after a match ends: an `away` seat that never reconnected is no longer skipped
  for ever. The room resets to `playing = false`, its leftover `idle` key is
  trimmed to the short lobby grace, and the next reaper pass removes the
  absent member (host passes to the next human, or the room dissolves).

A **spectator** with no live key is removed from the room -- never marked
`away`, never handed to the AI (they have no seat). See §Spectating.

Because the keys are in the store, a stream held open on server B keeps the
member present as far as server A's reaper is concerned.

## Differences from the original

* No host machine: hosting passes to the next human when the host leaves; the room
  closes when no humans remain.
* No LAN/Steam discovery or direct TCP; the room list comes from `/api/rooms`.
* Protocol version is `9` (the original TCP/Steam protocol was `8`).

## Sessions and seat identity

See [PROFILE.md](PROFILE.md) for the BFF game ticket, opaque bearer, and stable seat identity.
