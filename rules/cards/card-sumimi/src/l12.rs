//!
//!
//! 规则书（docs/rulebook/cards.json, id `Sumimi:#L12`）:
//! > #L12：
//! > [手]：
//! > 依次进行以下操作：
//! > 1. 从弃卡区或抽卡区选择1张“Sumimi”卡，加入手牌。
//! > 2. 将此卡置于自身场上。
//! > [持续]：
//!
//! > （1）[拥有者]的手牌数量上限减少1。
//!
//! > （2）每当你使用[火罐]时：为此卡添加1个[奇迹水晶]。
//!
//! > （3）此卡拥有6个[奇迹水晶]时：将此卡返回手牌。
//!
//! 规则书（the roster, id `Sumimi:#L12`）:
//! > [手] 从弃牌堆或抽牌堆选择一张“Sumimi”卡加入手牌并将此卡置于自身场上； [持续] （1）[拥有者]手卡上限数量减1。（2）每当你消耗火罐时，为此卡添加一个[奇迹水晶] （3）当此卡上拥有6个[奇迹水晶]时，将此卡返回手牌。
//!
//! from discard/draw, place this card, hand limit -1, crystals on fire spent.

use alloc::vec::Vec;

use bandori_std::ctx::{self, trigger, CardPile};
use bandori_std::kind::Actions;
use card_sdk::abi::prop;
use card_sdk::ctx::NameId;
use card_sdk::{it, items, para, sec, steps, CardText};
use card_sdk::{key, Action, CardDef, Msg, On};

pub const L12: CardDef = CardDef::new(
    "Sumimi:#L12",
    &[
        On::Play("", None, l12),
        // A whole `fire::spend` is one event, even when temp and pool pots
        // each emit their own `markerSpent` row.
        On::Action(Actions::ChargePaying(
            "card.placed && actor == owner",
            None,
            charge_paying,
        )),
        // 规则书[持续]（2）: 「每当你消耗火罐时，为此卡添加一个[奇迹水晶]」
        On::Action(Action::MarkerSpent(
            "card.placed",
            Some(fire_spent_guard),
            fire_spent,
        )),
        // 规则书[持续]（3）: 「当此卡上拥有6个[奇迹水晶]时，将此卡返回手牌。」 -- a
        // state trigger on the counter, so a crystal put here by another card
        // counts as much as this card's own fire spend.
        On::Action(Action::CounterChanged(
            "card.placed && counter_is('crystals') && card.counter('crystals') >= 6",
            Some(back_guard),
            back,
        )),
    ],
)
.meta(
    &card_sdk::meta::CardMeta::new()
        .name(r#""#)
        .raw_name(r#"unnamed"#)
        .tags(&[r#"手"#, r#"持续"#])
        .text(CardText::of(&[
            sec(
                r#"[手]："#,
                &[
                    para(r#"依次进行以下操作："#),
                    steps(&[
                        r#"从弃卡区或抽卡区选择1张“Sumimi”卡，加入手牌。"#,
                        r#"将此卡置于自身场上。"#,
                    ]),
                ],
            ),
            sec(
                r#"[持续]："#,
                &[items(&[
                    it(r#"[拥有者]的手牌数量上限减少1。"#),
                    it(r#"每当你使用[火罐]时：为此卡添加1个[奇迹水晶]。"#),
                    it(r#"此卡拥有6个[奇迹水晶]时：将此卡返回手牌。"#),
                ])],
            ),
        ]))
        .fields(&[("group", r#"Sumimi"#), ("owner", "")]),
) // 规则书[持续]（1）: 「[拥有者]手卡上限数量减1。」 -- the `handLimitDelta`
.props(&[(prop::HAND_LIMIT_DELTA, -1)]);

const ID: &str = "Sumimi:#L12";
const CHARGE: &str = "l12.charge";
const SPENT: &str = "l12.spent";

/// The copy being played is already on the field by now, so another `#L12` in the
/// discard is a legal pick and no self-exclusion is needed.
fn pool(player_id: i32) -> Vec<NameId> {
    let mut out: Vec<NameId> = Vec::new();
    for pile in [CardPile::Graveyard, CardPile::Deck] {
        for id in ctx::cards_in(player_id, pile) {
            if id.as_str().starts_with("Sumimi:") && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn l12(player_id: i32) -> card_sdk::Asked {
    // TODO(规则书)（从弃牌堆或抽牌堆选择一张“Sumimi”卡加入手牌并将此卡置于自身场上）: 书里先选卡加入手牌、再把此卡放场上 --
    // 我们先放置再询问（询问会暂停，结算顺序 因此与所写相反）。
    ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Play);
    ctx::place_card(player_id, ID, &Msg::new(key!("l12_note")));
    ctx::log(
        player_id,
        &Msg::new(key!("l12_placed")).player_id("who", player_id),
    );
    let pool = pool(player_id);
    if pool.is_empty() {
        return Ok(());
    }
    let picks: Vec<&str> = pool.iter().map(|s| s.as_str()).collect();
    let i = ctx::ask_card(
        player_id,
        &Msg::new(key!("l12_title")),
        &Msg::new(key!("l12_search")),
        &picks,
    )?;
    let id = pool[i];
    // `take_card` pulls one copy out of the pile without moving it; `add_to_dest`
    // then files it.
    if !ctx::take_card(player_id, id.as_str(), CardPile::Graveyard) {
        ctx::take_card(player_id, id.as_str(), CardPile::Deck);
        // TODO(规则书)（从弃牌堆或抽牌堆选择一张“Sumimi”卡加入手牌）:
        ctx::shuffle_into_deck(player_id, false, false);
    }
    ctx::add_to_dest(player_id, id.as_str(), ctx::Dest::Hand, false);
    ctx::log(
        player_id,
        &Msg::new(key!("l12_taken"))
            .player_id("who", player_id)
            .card("card", id.as_str()),
    );
    // 规则书[持续]（1）: 「[拥有者]手卡上限数量减1。」 -- the continuous delta declared on the `CardDef`
    // above (`props(&[(prop::HAND_LIMIT_DELTA, -1)])`), stamped at placement, gone
    // with the card. No state write: that would double-count.
    Ok(())
}

/// Guard for [`fire_spent`]: only a fire-pot spend counts (`markerSpent` is every
/// named counter of many) and only this seat's. `false` means the card is not
/// activated at all.
fn charge_paying(_player_id: i32) -> card_sdk::Asked {
    // `ChargePaying` is the whole spend, before its two possible counter rows.
    // The uid is stable across the replay of a torn action.
    ctx::set_prop(CHARGE, trigger::uid() + 1);
    Ok(())
}

fn fire_spent_guard(player_id: i32) -> bool {
    ctx::is_placed()
        && trigger::player_id() == player_id
        && matches!(
            trigger::name().as_str(),
            bandori_std::fire::KEY | bandori_std::fire::TEMP_KEY
        )
        && ctx::prop(CHARGE) != 0
        && ctx::prop(SPENT) != ctx::prop(CHARGE)
}

// TODO(规则书)（每当你消耗火罐时，为此卡添加一个[奇迹水晶]）: 书里的“消耗” -- 现在
// regime 的「每回合结束时失去1火罐 / 退出状态2时失去所有」也走 `spend_pool`，失去
// 同样会加一个晶。
fn fire_spent(player_id: i32) -> card_sdk::Asked {
    // 规则书[持续]（2）: 「每当你消耗火罐时，为此卡添加一个[奇迹水晶]」 -- one
    // crystal per spend, not per pot and not per temp/pool counter row.
    let n = trigger::value().max(0);
    if n == 0 {
        return Ok(());
    }
    ctx::set_prop(SPENT, ctx::prop(CHARGE));
    ctx::add_crystals(1, 0)?;
    ctx::log(
        player_id,
        &Msg::new(key!("l12_fire_spent"))
            .player_id("who", player_id)
            .i("n", 1),
    );
    Ok(())
}

/// 规则书[持续]（3）: 「当此卡上拥有6个[奇迹水晶]时，将此卡返回手牌。」 -- run by
/// the `counterChanged` entry above.
fn back(player_id: i32) -> card_sdk::Asked {
    ctx::set_dest(ctx::Dest::Hand, card_sdk::abi::ZoneChangeCause::Effect);
    ctx::log(
        player_id,
        &Msg::new(key!("l12_back")).player_id("who", player_id),
    );
    Ok(())
}

/// Residual the condition cannot express: the changed card is this instance
/// (the raise carries the card id, not the uid) and the counter is `crystals`.
fn back_guard(_player_id: i32) -> bool {
    ctx::is_placed() && bandori_std::crystals_changed_of(ID)
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn l12_kani(player_id: i32) -> card_sdk::Asked {
    l12(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn fire_spent_kani(player_id: i32) -> card_sdk::Asked {
    fire_spent(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn back_kani(player_id: i32) -> card_sdk::Asked {
    back(player_id)
}
