//! `event:卡池BUG` -- 事件卡「卡池BUG」（中立事件 A14）.
//!
//! 事件文本（`CardMeta` beside the rule body, id `卡池BUG`）:
//! > 将此卡放置于场地中央并将一张“[衍生]修复公告”背面朝上放置于事件牌堆顶部，下次触发事件时将此卡放入事件弃卡区。此卡在场时不可在造价1500及以上的格子上加盖房屋。

use bandori_std::ctx::{self, trigger};
use card_sdk::abi::prop;
use card_sdk::CardText;
use card_sdk::{Action, CardDef, Msg, On};

use crate::util::{expire, keep};

const ID: &str = "卡池BUG";

/// The derived event this one seeds onto the deck.
const FIX_NOTE: &str = "修复公告";

pub const POOL_BUG: CardDef = CardDef::new(
    "event:卡池BUG",
    &[
        On::Play("", None, play),
        On::Action(Action::Event("card.placed", Some(always), on_event)),
        On::Action(Action::BuildBefore("card.placed", Some(always), before_build)),
    ],
).rule()
        .meta(&card_sdk::meta::CardMeta::new()
            .name(r#"卡池BUG"#)
            .text(CardText::para(r#"将此卡放置于场地中央并将一张“[衍生]修复公告”背面朝上放置于事件牌堆顶部，下次触发事件时将此卡放入事件弃卡区。此卡在场时不可在造价1500及以上的格子上加盖房屋。"#))
            // sheet cell A14
            .derived(false));

fn always(_player_id: i32) -> bool {
    true
}

/// 规则书: 「将此卡放置于场地中央并将一张“[衍生]修复公告”背面朝上放置于事件
/// 牌堆顶部」 -- keep the event and seed the derived card face-down on top of the
/// event deck (`docs/EVENTS.md`).
/// 规则书: 「此卡在场时不可在造价1500及以上的格子上加盖房屋」 -- arm
/// `prop::NO_BUILD_ABOVE` on this instance so `cant_build_on` refuses the
/// build before the player is even offered it (the `BuildBefore` hook below is
/// the belt to that brace).
fn play(player_id: i32) -> card_sdk::Asked {
    keep();
    ctx::event_deck_push(FIX_NOTE, true);
    ctx::set_prop(prop::NO_BUILD_ABOVE, 1500);
    ctx::log(
        player_id,
        &Msg::new("log.event.pool_bug_on").card("event", ID),
    );
    Ok(())
}

/// 规则书: 「下次触发事件时将此卡放入事件弃卡区」 -- the next event draw (which is
/// the 修复公告 just seeded) files this one away.
///
/// The raise that draws the card is dispatched before the card binds, so the
/// card's own draw does not reach this hook; the `card_is` guard keeps that
/// true if the binding order ever changes.
fn on_event(_owner: i32) -> card_sdk::Asked {
    if ctx::trigger::card_is(ID) {
        return Ok(());
    }
    expire(ID);
    Ok(())
}

/// 规则书: 「此卡在场时不可在造价1500及以上的格子上加盖房屋」 -- refuse the build
/// outright when the tile's house cost is 1500 or more.
fn before_build(_owner: i32) -> card_sdk::Asked {
    let t = trigger::tile();
    if t < 0 {
        return Ok(());
    }
    // 「造价1500及以上」 -- the tile's build cost per level (`TileData.house`).
    if ctx::build_cost(t) < 1500 {
        return Ok(());
    }
    trigger::set_cancelled();
    ctx::log(
        trigger::player_id(),
        &Msg::new("log.event.pool_bug_ban_build")
            .player_id("who", trigger::player_id())
            .tile("tile", t),
    );
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn play_kani(player_id: i32) -> card_sdk::Asked {
    play(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_event_kani(player_id: i32) -> card_sdk::Asked {
    on_event(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn before_build_kani(player_id: i32) -> card_sdk::Asked {
    before_build(player_id)
}
