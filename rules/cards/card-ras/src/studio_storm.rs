//! placed on your Live House; CiRCLE passes charge it, a nearby settle spends it.
//!
//! 规则书（docs/rulebook/cards.json, id `RAS:练习室里的风暴`）:
//! > 练习室里的风暴：
//! > [资源]：此卡的[奇迹水晶]初始0，上限3。
//!
//! > （1）你位于自己拥有的Live House格子上时：可将此卡放置在当前格子上。每次[使用者][经过]CiRCLE时，为此卡放置1个[奇迹水晶]。
//!
//! > （2）[使用者]以外的玩家在距此卡所在格子X格处[结算]时，若X至少为1且不大于此卡的[奇迹水晶]数量：将此卡放入弃卡区，并对那名玩家进行1次收费，金额为此卡所在格子普通[结算]价格的(4-X)/4倍。
//!

use bandori_std::ctx::{self, trigger};
use card_sdk::{it, items, para, sec, CardText};
use card_sdk::{key, Action, CardDef, Msg, On};

pub const STUDIO_STORM: CardDef = CardDef::new(
    "RAS:练习室里的风暴",
    &[
        On::Play("", Some(cant_play), play),
        // 规则书（1）: 「每次[使用者]经过CiRCLE时为此卡放置一个[奇迹水晶]（初始0，上限3）」
        On::Action(Action::PassTile("actor == owner && card.placed && tile_is(tile.id, \"circle\")", None, pass_tile)),
        // （2）「在距此卡所在格子X个格子处[结算]时」 is 行动阶段 15
        // (`SETTLE-STAGES.md` §4 M2) -- an entry in the settle's effect list.
        // The body is a one-shot 「收费」 (sheet 2026-10-06), not a re-settle;
        // `settleBody` is still the raise point for 「[结算]时」.
        On::Action(Action::SettleBody("actor != owner && card.placed", None, settle_body)),
    ],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"练习室里的风暴"#)
        .raw_name(r#"练习室里的风暴"#)
        .tags(&[])
        .text(CardText::of(&[sec(r#""#, &[para(r#"[资源]：此卡的[奇迹水晶]初始0，上限3。"#), items(&[it(r#"你位于自己拥有的Live House格子上时：可将此卡放置在当前格子上。每次[使用者][经过]CiRCLE时，为此卡放置1个[奇迹水晶]。"#), it(r#"[使用者]以外的玩家在距此卡所在格子X格处[结算]时，若X至少为1且不大于此卡的[奇迹水晶]数量：将此卡放入弃卡区，并对那名玩家进行1次收费，金额为此卡所在格子普通[结算]价格的(4-X)/4倍。"#)])])]))
        // sheet cell H8
        .fields(&[("group", r#"RAISE A SUILEN"#), ("owner", "")]));

const ID: &str = "RAS:练习室里的风暴";

/// Is `player_id` standing on a livehouse they own?
fn on_own_lh(player_id: i32) -> bool {
    let t = ctx::tile_at(ctx::player_pos(player_id));
    t >= 0 && ctx::tile_owner(t) == player_id && ctx::is_live_house_for(player_id, t)
}

fn cant_play(player_id: i32) -> Option<Msg> {
    // 规则书（1）: 「当你位于你拥有的livehouse格子上时可将此卡放置在当前格子上」
    if !on_own_lh(player_id) {
        return Some(Msg::new(key!("studio_storm_not_on_lh")));
    }
    None
}

fn play(player_id: i32) -> card_sdk::Asked {
    let t = ctx::tile_at(ctx::player_pos(player_id));
    if !on_own_lh(player_id) {
        return Ok(());
    }
    ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Play);
    ctx::place_card_on(player_id, t, ID, &Msg::new(key!("studio_storm_note")));
    ctx::log(
        player_id,
        &Msg::new(key!("studio_storm_placed"))
            .player_id("who", player_id)
            .tile("tile", t),
    );
    // 规则书（1）: 「初始0」 -- the placement charges no crystal (the PassTile
    // hook adds them, cap 3).
    Ok(())
}

/// The activation gate (`actor == owner && …circle`) is the hook's condition
/// string; this body only runs once it passed.
fn pass_tile(player_id: i32) -> card_sdk::Asked {
    let t = trigger::tile();
    // 规则书（1）: 「为此卡放置一个[奇迹水晶]」 -- cap 3 is the printed 「上限3」.
    ctx::add_crystals(1, 3)?;
    ctx::log(
        player_id,
        &Msg::new(key!("studio_storm_crystal"))
            .player_id("who", player_id)
            .tile("tile", t),
    );
    Ok(())
}

/// 规则书（2）: 「…[结算]时将此卡放入弃牌堆且对那个玩家进行一次…收费」 -- 行动阶段 15 (`SETTLE-STAGES.md` §4 M2),
/// so a body replace skips it.
fn settle_body(player_id: i32) -> card_sdk::Asked {
    if trigger::cancelled() {
        return Ok(());
    }
    let Some(tile) = ctx::self_tile() else {
        return Ok(());
    };
    if tile < 0 {
        return Ok(());
    }
    // The settle's physical slot against the card's own tile's slot.
    let a = trigger::position();
    let a = if a >= 0 {
        a
    } else {
        ctx::player_pos(trigger::player_id())
    };
    // 规则书（2）: 「此效果只有在X至少为1且小等于此卡[奇迹水晶]数量时可发动」
    // 规则书（2）: 「在距此卡所在格子X个格子处[结算]时」 -- [绝对距离] is
    // the index difference, not the undirected ring minimum.
    let x = (a - ctx::position_of_tile(tile)).abs();
    let crystals = ctx::crystals();
    if x < 1 || x > crystals {
        return Ok(());
    }
    // The text order puts the discard before the 收费, so the card is gone first
    // either way.
    ctx::send_to_dest(ctx::Dest::Graveyard, card_sdk::abi::ZoneChangeCause::Effect);
    ctx::log(
        player_id,
        &Msg::new(key!("studio_storm_fired"))
            .player_id("who", trigger::player_id())
            .tile("tile", tile)
            .i("x", x as i64),
    );
    // 规则书（2）: 「对那个玩家进行一次相当于此卡所在格子普通[结算]的(4-X)/4倍
    // 价格的收费」 -- a one-shot 「收费」 to the tile owner, **not** a
    // `settle_tile_at` (a full settle also fires settle hooks / counteractions
    // and offers build/buy, which the printed wording does not ask for).
    // `ctx::charge_rent` computes 「普通[结算]的价格」 the way a settle would
    // (`table_rent` / houses / the dice-rent roll) and scales it at
    // `scale_settle_payment` -- `250 * (4-X)` milli-units is ×(4-X)/4.
    //
    // The mortgaged branch uses the forced-buy figure rather than `charge_rent`.
    // TODO(规则书)（相当于此卡所在格子普通[结算]的(4-X)/4倍价格的收费）:
    //   「普通[结算]的价格」 is open (OPEN-storm-price: base rent vs house-level) --
    //   `charge_rent` uses the tile's house-level / dice rent figure.
    let owner = ctx::tile_owner(tile);
    if owner < 0 {
        return Ok(());
    }
    // A mortgaged tile's ordinary settle is a forced-buy offer, so the
    // corresponding charge is the force-buy figure rather than rent.
    if ctx::mortgaged_of(tile) {
        let force_price =
            2 * (ctx::tile_price(tile) + ctx::houses_of(tile) * ctx::build_cost(tile));
        let amount = force_price * (4 - x) / 4;
        let _ = ctx::PayCommand::new(
            trigger::player_id(),
            owner,
            amount,
            &Msg::new(key!("studio_storm_charge")),
        )
        .kind(card_sdk::abi::PayKind::ForceBuy)
        .fixed()
        .send()?;
    } else {
        let _ = ctx::charge_rent(trigger::player_id(), tile, 250 * (4 - x))?;
    }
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
pub fn settle_body_kani(player_id: i32) -> card_sdk::Asked {
    settle_body(player_id)
}
