//! Machine-checked formal verification of BanG Dream Monopoly card clauses
//! (`docs/rulebook/spec/KANI.md`, `docs/rulebook/spec/KANI-FOUNDATION.md`).
//!
//! Layers:
//! * [`world`] / [`board`] -- general symbolic model of the host world + tiles.
//! * [`intern`] -- u16 interned names (no `String`/`memcmp` under `cfg(kani)`).
//! * [`host`] -- `ruleset_*` backend over that model (installed via `kani_host`).
//! * [`invoke`] -- registry lookup of shipped `CardDef` / skill / event entries.
//! * [`spec`] -- reference specifications written FROM the clause docs only.
//! * [`harness`] / [`shim`] -- clause-proof kit and temporary guard assumes.
//! * [`generated`] / [`ir_fill`] -- single-source guard IRs + World → IrCtx.
//! * [`proofs`] -- `#[kani::proof]` harnesses asserting card == spec (iff).

// Proof harnesses are cfg(kani)-only and share static state; range loops and
// wide predicate signatures mirror the model they check.
#![allow(dead_code, static_mut_refs, unreachable_patterns)]
#![allow(clippy::unreachable, clippy::manual_clamp, clippy::unnecessary_cast)]
#![allow(clippy::too_many_arguments, clippy::needless_range_loop)]
#![allow(
    clippy::doc_lazy_continuation,
    clippy::doc_overindented_list_items,
    unused_doc_comments
)]
#![allow(
    clippy::empty_line_after_doc_comments,
    clippy::if_same_then_else,
    unused_assignments,
    unreachable_code
)]
#![allow(clippy::field_reassign_with_default)]

pub mod board;
pub mod generated;
pub mod harness;
pub mod host;
pub mod intern;
pub mod invoke;
pub mod ir_fill;
#[cfg(kani)]
pub mod kani_stubs;
pub mod shim;
pub mod spec;
pub mod world;

#[cfg(kani)]
pub mod proofs;

/// Absolute path anchor for docs (used by the KANI.md write-up).
pub const CLAUSE_DOC_ROOT: &str = "docs/rulebook/spec/";

/// Re-export the guard shim marker so use sites stay greppable from one place.
pub use shim::GUARD_ASSUMED_MARKER;
