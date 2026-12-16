//! Export runtime used by [`ruleset!`](crate::ruleset).

use crate::abi::{export, pack, ManifestEntry, ManifestOn, ManifestTileText};
#[cfg(target_arch = "wasm32")]
use alloc::{boxed::Box, string::String, vec::Vec};

use crate::meta::{ordinal_of, MetaDoc, MetaRow, RosterSources};
use crate::{CardDef, CounteractEntry, MessageEntry, On, PlayEntry, RuleEntry};

/// The card manifest, `postcard`-encoded (ABI v5 -- the guest hand-writes no
/// JSON at all: messages and manifests both travel as serde bytes).
pub fn manifest(bands: &'static [&'static [CardDef]]) -> i64 {
    let entries: Vec<ManifestEntry> = bands
        .iter()
        .flat_map(|band| band.iter())
        .map(|c| ManifestEntry {
            id: String::from(c.id),
            on: c
                .on
                .iter()
                .map(|o| ManifestOn {
                    kind: o.kind() as i32,
                    triggers: o.triggers(),
                    condition: {
                        let p = o.condition_of();
                        if p.is_empty() {
                            None
                        } else {
                            Some(String::from(p))
                        }
                    },
                    has_guard: o.has_guard(),
                    has_declare: o.has_declare(),
                    id: {
                        let i = o.id_of();
                        if i.is_empty() {
                            None
                        } else {
                            Some(String::from(i))
                        }
                    },
                    messages: match o {
                        On::MessageBody(e) => e.names.iter().map(|s| String::from(*s)).collect(),
                        _ => Vec::new(),
                    },
                    // The clause display text rides the entry (`On::label`),
                    // so it cannot drift when entries are reordered.
                    label: {
                        let l = o.label_of();
                        if l.is_empty() {
                            None
                        } else {
                            Some(String::from(l))
                        }
                    },
                    // The entry's own accessors -- no index walk (the
                    // `CardDef::presentation` scan exists only for
                    // lookup-by-index callers).
                    presentation: o.header_of(),
                    flash: o.flash_of(),
                    numeric: match o {
                        On::CounteractBody(e) => e.numeric,
                        _ => crate::abi::NumericShape::Any,
                    },
                    pay_shape: match o {
                        On::CounteractBody(e) => e.pay_shape,
                        _ => crate::abi::AnswerPayShape::Any,
                    },
                    answer_effect: match o {
                        On::CounteractBody(e) => e.effect,
                        _ => crate::abi::AnswerEffect::NONE,
                    },
                    // Empty links used to mean "never"; v112 reads them as
                    // every kind.
                    all_kinds: matches!(o, On::CounteractBody(e) if e.links.is_empty()),
                    copies_previous: matches!(o, On::CounteractBody(e) if e.copies_previous),
                    cost: match o {
                        On::PlayBody(e) => e.cost.map(|(name, _)| String::from(name)),
                        _ => None,
                    },
                })
                .collect(),
            // Sorted by key so the wire bytes are deterministic regardless of
            // declaration order.
            props: {
                let mut p: Vec<(String, i32)> = c
                    .props
                    .iter()
                    .map(|(k, v)| (String::from(*k), *v))
                    .collect();
                p.sort_by(|a, b| a.0.cmp(&b.0));
                p
            },
            // Declaration order -- the view's text precedence uses this as the
            // third component of its order key (docs/ENGINE.md 「Effect
            // ordering」). Entry index is synthesised from enumeration order
            // (the rows ride the entry; `On::texts`); rows within an entry
            // keep their declaration order. Wire shape unchanged.
            texts: c
                .on
                .iter()
                .enumerate()
                .flat_map(|(ei, o)| {
                    o.texts_of()
                        .iter()
                        .map(move |(slot, tile, key)| ManifestTileText {
                            entry: ei as i32,
                            slot: String::from(*slot),
                            tile: String::from(*tile),
                            key: String::from(*key),
                        })
                })
                .collect(),
            board_role: String::from(c.board_role),
            governs: c.governs.iter().map(|k| String::from(*k)).collect(),
            gate_msgs: c
                .gate_msgs
                .iter()
                .map(|(g, k)| (*g, String::from(*k)))
                .collect(),
            exemption_prop: String::from(c.exemption_prop),
            gate_skip_msgs: c
                .gate_skip_msgs
                .iter()
                .map(|(g, k)| (*g, String::from(*k)))
                .collect(),
            rule: c.rule,
            // `CardMeta::derived` is the only home of the flag (no `CardDef`
            // duplicate); a card without metadata is non-derived.
            derived: c.meta.is_some_and(|m| m.derived),
        })
        .collect();
    // Leak justified by [`leak`]: the host reads the manifest bytes after this
    // export returns, so they must outlive the call. Built once per module
    // instantiation, not per query.
    leak(postcard::to_allocvec(&entries).unwrap_or_default())
}

/// `ruleset_metadata` -- the roster metadata blob (ABI v63), built only when
/// the host asks. Card rows come from every `CardDef` that declares
/// [`crate::meta::CardMeta`]; non-card rows ride `sources.lists`. Sorted by
/// `(kind, ordinal)` so the bytes are deterministic regardless of registration
/// order.
pub fn metadata(bands: &'static [&'static [CardDef]], sources: &RosterSources) -> i64 {
    let mut rows: Vec<MetaRow> = Vec::new();
    for band in bands {
        for c in band.iter() {
            if let Some(m) = c.meta {
                rows.push(m.to_row(c.id, ordinal_of(sources.card_ordinals, c.id)));
            }
        }
    }
    for list in sources.lists {
        for r in (list.rows)() {
            let mut row = r;
            row.kind = String::from(list.kind);
            // Canonical data-file order wins over whatever the def left in
            // `ordinal` (the shared table is the one source of truth).
            row.ordinal = ordinal_of(list.ordinals, &row.id);
            rows.push(row);
        }
    }
    rows.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then(a.ordinal.cmp(&b.ordinal))
            .then(a.id.cmp(&b.id))
    });
    let doc = MetaDoc { rows };
    // Leak justified by [`leak`]: host reads the roster blob after return.
    // Built only when the host asks (see the fn doc), so rare in practice.
    leak(postcard::to_allocvec(&doc).unwrap_or_default())
}

/// Hand a buffer to the host as packed `(ptr << 32) | len`. This is **the**
/// way a guest returns bytes; every guest-out buffer goes through here so the
/// wasm / native split cannot drift.
///
/// # Why this leaks
///
/// The guest returns a bare `i64` to the host -- there is no lifetime on the
/// ABI boundary, and no way for the host to free what it cannot name. So the
/// bytes must outlive the guest call that produced them: the host reads them
/// *after* this function has returned. The guest allocator is a bump allocator
/// that lives as long as the module instance (re-instantiated per run), so
/// `Box::leak` is not a bug here -- it is the only way to hand over a `'static`
/// slice. Cost is bounded by one run's worth of out-buffers and reset with the
/// instance.
///
/// # Why native does *not* leak
///
/// On a native build the "pointer" is an arena handle (see [`crate::native`]):
/// `b.as_ptr() as u32` would truncate a 64-bit address and the host's
/// `native::read` would look up a garbage slot. The arena is cleared at the
/// start of the next [`on`], which is long enough for the host to read the
/// buffer it just asked for -- so native interns instead of leaking, and the
/// memory is reclaimed.
///
/// Never hand-roll `(ptr << 32) | len` at a call site: it silently produces a
/// garbage handle on native. Call this.
pub fn leak(bytes: Vec<u8>) -> i64 {
    // Real pointers only for a pure wasm32 guest module. Native **and**
    // the wasm32-linked monolith (`native-rules`) go through the arena:
    // `NativeHost` always reads `card_sdk::native::read`.
    #[cfg(all(target_arch = "wasm32", not(feature = "native-rules")))]
    {
        // Justified: see the "Why this leaks" section above -- the host reads
        // these bytes after we return, and the bump allocator ties the
        // allocation to the module instance's lifetime, not to this frame.
        let b: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        pack(b.as_ptr() as u32, b.len() as u32)
    }
    #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
    {
        // No leak: an arena slot, reclaimed when the next [`on`] starts a
        // fresh frame. The handle plays the role the wasm path's pointer does.
        let (h, l) = crate::native::intern(&bytes);
        pack(h as u32, l as u32)
    }
}

/// A card handle is an index into the *flattened* manifest: every band's
/// table in the order they were passed to `ruleset!`.
fn card(bands: &'static [&'static [CardDef]], idx: i32) -> &'static CardDef {
    let mut i = idx;
    for band in bands {
        if i >= 0 && (i as usize) < band.len() {
            return &band[i as usize];
        }
        i -= band.len() as i32;
    }
    panic!("bad card handle {idx}")
}

/// `ruleset_on` -- call one entry point. See [`export::ON`] for the encoding.
pub fn on(
    bands: &'static [&'static [CardDef]],
    idx: i32,
    entry: i32,
    op: i32,
    player_id: i32,
) -> i64 {
    // Call boundary: every guest buffer this entry hands the host is interned
    // in a **per-call native frame**. Nested `call_entry`s push their own frame
    // so the parent's out-buffers remain valid after the child returns (the old
    // flat `clear()` emptied `buy_quotes` mid-call). The `Frame` guard pops on
    // exit or unwind (`C-unwind` runs `Drop`).
    #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
    let _native_frame = crate::native::enter();
    let def = card(bands, idx);
    let Some(o) = def.on.get(entry.max(0) as usize) else {
        panic!("bad entry {entry} on card {idx}")
    };
    // Guards, costs and declare have no body_enter. Body and filter entries
    // create their frame at the point their body actually runs.
    let _prefetch_frame = if matches!(op, export::OP_GUARD | export::OP_COST | export::OP_DECLARE) {
        Some(crate::ctx::prefetch::enter(o, player_id))
    } else {
        None
    };
    match (*o, op) {
        (
            On::CounteractBody(CounteractEntry { guard, .. })
            | On::SettleBody(RuleEntry { guard, .. })
            | On::MortgageBody(RuleEntry { guard, .. })
            | On::RedeemBody(RuleEntry { guard, .. })
            | On::BuyBody(RuleEntry { guard, .. })
            | On::BuildBody(RuleEntry { guard, .. })
            | On::ScheduleBody(RuleEntry { guard, .. })
            | On::MessageBody(MessageEntry { guard, .. }),
            export::OP_GUARD,
        ) => match guard {
            // G4-deleted residual: the condition alone decides, and the host
            // normally skips this call (`has_guard == false`). If it does ask,
            // the residual admits.
            None => 1,
            Some(g) => g(player_id) as i64,
        },
        (On::Action(e), export::OP_GUARD) => match e.guard {
            None => 1,
            Some(g) => g(player_id) as i64,
        },
        (On::Filter(e), export::OP_GUARD) => match e.guard {
            None => 1,
            Some(g) => g(player_id) as i64,
        },
        (On::PlayBody(PlayEntry { guard, .. }), export::OP_GUARD) => match guard {
            Some(g) => match g(player_id) {
                None => 0,
                // Kani: the Play `reason` reason is a `Msg`; serialising it allocates
                // a `Vec` (and the facade `Msg` is not the wire form). The
                // symbolic host treats a non-zero reason as "has reason" and
                // never reads the bytes. Production keeps the real postcard.
                #[cfg(kani)]
                Some(_reason) => 1,
                #[cfg(not(kani))]
                // Leak justified by [`leak`]: the host reads the reason bytes
                // after this call returns to render "why can't I play this".
                Some(reason) => leak(postcard::to_allocvec(&reason).unwrap_or_default()),
            },
            None => 0,
        },
        // ENG-COST: the entry's activation-cost amount for this player. Pure
        // and promptless (`fn(i32) -> i32`); the host refuses the press when
        // the player holds fewer and charges the amount before `OP_RUN`.
        (
            On::PlayBody(PlayEntry {
                cost: Some((_, amount)),
                ..
            }),
            export::OP_COST,
        ) => amount(player_id) as i64,
        (_, export::OP_COST) => 0,
        // Activation-argument collector (docs/ACTIVATION.md §2). Runs before
        // the point of no return; the host stores the postcard bytes and
        // serves them back to the body via `ctx::declared_arg`.
        (entry, export::OP_DECLARE) => fold_declare(declare_of(&entry), player_id),
        // Pure filter bodies: one `drive` per shape, which owns the type cast
        // of `body` and the host IO. See `payload::drive_*`. Filters never
        // declare.
        (On::Filter(e), _) => {
            let _prefetch_frame = crate::ctx::prefetch::enter(o, player_id);
            (e.drive)(player_id, e.body);
            0
        }
        (
            On::CounteractBody(CounteractEntry {
                body, drive, shape, ..
            })
            | On::PlayBody(PlayEntry {
                body, drive, shape, ..
            })
            | On::SettleBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::MortgageBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::RedeemBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::BuyBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::BuildBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::ScheduleBody(RuleEntry {
                body, drive, shape, ..
            })
            | On::MessageBody(MessageEntry {
                body, drive, shape, ..
            }),
            _,
        ) => {
            let _ = shape;
            // One body dispatcher: every host- or guest-started body enters a
            // resolution frame (the `cardFired` raise and the `resolving`
            // table) and leaves it on both the success and the ask path.
            let cid = def.id;
            let entered = crate::ctx::body_enter(cid);
            if entered == 0 {
                return 0;
            }
            // The frame's `cardFired` raise asked: halt here, and pop the
            // frame before the host re-runs us with the answer.
            // Asked: the frame stays up (the host settles the effects on it
            // and re-enters us), so no `body_leave` here.
            if entered == crate::abi::EXIT_NEED_INPUT {
                return crate::abi::EXIT_NEED_INPUT as i64;
            }
            let _prefetch_frame = crate::ctx::prefetch::enter(o, player_id);
            let out = match drive(player_id, body) {
                Ok(()) => 0,
                // Asked: the host reads the published question and re-runs us
                // with the answer. The old `EXIT_NEED_INPUT` trap, as a return
                // value.
                Err(crate::Prompt) => crate::abi::EXIT_NEED_INPUT as i64,
            };
            // A body that parked a host request keeps its frame up: the host
            // settles what it caused on that stack and re-enters us.
            if out != crate::abi::EXIT_NEED_INPUT as i64 {
                crate::ctx::body_leave();
            }
            out
        }
        (On::Action(e), _) => {
            let cid = def.id;
            let entered = crate::ctx::body_enter(cid);
            if entered == 0 {
                return 0;
            }
            // The frame's `cardFired` raise asked: halt here, and pop the
            // frame before the host re-runs us with the answer.
            // Asked: the frame stays up (the host settles the effects on it
            // and re-enters us), so no `body_leave` here.
            if entered == crate::abi::EXIT_NEED_INPUT {
                return crate::abi::EXIT_NEED_INPUT as i64;
            }
            let _prefetch_frame = crate::ctx::prefetch::enter(o, player_id);
            let out = match (e.drive)(player_id, e.body) {
                Ok(()) => 0,
                Err(crate::Prompt) => crate::abi::EXIT_NEED_INPUT as i64,
            };
            // A body that parked a host request keeps its frame up: the host
            // settles what it caused on that stack and re-enters us.
            if out != crate::abi::EXIT_NEED_INPUT as i64 {
                crate::ctx::body_leave();
            }
            out
        }
    }
}

/// The `declare` collector drive on an entry, if any. `On::Filter` never has
/// one.
fn declare_of(o: &On) -> Option<(crate::DeclareDrive, *const ())> {
    match o {
        On::PlayBody(e) => e.declare_drive.zip(e.declare),
        On::CounteractBody(e) => e.declare_drive.zip(e.declare),
        On::Action(e) => e.declare_drive.zip(e.declare),
        On::Filter(_) => None,
        On::SettleBody(e) => e.declare_drive.zip(e.declare),
        On::MortgageBody(e) => e.declare_drive.zip(e.declare),
        On::RedeemBody(e) => e.declare_drive.zip(e.declare),
        On::BuyBody(e) => e.declare_drive.zip(e.declare),
        On::BuildBody(e) => e.declare_drive.zip(e.declare),
        On::ScheduleBody(e) => e.declare_drive.zip(e.declare),
        On::MessageBody(e) => e.declare_drive.zip(e.declare),
    }
}

/// Run one collector and fold it to the wire: `EXIT_DECLINED`,
/// `EXIT_NEED_INPUT`, or packed `(ptr<<32)|len` of `postcard(T)`. A buffer
/// address, so no sentinel collision is possible.
fn fold_declare(decl: Option<(crate::DeclareDrive, *const ())>, player_id: i32) -> i64 {
    let Some((drive, f)) = decl else {
        // No collector. The host only calls `OP_DECLARE` when
        // `ManifestOn::has_declare`, so this is a backstop.
        return 0;
    };
    drive(player_id, f)
}

/// Generate the guest exports for a card table.
///
/// ```ignore
/// pub static CARDS: &[CardDef] = &[cards::yolo::CARD, cards::hagumi_marks::CARD];
/// card_sdk::ruleset!(CARDS);
/// ```
///
/// On `wasm32` this emits the `ruleset_*` exports the sandbox host calls. On a
/// native build (the `rules-native` bot path) it instead publishes a plain
/// `RULESET` table so every rule crate can link into one binary without
/// `#[no_mangle]` clashes; `rules-native` calls [`crate::rt::on`] over the
/// concatenated tables.
///
/// A trailing `; roster $sources` clause (ABI v63) points `ruleset_metadata`
/// at this game's [`crate::meta::RosterSources`] (card ordinals + the skill
/// crates' character / band tables). Without the clause the export still
/// exists but carries only cards that declare [`crate::meta::CardMeta`].
///
/// ```ignore
/// card_sdk::ruleset!(CARDS; roster: &RosterSources {
///     card_ordinals: bandori_std::roster_order::CARDS,
///     lists: &[...],
/// });
/// ```
#[macro_export]
macro_rules! ruleset {
    ($($cards:expr),+ $(,)?) => {
        $crate::ruleset!(@body [$($cards),+] ; &$crate::meta::EMPTY_ROSTER);
    };
    ($($cards:expr),+ ; roster: $sources:expr $(,)?) => {
        $crate::ruleset!(@body [$($cards),+] ; $sources);
    };
    (@body [$($cards:expr),+] ; $sources:expr) => {
        /// Every band's table, in the order given. `static` so the export
        /// functions can hand out `'static` references into it.
        #[allow(dead_code)]
        static BAND_TABLE: &[&[$crate::CardDef]] = &[$($cards),+];

        /// Linked-guest mode (native, or wasm32 + `native-rules`): the table
        /// `rules-native` aggregates. No `#[no_mangle]` so every rule crate can
        /// link into one binary.
        #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
        pub static RULESET: &[&[$crate::CardDef]] = &[$($cards),+];

        /// Linked call entry -- same body as the wasm export, no `#[no_mangle]`
        /// so every rule crate can link into one binary.
        #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
        pub fn ruleset_on(card: i32, entry: i32, op: i32, player_id: i32) -> i64 {
            $crate::rt::on(BAND_TABLE, card, entry, op, player_id)
        }

        /// Linked manifest -- same body as the wasm export.
        #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
        pub fn ruleset_manifest() -> i64 {
            $crate::rt::manifest(BAND_TABLE)
        }

        /// Linked roster metadata (ABI v63) -- same body as the wasm export.
        #[cfg(any(not(target_arch = "wasm32"), feature = "native-rules"))]
        pub fn ruleset_metadata() -> i64 {
            $crate::rt::metadata(BAND_TABLE, $sources)
        }

        #[cfg(all(target_arch = "wasm32", not(feature = "native-rules")))]
        #[no_mangle]
        pub extern "C" fn ruleset_abi_version() -> i32 {
            $crate::abi::ABI_VERSION
        }
        #[cfg(all(target_arch = "wasm32", not(feature = "native-rules")))]
        #[no_mangle]
        pub extern "C" fn ruleset_manifest() -> i64 {
            $crate::rt::manifest(BAND_TABLE)
        }
        #[cfg(all(target_arch = "wasm32", not(feature = "native-rules")))]
        #[no_mangle]
        pub extern "C" fn ruleset_on(card: i32, entry: i32, op: i32, player_id: i32) -> i64 {
            $crate::rt::on(BAND_TABLE, card, entry, op, player_id)
        }
        #[cfg(all(target_arch = "wasm32", not(feature = "native-rules")))]
        #[no_mangle]
        pub extern "C" fn ruleset_metadata() -> i64 {
            $crate::rt::metadata(BAND_TABLE, $sources)
        }
    };
}

/// Exports for a module holding exactly one card (the normal layout).
///
#[macro_export]
macro_rules! ruleset_card {
    ($card:expr) => {
        $crate::ruleset!(&[$card]);
    };
}

/// Guest panic handler: trap. The host turns the trap into "this card is out",
/// the same contract as a malformed message -- a card never gets to show a raw
/// panic to players.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
#[panic_handler]
fn on_panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// --------------------------------------------------------------- allocator

/// Bump allocator for guest builds. A card run allocates a handful of small
/// strings and never frees them -- the module is re-instantiated for every run
/// -- so a pointer that only moves up is enough, and far smaller than dlmalloc.
///
/// The heap is not a fixed static arena: the cursor starts at `__heap_base`
/// (just past data, bss and the stack) and linear memory is grown on demand
/// with `memory.grow`, so an instance boots with the module's small initial
/// memory and the ceiling is soft. The one concession to reuse is
/// `realloc`: when the block being resized is the most recent allocation it is
/// grown (or shrunk) in place, which is what `Vec`/`String` resizing wants.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
struct Bump;

#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
#[global_allocator]
static ALLOC: Bump = Bump;

/// Hard ceiling on the absolute addresses the bump allocator will hand out
/// (i.e. the whole linear memory, stack and data included -- `__heap_base` is
/// ~1 MiB into it). Matches the host's per-instance `memory_size` limit in
/// `game-rules` (`be_*::MAX_MEMORY_BYTES`); either side refusing is enough to
/// stop a runaway effect, and the guest hitting its own ceiling first keeps
/// the failure deterministic. Growth past this returns null and the run
/// aborts into the panic handler, which traps and takes the card out cleanly.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
const MAX_MEMORY: usize = 16 * 1024 * 1024;

/// One wasm page of linear memory.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
const PAGE: usize = 64 * 1024;

/// Bump cursor: the absolute address of the next free byte. `0` means "not
/// started yet" -- the first allocation latches [`__heap_base`]. Nothing in
/// the guest reads this for control flow, so it remains deterministic.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
static mut CURSOR: usize = 0;

#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
extern "C" {
    /// Linker-provided (rust-lld): the first address past data, bss and the
    /// wasm shadow stack. The heap starts here; below it is not ours.
    static __heap_base: u8;
}

/// Make sure linear memory covers the absolute address `end`. Grows by whole
/// pages. Returns `false` if the host refused (its own per-instance limit) --
/// `memory.grow` reports failure with `-1` instead of trapping, so we turn it
/// into the allocator's null contract here.
#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
fn ensure_mem(end: usize) -> bool {
    let have = core::arch::wasm32::memory_size::<0>() * PAGE;
    if end <= have {
        return true;
    }
    let pages = (end - have).div_ceil(PAGE);
    // Both ceilings are exact multiples of a page, so a grow that covers
    // `end` can never overshoot them by a partial page.
    if have / PAGE + pages > MAX_MEMORY / PAGE {
        return false;
    }
    core::arch::wasm32::memory_grow::<0>(pages) != usize::MAX
}

#[cfg(all(
    target_arch = "wasm32",
    feature = "guest",
    not(feature = "native-rules")
))]
unsafe impl core::alloc::GlobalAlloc for Bump {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        let align = layout.align().max(1);
        if CURSOR == 0 {
            CURSOR = &__heap_base as *const u8 as usize;
        }
        let start = (CURSOR + align - 1) & !(align - 1);
        let end = match start.checked_add(layout.size()) {
            Some(e) if e <= MAX_MEMORY && ensure_mem(e) => e,
            // Out of memory: return null so the allocator aborts into our
            // panic handler, which traps and takes the card out cleanly.
            _ => return core::ptr::null_mut(),
        };
        CURSOR = end;
        start as *mut u8
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: core::alloc::Layout) {
        // never freed -- see the note above
    }

    unsafe fn realloc(
        &self,
        ptr: *mut u8,
        layout: core::alloc::Layout,
        new_size: usize,
    ) -> *mut u8 {
        let old_size = layout.size();
        let addr = ptr as usize;
        // In place when the block is the most recent allocation: it ends
        // exactly at the cursor, so nothing has been handed out past it. The
        // base -- and therefore the alignment -- is unchanged, and the tail of
        // a shrink is simply handed back to the cursor.
        if addr.wrapping_add(old_size) == CURSOR {
            let end = match addr.checked_add(new_size) {
                Some(e) if e <= MAX_MEMORY => e,
                _ => return core::ptr::null_mut(),
            };
            if new_size > old_size && !ensure_mem(end) {
                return core::ptr::null_mut();
            }
            CURSOR = end;
            return ptr;
        }
        // Otherwise the default strategy: a fresh block and a copy. (Still
        // leaky, like `dealloc` -- the module is re-instantiated per run.)
        let new_layout = match core::alloc::Layout::from_size_align(new_size, layout.align().max(1))
        {
            Ok(l) => l,
            Err(_) => return core::ptr::null_mut(),
        };
        let new_ptr = self.alloc(new_layout);
        if new_ptr.is_null() {
            return core::ptr::null_mut();
        }
        core::ptr::copy_nonoverlapping(ptr, new_ptr, old_size.min(new_size));
        new_ptr
    }
}
