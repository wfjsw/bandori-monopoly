//! route marker that walks 流星堂 -> 大阪中之岛公园 as its user passes it, then
//!
//! 规则书（docs/rulebook/cards.json, id `PPP:Tomorrow's Door`）:
//! > Tomorrow's Door：
//!
//! > （1）此卡指定的序列（从前往后）为“流星堂”，“花咲川女子学院”，“Space”，“Live House Galaxy”，“武道馆”，“RiNG 1”，“RiNG 2”，“RiNG 3”，“RiNG 4”，“大阪中之岛公园”。
//!
//! > （2）将此卡放置在“流星堂”上，[使用者]每次[经过]此卡所在的格子时把此卡放置到此卡
//! > （1）效果的序列中的下一个，若此卡已位于“大阪中之岛公园”，则将此卡放置在此卡使用者的游玩区域。
//!
//! > （3）此卡在自身游玩区域时[拥有者]以外的玩家在[拥有者]拥有的格子或梦开始的地方[结算]时额外[支付][拥有者]“星之鼓动山丘”上的房屋数量×100的资金。
//!
//! taxes settles from the owner's field.

use bandori_std::ctx::{self, trigger};
use card_sdk::{it, CardText};
use card_sdk::{key, Action, CardDef, Filter, Msg, On, PayAddValue};

pub const TOMORROWS_DOOR: CardDef = CardDef::new(
    "PPP:Tomorrow's Door",
    &[
        On::Play("", None, play),
        // A hop per step: silent bookkeeping, the card's own position is the
        // trace (`docs/CARDS.md` "Per-step hooks").
        On::Action(Action::PassTile("card.placed && actor == owner", Some(pass_tile_guard), pass_tile))
            .silent(),
        // 规则书: 「[拥有者]以外的玩家在[拥有者]拥有的格子或梦开始的地方[结算]时额外
        // 支付[拥有者]星之鼓动山丘上房子数量×100的资金」 -- the surcharge joins the
        // rent payment at `paySplitAdd` (before `paySplitMul`), so a 「支付减半」
        // scaler sees the shaped total.
        // 「在[拥有者]拥有的格子或梦开始的地方[结算]时」 is checked by the
        // guard against owns_tile, including every co-owner, and the actual
        // payee for each leg. A rent-shaped 收费 outside a settle does not collect it.
        On::Filter(Filter::PaySplitAdd("card.placed && actor != owner && (settle.owner >= 0 || settle.tile == tile_named('梦开始的地方'))", Some(pay_add_guard), pay_add)),
        // （3）「…[结算]时额外支付」 -- the settle's effect list entry for the
        // shapes no rent payment carries (梦开始的地方, a mortgaged owner tile,
        // a replaced body). A committed rent payment is `settle_paid`, which
        // makes the two halves mutually exclusive.
        On::Action(Action::SettleAfter(
            "card.placed && actor != owner && tile.id >= 0",
            Some(tax_due_guard),
            settle_after,
        )),
    ],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"Tomorrow's Door"#)
        .raw_name(r#"Tomorrow's Door"#)
        .tags(&[])
        .text(CardText::items(&[it(r#"此卡指定的序列（从前往后）为“流星堂”，“花咲川女子学院”，“Space”，“Live House Galaxy”，“武道馆”，“RiNG 1”，“RiNG 2”，“RiNG 3”，“RiNG 4”，“大阪中之岛公园”。"#), it("将此卡放置在“流星堂”上，[使用者]每次[经过]此卡所在的格子时把此卡放置到此卡\n（1）效果的序列中的下一个，若此卡已位于“大阪中之岛公园”，则将此卡放置在此卡使用者的游玩区域。"), it(r#"此卡在自身游玩区域时[拥有者]以外的玩家在[拥有者]拥有的格子或梦开始的地方[结算]时额外[支付][拥有者]“星之鼓动山丘”上的房屋数量×100的资金。"#)]))
        // sheet cell B6
        .fields(&[("group", r#"Poppin' Party"#), ("owner", "")]));

const ROUTE: [&str; 10] = [
    "流星堂",
    "花咲川女子学院",
    "Space",
    "Live House Galaxy",
    "武道馆",
    "RiNG 1",
    "RiNG 2",
    "RiNG 3",
    "RiNG 4",
    "大阪中之岛公园",
];

/// While the cursor is below `ROUTE.len()` the card is still travelling and the
/// tax is dormant.
const PROP_STEP: &str = "tomorrows_door_step";

fn play(player_id: i32) -> card_sdk::Asked {
    // The card stays in play.
    ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Play);
    // 规则书（2）: 「将此卡放置在“流星堂”上」 -- bound to `ROUTE[0]`; the route
    // cursor is the per-card `Mem["step"]` (an instance prop, so copies do not
    // share it).
    ctx::place_card_on(
        player_id,
        ctx::tile_named(ROUTE[0]),
        "PPP:Tomorrow's Door",
        &Msg::new(key!("tomorrows_door_note")),
    );
    // After `place_card_on`, so the run is bound to the freshly placed copy.
    ctx::set_prop(PROP_STEP, 0);
    ctx::log(
        player_id,
        &Msg::new(key!("tomorrows_door_placed")).player_id("who", player_id),
    );
    Ok(())
}

/// 规则书（2）: 「此卡使用者每次[经过]此卡所在的格子时把此卡放置到此卡（1）效果的序列中
/// 的下一个，如果已经所在为“大阪中之岛公园”则将此卡放置在此卡使用者的游玩区域」 -- the
/// hop runs on the user's own pass over wherever the card currently sits.
/// Pure guard for [`pass_tile`] -- the activation gate. `false`
/// means the card is not activated at all. Also the route cursor and the
/// "am I on the tile being passed" checks -- applicability, not effect (a
/// hook body that ran and returned still flashes).
fn pass_tile_guard(_player_id: i32) -> bool {
    // `card.placed && actor == owner` is the condition. The route cursor and
    // "am I on the tile being passed" are residuals (`self_tile`).
    let step = ctx::prop(PROP_STEP);
    if step < 0 || step >= ROUTE.len() as i32 {
        return false;
    }
    let here = ctx::self_tile().unwrap_or(-1);
    here >= 0 && trigger::tile() == here
}

fn pass_tile(_player_id: i32) -> card_sdk::Asked {
    let step = ctx::prop(PROP_STEP);
    let next = step + 1;
    ctx::set_prop(PROP_STEP, next);
    // 「如果已经所在为“大阪中之岛公园”则将此卡放置在此卡使用者的游玩区域」 --
    // the last stop is 大阪中之岛公园; past it the card goes back to the owner
    // (`tile = -1`), which is when the tax's `Action::SettleAfter` entry wakes up.
    // The entry is silent: the card's own position is the trace of the hop.
    if next >= ROUTE.len() as i32 {
        ctx::set_self_tile(-1);
    } else {
        ctx::set_self_tile(ctx::tile_named(ROUTE[next as usize]));
    }
    Ok(())
}

/// (3)'s surcharge, as a flat add on the rent payment (`paySplitAdd` runs before
/// `paySplitMul`, so a 「支付减半」 scaler sees rent + surcharge as one figure).
/// The guard carries the whole applicability: the route must be finished, the
/// payment a rent on the owner's own tile by someone else, and there must be a
/// surcharge to add. `TriggerKind::PaySplitAdd` is the category's job -- not
/// re-checked here (docs/GUARDS.md).
fn pay_add_guard(player_id: i32) -> bool {
    // `settle.owner` is only the primary owner. Use owns_tile so every
    // co-owner is covered, but apply this Door only to the leg paid to it.
    let tile = trigger::settle_tile();
    let owned = ctx::owns_tile(tile, player_id);
    if !owned && tile != ctx::tile_named("梦开始的地方") {
        return false;
    }
    if owned && trigger::target() != player_id {
        return false;
    }
    // Still travelling / player_out / tax_due are residuals.
    if !in_play_area() && ctx::prop(PROP_STEP) < ROUTE.len() as i32 {
        return false;
    }
    if ctx::player_out(trigger::player_id()) {
        return false;
    }
    tax_due() > 0
}

/// Is the card in the owner's play area (the route finished)?
/// `place_raw` / a direct placement sets no route cursor, so the card's own
/// tile is the authority: `None` / `-1` = the play area.
fn in_play_area() -> bool {
    ctx::self_tile().unwrap_or(-1) < 0
}

/// 规则书（3）'s figure: 「星之鼓动山丘上房子数量×100」.
fn tax_due() -> i32 {
    let hill = ctx::tile_named("星之鼓动山丘");
    let houses = if hill >= 0 { ctx::houses_of(hill) } else { 0 };
    houses * 100
}

fn pay_add(player_id: i32, v: PayAddValue) -> PayAddValue {
    // 规则书: 「额外支付[拥有者]星之鼓动山丘上房子数量×100的资金」 -- add the figure
    // into the payment; the shell of the clause is in the registration above.
    let due = tax_due();
    let payer = trigger::player_id();
    ctx::log(
        player_id,
        &Msg::new(key!("tomorrows_door_tax"))
            .player_id("who", player_id)
            .player_id("target", payer)
            .n("money", due as i64),
    );
    PayAddValue {
        value: v.value + due,
        ..v
    }
}

/// The settleAfter guard carries the applicability (route finished, someone
/// else settling on the owner's tile or 梦开始的地方, a surcharge due, no
/// committed rent payment): the body is the transfer.
///
/// `settle_paid` is the whole "did the rent already pay this" question: a
/// committed rent payment carries the surcharge through `pay_add`, while a
/// dream tile, a mortgaged owner tile, a replaced body and a cancelled rent
/// are all not `paid` and charge here.
fn tax_due_guard(player_id: i32) -> bool {
    // `settle.owner` is only the primary owner; every co-owner gets this
    // settle-after half when the rent leg was not already committed.
    let tile = trigger::tile();
    if !ctx::owns_tile(tile, player_id) && tile != ctx::tile_named("梦开始的地方") {
        return false;
    }
    // player_out / tax_due / still-travelling are residuals.
    if !in_play_area() && ctx::prop(PROP_STEP) < ROUTE.len() as i32 {
        return false;
    }
    if ctx::player_out(trigger::player_id()) {
        return false;
    }
    if trigger::settle_paid() {
        return false;
    }
    tax_due() > 0
}

fn settle_after(player_id: i32) -> card_sdk::Asked {
    let due = tax_due();
    let payer = trigger::player_id();
    // The transfer's reason names the payment; the clause gets its own line so
    // the surcharge is observable without unpacking the pay event (the rent
    // half logs the same key from `pay_add`).
    ctx::log(
        player_id,
        &Msg::new(key!("tomorrows_door_tax"))
            .player_id("who", player_id)
            .player_id("target", payer)
            .n("money", due as i64),
    );
    ctx::transfer(
        payer,
        player_id,
        due,
        &Msg::new(key!("tomorrows_door_tax"))
            .player_id("who", player_id)
            .player_id("target", payer)
            .n("money", due as i64),
    )?;
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    play(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn pass_tile_kani(player_id: i32) -> card_sdk::Asked {
    pass_tile(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn pay_add_kani(player_id: i32, v: card_sdk::PayAddValue) -> card_sdk::PayAddValue {
    pay_add(player_id, v)
}

#[cfg(kani)]
#[inline(always)]
pub fn settle_after_kani(player_id: i32) -> card_sdk::Asked {
    settle_after(player_id)
}
