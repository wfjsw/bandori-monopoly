//! into a pure loss and make the payee lose half.
//!
//! 规则书（docs/rulebook/cards.json, id `Mor:（小白）`）:
//! > （小白）：
//! > [反击]当你将要向其他玩家支付时打出此卡，此次支付改为失去同等的资金并令此次支付的对象失去此次金额一半的资金。
//!
//!
//! Counteraction-only (`Normal => false`).

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::{ChainKind, PayKind, PayShape};
use card_sdk::CardText;
use card_sdk::{key, CardDef, Msg, On};

pub const MASHIRO_PAY: CardDef = CardDef::new(
    "Mor:（小白）",
    &[On::Counteract(
        &[ChainKind::Effect],
        // 规则书[反击]: 「[反击]当你将要向其他玩家支付时打出此卡」
        "actor == owner && effect.has(Pay) && target >= 0 && target != owner && value > 0",
        None,
        counteract).counter_reason(key!("mashiro_pay_when"))],
).meta(&card_sdk::meta::CardMeta::new()
        .name(r#"unnamed"#)
        .raw_name(r#"[仓田真白]unnamed"#)
        .tags(&[r#"反击"#])
        .text(CardText::para(r#"[反击]当你将要向其他玩家支付时打出此卡，此次支付改为失去同等的资金并令此次支付的对象失去此次金额一半的资金。"#))
        // sheet cell G9
        .fields(&[("group", r#"Morfonica"#), ("owner", r#"仓田真白"#)]));

fn counteract(player_id: i32) -> card_sdk::Asked {
    let amount = trigger::value();
    let to = trigger::target();
    // 规则书[反击]: 「此次支付改为失去同等的资金并令此次支付的对象失去此次金额一半的资金」
    // Redirecting to the bank is what turns the transfer into a pure loss (the
    // pending leg is rewritten in place, itself a [反击] point); `PayeeHalf`
    // makes the engine take half of the *settled* figure off the captured payee
    // afterwards, so no nested pay is needed. `Loss` drops the rent/tile
    // scales, so the redirected leg is the plain amount.
    // TODO(规则书)（向其他玩家支付）: the redirected settle still counts toward
    //   「本回合的[结算]向其他玩家支付」 (`turn.paid_in_settle`), though the money now
    //   went to the bank.
    trigger::set_pay_target(-1);
    trigger::set_pay_kind(PayKind::Loss);
    let _ = trigger::set_pay_shape(PayShape::PayeeHalf);
    ctx::log(
        player_id,
        &Msg::new(key!("mashiro_pay_rewritten"))
            .player_id("who", to)
            .player_id("to", player_id)
            .n("money", amount as i64)
            .n("half", (amount / 2) as i64),
    );
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn counteract_kani(player_id: i32) -> card_sdk::Asked {
    counteract(player_id)
}
