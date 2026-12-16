//! Host for the card ruleset -- one `.wasm` module per card -- executed with **wasmi** on both the
//! dedicated server (native) and the browser (inside our own wasm32 build).
//!
//! # Deterministic replay instead of suspension
//!
//! WebAssembly has no portable way to suspend a running effect at a prompt and
//! resume it later, so we don't: an effect runs from the start against a
//! **copy** of the world. If it reaches a prompt that has no answer in the
//! effect's answer log, the run is aborted and the copy -- with every side
//! effect the run made -- is thrown away. When the player answers, the effect
//! runs again from the same snapshot (RNG included), so dice re-roll identically
//! and it gets past the prompt this time. Only a run that finishes is committed.
//!
//! This covers every prompt shape the cards need, including the 14 classes whose
//! options depend on dice or loop state, and counteractions (another player's
//! counteraction is one more entry in the answer log). Cost: an effect with *k*
//! prompts runs *k + 1* times; the deepest effect in the shipped data asks 6
//! times in one run.
//!
//! See `docs/P0-FINDINGS.md` for why this replaced the CEL + Lua design.

// Host verbs mirror the ABI's flat argument lists; window/closure tuples are
// spelled inline at their one call seam, and a few entries carry a large
// boxed variant. Splitting them into structs would churn every shim.
#![allow(clippy::too_many_arguments)]
#![allow(clippy::type_complexity)]
#![allow(clippy::box_collection)]
// Host helpers are split across native / wasm / sandbox cfg paths, so a helper
// can look dead on one target; enum payloads mirror the ABI shapes.
#![allow(dead_code)]
#![allow(clippy::large_enum_variant)]
// `*mut PlayCtx<'a> -> *mut PlayCtx<'static>` needs a raw-pointer step first.
#![allow(clippy::unnecessary_cast)]

pub mod gate;
mod host;
pub mod hostfns;
pub mod inline;
/// Ruleset-declared kind flags (hook-only) read at load.
pub mod kind_flags;
/// The `ruleset_*` host-import shims. Lives here, not in
/// `rules-native`, so every binary that links `card-sdk` with `guest`
/// on -- including a server test binary in a unified `cargo test` -- resolves
/// the symbols (`docs/BOT.md` B1, the `LNK2019` fix). On wasm32 these are only
/// compiled for the **linked** monolith (`native-rules`): a sandbox guest
/// module imports them from the host instead. wasm-ld resolves the plain
/// symbol references inside the one module.
#[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
pub mod native_shims;
/// Roster metadata (ABI v63): `ruleset_metadata` -> [`game_core::data::Roster`].
pub mod roster;
/// THE ruleset class registration for `tile_in` (ABI v56).
pub mod tile_class;
mod wasm_rules;
mod world;

/// G0/G2 guard prefilter (docs/GUARDS.md): the serialized condition per
/// guarded entry and the one shared `admits()` every guard call site goes
/// through.
pub mod condition;

pub use card_sdk::abi::{
    AbKind, CardPile, ManifestOn, MoveKind, OnKind, PromptKind, TriggerKind, ABI_VERSION,
};
pub use condition::{
    admits, admits_condition, admits_gate, CompiledCondition, PrecompiledCond, PrecompiledConds,
    PRECOMPILED_CONDS_VERSION,
};
pub use game_core::msg::Msg;
/// Shared with `rules-native`: the engine-side `Msg` decoder and the per-run
/// fuel budget the nested-call plumbing shares.
pub use host::{engine_msg, DEFAULT_FUEL};
pub use host::{
    Call, CallOut, CardInfo, CardModules, DeclareOut, GuestMem, HookRun, HostCtx, HostError,
    HostRequest, HostState, KindMask, Outcome, Prompt, PromptOption, RuleError, RulesHandle,
    MAX_NESTING,
};
/// Sandbox-only: the wasmi/wasmtime card-module host (`Ruleset` is the
/// `CardModules` over loaded wasm; `RulesetBuilder` assembles one).
#[cfg(feature = "sandbox")]
pub use host::{Ruleset, RulesetBuilder};
/// Simulation-mode inline answers (`docs/BOT.md` §3.2).
pub use inline::{with_inline_host, InlineHost};
pub use kind_flags::{hook_only, set_kind_flags};
/// Sandbox-only `CardRules` over [`Ruleset`].
#[cfg(feature = "sandbox")]
pub use wasm_rules::WasmRules;
pub use wasm_rules::{reset_resolving, take_silent_visible, RulesBridge, Run};
mod trigger_reason;
/// The 「效果适用」 why-clause builder.
pub use trigger_reason::{
    counter_name, counteract_reason, mark_kind_name, state_key_name, trigger_reason,
};
pub use world::{CardWorld, Trigger, TriggerBuy, TriggerMove, TriggerPay};

/// Measurement counters for `docs/BOT.md` §5 (B0); see `host::bot_cost`.
#[cfg(feature = "bot-cost")]
pub use host::bot_cost;
