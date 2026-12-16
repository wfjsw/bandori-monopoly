# Guard prefilter — design (2026-10-07)

Status: **G0 + G1 + G2 + G3 + G4 landed, G3 scaffolding removed** (2026-10-07
G0–G4; §8 the G1 measurements and the CEL fork, §9 the G0/G2 wiring, §10 the
G3 audit + G4 authoring pass, §11 batch 2 + workspace hygiene). The G3
migration-audit scaffolding (`legacy_*` copies, `CardDef::legacy`,
`ManifestOn::has_legacy`, `export::OP_LEGACY_GUARD`, the `guard-audit` feature)
was removed 2026-10-14 after one final equivalence run (ABI **60 → 61**;
see §5.1 / §10). The **cached counteraction index** (BOT-RESEARCH.md #1) is in
`declare_one`: per-card kind bitmask + condition pre-filter before any
`Run`/`world_copy`.

Goal: a **serialized condition** per guarded entry, emitted in the manifest and
evaluated natively by the host, so the wasm guard is only instantiated when the
condition passes. The wasm guard stays as the secondary filter.

**Distinct responsibilities (user ruling 2026-10-07).** Each layer rejects what
only it can; nothing is rejected twice:

| layer | owns | evaluated by |
|---|---|---|
| 0. category | the trigger / chain kind (`On::*` kind, `declares()`) | host dispatch |
| 1. condition | everything expressible in the CEL schema (§4.2) | host, natively |
| 2. guard | only the residual the condition cannot express (§6) | wasm |

So a guard **does not re-check the kind** the category filter already checked
and **does not re-check a clause its condition states** — an authoring rule,
not a language restriction (conditions and guards may still read `kind`, e.g.
per-kind clauses). Ordinary card / skill definitions are candidates even when
unplaced; a field-only `On::Action` / `On::Filter` must therefore state
`card.placed` explicitly in its condition. The dispatcher adds no default
placement condition. `On::Counteract` still takes a list of `ChainKind` (a
[反击] may answer several chain links); `On::Action` / `On::Filter` are **one
kind per entry**. A guard whose whole body
moves into its condition is deleted (`None`). An entry may still read
the kind to *branch behaviour*, never to reject. Consequence: the condition is
no longer an optional hint — it is part of the decision and must be evaluated
at every call site of its guard (§4.4).

A **per-step** hook (`Pass` / `PassTile` / `PassPlayer` / `PassBefore`) is the
case where layer 1 also decides presentation: a clause that only applies on a
kind of tile must say so in the condition or the residual guard, never in a
body-top `if … return`. Narrowed, it announces on its own; still true on every
tile, it is silent bookkeeping (`docs/CARDS.md` "Per-step hooks").

## 1. Why — measurement

`docs/BOT.md` §5 (4 standard bots, real ruleset, n=3–10): **55 900 module
instantiations/game**, 49 900 `CardRules` entry calls of which **48 900 are
`counteract` guard probes** (`can_counteract`, host.rs:615-641). Fire-up (fresh
Store + instantiate) is 45 µs/run = 17 % of 14 957 ms (wasmtime) and 351 µs/run
= **57 % of 39 792 ms (wasmi / browser)**. Each probe also builds a `Run` +
`cx.world_copy()` *before* the guard (wasm_rules.rs:2658-2678).

Existing prefilters, keep as layer 0: `declares()` u128 bitmask (host.rs:367-370,
493) and per-card `counteracts_to(kind)` from the manifest kind list
(wasm_rules.rs:2655). Everything below is the layer that replaces the remaining
per-card probes.

## 2. Inventory (rules/, 310 .rs)

| family | decls | distinct fns | entry | where |
|---|---|---|---|---|
| counteract guards | 51 | 50 (`can_counteract`×48, `can_counteract2`, `can_counter_fire`, `can_negate`) | `On::Counteract` | cards + `tae.rs:87` |
| hook guards | 250 | ~44 (`mine`×118, `always`×19, `crystals_changed_guard`×11, `is_placed`-only ≈30, …) | `On::Action` | cards, skills, events, tiles |
| play gates | 97 of 201 `On::Play` (`None`×104) | `cant_play`×62 + `can_use`×19 + 16 one-offs | `On::Play().counter_reason(..)` | cards |
| skill usability | (in play gates) | `can_use` family ×35 | `On::Play` | skills/ |
| gates / settle / rollplan | no guard fn (body only) | — | `On::Filter(Filter::ActGate(..))`/`Settle`/`On::Filter(Filter::DiceRollPlan(..))` | tiles, cards |

### 2.1 Recurring patterns (50 counteract bodies; hot path)

| pattern | guards | fully expressible | example |
|---|---|---|---|
| trigger kind | 44 | 44 (`On::Counteract` multi-kind arms stay as OR-lists; `On::Action` / `On::Filter` are one kind per entry) | `detour.rs:34` `kind == DiceRollValue` |
| actor rel (self / other / any) | ~30 | 30 | `welcome_mujica.rs:67` `actor != owner` |
| target rel (self / other / exists) | ~13 | 13 | `cant_look_away.rs:21` `target == owner && actor != owner` |
| `by_card` rel | 6 | 6 | `riot.rs:21` `by != owner && effect.hits(owner)` |
| effect-chain `has(kind)` / `hits(seat)` | 15 | 15 (flat link list, host-readable) | `tritone.rs:23` `effect.has(Pay)` |
| move/roll fields (roll present, kind, tag, source, remaining) | 13 | 11 | `sayo_play.rs:21` `move.kind == Walk && move.roll != null` |
| value threshold | 9 | 9 | `vocal_too_hard.rs:18` `value >= 5000` |
| once-per-turn flag (`slot` vs `turn_key`) | 3 | 3 | `ran_as_usual.rs:25` `slot('asUsualTurn') != turn_key` |
| money / can_pay | 3 | 2 | `crimson_soul.rs:41` `money(owner) >= 500` |
| tile owner / named / houses / mortgaged | 9 | 6 | `hey_kids.rs:40` `tile.owner == owner && houses > 0` |
| player-exists (others / neighbor / on tile) | 6 | 3 | `hold_hands_again.rs:28` `actor == neighbor(owner,-1)` |
| character / band identity | 2 | 2 | `two_in_one.rs:28` `character_is(owner, …)` |
| geometry (`next_dist`, `on_path`, `within5`, `near`, `dist`, `players_on`, `between`, `card.tile`) | 8 | 8 | `meet_again.rs:51`, `repaint.rs:37` |
| derived accounting / lists (`gains_this_turn`, `targeted_count`, `repeated_digits`, `plan.fixed_roll`) | 8 | 8 | `secret_rainbow.rs:112`, `hagumi_marks.rs:172` |
| derived accounting / lists (`price_tag`, `grade_of`, `buildable_targets`) | 3 | 0 → prefix only | `secret_rainbow.rs:112` |

**FULL** (every body condition in the atom set): **~30/50 (60 %)**. **PARTIAL**
(cheap prefix — usually kind + actor + move/effect — is the dominant rejector):
**~20/50**. Two guards are *only* a prefix over an opaque residual
(`even_lost.rs:25`, `mana_champion.rs:18`).

### 2.2 Hook and play families

| pattern | decls | example |
|---|---|---|
| `mine` = `trigger.player_id == owner` | 118 | `skills/skill-bands/src/mygo.rs:34` |
| `mine` + `skill_blocked(band)` | 3 | `aya.rs:36` |
| `is_placed` only / + actor | ~30 | `charity_show.rs:92` |
| `crystals_changed_guard` (card_is(ID) ∧ crystals==0 ∧ value≤0) | 11 | `crimson_soul.rs:184` |
| threshold on fire / crystals / tokens / hand / state | ~40 | `tae.rs:87` `fire(owner) >= 4` |
| money threshold (play) | 7 | `gacha10.rs:17` `money < 1500` |
| `cant_move` / counts / tile-distance (play) | ~45 | `your_light.rs:16` (dist residual) |
| `always` (no-op prefilter) | 19 | events `embers.rs:26` |

Overall: **~75 % of guards fully expressible, ~20 % partial, ~5 % prefix-only**;
0 guards need "no condition at all" beyond `always`.

## 3. What dominates runtime

`declare_one` (wasm_rules.rs:2638-2681) probes every distinct hand card that
declares the answered kind, per seat visit, per chain link. Responders per
`ChainKind` (static): **Effect 18, DiceRollValue 10**, Card 4, Roll 3, SettleBefore 3,
Pass 2, Paid 2, 1 each ×15. Runtime frequency (≈250 probes/round × 196 rounds):
every move roll, every payment/effect declaration, every settle — i.e. the
Effect/DiceRollValue/Settle*/Card windows hold most of the 48 900 probes. The
actor-relation atom alone rejects ~3/4 of the probes on `actor == owner` guards
whenever the trigger belongs to another seat (13 of 50 counteract bodies lead
with it; 118 hook decls are exactly `mine`).

## 4. Condition language — CEL vs atoms

### 4.1 Options

| | A. closed atom set | B. CEL string (recommended) | C. CEL lowered to atoms |
|---|---|---|---|
| authoring | builder / const lists next to the guard | `condition: "actor == owner && move.roll < 6"` next to the guard | same as B |
| wire | postcard enum of atoms (~1–2 B/atom) | `Option<String>` in `ManifestOn` | atom IR, lowering at load |
| eval | match ladder, ~0.1–0.5 µs | tree-walk over parsed AST, est. **1–5 µs** | as A |
| deps / size | ~2 KB | `cel` 0.15.0 → antlr4rust + nom + serde (P0 spike: pure Rust, builds wasm32; **re-verify 0.15** after the crate rename) | host keeps `cel`; browser keeps only atoms |
| expressiveness | fixed vocabulary; `money >= tile_price/2` needs a bespoke atom | arithmetic, comparisons, `||` of arms; int-only mandate | anything that fits the atom grammar; build error otherwise |
| soundness | identical (authored necessary condition + audit) | identical | identical |

**Recommendation: B, CEL as first-class**, with C as a later optimisation if
measurement says eval or binary size matters. Rationale: the guards are already
small integer predicates — CEL re-expresses them without a vocabulary committee
(`tomoe_savior.rs:25` `money(owner) >= tile.price + tile.houses * tile_attr(tile.id, "house")`, `hold_hands_again.rs:28`
`actor == neighbor(owner, -1)`, `secret_rainbow.rs:112` grade compares), eval is
two orders of magnitude below instantiate cost, and the per-window context (§4.2)
amortises the rest. Mandate **ints only** (docs/P0-FINDINGS.md:76-85: CEL does
not mix Int/Float — reject float literals at compile); keep optional features
(`regex`/`chrono`/`json`) **off**. Spike gate: `cel` 0.15.0 must build for
`wasm32-unknown-unknown` (web-glue runs the engine in the browser) before G1.

### 4.2 Variable schema (host-side, no guest)

Built **once per chain window / trigger** (`declare_one`, `run_hook`), reused by
every candidate; the owner overlay is per candidate.

| layer | variables (ints / string ids) | source |
|---|---|---|
| window | `kind` (a **string** spelling, `VarTy::Str`), `actor`, `target`, `tile`, `value`, `step`, `by`, `pay_is_rent`, `pay_kind`, `pay_is_fixed`, `pay_total_stage`, `charge_is_skill`, `settle.tile`, `settle.owner`, `settle.houses`, `settle.mortgaged`, `settle.outcome`, `move.roll`, `move.kind`, `move.remaining`, `move.is_main_move`, `move.dir`, `move.rolled`, `move.effective`, `move.tag('name')`, `roll_source`, `roll_purpose`, `roll_rerolled`, `roll_unused_face`, `roll_chosen_index`, `roll_final_face`, `roll.count`, `abnormal`, `trigger_card`, `plan.fixed_roll`, `counter_name`, `chain_count` (alias `chain.count`), `chain_has(kind)`, `chain_hits(seat)`, `chain_depth`, `subject_range_card`, `extreme_armed`, `pending_negation` | `Trigger` + effect-link list (same data `effect::*` imports read); `settle.*` from `Trigger.settle_tile` / `Trigger.outcome` (stamped at raise), its `owner` / `houses` / `mortgaged` read off that tile; `roll.*` from `Trigger.roll`; `plan.fixed_roll` from `TurnCtx.fixed_roll` |
| window | `turn_player`, `turn_key` | `PlayCtx` / `TurnCtx` |
| candidate | `owner` (= `player_id` arg), `owner.money/hand/pos/out/stay/stun/exile/tiles` (count) | `World`/`Player` |
| candidate | `card.id`, `card.placed`, `card.counter('name')`, `card.tile`, `slot(name)`, `tok('name')`, `tile_named(name) -> id` (every board name registered; `-1` when unknown, matching the guest) | `World` field instances + marks; `card.tile` from the running instance (`ctx::self_tile`) |

Content sugar keys are **not** extra schema rows: they lower to `state(p, key)`
(see §4.2b) and read the one keyed-int door.

The G06 chain facts: `chain_depth` is 0 at the root link, `n` for `n` counters
deep; `subject_range_card` is 1 when the answered link's **subject** card
declares `prop::RANGE_CARD`; `extreme_armed` is 1 when an extreme is armed on
the play or a declared answer on this link declares `AnswerEffect::ARMS_EXTREME`;
`pending_negation` counts the declared, unresolved answers on this link whose
entry declares `AnswerEffect::NEGATES`. All four are stamped before the offer
(`wasm_rules::stamp_window`) and read the chain, never the world.

Not in the schema (residual, stays in the wasm guard): `price_tag` (rent-table
lookup), `grade_of` (a 48-row character→grade table local to the card),
`buildable_targets` (the engine's `cant_build_on`), `skill_blocked` semantics
beyond a `cand_has` int mirror, and `cant_move` (a 3-valued engine status
whose refusal message must stay specific). Geometry (`dist`, `next_dist`,
`on_path`, `between`, `near`/`owned_within`, `within5`/`others_within`,
`players_on`), the turn counters (`gains_this_turn`, `targeted_count`) and the
pure int predicate `repeated_digits` **are** in the schema now.

### 4.2b The condition vocabulary (kernel vs CondExt)

`rules-cond`'s `vocab.rs` is the definition of every **kernel** condition name:
one `VOCAB` entry per name, from which the schema/lint's name lists, the CEL
type info, the binding and the evaluator registration are all derived. Adding
a kernel name = one entry + a `CondView` accessor (and that accessor's host
implementations). No edits to `schema.rs` / `eval.rs` tables.

**Kernel vs content (`CondExt`).** The kernel keeps a closed generic algebra
(`money` / `hand` / `pos` / `tiles` / `out` / `stay` / `stun` / `exile` /
`state(p, key)` / `tile_is` / `tile_attr` / `tile_in` / `cand_has` / …). Game
spellings survive as **content-authored sugar `Name` rows** installed once via
`rules_cond::install_ext(bandori_std::cel::ext())` (assembled in
`bandori_std::cel`). Authoring strings do not change; the flat ids match the
old kernel rows so precompiled blobs keep binding.

| field | what it is |
|---|---|
| `cel` | the CEL spelling (`actor`, `move.is_main_move`, `tile_is`, `state`) |
| `aliases` | other CEL spellings that flatten to the same `flat` (`chain.count` for `effect.count`, `trigger.kind` for `kind`) |
| `flat` | the flat identifier after the `root.field` rewrite (`move_main`) |
| `scope` | `Window` / `Candidate` / `Func { arity, cand }` |
| `ty` | `Int` / `Bool` / `OptInt` (binds `null` when `-1`) / `Str` (only `kind`) |
| `get` | scalar fetch: `fn(&dyn CondView) -> i64` |
| `fx` | function shape (`hook::SeatInt` / `StrInt` / `IntHas` / `PairHas` / `Neighbor` / …), including the hidden table the eager evaluator bakes |
| `lower_as` | how the name lowers to the IR (`Direct` / `Call` / `CallEq` / `OwnerState`) |
| `doc` | one line |

**`LowerAs` sugar mechanism.** A content name lowers to the same IR the
canonical generic form produces:

| shape | emission | example |
|---|---|---|
| `Direct` | kernel `FnId` from the flat id | `money(p)` |
| `Call { fid, bake }` | `Call(fid, [user_args…, Const(id_of(bake))…])` (bake leads for `CandHas`) | `charge(p)` → `Call(State, [p, id_of("charge")])` |
| `CallEq { fid, bake }` | `Eq(Call(fid, [user_args[..n-1]…, Const(id_of(bake))…]), user_args[n-1])` | `persona_is(p, '名')` → `Eq(Call(State, [p, id_of("persona")]), id_of("名"))` |
| `OwnerState { fid, key }` | `Call(fid, [Var(Owner), Const(id_of(key))])` | `owner.charge` → `Call(State, [Var(Owner), id_of("charge")])` |

**`state(p, key)` key table (this ruleset).** Hosts match-dispatch the keyed
int reads. One shared list, `bandori_std::cel::STATE_KEYS`, is read by both the
host fill and `ir_fill`:

| key | host read |
|---|---|
| `"charge"` | `tok(seat, "charge")` |
| `"crystals"` | `group_pool(seat, "crystals")` |
| `"persona"` | `id_of(persona_name(seat))` |
| `"group"` | `id_of(group_name(seat))` |
| `"noHand"` | `MatchPlayer.state` / `state_get(seat,"noHand")` |
| `"stay"`, `"stun"`, `"stunStart"`, `"exile"`, … | existing `MatchPlayer.state` keys |

Missing = 0. `state_table()` emits the merged rows so the eager fill and
`IrCtx.state` agree. Owner sugar is `state(owner, key)` — the candidate fill
writes the overlay as a `state[owner]` row. One door.

**Three `CondView` implementors** (all call the underlying store directly —
never `self.<same method>`, which is trait-method recursion and a stack
overflow):

* `rules_cond::SnapshotView` (`view_impl.rs`) — the eager `WindowCtx` +
  `CandidateCtx` reference the tests and the precompiled-conds runtime use.
* `game-rules::condition::SnapView<S: SnapSrc>` — any `SnapSrc` (a
  `CardWorld`, or `rules-native`'s linked world) plus the candidate being
  probed. This is the generic host accessor implementation.
* `game-rules::wasm_rules::LiveSnap` — the live `World` + `GameData` +
  `Trigger` (+ optional candidate), reading `self.world.*` / `self.data.*`.

**Named counters / messages (v50).** Three names ride the kernel table; their
`doc` text is the definition:

| name | shape | doc |
|---|---|---|
| `card.counter('name')` (flat `card_counter`) | `hook::StrInt`, candidate | the candidate instance's named counter; missing = 0. Host maps well-known wire names onto dedicated card fields, anything else is an instance counter |
| `counter_name` (alias `trigger_name`) | window `Ty::Int` | the trigger's counter / message name hash (`Trigger.name`); `counter_is('…')` is the string spelling. Same encoding as `trigger_card` (`id_of`); `0` when empty |
| `counter_is('name')` | `hook::IntHas` | this window's `Trigger.name` is that counter / message |

**`card.cp` is gone.** The name was removed in de2fd9a9 and is **not** in
`VOCAB`. Do not restore it — the old `card.cp` read `FieldCard::crystals`, not
`FieldCard::cp`. Use `card.counter('crystals')` for crystals and
`card.counter('cp')` for real on-card [CP点]. Seat crystals (the band-skill
field instance's pool) are `state(p, 'crystals')` / the `crystals(p)` sugar.

**Reads hidden state?** No CEL vocabulary name reaches another seat's hand
**contents**, any deck **order**, or the RNG. `hand(p)` / `owner.hand` are
hand **sizes** (`CardWorld::hand_size` = `hidden[p].hand.len()`, kept in
sync with the public `MatchPlayer.hand` count) -- not card ids. Everything
else (`money` / `pos` / `out` / `stay` / `stun` / `exile` / `tiles` /
`state(p, key)` / `tile.*` / `slot` / `tok` / `card.counter` / `move.*` /
`chain.*`) is public board / player state or trigger ambient. A play-gate
window (`fill_window_ambient`) carries no `Trigger`, so the trigger names are
defaults.

That is the seat-view equivalence contract (`docs/BOT.md` §1.1): a CEL
`condition` alone can never make `playable` / `skills` diverge between the
server's `view_extras` and the client's determinized fork. A **residual wasm
guard** (`OP_GUARD` / the card's `cant_play` body) still can -- the card SDK
exposes `hand_count` / `cards_in` / `deck_count` / `ctx::roll` -- and those
call sites are listed in `docs/BOT.md` §1.1.C. Do not add a hidden-state
reader to VOCAB without updating that audit.

Accessors go through [`crate::view::CondView`] (`rules-cond/src/view.rs`): a
read-only query trait covering the trigger fields, the player/tile/card
queries, `slot`/`tok` and the tile-kind predicates -- the same vocabulary the
card SDK exposes to guests (`card-sdk` `ctx::*` reads). A condition and a
guard therefore read the world through one surface. The three host views are
listed in §4.2b.

**Eager vs lazy.** The evaluator **eagerly copies** the used names and the
function tables into the CEL context once per window (`bind_window`) and per
probe (`bind_candidate`, only `cond.used_vars()` / `used_fns()`). A true
lazy path -- every function closure fetching through a `&dyn CondView` at
call time -- was measured (`bench_cond`: `lazy dyn-CondView money(seat)` ≈
2.4 ns/call) and does **not** beat the ~1.2 µs/eval eager mean: a full eval
is dominated by the CEL AST walk, and a `Context<'static, 'static>` wants
owned values, so lazy still needs a thread-local side channel
(`eval::with_live_view`). Keep eager filling, now generated from VOCAB
through `CondView`. `WindowScope::new` (~30 µs) amortises over the
counteract pre-scan's ~200 probes per window.

`tests/cond_tests.rs::vocab_matches_schema_lists` keeps the table in step
with the lint (both sides derive from VOCAB, so this is a regression guard
for the projections and the CEL-stdlib list); `vocab_flats_are_unique`
guards the flat namespace.

**How to add a kernel condition name**

1. Add a `CondView` accessor in `rules-cond/src/view.rs` (if it reads
   something new).
2. Add one `VOCAB` entry in `rules-cond/src/vocab.rs` (scalar: `get` points
   at the accessor; function: `fx` picks an existing `hook` shape and its
   `fill`/`field` closure calls the accessor).
3. Implement the accessor on each host view: `SnapshotView`
   (`view_impl.rs`), `SnapView` (`game-rules/condition.rs`), `LiveSnap`
   (`game-rules/wasm_rules.rs`).
4. If the name reads **new** world state, also extend `SnapSrc` /
   `fill_window` / `fill_candidate` (the eager snapshot mapping). A name
   over existing snapshot fields needs no fill edit.
5. Run `cargo test -p rules-cond` -- `vocab_matches_schema_lists` fails if
   the lint and the table disagree.

**How to add a content sugar name** (game vocab): one `Sugar` row in
`rules/bandori-std/src/cel.rs` (turned into a `Name` by `cel::ext()`), plus
the host `state()` / `cand_set()` dispatch for its key. No kernel edit. Pin
the key against `STATE_KEYS` in the `bandori-std::cel` unit tests.

`schema.rs` and `eval.rs` are pure consumers of VOCAB + the installed
`CondExt`: the lint lists, the `root.field` rewrite (via `vocab::by_cel`),
the variable bindings (via `Name::get`) and the function registration (via
`Name::fx`) all iterate the merged table. Adding a name never edits their
bodies.

### 4.2c Window variables per entry kind (ABI v49)

`On::Filter(FilterEntry)` / `On::Action(ActionEntry)` /
`On::Settle` / `On::Mortgage` / `On::Redeem` / `On::Buy` / `On::Build` carry the same
`condition` + residual-guard pair as `On::Action` (v49), so their conditions see the
§4.2 schema. The window is built with `fill_window` from the **trigger / context
the entry is dispatched on**; the candidate is `owner` = the entry's
`player_id`. What is meaningful per kind (the rest of the schema still binds,
reading its default / sentinel):

| kind | dispatch trigger | meaningful window vars | notes |
|---|---|---|---|
| `Gate` | the gate's own raise (`ImmuneAll` / `Untargetable` / `Redirect` / `BuyGate` / `AbnormalGuard`, …) | `kind`, `actor` (the protected seat / buyer / named target), `target` (`Redirect`'s current name), `tile` (`BuyGate`'s tile), `value`, `by` (the causing card's seat, `null` when not card-caused), `trigger_card`, `turn_player`, `turn_key` | a gate is asked per raise; `card.placed` is true by construction (only placed instances are asked) |
| `DiceRollPlan` | `diceRollPlan` (the move being planned) | `actor` = the mover (`turn_player`), `turn_player`, `turn_key`, `move.*` (kind / main / remaining; `move.roll` is still `null` -- the dice are not cast yet), `card.*` | `pos(seat)` reads a seat's tile, so 「与自己同格」 is `pos(turn_player) == owner.pos` |
| `DiceRollCast` / `DiceRollAdd` / `DiceRollValue` | the roll ladder: cast (raw face on `value`), the additive pass, the final settlement | `actor` = roller, `value`, `roll.*` (id / purpose / rerolled / chosen_index / unused_face / count), `roll_source`, `move.*` on a Move cast (null on an effect roll), `card.*` | Add/Value are pure filters; the whole roll family is hook-only in this batch except Before/Result. `roll_final_face` is `-1` here |
| `DiceRollSettled` | `diceRollSettled` (the terminal cast settled) | `actor` = roller, `value` = `roll_final_face`, `roll.*`, `roll_source`, `move.*` | once per transaction; consume-one-shot slots here, not at After |
| `AtEnd` (`On::Schedule`) | `turnEndBefore` / `turnEndAfter` (the ended turn) | `owner.*` (the scheduled player), `turn_player`, `turn_key`, `actor` (the turn player whose turn ended) | `slot(name)` / `tok('name')` read `owner`'s counters -- the scheduling card's own state. `turnEndBefore` is **not** hook-only (LOY-DREAM-01): a [反击] window opens there, and a field candidate's condition sees `owner`/`card.counter` but **not** `card.placed` (`fill_candidate` passes `placed = false`; the field origin is `COUNTERACT_FROM_FIELD`) |
| `Settle` | a synthetic trigger (`kind = None`) on the settle: `actor` = the settling player, `target` = the tile's owner, `tile` = the tile being settled, `move.is_main_move` | `actor`, `target`, `tile.*`, `move.is_main_move`, `owner.*`, `turn_player`, `turn_key` | the settle chain's own `settle` / `settleBefore` / `settleAfter` frames it; a [反击] to those sees the normal chain window |
| `Message` | the `On::Message` dispatch (a `ctx::send` nested in the sender's run) | `actor` = sender seat, `target` = receiver owner seat, `value` = 0 (unused), `name` / `counter_name` = the message name (`Trigger.name`), `trigger_card` = the sender's card id hash if known else 0 | `ctx::message::{sender_uid, sender_seat, name, a, b, c, tile, seat, text}` carry the payload; `message::reply(v)` is the answer the sender's `ctx::send` returns. Does not flash the card |
| `Buy` / `Build` | a synthetic trigger (`kind = None`) on the perform: `actor` = the buyer / builder, `target` = the tile's owner, `tile` = the deed, `value` = the reason (0 = settle offer, 1 = card-driven, 2 = agent, 3 = acquire / auction); `buy.kind` is the [`BuyKind`] | `actor`, `target`, `tile.*`, `buy.kind`, `owner.*`, `turn_player`, `turn_key` | the body owns eligibility, the quote and the order of steps; `ctx::raise` / `ctx::pay_buy` / `ctx::pay_build` / `ctx::assign_deed` / `ctx::log` are the mechanism. Tile bodies do not flash |

A `CounterChanged` hook (`On::Action(Action::CounterChanged(…))`, wire
names `counterChanged`|`crystalsChanged`|`cpChanged`) sees: `actor` = the
owner of the instance whose counter changed (board-owned instances read
`-1`), `target` = `-1` (not seat-scoped -- the counter lives on a card, not
on a seat), `value` = the **signed delta** applied, `card` / `trigger_card` =
the instance's card id hash, `name` / `counter_name` = the counter name
(`'cp'` / `'crystals'` / any). The count after the write is
`card.counter(name)` on that instance. Filter with `counter_is('cp')` /
`card.counter('cp') == 0`.

`pay_is_rent`, `pay_kind`, `pay_is_fixed` and `pay_total_stage` are meaningful
only where the dispatch trigger carries a payment (a `pay`/`paid` raise); a
`Settle` / `AtEnd` / `DiceRollPlan` window reads `value = 0`,
`pay_is_rent = false`, `pay_is_fixed = 0`, `pay_kind = -1` and the neutral
`pay_total_stage = true`. Only `pay_kind` / `pay_is_fixed` reject there, so a
guard that must stay pay-only tests those rather than `pay_total_stage`,
which stays neutral so it never spuriously rejects inside its own window.
`roll_purpose`, `roll_chosen_index` and `roll_unused_face` are `-1`, `roll_rerolled`
`false`, `roll_final_face` `-1` and `roll.count` `0` outside a roll
(and `roll_final_face` before the settle). `charge_is_skill` is `false` unless
the `ChargePaying` window was raised as a
skill cost. `settle.*` reads the trigger's stamp of the innermost **open**
settle and is `-1` (`settle.tile`/`.owner`/`.outcome`), `0` (`settle.houses`)
or `false` (`settle.mortgaged`) when no settle is open; `settle.outcome` is
also `-1` until `tileResolved`. These are the G02 additions
(`spec/abi/G02-pay-pipeline.md` §4.7).

Derived state that the schema does not cover (`ctx::fixed_roll()`,
`ctx::abnormal_count`, a "every X is out" scan) stays a residual wasm guard --
exactly the G3 split.

### 4.3 ABI / authoring surface

* Manifest: `ManifestOn { kind, triggers, condition: Option<String> }` (postcard,
  abi.rs:1446). No `exact` flag: a fully expressed guard is simply removed, so
  "condition only" is `condition: Some(..)` + no guard.
* `On::*` gains a `condition: &'static str` (`""` = none) immediately before the
  residual guard -- the declaration reads category → condition → guard → body,
  matching the three layers above; or a const `.condition(..)` builder. ~490
  declaration sites. Sugar consts `condition::MINE` (`actor == owner`) replaces the
  118 `mine` guards outright; the 19 `always` guards are deleted. The condition
  sits beside the (now residual) guard fn, and each clause lives in exactly one
  of the two. **v49** extends the pair to `On::Filter(FilterEntry)` /
  `On::Action(ActionEntry)` / `On::Settle` /
  `On::Mortgage` / `On::Redeem` too (§4.2c): no entry kind is unguarded any
  more, and an entry whose condition rejects runs no body (and so emits no
  `card` flash).
* Load time: `RulesetBuilder::build` parses + compiles every `condition` once
  (TypeRegistry with the §4.2 vars); parse/unknown-var/int-literal errors are
  `RuleError::BadCondition` and fail the build-ruleset check.

### 4.4 Evaluation points

1. `declare_one` (wasm_rules.rs:2647-2680): after `counteracts_to`, **before**
   the `Run`/`world_copy` and `can_counteract` call. Build one window context
   per `top` trigger; evaluate per (card, seat). This is the 48 900-call path.
2. `run_hook` (host.rs) / `drive_inner` guard step: before
   `self.store(...)`; window context per trigger, owner = card's player.
   Since v49 this covers `On::Filter(FilterEntry)` entries too (they share `hook_entries`).
3. `run` (host.rs) for `On::Schedule(id, …)` / `On::Filter(Filter::DiceRollPlan(…))` /
   `On::Settle` / `On::Mortgage` / `On::Redeem` (v49):
   the same category → condition → guard → body, before `on_body` / `OP_RUN`,
   so a rejecting entry never flashes.
4. `cant_play` (host.rs:648-671, wasm_rules.rs:3099-3136) and the skill gates
   riding `On::Play`: before the `Run` build. Lower frequency, same schema with
   `kind` absent.
5. `can_counteract_now` (wasm_rules.rs:2922) and the `declares()` bitmask stay
   untouched (layer 0).
6. **Every other path that reaches a guard** (UI `playable` / `cant_act`,
   `ai_play`, any host request that asks another card's guard, the future
   `rules-native` bot build) goes through one host function
   `admits(entry, ctx) = condition(ctx) && guard(ctx)`. No caller may call a guard
   directly — with clauses removed from the guards, skipping the condition
   would admit what it should reject. The guest-facing spelling of "ask
   another card's guard" is **`ctx::can_fire(player_id, id, kind, trigger)`**
   (ABI v98; `ctx::card_replayable` is its `On::Play` case), evaluated in
   **probe mode**: an entry whose residual guard would prompt answers `false`.
   It is the query half next to `invoke_skill` / `play_card` / `send`. See
   `docs/ACTIVATION.md`.

**Asking is `declare`, not a guard (ABI v98).** A prompt that decides *whether
an entry fires* -- and any choice that is part of declaring it -- lives in a
**`declare`** phase (`fn(i32) -> Declared`, `Declared = Result<Option<i32>,
Prompt>`), which runs at the offer layer *before* the point of no return and
hands its `Some(arg)` to the body as an argument. `Ok(None)` declines and the
entry never fires. This keeps the residual guard pure (eligibility probes
never prompt), and makes decline real: for a [反击] the counter is not
declared, for a play the card never leaves the hand. A body-level `ask_yes` +
early return is the wrong shape -- the entry has already been announced and
any effect before the ask has been re-run once by the multi-pass replay.
`docs/ACTIVATION.md`.

**Play-gate messages (user ruling 2026-10-10).** A play gate (`On::Play`) must
not trade a specific refusal `Msg` for the generic `err.play_pre` a `condition`-reject
surfaces — the player reads that reason when a card will not play. So a clause
whose old `cant_play` / `can_use` guard returned a *specific* `Msg` stays in the
residual guard; only a clause whose old refusal was generic or absent (a silent
body-top, or a guard that already returned `err.play_pre`) may live in the `condition`.
Counteract / hook residuals are unaffected (they are a plain admit/reject with
no message).

**Pass-hook applicability is the condition (2026-11-14).** A `Pass` /
`PassTile` hook fires on every step of every walk. A branch at the body top
that returns early does not suppress the activation: the drive still completes
with no visible outcome and the log reads 「效果适用 …（无事发生）」 for a tile
the clause had nothing to do with. Put the whole applicability in the
`condition` (`tile_is(tile.id, 'circle')`, `tile.id == card.tile`,
`players_on(tile.id, owner) > 0`, a `slot`/`tok`/`card.counter` predicate …);
the residual guard then only carries what the CEL schema cannot express. Only
an entry whose body always produces something (an unconditional gain, a
`silent` bookkeeping write) may keep a bare `actor == owner` / `card.placed`.

### 4.5 Window algorithm (2026-10-08) — valid-option-first + processed set

The [反击] window (`hand_counteractions` / `build_round` / `declare_one`,
wasm_rules.rs) runs in three stages. The exactness contract: **same offers, same
order, same prompts, same settlements** as the naive ring — only the work done
to decide "nobody can respond" shrinks. Verified by
`examples/ckpt_equiv.rs` A/B (`BGD_COUNTERACT_SLOW=1` disables both stages):
`Match::save()` checkpoints per turn are byte-identical on standard and chaos
seeds, and the StubRules sim counts are unchanged.

**Stage 0 — open the window only if someone can respond.** Before any per-window
machinery (the answer-tree `Trigger` clone, `Priority`, per-visit offers), a
pre-scan asks "could any seat answer this link at all?":

1. seat eligibility (`can_counteract_now`: out / exiled / stunned /
   no-hand — live state reads, **no** world copy; a bot seat is eligible,
   it is a player);
2. the per-card kind bitmask (`Ruleset::counteracts_to`) over each eligible
   seat's distinct hand ids;
3. the compiled condition against a window context built straight from the live
   world (`LiveSnap`: `fill_window` / `fill_candidate` with **no** `Run`, **no**
   `world_copy`). The CEL `WindowScope` is built only if some candidate actually
   declares a condition.

Zero survivors ⇒ the whole ring is skipped. That is every raise nobody answers
(«the common case»): no chain clone, no `Priority`, no per-visit offers, no
world copies, no guards. A single quiet lap would have closed the round
identically, so the skip is exact — and if nothing's condition admits at
window start, nothing can declare, so nothing can flip a condition mid-ring
(a ring's only world change is a declaration removing a card from a hand).

**Stage 1 — offer one seat (`declare_one`), lazily.** The bitmask scan runs
first with no world access at all; a hand with nothing that answers this kind
returns before any per-window machinery exists. Survivors then run their
condition against the ring's shared scope (built lazily, see stage 2) using
`LiveSnap`. A candidate whose condition admitted **and** whose residual wasm
guard is deleted (G4, `entry_guard_is_none`) is eligible with **zero** world
copies — no `Run`, no store, no instantiation. Only a surviving entry that
still carries a guard builds the throwaway `Run` (`probe_run`, one world copy)
and goes through `can_counteract_scoped` (the one shared `admits` gate).

**Stage 2 — the per-window processed set (`ProbeMemo`).** Within one ring
(one trigger's round, across its laps) each `(seat, card)` probe's verdict is
remembered. The ring's only world change is a declaration removing a card from
a hand (`build_round`), so:

* a verdict that reads **no** hand field is stable for the whole window —
  `cond_reads_hand` (the condition names `owner_hand` or calls `hand(p)`) and
  any residual wasm guard (it may read anything) are the hand-sensitive ones.
  The 2026-10-10 native names are **none** of them hand-sensitive: `dist` /
  `players_on` / `next_dist` / `others_within` / `owned_within` / `on_path` /
  `between` / `card.tile` read board geometry and instance binding,
  `plan.fixed_roll` / `gains_this_turn` / `targeted_count` read turn state, and
  `repeated_digits` is pure math — a declaration mid-ring cannot flip any of
  them;
* only hand-sensitive verdicts are stamped with a `hand_gen` that bumps on
  every declaration; the rest are reused on later laps and on the re-offer
  after a seat declares;
* the CEL scope's `_hand` table is rebuilt only when a probe calls `hand(p)`
  and a declaration has moved the hands since it was built — `owner_hand` lives
  in the candidate overlay, which is rebuilt per probe from the live world, so
  a stale scope still answers it correctly.

"Resolved" (declared) cards leave the hand and are never re-scanned; a second
copy of the same id is a new offer (the `Distinct()` shape) and reuses the
memoised verdict when the inputs are unchanged. A seat that **passed** is
re-offered on a later lap (ruling 2026-10-07 «a later seat's declaration can
re-open earlier seats») — the processed set caches the *evaluation*, never the
prompt; the offer list is byte-identical to the naive ring's.

## 5. Soundness

Invariant: **category ∧ condition ∧ residual guard ≡ the old guard.** Since
clauses move out of the guards, a wrong condition now changes behaviour in both
directions (wrongly admits as well as wrongly rejects), so the check is
equivalence, not necessity.

1. **Migration audit (finished 2026-10-14)**: during G3–G4 each migrated card
   kept its pre-migration guard as `legacy_*` under the `guard-audit` feature;
   on every probe the host evaluated both `legacy(ctx)` and
   `kind ∧ condition(ctx) ∧ guard(ctx)` and **panicked** with card id + trigger dump
   on any mismatch. The final equivalence run on 2026-10-14
   (`cargo test -p game-rules --features guard-audit` and
   `cargo test -p ruleset-tests --features game-rules/guard-audit`) found the
   remaining `legacy_*` copies were stale `mine`-only snapshots (they omitted
   body-top clauses the migrated `condition` correctly carries), not condition bugs;
   the new `condition` text matched the rulebook on every mismatch. The scaffolding
   (`legacy_*`, `CardDef::legacy`, `has_legacy`, `OP_LEGACY_GUARD`,
   `legacy_probe` / `legacy_audit`, the `guard-audit` feature) was then deleted
   and ABI bumped to 61. The invariant below was therefore verified once, at
   removal time, over the ruleset-tests / game-rules suites and a fuzz sim.
2. **`precheck` tool** (rules/ or game-rules example): loads the ruleset,
   reports per-entry condition/guard split, rejects parse errors / unknown vars
   / float literals, and flags guards that still read the kind for rejection
   (a `kind`/`trigger.kind` compare followed by `return false`) — the category
   filter owns that.
3. **Fail-closed at build**: an unparsable condition is a `build-ruleset`
   error, never "treat as true" — the clauses it carries are gone from the guard.
   An absent condition means "no clauses beyond the guard".
4. The rulebook suites (`rules/tests/tests/*` (game suite)) stay the behavioural spec; they must stay
   green.

## 6. Savings estimate

Assume the prefilter rejects ~55–70 % of the 48 900 counteract probes (actor
relation + `effect.has`/`hits` + move/value atoms; §2.1) and ~30 % of hook/gate
runs (`mine` on other seats' triggers).

| | today | after prefilter |
|---|---|---|
| instantiations/game | 55 900 | **~22 000–28 000** (−50–60 %) |
| wasmtime fire-up saved | — | ~29 000 × 45 µs ≈ **1.3 s** (≈9 % of 14.96 s) + ~29 000 `world_copy`/Run ≈ 0.2 s |
| wasmi / browser saved | — | ~29 000 × 351 µs ≈ **10 s** (≈25 % of 39.8 s) |
| CEL eval cost | — | 48 900 × ~2–5 µs + 1 context/window ≈ 0.2 s (noise) |

Engine-shell share (82 %, BOT.md §5) is only partially touched (the bookkeeping
around each probe still runs); this is a **direct fire-up cut**, complementary
to B2 (inline answers), which removes the halt/replay amplification.

**Not expressible** (wasm residual; listed in §2.1): `secret_rainbow` grades
(a 48-row character→grade table local to the card; the body still needs it, so
lifting it to the host would duplicate it), `now_sumimi` price_tag (a rent-table
lookup + `ring_multiplier`, engine logic), `dream_return` targets (a tile loop
over `rent_of`, the rent table), `hey_kids` buildable_targets (the engine's
`cant_build_on` -- colour-group completeness, house caps, build-block props),
`tsukushi` all-player token scan, and the mark-count residuals
(`hagumi_marks`, `hagumi`, `uika_sumimi`, `black_suits`, `tae`) --
**deferred** to the `mark-counter-api` branch, which is replacing the whole
mark/token API with card-instance counters. Each residual keeps its
kind/actor prefix (and, for the partials, the expressible head is now in
`condition`).

**Moved into the schema** (2026-10-10, this batch): `meet_again` next_dist,
`repaint` on_path, `misaki_card` between, `council_check` near/owned_within,
`haruhikage` within5/others_within, `lisa_bond` players_on,
`rana_funny` card.tile, `hagumi_marks` gains_this_turn, `centrifugal`
targeted_count, and `plan.fixed_roll` (sports_talent / kaoru_thief /
soyo / kanon). `dist` and `repeated_digits` are in the vocabulary
too, but `your_light` / `no_breakup` keep those clauses in their residual
guard -- they are play gates whose refusal `Msg` is specific (§4.4).

## 7. Phases (after purchasing; sizes are LOC-ish)

| phase | content | size | gate |
|---|---|---|---|
| G0 | ABI bump (42): `ManifestOn.condition/exact`, `On` trailing field or `.condition()` builder, `rt.rs` serialise | ~200 | manifest round-trip test |
| G1 | **done** (2026-10-07, isolated `crates/rules-cond` — §8): `cel` 0.15.0 features off, wasm32 ok; `WindowCtx`/`CandidateCtx` + `compile`/`eval`; load-time errors; int-only lint; kind rejection | ~400 | load-time errors; int-only lint |
| G2 | single `admits()` entry; evaluate at §4.4 (1)–(5); counters for skipped probes | ~250 | no direct guard calls left; no behaviour change with `condition` absent |
| G3 | migration audit (`legacy_*` equivalence) + fuzz + replay corpus + `precheck` — **scaffolding removed 2026-10-14** after the final audit run (§5.1/§10.1) | ~300 | rb suite green under audit |
| G4 | authoring pass: **move** clauses from guards into conditions and delete the kind checks (category filter owns them); 50 counteract + 62 `cant_play` + 35 skill gates; `mine` → `condition::MINE`, `always` guards deleted; **`legacy_*` removed 2026-10-14** | ~150 sites | audit clean on corpus, then `legacy_*` removed |
| G5 | optional: lower the atom grammar to a match-ladder fast path / dep-free browser build (option C); re-run `bot_cost` | ~200 | BOT.md §5 numbers updated |

Ordering note: G0–G2 must rebase over purchasing's host.rs/wasm_rules.rs edits;
G3 is the merge gate for G4.
## 8. G1 status (2026-10-07) — `crates/rules-cond`

Isolated module: workspace member `crates/rules-cond`, **no** dependency on
`game-core` / `card-sdk`, not referenced by host/ABI/`crates/card-sdk` (those
are being edited concurrently). The host fills the two pure-data snapshots in
G2.

### 8.1 The `cel` fork — `third_party/cel-rust`

`cel` 0.15.0 is vendored and patched in via the root `[patch.crates-io]`; see
**`third_party/cel-rust/FORK.md`** for the base commit, the diff summary and
the test commands. Two things matter here:

* **`parser` feature (default ON)** — antlr4rust and everything parse-time
  (`Program::compile`, `Env::compile`, the macro expander) behind one
  feature. `--no-default-features` is a pure interpreter: no antlr4rust in
  the binary. `nom` is only the `chrono` duration-literal parser, not part of
  the expression parser.
* **`Program::from_ast` / `wire::Compiled`** — evaluate a deserialized AST
  with the same interpreter and function registry as a compiled one.

### 8.2 The serialized compiled form

**Serde-derived native AST, postcard on the wire** (the same format as the
ruleset manifest). Not protobuf: the user ruled that compatibility with other
CEL implementations is not a goal (2026-10-07), and postcard of the native
AST is smaller and already in the dependency set.

| | |
|---|---|
| shape | `cel::wire::Compiled { version: u8, expression: IdedExpr, source: Option<String> }` |
| format version | first field = first byte of the blob. `Cond::from_bytes` rejects any other value with `CondError::WireVersion` — postcard is not self-describing, so a fork bump that changes the AST shape must bump `wire::FORMAT_VERSION` and every older blob fails loudly. No migration |
| on the wire | the expression tree only. Source offsets, macro bookkeeping and types are not carried (parse errors happen on the host; names resolve against the `Context` at runtime). Source *text* is optional — `to_bytes(false)` is the lean runtime-only form |
| host | `compile(src)` parses + lints + rewrites once, `Cond::to_bytes` caches the blob per guarded entry |
| browser | `Cond::from_bytes(blob)` + `eval` — no parser, no `compile` feature |

`rules-cond` features: default `compile + wire` (host); the browser build is
`--no-default-features --features runtime-only` (= `wire`).

**Shipping the compiled form.** `tools/build-ruleset.mjs` compiles every
shipped `condition` on the host (fail-closed) and publishes one postcard envelope,
`PrecompiledConds { version: u8, entries: Vec<{card, entry, blob}> }` (entries
sorted by `(card, entry)`), as the content-addressed `conds-<sha256>.bin`
listed in `dist/cards/index.json` (`"conds": {file, sha256, bytes, entries}`);
the set identity mixes each entry's blob hash into `Ruleset::sha256`, so
record stamps and bundle ids change with the conditions, not only with the
module bytes. The page (`webui/src/core/rulesetLoad.ts`, shared with the node
gate) fetches it with the modules and feeds it through
`RulesetBuilder::precompiled` before `ruleset_build`; `index.json` with no
`conds` entry means no entry has a condition, and older bundles keep working.
A `condition` with no blob on that path is a loud `BadCondition` — never "treat as true" —
and a blob for an entry that declares no condition (or a blob that disagrees
with the host compile, checked whenever a native build is handed one) is
refused the same way. Server / `rules-worker` / `rules-native` keep compiling
the sources themselves; `cargo test -p game-rules --test pre_conditions` pins
the shipped blob to that compile.

### 8.3 Binary size impact (browser glue)

Throwaway cdylib examples, `wasm32-unknown-unknown`, vs `size_baseline`
(same export, no `cel`): `size_spike` (host path: parse + evaluate) and
`size_wire` (runtime-only: `Cond::from_bytes` + evaluate, built with
`--no-default-features --features runtime-only`).

| build | baseline | full (`compile`) | runtime-only (`wire`) | Δ full | Δ runtime-only |
|---|---|---|---|---|---|
| `opt-level=3`, `lto=thin` (workspace release) | 585 B | 1 955 900 B | 824 992 B | ≈ 1.96 MB | **≈ 0.82 MB** |
| `opt-level=s`, `lto=fat`, `strip=symbols` | 165 B | 1 042 661 B | 383 904 B | ≈ 1.04 MB | **≈ 0.38 MB** |

The runtime-only build is **60 % smaller** than shipping the parser: the
remaining weight is the interpreter, the serde/postcard decoder and the
minimal stdlib (below). Current `web_glue.wasm` is ≈ 6.36 MB, so shipping the
runtime-only evaluator is **+6 %** (vs +16–30 % for the full one). The host
side (wasmtime / server) is unaffected either way.

`Env::with_minimal_stdlib` (fork addition) registers only the scalar
conversions and string predicates the §4.2 schema needs — operators are
interpreted natively and need no registration — and is worth another 33–45 KB
(417 KB → 384 KB at `opt-level=s`). `size` of a list/map needs the full
`Env::stdlib` (`rules-cond` does not use it).

### 8.4 Eval and load cost (release, `bench_cond`)

Eval, `WindowScope` reused across candidates (n = 200 000/cell):

| condition | ns/eval (scope reused) |
|---|---|
| `actor == owner` | 548 |
| `actor != owner && owner.money >= 500` | 959 |
| `effect.hits(owner) && value >= 5000` | 951 |
| `tile.owner == owner && tile.houses > 0` | 822 |
| `move.kind == Walk && move.roll != null` | 673 |
| `effect.has(Pay)` | 706 |
| `slot('asUsualTurn') != turn_key` | 1 692 |
| `money(owner) >= 500` | 1 437 |
| **mean** | **974 ns** (0.97 µs) |

Scope rebuilt per call: 25.5 µs mean (26×). Well under the ~45 µs wasmi
instantiate (§1) — 46× at the mean, and a *rejecting* condition skips the
instantiate entirely.

Load path, per guarded entry (one-shot, load time):

| | |
|---|---|
| `compile(src)` (host, parse + lint + rewrite) | 33.7 µs |
| `Cond::from_bytes` (runtime-only, postcard + AST) | **1.7 µs** |
| `WindowScope::new` | 22.5 µs (once per trigger window, ~250/game) |
| postcard decode alone (67 B, release) | 0.76 µs |

The runtime-only path never parses: the browser decodes a 22–67 B blob and
evaluates. Eval of a loaded cond is the same code (1.07 µs end-to-end
`from_bytes` + `WindowScope::eval`).

### 8.5 Wire sizes (postcard, the §8.4 sample conditions)

| condition | source | lean (`to_bytes(false)`) | with source |
|---|---|---|---|
| `actor == owner` | 14 B | 27 B | 42 B |
| `actor != owner && owner.money >= 500` | 36 B | 64 B | 101 B |
| `effect.hits(owner) && value >= 5000` | 35 B | 56 B | 92 B |
| `tile.owner == owner && tile.houses > 0` | 38 B | 67 B | 106 B |
| `move.kind == Walk && move.roll != null` | 38 B | 63 B | 102 B |
| `effect.has(Pay)` | 15 B | 22 B | 38 B |
| `slot('asUsualTurn') != turn_key` | 31 B | 46 B | 78 B |
| `money(owner) >= 500` | 19 B | 34 B | 54 B |

The blob is 1.5–2× the source text (tree ids + node tags). Small enough that
the manifest stays postcard and the browser never sees a `String` of CEL.

### 8.6 What landed

* `WindowCtx` / `CandidateCtx` — pure data, no game-core types (structs, not a
  host trait: no vtable in the hot path, and "built once per window" is then a
  literal value the host fills from `Trigger` + effect-link list + `World`).
* `compile(src) -> Result<Cond, CondError>`: parse, unknown-var / unknown-fn
  check against the §4.2 schema, int-only lint (float / uint literals and
  `double()` rejected). `kind` (alias `trigger.kind`) is an ordinary window
  variable of type `VarTy::Str` — it compares wire spellings
  (`"turnStart"`, `"r:bandori:21"`), not ints. A bare ident (`kind == Exile`)
  binds the spelling constant; a string literal works too
  (`kind == "turnStart"`). `move.kind` stays `int` (`MoveKind` is a closed
  engine enum). No language limit (user, 2026-10-07): an entry may need
  per-kind clauses. Not restating the declared category is an authoring
  discipline for review / `precheck` (a warning at most), not a compile error.
  Dotted roots flatten (`owner.money` → `owner_money`); `effect.has(x)` /
  `effect.hits(x)` rewrite to `chain_has` / `chain_hits`.
* `Cond::to_bytes` / `Cond::from_bytes` — the serialized compiled form (§8.2).
  `used_vars` / `used_fns` are recomputed from the tree on load; the wire
  carries only the (rewritten) AST and the optional source text.
* `Cond::eval(&WindowCtx, &CandidateCtx) -> bool`, plus `WindowScope` for the
  §4.4 (1) hot path. `eval_checked` surfaces type errors for the G3 audit.
* `slot` / `tok` are CEL functions (as in §4.2); `tile_named`, `money(p)`,
  `character_is`, `band_is`, `blocked`, `neighbor` likewise. The 2026-10-10
  native batch adds `dist`, `players_on`, `next_dist`, `others_within`,
  `owned_within`, `on_path`, `between`, `gains_this_turn`, `targeted_count`
  and the pure predicate `repeated_digits` (three new `hook` shapes:
  `IntIntConst` / `BinInt` / `IntPred`). The status-gate batch adds
  `state(p, 'key')` -- the seat's player-state value for an arbitrary string
  key (`'stay'` / `'stun'` / `'stunStart'` / `'exile'` / `'unstoppable'` /
  …); missing = 0.
* Unit tests (`tests/cond_tests.rs`, 29 + 4 wire + doctest): parse errors,
  unknown vars, float / kind rejection, truth tables for the sample
  conditions, function lookups, scope-reuse equivalence, **postcard
  round-trip** (compile → bytes → `from_bytes` → eval equals direct eval,
  plus a loud `CondError::WireVersion` on a format bump). Benchmark:
  `examples/bench_cond.rs` (eval + load paths). Size spikes:
  `examples/{size_baseline,size_spike,size_wire}.rs`.
* **Not in G1 (G3):** the `precheck` lint helper that flags kind-based
  rejection inside *guards*. Conditions already reject kind at compile; the
  guard-side scan is a G3 item (§5.2). Note left in `rules-cond/src/lib.rs`.

## 9. G0 + G2 status (2026-10-07)

### 9.1 What landed

**G0 — surface.** `On::Counteract` / `On::Action` / `On::Play` (the guarded
entries) carry a `condition: &'static str` condition immediately before the residual
guard (`On::Counteract(kinds, condition, guard, body)`,
`On::Action(Action::Name(condition, guard, body))`,
`On::Play(condition, gate, body)`); `""` = none. `On::condition(..)` is
the const builder and `card_sdk::condition::MINE` (`actor == owner`) the sugar.
`ManifestOn` gains `condition: Option<String>` (the CEL source) and `ABI_VERSION`
goes **44 → 45**. `rt::manifest` serialises it (postcard; never
`skip_serializing_if` — postcard is not self-describing). ~640 declaration
sites under `rules/` updated mechanically to the new arity.

**Ruleset build.** `RulesetBuilder::build` compiles every condition once
(`rules_cond::compile`, fail-closed → `RuleError::BadCondition`) and stores the lean
compiled form (`Cond::to_bytes(false)`) in `Inner.condition`, parallel to
`cards[i].on[j]`. The same strings are read and compiled by
`crates/rules-native` from its linked `RULESET` table
(`On::condition()` → `CompiledCondition::compile`). The browser glue builds
`game-rules` against `rules-cond` with `runtime-only` (no parser) and loads
the blob via `RulesetBuilder::precompiled` / `CompiledCondition::from_bytes`; a
source-only `condition` on that path is a build error (fail-closed), so the compiled
form is what crosses.

**G2 — one `admits()`.** `game_rules::condition` owns the single gate
`admits(entry, window, candidate) = cond(window, candidate) && guard(...)`,
plus `admits_gate` (the `On::Play` `Option<Msg>` shape) and `admits_condition`
(condition-only, for G4's deleted guards). `WindowCtx` is built once per
trigger / chain window (`condition::fill_window`, `WindowScope`) and reused
across candidates; `CandidateCtx` is filled per (card, seat) from `World`.
Counters in `condition::guard_cost` (`COND_EVALS` / `SKIPPED_BY_CONDITION` /
`GUARD_ASKED` / `COND_EVAL_NS`) are ready for G3/G4 measurement, same style as
`bot_cost`.

### 9.2 Guard call sites now routed through `admits()`

| site | file | shape |
|---|---|---|
| `Ruleset::can_counteract` / `can_counteract_scoped` | `crates/game-rules/src/host.rs` | `admits` (bool guard) |
| `Ruleset::run_hook` guard step | `crates/game-rules/src/host.rs` | `admits` (bool guard) |
| `Ruleset::cant_play` | `crates/game-rules/src/host.rs` | `admits_gate` (→ `err.play_pre`) |
| `card_replayable` nested `OP_GUARD` | `crates/game-rules/src/hostfns.rs` | `admits_gate` |
| `RulesBridge::run_hook` guard step | `crates/rules-native/src/lib.rs` | `admits` |
| `RulesBridge::can_counteract` | `crates/rules-native/src/lib.rs` | `admits` |
| `RulesBridge::cant_play` | `crates/rules-native/src/lib.rs` | `admits_gate` |

Every other path already goes through one of these:
`declare_one` (the 48 900-call counteract probe loop, `wasm_rules.rs`) calls
`can_counteract_scoped` with one `WindowScope` per offer window; the view's
`playable` flags (`engine/mod.rs` `view_extras`), `cant_act`,
`ai_card_choice` / `ai_skill_choice` (`engine/ai.rs`) and `PlayCtx::cant_play`
(`engine/play.rs`) all call `cant_play`. No caller invokes a guard directly.

Not routed (layer 0 / not a guard, by design):
`can_counteract_now` (§4.4 item 4), `declares()` / `counteracts_to(kind)`,
and `game_core::deck::cant_play` (deck legality, not the live-match gate).

The only remaining raw `OP_GUARD` calls are the ones *inside* those `admits`
closures (`host.rs`, `hostfns.rs`, `rules-native/src/lib.rs`) — that is the
guard half of `admits = cond && guard`, not a bypass.

### 9.3 Sizes

| | |
|---|---|
| `webui/src/wasm/glue_bg.wasm` before | 5 947 869 B |
| after (rules-cond `runtime-only` linked via game-rules) | **6 524 119 B** |
| Δ | **+576 250 B ≈ 0.55 MB** |
| §8.3 expectation (runtime-only evaluator alone) | ≈ +0.38 MB |

The delta is larger than the evaluator-only spike because it also carries the
`condition` host plumbing (`fill_window` / `fill_candidate` / `admits`) and
concurrent `game-rules` edits landing in the same build; the evaluator share
matches §8.3's runtime-only figure. Host side (wasmtime / server) is
unaffected either way.

### 9.4 Files

* `crates/card-sdk/src/{lib.rs,rt.rs,abi.rs}` — `On` `condition` before the guard,
  `condition::MINE`, `On::condition()` builder, `ManifestOn.condition`, `ABI_VERSION = 45`.
* `crates/game-rules/src/condition.rs` (new) — `CompiledCondition`, `PrecompiledConds`
  (the shipped `conds-*.bin` envelope, §8.2), `admits` /
  `admits_gate` / `admits_condition`, `fill_window` / `fill_window_ambient` /
  `fill_candidate`, `guard_cost`.
* `crates/game-rules/src/{host.rs,hostfns.rs,wasm_rules.rs,lib.rs}` —
  `RuleError::BadCondition`, `Inner.condition`, `RulesetBuilder::build` compile +
  `precompiled()`, `RulesHandle::condition`, the three guard methods through
  `admits`, `declare_one`'s shared `WindowScope`.
* `crates/rules-native/src/lib.rs` — same conditions from the linked table,
  the three guard methods through `admits`.
* Shipping the compiled form (G4 fix): `crates/game-rules/examples/ruleset_index.rs`
  (emits `conds-<sha>.bin` + the `conds` index entry),
  `crates/web-glue/src/lib.rs` (`ruleset_precompiled`, `ruleset_pre_eval`),
  `webui/src/core/rulesetLoad.ts` (shared load sequence),
  `webui/src/game/ruleset.test.ts` (the node gate),
  `tools/build-ruleset.mjs` / `archive-engine.mjs` / `rebuild-engine.mjs` /
  `webui/public/assets/engine/replay-worker.js` (carry the blob).
* `rules/fixtures/test-cards` — `TEST:preReject` / `preAccept` / `prePlay` /
  `preHook`.
* `crates/game-rules/tests/ruleset.rs` — `pre_*` fixtures tests (reject skips
  the guard, accept runs it, compile errors fail closed, runtime-only path
  matches the host).
* `webui/src/i18n/locales/{zh-CN,en}/game.json` — `err.play_pre`.

## 10. G3 + G4 status (2026-10-07)

### 10.1 G3 — migration audit + `precheck` (scaffolding removed 2026-10-14)

* The G3 migration audit (`condition::legacy_audit` under the `guard-audit`
  feature, `export::OP_LEGACY_GUARD`, `CardDef::legacy` / `legacy_*` copies,
  `ManifestOn::has_legacy`, host `legacy_probe`) ran its final equivalence pass
  on **2026-10-14** over `ruleset-tests` + `game-rules` and a fuzz sim. The
  remaining mismatches were all stale `mine`-only `legacy_*` snapshots (the
  migrated `condition` correctly carried body-top clauses the copy omitted); no
  condition bugs. The scaffolding was deleted and ABI bumped 60 → 61.
* **`precheck`** (`cargo run -p game-rules --example precheck`) loads the
  ruleset and reports the per-entry condition/guard split; flags guards that
  still reject on the trigger kind (the category owns that).
* `fill_window` now filters negative `move_roll` to `null` (matching the
  guest's `trigger::move_roll()`, which treats the pre-cast `value = -1`
  sentinel as "no face yet") — this was a G3 audit catch. From v109 the main
  roll's `diceRollBefore` carries the face, so the sentinel survives only on
  `diceRollPlan` and on the roll kinds raised by an effect roll (no move
  view).

### 10.2 G4 — authoring pass (first batch)

Coverage after the first batch (precheck, 600 guarded entries):

| | count | share |
|---|---|---|
| entries with a condition (`condition`) | **128** | 21 % |
| residual guard kept | 258 | 43 % |
| guard deleted (`None`, condition-only or always) | **342** | 57 % |
| `legacy_*` audit copies | 128 | — |
| of which `Counteract` | 51 entries (17 with conditions) | |
| of which `Hook` | 349 entries | |
| of which `Play` | 200 entries | |

What moved:

* **`mine` → `condition::MINE`** (111 hook entries): the 118 `mine` guards
  (`trigger::player_id() == player_id`) became `card_sdk::condition::MINE` on the
  entry; where the guard was *only* `mine` it is deleted (`None`). Two files
  that also call `mine()` in-body keep a forwarding alias.
* **`always` deleted** (111 `Some(|_| true)`): the no-op prefilter is gone —
  the category + condition decide.
* **Counteract clause moves** (17 entries, `card-ag` + one per other band):
  kind re-checks stripped (the category list owns them); actor/target/by
  relations, value thresholds, `effect.has(Pay)`/`effect.has(Abnormal)`/
  `effect.hits(owner)`, `move.roll`/`move.kind` fields, the `slot != turn_key`
  once-per-turn flag all moved into `condition`. Residuals kept only for derived
  lists / geometry (`players_on`, `is_shop`, `abnormal_kind`, `card_is` —
  GUARDS.md §6).
* **Play gates** unchanged this batch (the `Some(cant_play)` shape already
  matched `On::Play`'s `Option`); their kind-free bodies stay in the gate.

### 10.3 Cached counteraction index (BOT-RESEARCH.md #1)

`declare_one` (`wasm_rules.rs`) now, per offer window:

1. builds one `WindowScope` (as before);
2. tests the per-card **kind bitmask** (`Ruleset::counteracts_to(card, kind)`,
   one shift of `Inner.counteract_mask`) — no entry-table scan, no `Run`;
3. evaluates the **condition** via `counteract_pre_allows` against the shared
   `win_run` (no per-candidate `world_copy`) — rejects most probes before any
   sandbox/native run;
4. only survivors build a `Run` + `world_copy` and ask the residual wasm guard.

Same for the hook dispatch (`Ruleset::hooks_to` bitmask) and every guard call
stays behind `admits` / `admits_condition`. `rules-native` mirrors the shape.

### 10.4 Measurements (AMD Ryzen 7 5800H, release, `bot-cost`)

`cargo run -p game-rules --release --features bot-cost --example bot_cost -- 2 4 200`
(2 games × 4 standard bots, real `dist/cards` ruleset):

| | B0/B2 baseline | after G3/G4 + index |
|---|---|---|
| `counteract` entry calls/game | 48 900 | 59 350 (2-game sample; game-length variance) |
| module instantiations/game | 55 900 | **47 836** (−14 %) |
| ms/game (wasmtime) | 14 957 | 28 183 (2-game sample, machine loaded) |
| inline rollout N=2 | 130 959 µs | **125 304 µs** (−4 %) |
| inline rollout N=1 | 49 742 µs | **48 767 µs** |
| StubRules inline N=2 | 470 µs | 511 µs |

The instantiation cut is the index + condition pre-filter working; the modest
rollout cut reflects that most counteract guards are **not yet** expressed as
conditions (only 12/51 counteract entries carry a `condition`). The 20–40 ms
depth-2 target (BOT-RESEARCH #1) needs the remaining ~39 counteract bodies
moved — the next batch. `cargo run -p game-core --release --example sim --
50 4 200` is **320.1 ms/game** (≤ 323 budget) with counts identical to the
required set (buy 2899 / forcebuy 392 / auctions 255 / rent 19567 / bankrupt 96).

### 10.5 Files (G3/G4; legacy scaffolding removed 2026-10-14)

* `crates/card-sdk/src/{lib.rs,abi.rs,rt.rs}` — `On::*` guard `Option<fn>`,
  `On::has_guard`, `ManifestOn::has_guard`. The G3 audit
  pieces (`CardDef::legacy`, `ManifestOn::has_legacy`, `export::OP_LEGACY_GUARD`)
  shipped with G3 and were deleted at removal time (ABI **61**).
* `crates/game-rules/src/condition.rs` — `move.roll` sentinel filter in
  `fill_window` (the `legacy_audit` hook is gone).
* `crates/game-rules/src/host.rs` — `counteract_mask`/`hook_mask`,
  `counteracts_to`/`hooks_to`/`counteract_pre_allows`/`guard_is_none`,
  `CardModules::{counteracts_to,counteract_pre_allows,condition}` (no `legacy_probe`).
* `crates/game-rules/src/wasm_rules.rs` — `declare_one` index + condition
  pre-filter before `Run`.
* `crates/game-rules/examples/precheck.rs` — the §5.2 lint.
* `crates/rules-native/src/lib.rs` — `has_guard`, `condition` on `CardModules`.
* `rules/**` — 111 `mine` → `condition::MINE`, 111 `always` deleted,
  12 counteract clause moves; every `legacy_*` audit copy deleted 2026-10-14.

### 10.6 Replay re-run cache (considered, deferred)

BOT-RESEARCH.md #1 also asks about caching `can_counteract` results across the
halt/replay re-runs of the same routine (the window is identical on replay --
same trigger, same world snapshot). The `WindowScope` is already reused per
offer window (the main win); a cross-rerun cache would key on a trigger
fingerprint + (seat, card) and is sound while the routine's snapshot is
unchanged. **Deferred**: the G4 condition pre-filter is the dominant rejector
and gets the same probes skipped without a cache's invalidation surface. Revisit
after G4 batch 2 with `bot_cost`'s `SKIPPED_BY_CONDITION` vs `GUARD_ASKED`
counters to see what a cache would still save.

## 11. Batch 2 + workspace hygiene (2026-10-07)

### 11.1 Sim regression — root cause (NOT the G2/G3/G4 plumbing)

`cargo run -p game-core --release --example sim -- 50 4 200` (StubRules) read
**320.1 ms/game** after G3/G4 + index vs ~270 before. The G2/G3/G4 plumbing
cannot be the cause: `game-core` does not depend on `game-rules` at all
(`cargo tree -p game-core`), so `admits()` / `condition` / the legacy audit /
the counteract index are not on the StubRules path. The 320 reading was taken
under concurrent build load (RESUME.md: "Perf can't be measured reliably under
concurrent load"); an idle-machine reading of the same tree was **293 ms/game**.

Allocation-profiled (`examples/sim_prof.rs`, throwaway, deleted after): the sim
loop is **53 % `Match::state()`** (8.3 µs/call × 21 700 calls/game = 180 ms/game)
and only 22 % `tick()`. `state()` → `World::public_state()` deep-cloned the
**80-event view window** on every call (174 allocs/call, 84 of them the event
tail). The sim polls `state()` every 0.25 s tick just to read `prompt.id` and
`round`; the server calls it once per broadcast.

**Fix.** `EventTail` caches the `STATE_EVENTS` window behind a `Mutex`, rebuilt
only when the stream's `gen` changes (`push_back` / `back_mut` / `drain_front`);
`MatchState::events` is now `Arc<Vec<MatchEvent>>` so a poll between log lines is
a refcount bump. Serde output is unchanged (an `Arc<Vec<_>>` serialises as the
same JSON array). One call site (`bot-core` `determinize.rs`) moved from
`for e in &view.state.events` to `.iter()`.

Result: **sim 182 ms/game** (≤ 323 budget, target ~270), counts identical
(buy 2899 / forcebuy 392 / auctions 255 / rent 19567 / bankrupt 96). The
remaining loop cost is `tick()`'s routine bookkeeping and the sim's own
per-event `msg.to_string()` scan.

### 11.2 `LNK2019` on `ruleset_*` — shim table moved to `game-rules`

`cargo test -p server -p rules-native` (any multi-crate run building both)
failed LNK2019 on 289 `ruleset_*` symbols: feature unification turns
`card-sdk/guest` on for the server's copy of `card-sdk`, which compiles `ctx`'s
`#[link_name = "ruleset_*"]` externs, while the `#[no_mangle]` shims lived in
`rules-native/src/symbols.rs` — a crate the server never links.

The shim table now lives in **`game-rules/src/native_shims.rs`** (the crate
every `card-sdk/guest` consumer links) as 296 `#[no_mangle]` wrappers over an
object-safe `HostOps` forwarding trait, blanket-implemented for every
`HostCtx`. `rules-native` installs its concrete `NativeHost` with
`native_shims::install_host` for the duration of a card call and recovers it
with `take_host` (fat-to-thin `Box` cast; this crate is the only installer).
Behaviour is unchanged: the bodies still call `crate::hostfns::*`, the same
functions the sandbox linker registers. `rules-native/tests/abi_link_names.rs`
now checks the new path. A single `cargo test` over all crates links.

### 11.3 `pre_*` fixture tests isolated

The `TEST:condition*` guard-condition tests assert on the **process-global**
`guard_cost` counters, which every other test in `ruleset.rs` bumps through
`can_counteract` / `run_hook` / `cant_play`. Under parallel test threads the
absolute assertions raced (and a panicking test poisoned the shared `Mutex`).
They now live in their own test binary (`crates/game-rules/tests/pre_conditions.rs`) with a
poison-tolerant lock; `tests/testworld.rs` is the shared `TestWorld` both
binaries include via `#[path]`.

### 11.4 `slot()` read the wrong key (audit catch)

`condition::fill_candidate_extras` looked the CEL `slot('name')` up under a
`slot:<name>`-prefixed player-state key, while the guest's `ctx::slot(player_id,
name)` reads the **bare** key through `CardWorld::slot`. Every `slot('…')`
condition therefore read `0`: `slot('lastWalk') > 0` silently closed
`MyGO:普通与理所当然`'s counteraction window
(`guards::ordinary_matches_only_abnormal`), and `slot('asUsualTurn') !=
turn_key` degenerated to `0 != turn_key`. The function also only scanned a
hardcoded `["asUsualTurn"]`. Fixed: the bare key (matching the guest),
`SLOT_NAMES` covers `asUsualTurn` + `lastWalk`, and `fill_candidate` always
fills them (the old `fill_candidate_extras` call site had been forgotten —
`slots` was always empty). Extend `SLOT_NAMES` when a new `slot('…')` shows up
in a `condition`.

### 11.5 G4 batch 2 coverage (2026-10-08)

| | batch 1 | batch 2 |
|---|---|---|
| entries with a condition (`condition`) | 128 | **139** |
| residual guard kept | 258 | 250 |
| guard deleted (`None`) | 342 | **350** |
| kind re-checks (precheck) | 34 | **0** |
| `legacy_*` audit copies | 128 | 137 (all deleted 2026-10-14) |

Counteract entries migrated in batch 2 (expressible clauses into `condition`,
`legacy_*` kept for the audit until 2026-10-14): `elegant_shout`, `taki_even_if`, `marina_work`,
`layer_keep` (`roll_source == 1`), `two_in_one` (`character_is`), `hold_hands_again`
(`actor == neighbor(owner, -1)`), `even_lost` / `mana_champion`
(`by != owner && by >= 0 && effect.hits(owner)`), `here_the_world` (prefix
`actor != owner`; `player_out` stays as the residual). Plus the
`actor == owner && card.placed` move onto `here_the_world`'s two hook entries.

All 34 kind re-checks the precheck flagged are stripped: pure
`if kind != X { return }` blocks deleted (the `On::*` kind list owns them),
compound forms (`kind != X || other`) keep only `other`. Hook **bodies** with
`return Ok(())` early-outs are the same category-owned rejection and were
stripped the same way. `cargo run -p game-rules --example precheck` now prints
`(none)` and exits 0.

Still open for a later batch: the `cant_play` money/fire/crystal thresholds and
the `skill_blocked` / once-flag play gates (their *expression* can move into
`condition`; marker press checks stay as gates per the user's ruling), and the
geometry / derived-list residuals GUARDS.md §6 lists (`meet_again` `next_dist`,
`repaint` `on_path`, `secret_rainbow` grades, …).

### 11.6 Fuzz soak finding (2026-10-08) -- FIXED

`FUZZ_ITERS=2000 cargo test -p ruleset-tests --test fuzz_interactions` (the
default suite runs 900 and is green) found **one** finding at
`seed=10174556463119430459` (iter 1517): `drain_prompts: prompts never
stopped` — a `choice` prompt storm around `cards:card-ppp.returns_title` /
`returns_which_band` (PPP:Returns' [持续]（2） turn-start band borrow). The
prompt loop caps at 400 iterations in the fuzz driver.

**Root cause (not Returns).** The fuzz `arrange` wrote `[晕眩]` through the
raw `Table::set_state` → `MatchPlayer::state_set("stun", 1)`, which named no
`StateVar::expires`; `tick_state` only wears a counter down when the item
says when it expires, so both seats stayed stunned forever. Every later turn
was skipped (`log.stunned_skip` → `end_turn`), and Returns' 「[拥有者]每回合
开始时选择一个其他存活玩家的团卡」 correctly raised one prompt per turn
start *before* the stun skip -- one prompt per skipped turn, forever. The
prompt history shows the tell: `turn` flipping 0↔1 every answer with
`stun=1(None)` on both seats.

**Fix (engine, `crates/game-core/src/state.rs`).** 规则书 [停留]/[晕眩]
「玩家的每回合结束时移除一层」 (and `stunStart`'s turn-start tick) is a
property of the *status*, not of whichever writer landed the layer:
`MatchPlayer::state_set` now stamps `default_expiry(key)` on any stay / stun
/ stunStart write whose item has no tick. An explicit non-default
`state_set_expires` still wins. The card rule needed no change -- the ask is
correct per 「每回合开始时」.

**Regression:** `ppp::returns_turn_start_ask_survives_stun_skip`,
`fuzz_found::returns_prompt_storm` (the seed), and
`state::tests::status_writes_carry_the_books_tick` /
`explicit_expiry_is_not_overridden`. Re-checked green at `FUZZ_ITERS=2000`
(only the known `money_ledger_gap` trips). **No `KNOWN_FINDINGS` entry**:
`drain_prompts: prompts never stopped` is an over-broad signature and the
root cause is fixed -- a future prompt storm is a new finding and must fail
the soak. See `docs/rulebook/TEST-FINDINGS.md`.


## Status-gate functions (ABI 58)

`state(p, 'key')` returns a seat's player-state value for an arbitrary string
key (`MatchPlayer.state` / `state_get`); missing = 0. The status gates spell
their clauses as `state(actor,'stay') > 0 && state(actor,'unstoppable') == 0`,
`state(actor,'stun') + state(actor,'stunStart') > 0`,
`state(actor,'exile') > 0`. They exist so the CEL-only
`ActGate` / `PayGate` / `MoveGate` entries of the `status:*` rules
(`docs/STATUS-HOSTS.md` §9) can read each other's statuses. Those gate entries
carry **no** residual guard (the load refuses one): the condition is the answer.


## Exclusive-use gate (ABI 60)

A band skill may further restrict **which exclusive cards its members play**.
The question is the CEL-only `On::Filter(Filter::ExclusiveUse(...))` kind
(wire name `exclusiveUse`), asked of the ruleset whenever an exclusive card is
about to be played from hand. Same CEL-only rule as the status gates: the
condition is the whole answer; a residual guard or a missing condition is
refused at load.

### Window shape

| name | meaning |
|---|---|
| `actor` | the player wanting to play |
| `trigger_card` | the exclusive card's id hash (comparable to a card-id literal) |
| `name` / `counter_name` / `counter_is('名')` | the card's `owner` character name |
| `value` | `1` when that owner is the actor's **base** character (`variant_of`), else `0` |
| `step` | `1` when that owner is the actor's **own** character, else `0` |
| `band_is(p, 'Band')` / `character_is(p, '名')` | the asked seat's identity (the character row's band -- stable across a CRYCHIC transform) |

### Default verdict (the engine)

An exclusive is playable iff `card.owner` is the actor's character **or** its
base (`variant_of`). That is the generic exclusive rule
(「角色专属卡在卡名里会有角色名」 plus the variant/base exception) and it stays
in the engine -- it is not band knowledge. Only a closing gate entry can
further deny.

### Band-skill denial (the card)

CRYCHIC's 「variants may not use the base character's exclusives」 is an
`On::Filter(Filter::ExclusiveUse(...))` entry on `skill:CRYCHIC:美好的往日幻影`
(`rules/skills/skill-bands/src/crychic.rs`):

```
band_is(actor, 'CRYCHIC') && value == 1 && step == 0
```

i.e. the owner is the base (a foreign base exclusive when `step == 0`) and the
asked seat is in CRYCHIC. A new band declares its own exclusive rule the same
way: a CEL-only `ExclusiveUse` entry on its band-skill card. The engine
contains no band names and no `ownExclusivesOnly` data lookup.

### Deck building is data, not a gate

Starting-deck legality (`game_core::deck`) runs with **no ruleset / wasm
handle** -- `web-glue`'s deck endpoints, `deck_book` suggestions and the
server's saved-deck storage all take `GameData` alone. Routing the carry rule
through an `ExclusiveUse` gate would need a rules instance at deck-build time
on every one of those paths, so it is **not** done. Sumimi's
「你可携带两个角色的专属卡牌」 stays the roster band trait
`sharesExclusives` / `GameData::band_shares_exclusives`, used by
`deck::shares_exclusives` **only**. The in-match play half of Sumimi (3) --
「仅有在你的角色卡为对应角色时才可打出」 -- is the engine's generic own/base
rule; Sumimi declares no `ExclusiveUse` entry. One source of truth per rule:
carry = data, play = engine default + band gate. (`ownExclusivesOnly` is
deleted; the CRYCHIC denial lives only on the band-skill card.)
