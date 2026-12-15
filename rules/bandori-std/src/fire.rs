//! 火罐 -- a capped **技能指示物** (not a status; see `docs/STATUS-HOSTS.md`
//! taxonomy), owner-routed marker kernel (`docs/MARKERS.md` §3 / §7).
//!
//! 规则书（`data/rules.txt` 126）:
//! > · 火罐：技能指示物，在任意时刻，您持有的火罐数量不能超过持有上限
//!
//! MARKERS.md §3 / §7: 火罐 is **instance-owned** by the character skill that
//! prints 「（初始N，上限M）」. That face owns the numbers: it declares them on
//! its own [`CardDef`] as the [`FIRE_INITIAL`] / [`FIRE_CAP`] props.
//! Guests (hand cards, events, the Ave Mujica regime) write only through this
//! kernel, which applies the owner's policy and returns **actuals** so caller
//! clauses keep their own text (`Sumimi:一人两个甜甜圈` converts the pots that
//! did not fit into 500资金).
//!
//! ## Clause-by-clause
//!
//! * **「技能指示物」** -- 火罐 is a named counter **of the persona-skill
//!   instance**, held by the player, capped by that face's 「持有上限」.
//!   Storage is the seat's `tokens` row (`name = "charge"`, `instance =
//!   persona-skill uid`); the row dies with the skill instance
//!   (`destroy_instance_units`).
//! * **「在任意时刻，您持有的火罐数量不能超过持有上限」** -- I2. This kernel
//!   polices the cap (the engine stores the advertised `max` for display but
//!   does **not** clamp to it). Gain is partial (at most up to the cap); a cap
//!   change pulls the value down; the kernel never lets a write land above the
//!   declared max.
//! * **Gain** logs one 效果适用 entry (`log.gain_charge`): which effect, why,
//!   how many landed, the new count and cap.
//! * **Spend** opens the `markerSpend` [反击] window **before** the pots move
//!   (user ruling 2026-10-07); a cancelled window spends nothing. After a
//!   successful spend the engine raises `fireSpent` (「每当你消耗火罐时」).
//! * **`fire.temp`** (lisa's 「可超过上限的临时火罐」) is a **second declared
//!   counter** of the same instance, kernel-managed. Spend draws temp first
//!   (MARKERS.md §10(2): it is the over-cap allowance). The provider rides
//!   the grant: an active use pays it 600 per pot, a passive one does not,
//!   and each grant is lost at the provider's second own turn start after it
//!   (「在提供后自己的第二次回合开始前失去」).
//!
//! 火罐 does not set any player gate -- it is a resource, not a status
//! marker. The cap is the only bound.

use crate::ctx;
use card_sdk::abi::TriggerKind;
use card_sdk::{Msg, Prompt};

// ------------------------------------------------------------- declaration keys

/// 「（初始N，上限M）」 -- the face's initial pot count, as a `CardDef` prop.
/// Read back with `ctx::card_prop(skill, FIRE_INITIAL)`.
pub const FIRE_INITIAL: &str = "fireInitial";

/// 「（初始N，上限M）」 -- the face's held cap, as a `CardDef` prop.
/// Read back with `ctx::card_prop(skill, FIRE_CAP)`.
pub const FIRE_CAP: &str = "fireCap";

// The numbers live on the skill that prints them (MARKERS.md §7: the face
// printing the numbers owns the pool), declared on its own `CardDef` as the
// two props above -- no central table, no engine field:
//
// ```
// pub const ANON_RESTART: CardDef = CardDef::new("skill:千早爱音:重新开始", &[…])
//     // 「（初始2，上限3）」
//     .props(&[(fire::FIRE_INITIAL, 2), (fire::FIRE_CAP, 3)]);
// ```
//
// Cap-only faces (「（上限7）」) pass `initial = 0`. [`declare_own`] /
// [`declare_from`] / [`overlay`] read them back through `ctx::card_prop`. A
// skill with no [`FIRE_INITIAL`] / [`FIRE_CAP`] props owns no pots (cap 0).

// ------------------------------------------------------------- storage keys

/// The held-token name this kernel owns (frozen webui wire).
pub const KEY: &str = "charge";

/// lisa's 「可超过上限的临时火罐」 -- a second declared counter of the same
/// instance (MARKERS.md §7). Storage is a second `tokens` row of the persona
/// skill; writes go through [`temp`] so no card invents a free key.
pub const TEMP_KEY: &str = "tempFire";

// ------------------------------------------------------------- ownership

/// The persona-skill field instance that owns this seat's fire pools.
/// Resolved through the existing guest lookup (`persona_skill` + `find_card`)
/// -- no dedicated host import. -1 when the seat has no persona skill.
///
/// Under `cfg(kani)` both halves go by intern id (`persona_skill_id` /
/// `find_card_id`): `total` asks this twice, and the `String` round trip was
/// the dominant cost of the nanami harnesses.
#[cfg(kani)]
fn skill_uid(player_id: i32) -> i32 {
    let Some(skill) = crate::persona_skill_id(player_id) else {
        return -1;
    };
    ctx::find_card_id(player_id, skill).unwrap_or(-1)
}

#[cfg(not(kani))]
fn skill_uid(player_id: i32) -> i32 {
    let Some(skill) = ctx::persona_skill(player_id) else {
        return -1;
    };
    ctx::find_card(player_id, &skill).unwrap_or(-1)
}

/// Does a live row already exist? A declared pool keeps its row even at
/// `value == 0` (the `max > 0` latch); an undeclared name has neither.
fn row_live(player_id: i32, name: &str) -> bool {
    ctx::held_count(player_id, name) > 0 || ctx::held_max(player_id, name) > 0
}

/// Can this seat hold fire? A persona-skill instance owns the pool; a row
/// that is already live (declared, or arranged by a test harness) is also
/// writable so guests do not have to re-bind it. A seat with neither owns no
/// pots -- every write is a no-op and every read is 0.
fn writable(player_id: i32) -> bool {
    skill_uid(player_id) >= 0 || row_live(player_id, KEY)
}

/// Write the named row of the persona-skill instance. `max` is the production
/// tri-state: `>= 0` writes that ceiling (0 clears it and drops the row),
/// `< 0` leaves any stored ceiling alone. Used by `adjust_cap` even before a
/// pool exists (it advertises the ceiling); `gain` / `spend` go through
/// [`writable`].
fn set_row(player_id: i32, name: &str, value: i32, max: i32) {
    let uid = skill_uid(player_id);
    ctx::set_held(player_id, name, value, max, uid);
}

// ------------------------------------------------------------- pure policy

/// Gain `n`, at most up to the cap; returns how many landed. This is the
/// kernel's clause (「在任意时刻，您持有的火罐数量不能超过持有上限」). The
/// engine stores the advertised cap but does not police it -- this is the
/// arithmetic.
pub fn gain_clamped(have: i32, cap: i32, n: i32) -> i32 {
    if n <= 0 || cap <= 0 {
        return 0;
    }
    n.clamp(0, (cap - have).max(0))
}

/// A cap change pulls the value down under the new ceiling
/// (「不能超过持有上限」, applied 「在任意时刻」).
pub fn pull_under_cap(have: i32, cap: i32) -> i32 {
    have.min(cap.max(0))
}

// ------------------------------------------------------------- reads

/// 火罐 held (the capped pool; does not include [`temp`]).
pub fn get(player_id: i32) -> i32 {
    if !writable(player_id) {
        return 0;
    }
    ctx::held_count(player_id, KEY)
}

/// The declared cap (0 = none declared).
pub fn max(player_id: i32) -> i32 {
    if !writable(player_id) {
        return 0;
    }
    ctx::held_max(player_id, KEY)
}

/// Total pots the seat can spend: the pool plus any live temp pots
/// (MARKERS.md §10(2) spend order).
pub fn total(player_id: i32) -> i32 {
    // One `writable` for both reads: it is a pure lookup, and each half used to
    // resolve the owner instance again through `get` / `temp::get`.
    if !writable(player_id) {
        return 0;
    }
    ctx::held_count(player_id, KEY) + ctx::held_count(player_id, TEMP_KEY)
}

// ------------------------------------------------------------- declaration

/// The face's 「（初始N，上限M）」 off its `CardDef` props. Both default to 0
/// when the face declares no [`FIRE_INITIAL`] / [`FIRE_CAP`] props (owns no pots).
fn face_bounds(skill: &str) -> (i32, i32) {
    (
        ctx::card_prop(skill, FIRE_INITIAL),
        ctx::card_prop(skill, FIRE_CAP),
    )
}

/// Write the face's 「（初始N，上限M）」.
///
/// The `Counter.max` write is the **advertisement** (the UI shows 「3/5」 from
/// it); the engine stores it and does not police it. The cap is written
/// **only when the token row does not yet exist**, so a later [`adjust_cap`]
/// (「火罐上限加1」) survives the per-turn re-hook -- the live row *is* the
/// "already declared" latch. Initial is created at `DeckAtGameStart` only
/// (where 「初始N」 belongs).
///
/// For a swap / overlay that must **replace** the previous face's numbers,
/// use [`redeclare`].
pub fn declare(player_id: i32, initial: i32, cap: i32) {
    if !writable(player_id) {
        return;
    }
    // Cap only on first declaration (row absent). A per-turn `TurnStartBefore`
    // re-hook finds the live row and leaves the ceiling alone -- `adjust_cap`'s
    // 「火罐上限加1」 must survive it.
    if !row_live(player_id, KEY) {
        set_row(player_id, KEY, 0, cap.max(0));
    } else {
        // Row already live (an `adjust_cap` ceiling, or a swap remnant): keep
        // its ceiling and value, but re-stamp the owner so it still dies with
        // the persona-skill instance.
        set_row(player_id, KEY, get(player_id), -1);
    }
    if ctx::trigger::kind() == TriggerKind::DeckAtGameStart {
        let live = max(player_id);
        set_row(player_id, KEY, initial.clamp(0, live.max(0)), live);
    }
}

/// Force-write the face's numbers (swap 「替换为…及其初始火罐数」, mutsumi's
/// 「获得其初始火罐」 overlay). Pulls the value under the new cap (I2) and
/// rebinds the row to the persona-skill instance.
pub fn redeclare(player_id: i32, initial: i32, cap: i32) -> i32 {
    let cap = cap.max(0);
    let want = pull_under_cap(initial, cap);
    // On a swap the face's 初始 is the new pool; on an overlay it is the
    // borrowed face's 初始. Either way the written value is the declaration.
    set_row(player_id, KEY, want, cap);
    want
}

/// Declare this seat's own character-skill numbers from its `CardDef` props
/// (`ctx::card_prop`). No-op when the face prints no fire pots.
pub fn declare_own(player_id: i32) -> bool {
    let Some(skill) = ctx::persona_skill(player_id) else {
        return false;
    };
    declare_from(player_id, &skill)
}

/// Declare from a named face's `CardDef` props (swap / overlay).
/// Returns whether the face declares any fire pots.
pub fn declare_from(player_id: i32, skill: &str) -> bool {
    let (initial, cap) = face_bounds(skill);
    if cap <= 0 && initial <= 0 {
        return false;
    }
    declare(player_id, initial, cap);
    true
}

/// Force-write a named face's `CardDef` props (swap 「替换为…及其初始火罐数」).
pub fn redeclare_from(player_id: i32, skill: &str) -> i32 {
    let (initial, cap) = face_bounds(skill);
    redeclare(player_id, initial, cap)
}

/// Overlay a borrowed face's numbers (mutsumi 「获得其初始火罐」): force-write
/// the borrowed 初始/上限. On 状态2 exit call [`end_overlay`].
pub fn overlay(player_id: i32, skill: &str) -> i32 {
    // No fire on the borrowed face: the overlay is an empty pool.
    redeclare_from(player_id, skill)
}

/// End an overlay and re-declare the seat's own face (MARKERS.md §7: her face
/// text is the ground fact). A face that prints no fire pots gets cap 0.
pub fn end_overlay(player_id: i32) -> i32 {
    match ctx::persona_skill(player_id) {
        Some(skill) => redeclare_from(player_id, &skill),
        None => redeclare(player_id, 0, 0),
    }
}

// ------------------------------------------------------------- kernel verbs

/// Gain `n` pots, at most up to the cap. Logs the gain. Returns how many
/// landed (actuals -- `Sumimi:一人两个甜甜圈` converts the rest to 500资金).
///
/// 「在任意时刻，您持有的火罐数量不能超过持有上限」 -- this kernel does the
/// arithmetic (`gain_clamped`); the engine stores the advertised cap but does
/// **not** police it. Opens `markerGain` before the pots move (host verb,
/// unchanged window). The window payload is the **actual** `want` (what will
/// land); a cancelled window moves nothing.
pub fn gain(player_id: i32, n: i32, reason: &Msg) -> Result<i32, Prompt> {
    if n <= 0 {
        return Ok(0);
    }
    if !writable(player_id) {
        return Ok(0);
    }
    // I2: clamp here, not in the engine. `max == 0` (no declaration) refuses
    // (an undeclared resource cannot be gained).
    let have = get(player_id);
    let cap = max(player_id);
    let want = gain_clamped(have, cap, n);
    if want <= 0 {
        // Refuse before the write (and before the window): nothing would
        // move. Narrate -- 「不能超过持有上限」.
        ctx::log(
            player_id,
            &Msg::new("log.gain_charge_capped")
                .player_id("who", player_id)
                .msg("reason", reason)
                .i("charge", have as i64)
                .i("max", cap as i64),
        );
        return Ok(0);
    }
    // Ensure the row is bound to the persona-skill instance before the dumb
    // add (a fresh row would otherwise stamp the guest's uid).
    if !row_live(player_id, KEY) {
        set_row(player_id, KEY, 0, cap);
    }
    // Window payload is the actual `want` (the amount that will land);
    // a cancelled window writes nothing. The host verb is a dumb add and
    // logs `log.gain_charge` with the actual.
    ctx::gain_marker(player_id, KEY, want, reason)
}

/// Spend `n` pots. `ChargePaying` runs first over the **whole** cost -- one
/// crystal replaces 「以代替此次技能的火罐消耗」, temp pots included -- then the
/// temp and pool pots move, each `markerSpend` opening **before** its write; a
/// cancelled `ChargePaying` spends nothing. After a successful spend the engine
/// raises `markerSpent` for each counter that moved.
///
/// Spend draws [`temp`] pots first (§10(2): it is the over-cap allowance),
/// then the pool. Returns whether the full cost was paid; a cancelled temp
/// `markerSpend` leaves the temp pots and falls back to the pool for the whole
/// cost, which then refuses if the pool cannot cover it.
///
/// The `ChargePaying` window opens even when the pots can cover nothing (the
/// substitution path) and for a fully-temp cost, which never reaches the pool
/// verb. A pre-check on the pool would skip the window and break
/// 「以代替此次技能的火罐消耗」.
pub fn spend(player_id: i32, n: i32, reason: &Msg) -> Result<bool, Prompt> {
    spend_from(
        player_id,
        n,
        reason,
        card_sdk::abi::ChargeSource::Other,
        SpendKind::Active,
    )
}

/// [`spend`] for a **skill cost**: the same pots and window, with
/// `ChargeSource::Skill` on the raise so the `ChargePaying` hook reads
/// `charge_is_skill` (I12). The skill bodies use this verb; a card's own
/// counter cost keeps [`spend`].
pub fn spend_skill(player_id: i32, n: i32, reason: &Msg) -> Result<bool, Prompt> {
    spend_from(
        player_id,
        n,
        reason,
        card_sdk::abi::ChargeSource::Skill,
        SpendKind::Active,
    )
}

/// A **passive** spend: a use of the seat's own pots that is not its choice
/// but another effect's (「被冲榜类效果被动消耗」). Same pots and windows as
/// [`spend`], but a temp pot taken this way pays its provider nothing --
/// lisa's 「使用你提供的临时火罐需要支付你600资金（被冲榜类效果被动消耗无需
/// 支付）」. The 冲榜 event is the standing caller.
pub fn spend_passive(player_id: i32, n: i32, reason: &Msg) -> Result<bool, Prompt> {
    spend_from(
        player_id,
        n,
        reason,
        card_sdk::abi::ChargeSource::Other,
        SpendKind::Passive,
    )
}

/// Who chose the spend. 「使用」 (active) is the player spending a pot;
/// 「被动消耗」 (passive) is an effect taking it. Only the temp-pot 600
/// (lisa （2）) distinguishes the two.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SpendKind {
    Active,
    Passive,
}

fn spend_from(
    player_id: i32,
    n: i32,
    reason: &Msg,
    source: card_sdk::abi::ChargeSource,
    kind: SpendKind,
) -> Result<bool, Prompt> {
    if n <= 0 {
        return Ok(true);
    }
    if !writable(player_id) {
        return Ok(false);
    }
    // 规则书: 「以代替此次技能的火罐消耗」 -- the swap covers the whole cost,
    // temp pots included, so the window opens before *any* pot moves.
    if !ctx::raise_from(player_id, crate::kind::ChargePaying, n, source)? {
        return Ok(true);
    }
    let from_temp = temp::get(player_id).min(n);
    let from_pool = n - from_temp;
    // Capture this before spending: exhausting a stamped batch clears its stamp.
    // Stamped batches leave before providerless pots, earliest expiry first.
    let provider = temp::provider_of(player_id);
    let from_provided = temp::provided(player_id).min(from_temp);
    // Temp first: the over-cap allowance is spent before the declared pool.
    // A cancelled temp `markerSpend` leaves the temp pots, so the pool must
    // then cover the whole cost.
    if from_temp > 0 && !temp::spend(player_id, from_temp, reason)? {
        return spend_pool(player_id, n, reason);
    }
    // lisa （2）: 「其他玩家使用自己提供的临时火罐时，需支付自己600资金；
    // 被冲榜类效果被动消耗时无需支付」 -- only active use pays, and only for
    // the stamped pots that actually left.
    if from_temp > 0 && kind == SpendKind::Active {
        temp::pay_provider(player_id, provider, from_provided)?;
    }
    if from_pool > 0 {
        return spend_pool(player_id, from_pool, reason);
    }
    Ok(true)
}

/// Pool-only spend (never temp): `markerSpend`, then the write. The caller has
/// already opened the `ChargePaying` window for the whole cost.
fn spend_pool(player_id: i32, n: i32, reason: &Msg) -> Result<bool, Prompt> {
    if n <= 0 {
        return Ok(true);
    }
    Ok(ctx::spend_marker(player_id, KEY, n, reason)? != 0)
}

/// Move the cap by `n`; pulls the value down under the new ceiling (I2
/// 「在任意时刻」). Returns the new cap.
///
/// Allowed even when the seat has no fire skill (「此卡拥有者火罐上限加1」
/// creates the ceiling over a baseline of 0); [`gain`] still refuses until
/// there is a live pool.
///
/// One `set_row` does both jobs -- it binds the row to the persona-skill
/// instance and advertises the ceiling. Going through `add_marker_max` instead
/// would create an **unowned** row (it preserves an existing owner and stamps
/// `-1` on a fresh one), which `destroy_instance_units` then never drops.
pub fn adjust_cap(player_id: i32, n: i32) -> i32 {
    let cap = max(player_id).saturating_add(n).max(0);
    let want = pull_under_cap(get(player_id), cap);
    set_row(player_id, KEY, want, cap);
    cap
}

/// Backwards-compatible alias of [`adjust_cap`] (the old `add_max` name).
pub fn add_max(player_id: i32, n: i32) -> i32 {
    adjust_cap(player_id, n)
}

// ------------------------------------------------------------- regime protocol

/// Named regime guests (MARKERS.md §4.3) over the **owner's** pool -- never a
/// raw write. `skill:Ave Mujica:假面之下的真实` is the standing user:
/// 「进入状态2时将火罐补充至上限且每回合结束时失去1火罐…退出状态2时，失去所有
/// 剩余火罐」.
pub mod regime {
    use super::*;
    use card_sdk::Msg;

    /// Live pots in the regime's pool (the declared counter).
    pub fn count(player_id: i32) -> i32 {
        get(player_id)
    }

    /// 「将火罐补充至上限」 -- fill the pool to the declared cap. Returns how
    /// many landed.
    pub fn fill_to_cap(player_id: i32, reason: &Msg) -> Result<i32, Prompt> {
        let room = (max(player_id) - get(player_id)).max(0);
        gain(player_id, room, reason)
    }

    /// 「每回合结束时失去1火罐」 -- drain `n` from the pool (not temp).
    /// Returns how many actually left. Opens the same `ChargePaying` window as
    /// [`super::spend`]; a substituted loss leaves the pool alone.
    pub fn drain(player_id: i32, n: i32, reason: &Msg) -> Result<i32, Prompt> {
        let have = get(player_id);
        let take = n.clamp(0, have);
        if take <= 0 {
            return Ok(0);
        }
        if !ctx::raise(player_id, crate::kind::ChargePaying, take)? {
            return Ok(0);
        }
        if !spend_pool(player_id, take, reason)? {
            return Ok(0);
        }
        Ok(take)
    }

    /// 「退出状态2时，失去所有剩余火罐」 -- burn the pool (not temp) down to 0.
    /// Returns how many left.
    pub fn burn_all(player_id: i32, reason: &Msg) -> Result<i32, Prompt> {
        let have = get(player_id);
        drain(player_id, have, reason)
    }
}

// ------------------------------------------------------------- temp pots

/// lisa's 「可超过上限的临时火罐」 -- a second declared counter of the same
/// instance (MARKERS.md §7). Kernel-managed, not a free key.
///
/// lisa （2）: 「自己提供的每个临时火罐，在提供后自己的第二次回合开始前失去。
/// 其他玩家使用自己提供的临时火罐时，需支付自己600资金；被“冲榜”类效果被动
/// 消耗时无需支付」. The kernel keeps the **provenance** with the counter: who
/// provided each live batch and how many of the provider's own turn starts it
/// has left. [`super::spend_from`] charges the provider (active spends only),
/// and [`expire_owned_by`] ages each batch from the provider's `TurnStartBefore`.
///
/// Only lisa provides stamped pots, so a holder has one provider and at most
/// two live batches: the earlier grant has one start left when the intervening
/// grant is made with two. Providerless pots are the uncounted remainder of
/// [`TEMP_KEY`]. Stamped batches are spent first, earliest expiry first; this
/// keeps a partial spend from changing the later batch's expiry.
pub mod temp {
    use super::*;
    use crate::ctx::state;
    use card_sdk::Msg;

    /// Who provided the stamped batches, stored as `provider + 1` (0 = none).
    const PROVIDER: &str = "fire.tempProvider";
    /// Provider turn starts remaining for the earlier batch.
    const EXPIRY: &str = "fire.tempExpiry";
    /// Pots in the earlier batch. Zero with a provider and no later batch is
    /// also the pre-count save representation: all held pots belonged to it.
    const COUNT: &str = "fire.tempCount";
    /// Provider turn starts remaining for the later, independently granted batch.
    const NEXT_EXPIRY: &str = "fire.tempExpiryNext";
    /// Pots in the later batch.
    const NEXT_COUNT: &str = "fire.tempCountNext";
    /// 「使用你提供的临时火罐需要支付你600资金」 -- per pot.
    pub const COST: i32 = 600;

    /// 「在提供后自己的第二次回合开始前失去」.
    const TURNS: i32 = 2;

    fn clear_stamps(player_id: i32) {
        state::set(player_id, PROVIDER, 0);
        state::set(player_id, EXPIRY, 0);
        state::set(player_id, COUNT, 0);
        state::set(player_id, NEXT_EXPIRY, 0);
        state::set(player_id, NEXT_COUNT, 0);
    }

    fn first_count(player_id: i32) -> i32 {
        let count = state::get(player_id, COUNT);
        if count == 0
            && provider_of(player_id) >= 0
            && state::get(player_id, EXPIRY) > 0
            && state::get(player_id, NEXT_COUNT) == 0
        {
            get(player_id)
        } else {
            count
        }
    }

    /// Compact the two batches and materialize the legacy one-stamp count.
    /// Legacy expiries were the next provider start, hence one start left.
    fn normalize(player_id: i32) {
        if provider_of(player_id) < 0 || get(player_id) == 0 {
            clear_stamps(player_id);
            return;
        }
        let legacy = state::get(player_id, COUNT) == 0
            && state::get(player_id, EXPIRY) > 0
            && state::get(player_id, NEXT_COUNT) == 0;
        let mut first = first_count(player_id);
        let mut first_expiry = state::get(player_id, EXPIRY);
        let mut second = state::get(player_id, NEXT_COUNT);
        let mut second_expiry = state::get(player_id, NEXT_EXPIRY);
        if legacy {
            first_expiry = 1;
        }
        if first == 0 {
            first = second;
            first_expiry = second_expiry;
            second = 0;
            second_expiry = 0;
        }
        if first == 0 {
            clear_stamps(player_id);
            return;
        }
        state::set(player_id, COUNT, first);
        state::set(player_id, EXPIRY, first_expiry);
        state::set(player_id, NEXT_COUNT, second);
        state::set(player_id, NEXT_EXPIRY, second_expiry);
    }

    /// Temp pots held.
    pub fn get(player_id: i32) -> i32 {
        if !writable(player_id) {
            return 0;
        }
        ctx::held_count(player_id, TEMP_KEY)
    }

    /// The temp ceiling. lisa's face allows exceeding the pool cap, so this
    /// is unbounded by default; the kernel still owns the key.
    pub fn max(player_id: i32) -> i32 {
        if !writable(player_id) {
            return 0;
        }
        ctx::held_max(player_id, TEMP_KEY)
    }

    /// Grant `n` temp pots (「获得一个可超过上限的临时火罐」). These are the
    /// over-cap allowance: they do **not** count against the pool cap (I2 is
    /// about the declared pool). Returns how many landed under the temp
    /// ceiling. A providerless grant has no expiry and charges nobody on use.
    pub fn grant(player_id: i32, n: i32) -> i32 {
        if n <= 0 || !writable(player_id) {
            return 0;
        }
        // First grant arms the over-cap allowance (unbounded by the pool cap).
        if !row_live(player_id, TEMP_KEY) {
            set_row(player_id, TEMP_KEY, 0, i32::MAX);
        }
        // The temp ceiling is its own bound (default i32::MAX); the pool cap
        // does not apply -- 「可超过上限」 is the whole point.
        let room = (max(player_id) - get(player_id)).max(0);
        let got = n.min(room);
        if got > 0 {
            // `-1` = leave the stored temp ceiling alone (its own bound).
            set_row(player_id, TEMP_KEY, get(player_id) + got, -1);
        }
        got
    }

    /// Who provided the stamped batches (`-1` = none / providerless).
    pub fn provider_of(player_id: i32) -> i32 {
        state::get(player_id, PROVIDER) - 1
    }

    /// Stamped pots held; the rest are providerless and never incur the 600.
    pub fn provided(player_id: i32) -> i32 {
        if provider_of(player_id) < 0 {
            return 0;
        }
        (first_count(player_id) + state::get(player_id, NEXT_COUNT))
            .min(get(player_id))
            .max(0)
    }

    /// [`grant`] with provenance: `provider_id` provided the pots, so their
    /// active use pays it (lisa （2）) and they expire at that provider's second
    /// own `TurnStartBefore` after the grant. Grants with the same expiry
    /// coalesce; a later grant gets its own slot rather than extending the first.
    pub fn grant_from(provider_id: i32, player_id: i32, n: i32) -> i32 {
        normalize(player_id);
        let got = grant(player_id, n);
        if got == 0 {
            return 0;
        }
        state::set(player_id, PROVIDER, provider_id + 1);
        let first = state::get(player_id, COUNT);
        let second = state::get(player_id, NEXT_COUNT);
        if first == 0 {
            state::set(player_id, COUNT, got);
            state::set(player_id, EXPIRY, TURNS);
        } else if state::get(player_id, EXPIRY) == TURNS {
            state::set(player_id, COUNT, first + got);
        } else if second == 0 {
            state::set(player_id, NEXT_COUNT, got);
            state::set(player_id, NEXT_EXPIRY, TURNS);
        } else {
            debug_assert_eq!(state::get(player_id, NEXT_EXPIRY), TURNS);
            state::set(player_id, NEXT_COUNT, second + got);
        }
        got
    }

    /// 「其他玩家使用自己提供的临时火罐时，需支付自己600资金」 -- the holder
    /// pays the provider `COST` per stamped pot taken. The caller captures the
    /// provider and stamped-pot amount before the spend clears exhausted stamps.
    /// Passive spends and self-use are free; providerless pots charge nobody.
    pub fn pay_provider(player_id: i32, provider: i32, pots: i32) -> Result<(), Prompt> {
        if pots <= 0 || provider < 0 || provider == player_id {
            return Ok(());
        }
        ctx::transfer(
            player_id,
            provider,
            COST * pots,
            &Msg::new("log.fire_temp_pay")
                .player_id("who", player_id)
                .player_id("to", provider)
                .i("n", (COST * pots) as i64),
        )?;
        Ok(())
    }

    /// Age every batch owned by `provider_id`; a batch with two starts left is
    /// kept by the first one and dropped by the second. Expiry loses pots rather
    /// than spending them: no `markerSpend`, no 600. Returns how many holders
    /// had at least one batch expire.
    pub fn expire_owned_by(provider_id: i32) -> i32 {
        // TurnStartBefore is global to the skill hook: only the provider's own
        // turn starts age a grant, not the recipient's turns.
        if ctx::turn_player() != provider_id {
            return 0;
        }
        let mut cleared = 0;
        for p in 0..ctx::player_count() {
            if provider_of(p) != provider_id {
                continue;
            }
            normalize(p);
            let had = get(p);
            let mut expired = 0;
            for (count_key, expiry_key) in [(COUNT, EXPIRY), (NEXT_COUNT, NEXT_EXPIRY)] {
                let count = state::get(p, count_key);
                if count <= 0 {
                    continue;
                }
                let expiry = state::get(p, expiry_key) - 1;
                if expiry == 0 {
                    expired += count;
                    state::set(p, count_key, 0);
                    state::set(p, expiry_key, 0);
                } else {
                    state::set(p, expiry_key, expiry);
                }
            }
            if expired > 0 {
                set_row(p, TEMP_KEY, (had - expired).max(0), -1);
                ctx::log(
                    p,
                    &Msg::new("log.fire_temp_expired")
                        .player_id("who", p)
                        .player_id("by", provider_id),
                );
                cleared += 1;
            }
            normalize(p);
        }
        cleared
    }

    /// Spend `n` temp pots. Returns whether the full amount left. Stamped
    /// batches are consumed before providerless pots, earliest expiry first.
    /// A temp pot is a 火罐, so the spend also raises `markerSpent` (name
    /// [`TEMP_KEY`]) like the pool does -- 「每当你消耗火罐时」 sees it.
    pub fn spend(player_id: i32, n: i32, reason: &Msg) -> Result<bool, Prompt> {
        if n <= 0 {
            return Ok(true);
        }
        if !writable(player_id) {
            return Ok(false);
        }
        normalize(player_id);
        if ctx::spend_marker(player_id, TEMP_KEY, n, reason)? == 0 {
            return Ok(false);
        }
        let mut left = n;
        for (count_key, expiry_key) in [(COUNT, EXPIRY), (NEXT_COUNT, NEXT_EXPIRY)] {
            let count = state::get(player_id, count_key);
            let used = count.min(left);
            let remaining = count - used;
            state::set(player_id, count_key, remaining);
            if remaining == 0 {
                // A real zero must not look like the legacy missing-count row
                // when only providerless pots remain.
                state::set(player_id, expiry_key, 0);
            }
            left -= used;
        }
        normalize(player_id);
        Ok(true)
    }
}
