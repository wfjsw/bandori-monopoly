//! `skill:花园多惠:花园警察，出警！`
//!
//! 规则书（skill sheet, 花园多惠）:
//! > [资源]：
//! > （1）[火罐]：初始2，上限4。
//! > [自动]：
//! > （1）每次自己领取[CiRCLE奖励]时：[投掷]3d20。如果结果对应的格子不是“星空齿科”，则在该格子放置1个[多惠标记]。自己[经过]有[多惠标记]的格子时，移除该格子上的所有[多惠标记]，并获得X个[火罐]；X为此次移除的格子状态[多惠标记]数量。
//! > [主动]：
//! > （1）其他玩家发动角色或乐队技能的[主动]效果，或使用手牌的[手]效果时：可使用4个[火罐]，依次进行以下操作：
//! > 1. 抵消该效果。
//! > 2. 自己[获得]500资金。
//! > 3. 被抵消效果的玩家[获得]2000资金。
//!
//! [自动]（1）'s 「[多惠标记]」 is a tile mark, which is what `place_mark_new` /
//! `bump_mark` carry; 「[移除]该格子上的所有[多惠标记]并获得等量的[火罐]」 is a
//! count-and-clear on the pass.
//!
//! [主动]（1） 「将其抵消」 is a [反击]: the effect is named and then voided, which is
//! `trigger::set_cancelled`. 「使用角色/团技能的[主]效果或使用手牌的[手]效果」
//! is the `card` chain for a hand play and `cardUsed` for a field-card press;
//! the guard narrows both to the named effect classes ([手] tag / skill card).

use bandori_std::ctx::{self, trigger};
use bandori_std::kind::Actions;
use card_sdk::abi::{prop, roll_source, ChainKind, MarkFilter, RollPurpose, TriggerKind};
use card_sdk::{key, Action, CardDef, Msg, On};

/// The mark kind 「[多惠标记]」 (engine key 「多惠兔子」).
const RABBIT: &str = "多惠兔子";

pub const TAE: CardDef = CardDef::new(
    "skill:花园多惠:花园警察，出警！",
    &[
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        On::Action(Actions::PassRewardAffected(
            "card.placed && (actor == owner)",
            None,
            on_circle,
        )),
        // 「当你经过有[多惠标记]的格子时」 -- a tile with rabbits is the hook's
        // applicability (residual guard; `condition::MINE` already states the actor).
        On::Action(Action::Pass(
            "card.placed && (actor == owner)",
            Some(on_pass_has_rabbits),
            on_pass,
        )),
        // [主动]（1） 「在其他玩家使用角色/团技能的[主]效果或使用手牌的[手]效果时你可以使用4个
        // [火罐]将其抵消」 -- a [反击] from the bound skill (always in play), so it
        // must be offered from the field (`COUNTERACT_FROM_FIELD`, the same shape
        // as 冰川纱夜[主动]（1）'s move-length counteraction).
        On::Counteract(
            &[
                ChainKind::Card,
                card_sdk::abi::ActionKind::CardUsed.as_trigger(),
            ],
            "",
            Some(can_negate),
            negate,
        ),
    ],
)
.rule()
// 「（初始2，上限4）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 2),
    (bandori_std::fire::FIRE_CAP, 4),
    (prop::COUNTERACT_FROM_FIELD, 1),
    // One cancel per activation: the skill stays in play, so without a
    // group reservation the ring would re-offer it after the declaration
    // (the seat keeps the floor until it passes).
    (prop::COUNTERACT_GROUP, 1),
]);

/// 「初始2，上限4」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「每次你领取[CiRCLE奖励]时投掷3d20，如果结果对应的格子不是"星空齿科"
/// 则在结果对应的格子放置一个[多惠标记]」.
fn on_circle(player_id: i32) -> card_sdk::Asked {
    let n = ctx::roll(player_id, 3, 20, RollPurpose::Effect, roll_source::SKILL)?;
    let total = ctx::tile_count();
    if total <= 0 {
        return Ok(());
    }
    let t = (n - 1).rem_euclid(total);
    if t == ctx::tile_named("星空齿科") {
        return Ok(());
    }
    // One rabbit per placement, each its own row (tests pin row identity).
    ctx::place_mark(
        t,
        RABBIT,
        "",
        player_id,
        ctx::self_uid(),
        1,
        &Msg::new(key!("tae_note")),
        card_sdk::abi::Stack::Fresh,
    );
    ctx::log(
        player_id,
        &Msg::new(key!("tae_placed"))
            .tile("tile", t)
            .i("n", n as i64),
    );
    Ok(())
}

/// 「经过有[多惠标记]的格子」 -- the applicability of the `Pass` hook.
fn on_pass_has_rabbits(_player_id: i32) -> bool {
    ctx::count_marks(ctx::trigger::tile(), &MarkFilter::any().kind(RABBIT)) > 0
}

/// [自动]（1）「当你经过有[多惠标记]的格子时[移除]该格子上的所有[多惠标记]并获得
/// 等量的[火罐]」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    let n = ctx::count_marks(t, &MarkFilter::any().kind(RABBIT));
    ctx::remove_marks(t, &MarkFilter::any().kind(RABBIT));
    bandori_std::fire::gain(player_id, n, &Msg::new(key!("tae_gain")))?;
    Ok(())
}

/// [主动]（1） 「你可以使用4个[火罐]将其抵消」 -- only against someone else's activation.
///
/// The clause names 「角色/团技能的[主]效果」 and 「手牌的[手]效果」, not every
/// activation: a field-card press (`cardUsed`) counts only when the pressed
/// card is a skill card -- a skill's press *is* its [主] effect -- and a hand
/// play (`card`) only when the played card carries the [手] tag, so a [反击] /
/// [特] card played from hand is not one. The tag read is
/// `trigger::card_tags`.
fn can_negate(player_id: i32) -> bool {
    if !ctx::is_placed()
        || trigger::player_id() == player_id
        || bandori_std::fire::get(player_id) < 4
    {
        return false;
    }
    match trigger::kind() {
        TriggerKind::Card => trigger::card_tags().iter().any(|t| t.as_str() == "手"),
        TriggerKind::CardUsed => trigger::cards()
            .iter()
            .any(|c| c.as_str().starts_with("skill:")),
        _ => false,
    }
}

/// [主动]（1）「将其抵消，然后你获得500资金且被抵消的玩家获得2000资金」.
///
/// The [反击] window's play-vs-skip *is* the 「你可以使用」 choice; declaring
/// the counteraction spends the 4 [火罐] and voids the effect. No extra confirm.
fn negate(player_id: i32) -> card_sdk::Asked {
    if !bandori_std::fire::spend_skill(player_id, 4, &Msg::new(key!("tae_spend")))? {
        return Ok(());
    }
    trigger::set_cancelled();
    let src = trigger::player_id();
    ctx::gain(player_id, 500, &Msg::new(key!("tae_gain_self")))?;
    if src >= 0 && !ctx::player_out(src) {
        ctx::gain(src, 2000, &Msg::new(key!("tae_gain_other")))?;
    }
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn declare_cap_kani(player_id: i32) -> card_sdk::Asked {
    declare_cap(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_circle_kani(player_id: i32) -> card_sdk::Asked {
    on_circle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn negate_kani(player_id: i32) -> card_sdk::Asked {
    negate(player_id)
}
