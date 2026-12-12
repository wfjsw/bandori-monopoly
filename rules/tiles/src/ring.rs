//! `tile:ring` -- RiNG's [结算].
//!
//! 规则书（data/rules.txt, 「基础[结算]规则」, line 102, the parenthetical）:
//! > 每块地有标注的等级上限（例：所有RiNG不可升级，购物中心最大等级为三栋房屋）。
//!
//! RiNG is a [可购买格子] (line 19: 「[可购买格子]：非CiRCLE，CiRCLE 咖啡厅，江户川
//! 乐器店，流星堂，或[地产商]的格子」 -- RiNG is none of those), so the whole of
//! lines 100–106 applies to it with one exception: **it cannot be upgraded**.
//! That is `prop::BUILD_MAX = 0` (its `rent` table is empty).
//!
//! C-Q15 makes `data/match_rules.json`'s formula authoritative: RiNG rent is
//! 「地主拥有的 RiNG 数量 × ringMultiplier × 1d20」, with **no** minimum on the
//! owned count (zero owned RiNGs gives zero). The same ruling allows RiNG to
//! be mortgaged and redeemed like any other deed.
//!
//! So this body is [`super::property::settle`] (the four-way branch) with the
//! RiNG facts already on the instance: `buildMax = 0`, `ringMult` = the match
//! rule. `ctx::pay_rent` picks the dice formula because the tile's `kind` is
//! `ring`.

use card_sdk::abi::prop;
use card_sdk::{CardDef, On};

/// Default dice-rent multiplier (match_rules note 「× ringMultiplier」).
/// The engine charges `count_owned_kind(owner, kind) × rentDiceMult × 1d20`.
pub const RENT_DICE_MULT: i32 = 10;

pub const RING: CardDef = CardDef::new(
    "tile:ring",
    &[
        On::Settle("", None, settle),
        On::Buy("", None, buy),
        On::Build("", None, build),
        On::Mortgage("", None, mortgage),
        On::Redeem("", None, redeem),
    ],
)
.board_role("tile")
.props(&[(prop::RENT_DICE_MULT, RENT_DICE_MULT)]);

/// 规则书: the [可购买格子] branch (lines 100–106) with 「所有RiNG不可升级」
/// folded in as `buildMax = 0`. Dice rent is `prop::RENT_DICE_MULT` (see above).
fn settle(player_id: i32) -> card_sdk::Asked {
    super::property::settle(player_id)
}

/// Same buy body as `tile:property`.
fn buy(player_id: i32) -> card_sdk::Asked {
    super::property::buy(player_id)
}

/// Same build body as `tile:property` (RiNG's `buildMax = 0` refuses it).
fn build(player_id: i32) -> card_sdk::Asked {
    super::property::build(player_id)
}

/// Same mortgage body as `tile:property`. C-Q15 leaves RiNG mortgageable
/// like any other deed.
fn mortgage(player_id: i32) -> card_sdk::Asked {
    super::property::mortgage(player_id)
}

fn redeem(player_id: i32) -> card_sdk::Asked {
    super::property::redeem(player_id)
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn settle_kani(player_id: i32) -> card_sdk::Asked {
    settle(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn buy_kani(player_id: i32) -> card_sdk::Asked {
    buy(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn build_kani(player_id: i32) -> card_sdk::Asked {
    build(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn mortgage_kani(player_id: i32) -> card_sdk::Asked {
    mortgage(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn redeem_kani(player_id: i32) -> card_sdk::Asked {
    redeem(player_id)
}
