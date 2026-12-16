//! `skill:弦卷心:弦卷集团`
//!
//! 规则书（skill sheet, 弦卷心）:
//! > [自动]：
//! > （1）游戏开始时：自己[获得]1000资金。
//! > （2）自己[经过]CiRCLE时：自己[获得]1500资金。
//!
//! [自动]（2） is a field event -- [`On::Action`] at `Pass`, this player's own landing on
//! a CiRCLE tile. 「自己[获得]1500资金」 is on top of the CiRCLE reward the tile already
//! pays, so it is a plain gain and not a replacement.
//!
//! [自动]（1） 「游戏开始时」 has no occurrence to hang on: the character is picked during
//! setup and the first thing that fires after is a turn. It is declared at the
//! first `TurnStartBefore` and latched in the keyed state so it happens once.
//! That is close to 游戏开始 rather than equal to it -- anything that paid out
//! between setup and the first turn start would come first.

use bandori_std::ctx::{self, state};
use card_sdk::{key, Action, CardDef, Msg, On};

/// Latch so 「游戏开始时」 pays once. Free-form state: this is a consumer naming its
/// own key, which is what the keyed map is for.
const DONE: &str = "skill.kasumiGroup.start";

pub const KOKORO: CardDef = CardDef::new(
    "skill:弦卷心:弦卷集团",
    &[
        On::Action(Action::TurnStartBefore(
            "card.placed && (slot('skill.kasumiGroup.start') == 0)",
            None,
            at_start,
        )),
        On::Action(Action::Pass(
            "card.placed && (actor == owner && tile_is(tile.id, \"circle\"))",
            None,
            on_pass,
        )),
    ],
)
.rule();

/// [自动]（1）「游戏开始时：自己[获得]1000资金」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    state::set(player_id, DONE, 1);
    ctx::gain(player_id, 1000, &Msg::new(key!("kokoro_start")))?;
    Ok(())
}

/// [自动]（2）「自己[经过]CiRCLE时：自己[获得]1500资金」 -- this player's own pass, onto a
/// CiRCLE tile.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    ctx::gain(player_id, 1500, &Msg::new(key!("kokoro_pass")))?;
    Ok(())
}

//

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn at_start_kani(player_id: i32) -> card_sdk::Asked {
    at_start(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}
