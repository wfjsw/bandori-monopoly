# Card Development Handbook

This guide takes a card from its rulebook passage to a tested, buildable, replayable, and deployable rule. It focuses on the authoring workflow; the complete trigger, payment, guard, and replay references are in [CARDS.md](CARDS.md), [GUARDS.md](GUARDS.md), [ACTIVATION.md](ACTIVATION.md), and [REPLAY.md](REPLAY.md).

> **Read the current source.** This worktree was checked at commit `ff825f35` (base `c274384e`), where `card_sdk::abi::ABI_VERSION` is `126`. Treat the source, not a historical version in an example, as authoritative. In particular, ordinary effect bodies return `card_sdk::Asked`, and `ctx::set_dest` requires a `ZoneChangeCause`.

## 1. Architecture and execution model

| Layer | Real paths | Responsibility |
|---|---|---|
| Card authoring | `rules/cards/card-*/src/*.rs` | One `CardDef`, its entries, metadata, and Rust effect functions |
| Generic SDK and ABI | `crates/card-sdk` | `On`, `ctx`, `Msg`, filter payloads, host imports/exports, and postcard wire types |
| Game-specific shared library | `rules/bandori-std`, `rules/status`, `rules/markers` | Game vocabulary and helpers shared by multiple rule crates |
| Rules host and engine | `crates/game-rules`, `crates/game-core` | Dispatch, world snapshots, prompts, commits, settlement, and sandbox instances |
| Registration and aggregation | `rules/cards/card-*/src/lib.rs`, `rules/Cargo.toml`, `rules/cards/card-all` | Band `rlib` crates linked into one shipped `cdylib` |
| Build products and consumers | `dist/cards`, `dist/fixtures`, `webui/public/assets/rules`, `crates/rules-native` | Server/browser modules, test fixtures, and native bot rules |

The source layout is **not one published WASM file per card**. Each band is an `rlib` crate containing one Rust module per card. `tools/rules-aggregate.mjs` generates `rules/cards/card-all/Cargo.toml` and `rules/cards/card-all/src/lib.rs`; that `cdylib` links cards, skills, tiles, marks, statuses, and events into one shipped `card_all` module. The aggregate files are generated: do not edit them by hand.

### 1.1 A body is straight-line, replayed Rust

A normal body is `fn(player_id: i32) -> card_sdk::Asked`, where `Asked = Result<(), Prompt>`:

1. An `ctx::ask_*` call or pausing host effect needs an answer.
2. The host stops the run, publishes a prompt, and retains the world snapshot, including RNG.
3. After the answer, the host runs the body **from the beginning** against that snapshot.
4. The body reaches the same prompt with the recorded answer and continues. The host commits the completed run.

Use `?` on every `Asked` result and finish with `Ok(())`. Do not use `unwrap_or`, `ok()`, or `let _ =` to discard a prompt: the host rejects a body that publishes a prompt and keeps running. Guards are queries against a throwaway world; they are not effects and must not prompt.

Dispatch is **entry category -> CEL condition -> residual WASM guard -> body**. `On::Action` reacts to an event and may emit effects. `On::Filter` is a pure value, decision, gate, or payload rewrite; it cannot prompt and must not use effect calls such as `ctx::gain`. Each Action or Filter entry has one kind. A Counteract entry may list several `ChainKind`s.

### 1.2 What crosses the boundary

- `card_sdk::ruleset!` exports `ruleset_abi_version`, `ruleset_manifest`, `ruleset_on`, and `ruleset_metadata`. Manifest and metadata are postcard, not hand-written JSON.
- `card` and `entry` identify flattened manifest entries. `ruleset_on` runs `OP_GUARD`, `OP_DECLARE`, `OP_COST`, or `OP_RUN`; a Filter's body has its own typed shape.
- `.declare_arg` serializes a card-private activation type with postcard. The host stores it, then returns it to the body on the next call. `Declared<T>` is `Result<Activation<T>, Prompt>`; use `Activation::Decline` or `Activation::Arg(value)`.
- Messages and other byte buffers use packed `(pointer << 32) | length` values. `rt::leak` handles that representation; native builds use an arena handle instead of truncating a 64-bit pointer. Do not hand-roll pointers at card call sites.
- `key!("name")` creates `cards:<crate-name>.name`. `Msg` is a key plus typed arguments, not pre-rendered English or Chinese text.
- `card_sdk::ctx` is generic. `bandori_std::ctx` re-exports it and adds game vocabulary. Shared filter types such as `PlanValue` belong in the SDK; activation structs belong to their card; cross-card calls use `ctx::send`, `ctx::query_guard`, `ctx::invoke_entry`, or `ctx::play_card`.

## 2. Add a card from scratch

### 2.1 Establish the rule contract first

1. Read the exact id and passage in `docs/rulebook/cards.json` and `docs/rulebook/cards-sheet.csv`. The rulebook is the specification, not the behavior of an existing implementation.
2. Split the text into clauses. For each, write down its trigger, eligibility, optional decision, targets, ordered effects, destination, expiry, and behavior when there is no target or the effect is negated.
3. Keep the printed source and its card name, tags, group, and owner in the module's metadata. Character-exclusive deck/activation rules are roster data, not an improvised body check.
4. Quote the passage in the module and cite each clause beside its code. Use `TODO(规则书)` for an unresolved ruling and `TODO(ABI)` for a missing mechanism.
5. Check the same vocabulary in existing cards and tests. Do not invent an `On`, `ctx`, or `ChainKind` name from a translated phrase.

`python tools/rulebook/cite.py` refreshes source quotations; `python tools/rulebook/check.py` checks quotations and citations. Use `python3` if `python` is not installed.

### 2.2 Create and register the source

For a new card in an existing band:

- Add `rules/cards/card-xxx/src/<card>.rs`.
- In `rules/cards/card-xxx/src/lib.rs`, add `pub mod <card>;`, `use <card>::CONSTANT;`, and the constant to `pub static CARDS: &[card_sdk::CardDef]`.
- Add every `key!` to both `rules/cards/card-xxx/locales/zh-CN.json` and `en.json`.
- Add focused tests under `rules/tests/tests/`, normally the band's file or `spec_card_<band>.rs`; put cross-rule tests in `cross_*.rs`.
- For a **new band crate**, add an `rlib` `Cargo.toml`, add its workspace dependency in `rules/Cargo.toml`, and mirror that path in the root `Cargo.toml` for native hosts. The build's aggregate generator scans the band automatically. Add `rules-status` only if the crate uses it.

The minimal registration shape is:

```rust
// rules/cards/card-xxx/src/lib.rs
pub mod example_card;
use example_card::EXAMPLE_CARD;

pub static CARDS: &[card_sdk::CardDef] = &[EXAMPLE_CARD];
```

### 2.3 A complete minimal example

This is a real, compilable example. `PPP:Example` is a proposed id, so add its actual rulebook entry and use its real title when implementing it. The example deliberately demonstrates a gate, a player decision, and a state latch; a simpler card needs no `state` or `ask_yes`.

```rust
//! 规则书（docs/rulebook/cards.json, id `PPP:Example`）:
//! > Example:
//! > [手]:
//! > Gain 1000 money. On your first play, optionally draw 1 card. Banish this card.

use bandori_std::ctx;
use card_sdk::{key, para, sec, CardDef, CardText, Msg, On};

const USED: &str = "latch:example_used";

pub const EXAMPLE: CardDef = CardDef::new(
    "PPP:Example",
    &[On::Play("state(owner, 'latch:example_used') == 0", None, play)],
)
.meta(&card_sdk::meta::CardMeta::new()
    .name("Example")
    .raw_name("Example")
    .tags(&["手"])
    .text(CardText::of(&[sec("[手]:", &[
        para("Gain 1000 money. On your first play, optionally draw 1 card. Banish this card."),
    ])]))
    .fields(&[("group", "Poppin' Party"), ("owner", "")]));

fn play(player_id: i32) -> card_sdk::Asked {
    // The printed card is banished after this effect.
    ctx::set_dest(ctx::Dest::Banished, card_sdk::abi::ZoneChangeCause::Effect);
    ctx::gain(player_id, 1000, &Msg::new(key!("example_reason")))?;
    let take = ctx::ask_yes(
        player_id,
        &Msg::new(key!("example_title")),
        &Msg::new(key!("example_draw")),
    )?;
    if take {
        ctx::state::set(player_id, USED, 1);
        ctx::draw(player_id, 1)?;
    }
    Ok(())
}
```

If using a residual play gate instead, its signature is `fn(i32) -> Option<Msg>`:

```rust
fn cant_play(player_id: i32) -> Option<Msg> {
    if ctx::state::get(player_id, USED) == 0 {
        None
    } else {
        Some(Msg::new(key!("example_already_used")))
    }
}
```

Declare it as `On::Play("", Some(cant_play), play)`. Keep eligibility in the condition/gate, not in the body's first effect. The corresponding JSON keys are:

```json
"example_reason": "Example",
"example_title": "Example",
"example_draw": "Draw 1 card?",
"example_already_used": "Example has already been used"
```

Add these to both locale files, with translations appropriate to each language. Do not paste them as a second JSON object into an existing file; they are properties of its existing top-level object.

### 2.4 Start with real simple cards

Read `rules/cards/card-ppp/src/popipa.rs` for `PPP:Popipa`. Its body uses the current API exactly:

```rust
fn popipa(player_id: i32) -> card_sdk::Asked {
    ctx::set_dest(ctx::Dest::Banished, card_sdk::abi::ZoneChangeCause::Effect);
    ctx::gain(player_id, 1000, &Msg::new(key!("popipa_reason")))?;
    ctx::add_to_dest(player_id, "PPP:[衍生]Pipopa", ctx::Dest::DeckRandom, false);
    ctx::log(
        player_id,
        &Msg::new(key!("popipa_added")).player_id("who", player_id),
    );
    ctx::draw(player_id, 1)?;
    Ok(())
}
```

`POPIPA` is registered in `rules/cards/card-ppp/src/lib.rs`; its `popipa_reason` and `popipa_added` keys are in that crate's locale files. Its test is `rules/tests/tests/ppp.rs::popipa_gains_adds_draws_and_removes`.

For a field card that places itself, use `ctx::place_self_to_field(player_id, ID, &note, ZoneChangeCause::Play)`; it combines `set_dest(Dest::Field, cause)` with `place_card`. `place_card` alone creates another field instance and does not set the played hand card's destination. `PPP:（有咲）等等等一下` in `rules/cards/card-ppp/src/arisa_wait.rs` is a worked example.

### 2.5 Metadata and entry presentation

`CardMeta::name`, `raw_name`, `text`, `tags`, `derived`, and `fields` live beside the rule. `CardText` uses `sec`, `para`, `steps`, `it`, `items`, and `it_sub`; it is not a flat string whose structure the frontend must guess. `CardDef::props` declares static facts such as `prop::EST_COST`, `prop::HAND_LIMIT_DELTA`, or `prop::SONG`, not mutable per-turn state.

The roster is exported from `ruleset_metadata`. There is no longer a flat `data/cards.json`, `data/characters.json`, or `data/bands.json`. `rules/bandori-std/src/roster_order.rs` is generated canonical order data. Display-only columns are exported to `webui/src/generated/display.json` by `tools/export-display.mjs`; see [DISPLAY.md](DISPLAY.md). When changing the fixture roster, regenerate it with:

```sh
cargo run -p rules-native --example dump_roster -- --fixture crates/game-core/tests/fixtures/roster.json
```

Do not confuse the entry fields:

- `On::id` is a stable internal ASCII slug, not a title.
- `On::label` is display text for the effect-applied clause.
- `.counter_reason(key!(...))` is a localized timing clause for the prompt.
- `On::texts` supplies tile/deed text for tile and event rules.
- `.silent()` hides mechanical bookkeeping's header and flash, not a real effect.
- `.flash(...)` changes the flash policy, not the condition or state.

## 3. Conditions, guards, and effects

### 3.1 Conditions and residual guards

The condition is a CEL string, `""` for no additional condition. `card_sdk::condition::MINE` is `"actor == owner"`. Conditions are compiled once by `RulesetBuilder::build` and during `build-ruleset`; parse errors, unknown names, and non-integer literals fail closed with `RuleError::BadCondition`.

```rust
use card_sdk::{Action, CardDef, On};

On::Action(Action::TurnEnd(
    "card.placed && actor == owner",
    Some(residual_guard),
    tick,
))
```

The category already owns the trigger kind; do not repeat it in a condition. Put schema-expressible checks in CEL, and leave derived scans, game-specific helpers, and cross-card applicability in the residual guard. The schema is in [GUARDS.md](GUARDS.md). `crates/cond` is the `rules-cond` compiler/runtime; `crates/cond-ir` is the `rules-cond-ir` representation. `rules/bandori-std/src/cel.rs` supplies ruleset-specific vocabulary, not the host CEL implementation.

`tools/build-ruleset.mjs` writes the compiled conditions to a content-addressed `conds-<sha256>.bin` and lists it in `dist/cards/index.json`. The browser loads the lean compiled form with `rules-cond`'s runtime-only feature; a missing required condition blob is an error, not an implicit true condition.

For an optional declaration decision, use `.declare_arg(collect, body_with_arg)`. The argument type implements `serde::Serialize`, `serde::Deserialize`, and `Default`. The collector returns `Declared<T>`; the body takes `fn(i32, T) -> Asked`. This is before the play commits. A `Decline` does not fire the body or remove the hand card. Filters do not declare.

### 3.2 Choose the right entry

| Rule text | Entry and mechanism | Constraint |
|---|---|---|
| Play from hand | `On::Play(condition, play_gate, body)` | Gate returns `Option<Msg>` and has no side effects |
| Persistent reaction | `On::Action(Action::<Kind>(condition, guard, body))` | One kind per entry; effects return `Asked` |
| Pure rewrite or decision | `On::Filter(Filter::<Kind>(condition, guard, body))` | No prompt, no mutating effect |
| Counteraction | `On::Counteract(&[ChainKind::...], condition, guard, body)` | Choose the actual chain link |
| Choose before activation | `.declare_arg(collect, body)` | Decline means the entry does not fire |
| Turn-end cleanup | `On::Schedule("id", condition, guard, body)` plus `ctx::at_turn_end` | Stable ASCII id; use `before_turn_end` or `at_next_turn_end` when the text requires |
| Tile/deed behavior | `On::Settle`, `On::Buy`, `On::Build`, `On::Mortgage`, `On::Redeem` | Use the tile-rule APIs, not an invented card hook |
| Ask another rule's applicability | `ctx::query_guard(player, id, entry_id)` | Probe only; does not execute its body |
| Ask another rule for data | `ctx::send` plus `On::Message` | Use `ctx::message` to read and reply |

A `play` is not necessarily a field placement. A card goes to its default destination unless `set_dest`, `send_to_dest`, or `place_self_to_field` says otherwise. A counteraction usually does not become a field card; a persistent effect must explicitly use `card.placed` when the text requires it to be in play.

### 3.3 Effects, nested effects, and timing

An effect link is separate from its settlement. `ChainKind::Effect` identifies the point at which an effect names its recipients; `Target`, `Abnormal`, and `Pay` happen later during settlement. Use `ctx::trigger` to inspect the current raise and `ctx::effect` to inspect its declared effect list. Do not use a payment hook to reconstruct an effect's original recipients.

Use `ctx::gain`, `ctx::pay`, `ctx::transfer`, `ctx::draw`, `ctx::add_to_dest`, and the other primitives instead of editing engine state directly. `ctx::roll` is the windowed effect-roll path; `ctx::roll_direct` is a direct roll that still animates; `ctx::roll_move` is a standalone move roll. Their signatures and purposes are in `crates/card-sdk/src/ctx.rs`. All randomness and world access must go through `ctx` or the host.

Nested calls have different meanings:

- `ctx::play_card(id, player)` runs another card's play and returns its `Dest`; the caller handles the source card's destination.
- `ctx::invoke_skill(player, id)` invokes the skill's press entry; `ctx::invoke_entry` invokes a named entry.
- `ctx::query_guard` tests whether a named entry would admit, without prompting or running its body.
- `ctx::send(&Target::..., name, &Message)` runs a matching `On::Message`; it does not directly call the other crate's Rust function.
- `ctx::raise` raises a defined kind and `ctx::raise_after` queues a post-commit raise. These are not replacements for the engine's existing payment, move, and settlement stages.

Nested calls may prompt, so propagate `?`. The host caps nested calls at `MAX_NESTING = 8` and shares remaining fuel. Nested money pipelines can open their own windows; the engine's reentrant-hook suppression prevents a card from retriggering itself on its own payment, while depth limits catch runaway recursion.

For a persistent effect, use the actual lifecycle hook. The lifecycle table in [CARDS.md](CARDS.md) distinguishes `deckBeforeGame`, `deckAtGameStart`, `drawn`, `drew`, move, settle, and turn-end points. Do not place `turnEnd` logic in `turnStart` or assume a scheduled callback runs when the card is still in play. `On::Schedule` requires an id, and the scheduling function does not require the card to remain in play.

### 3.4 A complex example: `AG:回家的路上绕个道`

Read `rules/cards/card-ag/src/detour.rs` and its tests in `rules/tests/tests/ag.rs`:

1. `some_plan_fires` uses `ctx::query_guard` on the Afterglow skill entries.
2. `On::Play` and `On::Counteract` both use `.declare_arg(pick_plan, ...)`; the card-private `DetourPick` derives `serde` traits.
3. `pick_plan` maps only live candidates into the prompt, preserving the original index mapping.
4. `On::Filter(Filter::DiceRollPlan(...))` returns a `PlanValue` with `base: Some(Dice { count: 1, sides: 6 })` and a pure reverse rewrite.
5. `On::Action(Action::DiceRollAfter(...))` consumes the one-shot latch, while `TurnStartBefore` clears an expired latch. `On::Schedule("clear_no_reward", ...)` clears the CiRCLE `NO_REWARD` prop.

The tests `detour_can_be_a_counter`, `detour_counter_arms_the_next_roll_with_explicit_state`, and `detour_next_roll_expires_at_extra_turn_start` cover declaration, state across windows, and extra-turn expiry. The lesson is to separate declaration, pure rewriting, effect, and cleanup rather than combining them in one large body.

## 4. WASM ABI, memory, and failure boundaries

`crates/card-sdk/src/abi.rs` defines the ABI and its current version. `crates/card-sdk/src/rt.rs` generates the exports; `crates/game-rules/src/host.rs` loads them, invokes entries, and turns errors into `RuleError`. `crates/game-rules/src/be_wasmtime.rs` and `be_wasmi.rs` are the server and browser backends.

The important boundary rules are:

- A guest must export the ABI version, manifest, invocation, and memory expected by the host. The loader rejects invalid modules, missing exports, incompatible ABI, and duplicate card ids. `RuleError::Load`, `DuplicateCard`, `NoSuchCard`, and `BadCondition` describe load/build failures.
- Scalar values cross as `i32`/`i64`. Structured data is postcard; the format is not self-describing, so field order matters. The guest uses `ruleset_on` for all invocation operations, not an arbitrary exported function per card.
- Guest buffers use `rt::leak`. The host reads the bytes after the guest returns, then reads/writes the exported `memory` through the backend. The guest owns the buffer; the host does not allocate inside it.
- Guest builds are `no_std` plus `alloc` on wasm32. Use `alloc::vec::Vec` and `alloc::string::String` where required. Native builds retain `std` for the host and native bot monolith. Do not rely on `std::time`, `std::thread_rng`, or process-global state in guest code.
- The wasm32 bump allocator is bounded by `MAX_MEMORY` in `rt.rs` (16 MiB); the host backends also enforce a 16 MiB memory limit. A large allocation, out-of-bounds read/write, or runaway `memory.grow` becomes a trap, not a recoverable game error.
- `DEFAULT_FUEL` is `5_000_000` for a normal run and metadata uses `500_000_000` in the host. Keep loops bounded and avoid unbounded prompt, allocation, and nested-call chains. These are implementation limits, not rulebook semantics.
- A panic, fuel exhaustion, nesting overflow, or invalid host call becomes `RuleError::Trap`. The body has a trap boundary; the host logs a card trap and follows the entry's trap/decline path. A guard that prompts is `RuleError::GuardPrompted`; `ctx::query_guard` treats it as not eligible.
- `Err(Prompt)` is a normal control-flow result, not an error. `EXIT_NEED_INPUT` and `EXIT_DECLINED` are wire sentinels. Some host primitives still use a need-input trap because their return type cannot carry the sentinel. Do not swallow either form.

Changing a shared import, export, wire type, or semantic requires a deliberate ABI update and host/native/guest compatibility checks. Adding an ordinary card does not normally require changing `ABI_VERSION`. Bump it for an incompatible wire change, not for every card edit.

## 5. Internationalization and display

Every card-generated prompt or log is a `Msg` with a locale key. Put the key in both `rules/cards/<crate>/locales/zh-CN.json` and `en.json`, and use typed arguments for names:

```rust
let msg = Msg::new(key!("example_moved"))
    .player_id("who", player_id)
    .tile("tile", destination)
    .card("card", "PPP:Example");
```

`key!` resolves to `cards:<crate-name>.<key>`. The build collects card locales into `dist/cards/locales` and then `webui/public/assets/i18n/cards-<lang>.json`. `tools/i18n/check.py` checks code/locale drift; missing keys otherwise appear as raw keys. Card text and data ids are content, while `Msg` keys are UI text. `webui/src/i18n/msg.ts` resolves `player_id`, `tile`, `card`, and other arguments; see [I18N.md](I18N.md).

Run:

```sh
python3 tools/i18n/check.py
python3 tools/i18n/scan.py
node tools/build-ruleset.mjs
node tools/export-display.mjs
```

Do not manually edit generated `webui/src/generated/display.json` or bundled locale assets when the source is the card metadata or a locale file.

## 6. Testing and determinism

### 6.1 Build and focused tests

`rules/tests/tests/common/mod.rs` is the black-box `Table` harness. It drives a real `Match` with the shipped `dist/cards` and `dist/fixtures` modules. Build those modules before running tests:

```sh
node tools/build-ruleset.mjs
cargo test -p ruleset-tests --test ppp popipa_gains_adds_draws_and_removes
cargo test -p ruleset-tests --test ag detour_counter_arms_the_next_roll_with_explicit_state
```

The package name is `ruleset-tests`, not `rules/tests`. `Table::vanilla`, `Table::with_seed`, `Table::with_opening_draw`, `Table::give`, `Table::give_play`, `Table::dice`, and prompt helpers are the available harness seams; use the exact method signatures in `common/mod.rs`. Tests should assert exact money, zones, counters, field instances, event keys, and negative cases, not merely `Ok(())`.

A useful test matrix is:

- The normal printed effect and its destination.
- A guard that rejects and a guard that admits.
- A prompt with accept, decline, and no-target cases.
- The same effect on a second play and after a turn boundary.
- A counteraction, negation, or cancellation if the text interacts with them.
- Another card, skill, tile, status, or event that can observe the effect.
- A deterministic seed and a prompt replay: assert exact outcomes and that loaded dice are consumed as expected.

For deterministic tests, use `Table::with_seed` or the harness's fixed `SEED`, load dice with `Table::dice`, and use a known draw pile. Do not use wall-clock time, `thread_rng`, `HashMap` iteration order, or `static mut` in a card. If the test needs to replay a saved match, use the existing replay probe patterns and `fresh_rules()` rather than assuming a shared rules instance is a fresh engine.

`rules/tests/tests/spec_example_card.rs` shows how to derive a contract from the printed text, use `forall`, and assert a frame. `rules/tests/tests/testworld.rs` is a lightweight `CardWorld` alternative; the full `Table` harness is the black-box integration test. `rules/fixtures/test-cards` is for test-only rules and cross-module tests, not a requirement for every new card.

### 6.2 Checks and optional suites

```sh
python3 tools/i18n/check.py
python3 tools/rulebook/check.py
cargo test -p game-rules --test pre_conditions
cargo test -p game-rules
```

Use `cargo test -p game-rules` when changing host, ABI, or shared rule behavior; do not run the entire workspace for every small card edit. Kani and fuzz are **opt-in** and are `#[ignore]`d in the default pass:

```sh
tools/kani/run.sh
cargo test -p rules-kani -- --ignored
FUZZ_ITERS=2000 cargo test -p ruleset-tests --test fuzz_interactions -- --ignored
cargo test -p ruleset-tests --test fuzz_found -- --ignored
```

Add a `#[cfg(kani)]` wrapper and harness only when a proof, boundary, or new SDK abstraction justifies it. Add fuzz coverage for interactions, long chains, or a bug seed. They are not mandatory for every card. A user replay probe is optional when a record exists:

```sh
REC=/path/to/match.bdrec cargo test -p ruleset-tests --test replay_user_probe -- --ignored
```

For a condition-focused diagnosis, run:

```sh
cargo run -p game-rules --example precheck -- rules/cards dist/cards
```

`precheck` reports condition/guard splits and kind re-checks; it is not a substitute for behavior tests.

## 7. Build, inspect, and debug

### 7.1 Build products and commands

From the worktree root:

```sh
node tools/rules-aggregate.mjs
node tools/build-ruleset.mjs
node tools/build-glue.mjs
node tools/build-bot-glue.mjs
node tools/export-display.mjs
```

`build-ruleset.mjs` runs the aggregate generator, builds the guest workspace with `wasm32-unknown-unknown`, validates modules, writes `dist/cards/index.json` and `dist/fixtures/index.json`, writes content-addressed modules and condition blobs, publishes locales and browser assets, and rebuilds the bot monolith. Its index contains the ABI, module hashes, card list, and `ruleset_sha256`; it is not a source file to edit. Do not set an extra `CARGO_TARGET_DIR` for this build unless you know how the script's staging paths interact.

`webui/package.json` wires `predev` and `prebuild` to `export-display` and `build-glue`. For a local browser:

```sh
cd webui
npm run dev
```

For a complete production build:

```sh
node tools/build-production.mjs
node tools/archive-engine.mjs --check
```

The production build runs rules, web glue, bot glue, web UI, archive, archive validation, and release server binaries in the order in `tools/build-production.mjs`. It is more than a card-only check. Deployment is separate: `tools/deploy-production.sh` operates on the dedicated deploy worktree, publishes `bm-live` and `bm-webui`, restarts `monopoly.service`, and performs health checks. Read [SERVER.md](SERVER.md) before deploying; it does not commit or push for you.

### 7.2 Debugging checklist

| Symptom | Inspect first |
|---|---|
| Module load or duplicate-id error | `ruleset_index`, the crate's `CARDS`, the generated aggregate, and the exact id in `CardDef` |
| Bad condition | The condition's schema, integer-only literals, and the `precheck` output |
| Card never fires | `CARDS` registration, `card.placed`, the actual kind, condition, and residual guard |
| Prompt appears but no effect | `?` propagation, the prompt answer, and whether the body was replayed |
| Effect occurs twice | Replay-from-the-top assumptions, `On::Action` versus `On::Filter`, and destination writes |
| Wrong destination | `set_dest` versus `place_card` versus `place_self_to_field`; the cause must be explicit |
| Wrong choice | `ask_choice` index mapping and `ask_tile` tile-id versus option-index semantics |
| Replay divergence | `static mut`, wall-clock time, random sources, hash iteration, state outside the world, and hidden test assumptions |
| Trap or exhaustion | Fuel, allocation, bounds, nested calls, and a body that continues after a prompt |
| Raw locale key or stale display | Both locale files, `key!` crate name, and the build/display export |
| Bot and server disagree | Rebuild the ruleset and bot monolith together; compare `ruleset_sha256` |

For a quick source inspection, use `ruleset_index`, `precheck`, `rules-native --example dump_roster`, and the existing test harness. Do not treat a successful Rust compile as proof of a card's printed behavior. `rules/cards/card-all` is a generated artifact, so a stale generated file is a build issue, not a place to patch a card.

## 8. Release checklist

Before handing off a card:

1. The rulebook quotation, id, tags, metadata, and clause citations are correct.
2. Every entry has the right kind, condition, guard, body, and return signature. `Action`/`Filter` and `Play`/`Counteract` are not interchangeable.
3. `CARDS` registration and any new crate workspace dependencies are complete. Generated aggregate files are not manually edited.
4. All locale keys exist in both languages; display metadata is regenerated if needed.
5. Prompts, no-target cases, negation, expiry, and destinations are tested.
6. Deterministic seed and loaded-dice tests cover the important randomness; replay/state is checked for multi-turn effects.
7. `node tools/build-ruleset.mjs`, `python3 tools/i18n/check.py`, `python3 tools/rulebook/check.py`, and focused `ruleset-tests` pass on the final worktree.
8. Host/ABI/condition changes have the appropriate `game-rules` checks; Kani/fuzz remain opt-in unless explicitly required.
9. Production and archive checks run only when the change needs them. Deployment and publication remain owner-controlled.
10. Record the exact commands and results, the worktree revision, any remaining rulebook questions, and any unverified compatibility or deployment risk.

A card does not require a new ABI for every rule. Extend `bandori-std` only for genuinely shared vocabulary; use the existing `CardDef`/`On` shape for cards, skills, events, tiles, marks, and statuses. Add a new host mechanism only when the existing `ctx` and entry model cannot express the text.

## 9. Related rules and useful references

- [CARDS.md](CARDS.md): complete entry vocabulary, trigger lifecycle, properties, counters, and nested messages.
- [GUARDS.md](GUARDS.md): CEL schema, guard layering, precompiled conditions, and counteraction eligibility.
- [ACTIVATION.md](ACTIVATION.md): declaration arguments, decline, and cross-card applicability.
- [ENGINE.md](ENGINE.md): effect versus settlement, prompt replay, nested pipelines, and ordering.
- [I18N.md](I18N.md): locale files, message wire format, and checks.
- [DISPLAY.md](DISPLAY.md): generated display data.
- [TILES.md](TILES.md): tile rules, settle, buy, build, marks, and board-owned instances.
- [EVENTS.md](EVENTS.md): event rules, active events, and expiry.
- [STATUS-HOSTS.md](STATUS-HOSTS.md): status rule hosts.
- [REPLAY.md](REPLAY.md): records, engine identity, archives, and replay.
- [SERVER.md](SERVER.md): local build, production, and deployment.

For Kani-specific harnesses and commands, see `rules/kani` and the repository `AGENTS.md`; for source-level examples, see the real paths in `rules/cards`, `rules/tests`, and `crates/card-sdk` above.
