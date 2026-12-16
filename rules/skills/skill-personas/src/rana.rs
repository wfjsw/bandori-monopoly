//! `skill:要乐奈:投币式停车场的猫`
//!
//! 规则书（skill sheet, 要乐奈）:
//! > [资源]：
//! > （1）[火罐]：初始3，上限3。
//! > [自动]：
//! > （1）自己每次[经过][CiRCLE]时：获得1个[火罐]。
//! > （2）自己在“Space”（43号格子）上[结算]时：依次进行以下操作：
//! > 1. 如果“Space”属于其他玩家，则将本次[结算]流程中的基础[结算]改为自己[抽卡]1张。
//! > 2. 如果自己为“Space”的拥有者，则可选择将此次将本次[结算]流程中的基础[结算]改为在该格子添加1层“使租金增加层数×500资金”的[抹茶芭菲状态]状态。
//! > （3）其他玩家在“Space”[结算]时：则可选择将此次将本次[结算]流程中的基础[结算]改为使用的1个[抹茶芭菲资源]，此格子获得1层[抹茶芭菲状态]状态。
//! > （4）自己与其他玩家[重叠]时：依次进行以下操作：
//! > 1. 那名玩家[支付]自己800资金。
//! > 2. 那名玩家获得1个[抹茶芭菲资源]。
//! > （5）拥有[抹茶芭菲资源]的玩家[经过]任意RiNG时：可使用1个[抹茶芭菲资源]，[获得]400资金。
//! > [主动]：
//! > 自己的运营阶段中：可选择使用此卡的1个[奇迹水晶]，立刻进入移动阶段并将本回合的主要移动改为“正向移动1格”。
//! > （1）自己的运营阶段可：可选择使用3个[火罐]，依次进行以下操作：
//! > 1. 获得1层“基础[结算]不可进行地契购买，[结算]后减少1层”的[无法购买地契]状态。
//! > 2. 立刻进入移动阶段并将本回合的主要移动改为“[传送]至“Space””。
//!
//! The 「抹茶芭菲」 is the tile-mark / player-counter split again: the board
//! holds them on space, a player holds them as a counter, and 「每个将使其收费
//! 增加500资金」 is the tile's rent reading the mark count.
//!
//! R4 (`SETTLE-STAGES.md` §9, user ruling 2026-10-07): （2）'s two branches are
//! two different gestures and live on two different stages. 「免除付款」 is a
//! **payment-stage cancel** (`payCombinedCancel`, 规则书 支付阶段 5). 「将该次结算
//! 改为在space格子上添加一个"抹茶芭菲"」 is a **settle replacement** -- the
//! `settleBody` body-replace gesture (「将该次结算改为」, the same shape as Hey
//! Kids / Parking Space), not a pre-settle write. Both used to be done at
//! `settleBefore`.

use bandori_std::ctx::{self, plan, trigger};
use card_sdk::{key, Action, CardDef, Filter, Msg, On};

/// The 「抹茶芭菲」 counter on this skill instance. Tile units (parked on
/// space) and held units (a player's tokens) are the same counter bound to
/// different locations.
const PARFAIT: &str = "抹茶芭菲";

pub const RANA: CardDef = CardDef::new(
    "skill:要乐奈:投币式停车场的猫",
    &[
        On::Play("", Some(can_use), use_skill),
        On::Action(Action::TurnStartBefore("card.placed", None, declare_cap)).silent(),
        On::Action(Action::DeckAtGameStart("card.placed", None, declare_cap)).silent(),
        // （1） 「每次[经过]CiRCLE时获得一个[火罐]」, and （3）'s RiNG half
        // 「拥有"抹茶芭菲"的玩家经过任意"RiNG"时可使用一个"抹茶芭菲"获得400资金」.
        // The pass hook fires on every step of every walk, so the whole
        // applicability is the condition: a tile with nothing for （1）/（3）
        // must not activate at all (a body-top branch that returns would still
        // announce 「效果适用 …（无事发生）」 on every plain tile).
        On::Action(Action::Pass(
            "card.placed && (actor == owner && (tile_is(tile.id, \"circle\") || (tile_is(tile.id, \"ring\") && tok('抹茶芭菲') >= 1)))",
            None,
            on_pass,
        ))
        .label("（1）"),
        // （2）「免除付款」 -- a payment-stage cancel (R4). The 「并抽1张卡」
        // rides the settle's effect list below.
        //
        // ABI v74 split (FilterFlag + Action): the owner-branch auto-cancel
        // (「若space已属于其他玩家」) is non-interactive and stays on
        // `FilterFlag(PayCombinedCancel)` (false = drop the command). The
        // non-owner parfait-transfer branch prompts (「可」), so its
        // `ask_yes` + `move_units` + `set_cancelled` ride `ActionKind::Effect`
        // (the payment declaration -- `t.value` the engine still folds).
        // PayAfter is too late to cancel. Effect fires per `money()` call,
        // so on a split-pay the interactive offer is per leg rather than once
        // on the command total (single-pair behaviour is identical).
        On::Filter(Filter::PayCombinedCancel(
            "card.placed && (tile.id == tile_named('Space'))",
            Some(any),
            exempt_flag,
        ))
        .label("（2）"),
        On::Action(Action::Effect(
            "card.placed && (tile.id == tile_named('Space'))",
            Some(any),
            exempt_offer,
        ))
        .label("（2）"),
        // （2）「将该次结算改为在space格子上添加一个"抹茶芭菲"」 -- the
        // settle-body replace gesture (R4), and the 「抽1张卡」 half of the
        // other branch.
        On::Action(Action::SettleBody(
            "card.placed && (tile.id == tile_named('Space'))",
            Some(any),
            replace_body,
        ))
        .label("（2）"),
        // （3）「你与其他玩家重合时」 -- 行动阶段 13 [重叠] (`passPlayer`). The
        // condition puts the owner in the actor seat (the mover); `target` is the
        // other player already standing on the landing tile (one raise per
        // such other). The body must read `target`, not `player_id`.
        // （3） 「你与其他玩家重合时」
        On::Action(Action::PassPlayer(
            "card.placed && (actor == owner)",
            None,
            on_overlap,
        ))
        .label("（3）"),
    ],
)
.rule()
// 「（初始3，上限3）」
.props(&[
    (bandori_std::fire::FIRE_INITIAL, 3),
    (bandori_std::fire::FIRE_CAP, 3),
]);

fn any(_player_id: i32) -> bool {
    true
}

/// 「初始3，上限3」.
fn declare_cap(player_id: i32) -> card_sdk::Asked {
    crate::fire_pot(player_id);
    Ok(())
}

/// [自动]（1）「每次[经过]CiRCLE时获得一个[火罐]」, and [自动]（5）「拥有"抹茶芭菲"的玩家经过
/// 任意"RiNG"时可使用一个"抹茶芭菲"获得400资金」.
fn on_pass(player_id: i32) -> card_sdk::Asked {
    let t = ctx::trigger::tile();
    if ctx::is_start(t) {
        bandori_std::fire::gain(player_id, 1, &Msg::new(key!("rana_gain")))?;
        return Ok(());
    }
    // The condition admitted a RiNG with a held 抹茶芭菲.
    if ctx::ask_yes(
        player_id,
        &Msg::new(key!("rana_title")),
        &Msg::new(key!("rana_ring")),
    )? {
        ctx::add_held_by_name(player_id, PARFAIT, -1, i32::MAX)?;
        ctx::gain(player_id, 400, &Msg::new(key!("rana_ring_gain")))?;
    }
    Ok(())
}

/// [主动]（1） 「可花费3个火罐传送至space代替本回合的移动」.
fn can_use(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if bandori_std::fire::get(player_id) < 3 {
        return Some(Msg::new(key!("rana_no_fire")));
    }
    None
}

/// [主动]（1）「传送至space代替本回合的移动，该次传送不可进行地契购买」.
fn use_skill(player_id: i32) -> card_sdk::Asked {
    let space = ctx::tile_named("Space");
    if space < 0 {
        return Ok(());
    }
    if !bandori_std::fire::spend_skill(player_id, 3, &Msg::new(key!("rana_spend")))? {
        return Ok(());
    }
    plan::set_kind(card_sdk::abi::MoveKind::Teleport);
    plan::set_teleport_to(space);
    plan::set_settles(true);
    // 「该次传送不可进行地契购买」 -- the plan's no-buy flag.
    plan::set_no_buy(true);
    // 「传送至space代替本回合的移动」 -- the press *is* the main move. Setting
    // the plan alone leaves the piece put; `run_planned_move` executes it (and marks
    // `MainMoved`, so no further main move this turn).
    ctx::run_planned_move(player_id);
    ctx::log(player_id, &Msg::new(key!("rana_moved")).tile("tile", space));
    Ok(())
}

/// [自动]（2）「若space已属于其他玩家，免除付款」 -- R4: a **payment-stage cancel**
/// (规则书 支付阶段 5 「取消支付」). Non-interactive owner-branch half (ABI v74
/// FilterFlag): the settling player is the Space owner and the tile belongs to
/// someone else, so the payment is dropped outright. `false` = cancel (the host
/// calls `set_cancelled()`). The interactive parfait-transfer half is
/// [`exempt_offer`] on `ActionKind::Effect`.
fn exempt_flag(player_id: i32, _value: i32) -> bool {
    // true = keep
    if trigger::cancelled() {
        return true;
    }
    let space = ctx::tile_named("Space");
    if space < 0 || trigger::tile() != space {
        return true;
    }
    let mover = trigger::player_id();
    if mover != player_id {
        // The non-owner branch is interactive (「可」) -- left to [`exempt_offer`].
        return true;
    }
    let owner = ctx::tile_owner(space);
    // 「若space已属于其他玩家」 -- the owner-branch is the settle replace, not
    // this.
    if owner < 0 || owner == mover {
        return true;
    }
    // 「免除付款」 -- drop the payment command.
    ctx::log(player_id, &Msg::new(key!("rana_free")));
    false
}

/// [自动]（3）'s non-owner branch: 「其他人在space触发结算时可将自己拥有的一个"抹茶芭菲"
/// 转移到该格上以免除当次付款」 -- the settling non-owner **may** (「可」) pay a
/// held parfait instead of money. ABI v74 Pattern E: `ask_yes` + `move_units` +
/// `set_cancelled` cannot live in a FilterFlag (which cannot prompt), so the
/// offer rides `ActionKind::Effect` (the payment declaration).
fn exempt_offer(player_id: i32) -> card_sdk::Asked {
    if trigger::cancelled() {
        return Ok(());
    }
    let space = ctx::tile_named("Space");
    if space < 0 || trigger::tile() != space {
        return Ok(());
    }
    let mover = trigger::player_id();
    if mover == player_id {
        // The owner-branch auto-cancel is [`exempt_flag`].
        return Ok(());
    }
    if ctx::held_count(mover, PARFAIT) < 1 {
        return Ok(());
    }
    let yes = ctx::ask_yes(
        mover,
        &Msg::new(key!("rana_title")),
        &Msg::new(key!("rana_transfer")),
    )?;
    if !yes {
        return Ok(());
    }
    // One held unit moves onto space; the payment never runs.
    ctx::move_units(PARFAIT, -1, mover, space, -1, 1);
    trigger::set_cancelled();
    ctx::log(
        player_id,
        &Msg::new(key!("rana_transfer_done")).player_id("who", mover),
    );
    Ok(())
}

/// [自动]（2）'s two settle-stage halves (`SETTLE-STAGES.md` §9 R4).
///
/// * 「若space已属于其他玩家，…并抽1张卡」 -- an entry in the settle's effect
///   list: the settle happens, the payment was already exempted above, and the
///   mover draws.
/// * 「若自己为space的拥有者，则可选择将该次结算改为在space格子上添加一个
///   "抹茶芭菲"」 -- the **body-replace** gesture (`trigger::set_cancelled()`,
///   the same shape as Parking Space / Hey Kids): the settle becomes "add a
///   parfait", so the tile's own effect list (including any payment) never
///   runs.
fn replace_body(player_id: i32) -> card_sdk::Asked {
    if trigger::cancelled() {
        return Ok(());
    }
    let space = ctx::tile_named("Space");
    if space < 0 || trigger::tile() != space {
        return Ok(());
    }
    let owner = ctx::tile_owner(space);
    let mover = trigger::player_id();
    if owner >= 0 && owner != mover {
        // 「免除付款并抽1张卡」 -- the draw half. (The payment cancel already
        // ran at `payCombinedCancel`.)
        if mover == player_id {
            ctx::draw(player_id, 1)?;
            ctx::log(player_id, &Msg::new(key!("rana_free")));
        }
        return Ok(());
    }
    if owner != player_id {
        return Ok(());
    }
    // 「若自己为space的拥有者，则可选择将该次结算改为在space格子上添加一个
    // "抹茶芭菲"」 -- the body-replace gesture (R4).
    if !ctx::ask_yes(
        player_id,
        &Msg::new(key!("rana_title")),
        &Msg::new(key!("rana_parfait")),
    )? {
        return Ok(());
    }
    // 「将该次结算改为…」 -- replace the body: the tile's own effect list is
    // skipped and the parfait is what the settle does instead.
    trigger::set_cancelled();
    // One unit of this instance's 「抹茶芭菲」 counter bound to space. Stacks
    // onto the tile row -- 「每个将使其收费增加500资金」 reads the summed count.
    ctx::place_mark(
        space,
        PARFAIT,
        "",
        player_id,
        ctx::self_uid(),
        1,
        &Msg::new(key!("rana_note")),
        card_sdk::abi::Stack::Merge,
    );
    ctx::log(
        player_id,
        &Msg::new(key!("rana_placed")).tile("tile", space),
    );
    Ok(())
}

/// [自动]（4）「你与其他玩家重合时，获得其800资金并使那个玩家获得一个"抹茶芭菲"」.
/// `passPlayer`'s `player_id`/`actor` is the mover (the owner, on this `MINE`
/// condition); `target` is the other player already on the landing tile.
fn on_overlap(player_id: i32) -> card_sdk::Asked {
    let other = ctx::trigger::target();
    if other < 0 || other == player_id {
        return Ok(());
    }
    ctx::transfer(other, player_id, 800, &Msg::new(key!("rana_overlap")))?;
    ctx::add_held_by_name(other, PARFAIT, 1, i32::MAX)?;
    ctx::log(
        player_id,
        &Msg::new(key!("rana_gave")).player_id("who", other),
    );
    Ok(())
}

//

// Kani-only direct-call exports (ppcost). Production builds omit these.
#[cfg(kani)]
#[inline(always)]
pub fn use_skill_kani(player_id: i32) -> card_sdk::Asked {
    use_skill(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn declare_cap_kani(player_id: i32) -> card_sdk::Asked {
    declare_cap(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_pass_kani(player_id: i32) -> card_sdk::Asked {
    on_pass(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn exempt_flag_kani(player_id: i32, value: i32) -> bool {
    exempt_flag(player_id, value)
}

#[cfg(kani)]
#[inline(always)]
pub fn exempt_offer_kani(player_id: i32) -> card_sdk::Asked {
    exempt_offer(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn replace_body_kani(player_id: i32) -> card_sdk::Asked {
    replace_body(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_overlap_kani(player_id: i32) -> card_sdk::Asked {
    on_overlap(player_id)
}
