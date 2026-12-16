//! `skill:MyGO!!!!!:迷途之星`
//!
//! 规则书（band sheet, MyGO!!!!!）:
//! > [资源]：
//! > （1）[奇迹水晶]：初始0，上限1。
//! > （2）来自“迷途之星”[自动]（3）的临时[奇迹水晶]：初始0，上限2。
//! > [自动]：
//! > （1）游戏开始时：自己[投掷]3d20，以结果对应的格子作为本局游戏的起点。
//! > （2）自己的移动[投掷]结果至少为16时：为此卡添加1个[奇迹水晶]。
//! > （3）自己的卡在未生效的情况下进入弃卡区时：为此卡添加1个临时[奇迹水晶]。
//! > [主动]：
//! > （1）自己的运营阶段中：可选择使用此卡的1个[奇迹水晶]，立刻进入移动阶段并将本回合的主要移动改为“正向移动1格”。
//! > （2）自己的运营阶段中：可选择使用此卡的2个[奇迹水晶]，自己[抽卡]1张。
//!
//! 「为此卡添加一个[奇迹水晶]」 is a *band-card* crystal -- `add_card_crystals`
//! on this rule's own id -- not the player's counter.

use bandori_std::ctx::{self, plan, state};
use card_sdk::abi::{roll_source, RollPurpose};
use card_sdk::{key, Action, CardDef, Msg, On};

#[allow(dead_code)]
const ID: &str = "skill:MyGO!!!!!:迷途之星";
/// 「可超出上限的[奇迹水晶]（最多超出2个）」 -- overflow allowance.
const OVER: &str = "skill.mygo.over";

pub const MYGO: CardDef = CardDef::new(
    "skill:MyGO!!!!!:迷途之星",
    &[
        // （1）「开局时投掷3d20，并取出目作为你本局游戏的起始点」 -- a start
        // position: the before-match-start point decides those.
        On::Action(Action::DeckBeforeGame("card.placed", None, at_start)),
        On::Action(Action::DiceRollAfter(
            "card.placed && (actor == owner && move.roll >= 16)",
            None,
            after_roll,
        )),
        // 规则书（3）: 「每次你的卡在未生效的情况下进入弃牌堆时」 -- only a
        // discard raised with the waste bit (`set_ineffective_at`, MIRACLE's own
        // 「视为此卡未生效」 included); a plain discard does not count.
        On::Action(Action::Discarded(
            "card.placed && (actor == owner)",
            Some(wasted),
            on_discarded,
        )),
        // One Play entry for both press effects. 规则书（2）/（3） give two
        // independent 「可」 abilities (move-1 before the move roll for 1
        // crystal; draw 1 for 2 crystals) rather than one press with two modes,
        // so each press activates one of them. Ruled (C-Q6, 2026-11-20): when
        // both are available the body offers both and the player picks; the
        // player presses again for the other. The gate admits whenever either
        // is available and the prompt is skipped when only one is.
        // 规则书（`PPP:Returns` [持续]（3））: 「使用因此卡获得的团卡的主动效果时需要
        // 支付1星星贴纸」 -- declared activation cost (ENG-COST); the host refuses
        // a short player and charges before the body.
        On::Play("", Some(cant_play), press).cost("星星贴纸", crate::copy_sticker_cost),
    ],
)
.rule();

/// （1）「开局时投掷3d20，并取出目作为你本局游戏的起始点」.
fn at_start(player_id: i32) -> card_sdk::Asked {
    let roll = ctx::roll(player_id, 3, 20, RollPurpose::Effect, roll_source::SKILL)?;
    let start = (roll % ctx::tile_count().max(1) + ctx::tile_count()) % ctx::tile_count().max(1);
    state::set(player_id, "skill.mygo.start", start);
    ctx::teleport_to(player_id, start);
    ctx::log(
        player_id,
        &Msg::new(key!("mygo_start"))
            .i("n", roll as i64)
            .tile("tile", start),
    );
    Ok(())
}

/// （2）「若移动掷骰出目为16及以上，为此卡添加一个[奇迹水晶]（上限1）」.
fn after_roll(player_id: i32) -> card_sdk::Asked {
    ctx::add_crystals(1, 1)?;
    ctx::log(player_id, &Msg::new(key!("mygo_crystal")));
    Ok(())
}

/// （3）「每次你的卡在未生效的情况下进入弃牌堆时，为此卡添加一个可超出上限的
/// [奇迹水晶]（最多超出2个）」.
/// 规则书（3）: 「未生效的情况下进入弃牌堆」 -- the `discarded` raise's waste bit.
fn wasted(player_id: i32) -> bool {
    let zone = ctx::trigger::zone();
    // Debug line: `z` = a zone was read at all, `w` = its waste bit (-1 when
    // there is none). Only an ineffective discard should ever show `w=1`.
    ctx::log(
        player_id,
        &Msg::new("dbg.mygo_guard")
            .i("z", zone.is_some() as i64)
            .i("w", zone.map_or(-1, |z| z.wasted as i64)),
    );
    zone.is_some_and(|z| z.wasted)
}

fn on_discarded(player_id: i32) -> card_sdk::Asked {
    // 「上限1」 + 「最多超出2个」 -- held total never exceeds 3. Each ineffective
    // discard adds one uncapped crystal while under that ceiling. The `OVER`
    // counter records how many over-cap grants have landed (audit / display).
    let have = ctx::crystals();
    let max = 1 + 2;
    if have >= max {
        return Ok(());
    }
    // `OVER` = how far above the base cap of 1 the post-add count sits.
    state::set(player_id, OVER, have.min(2));
    ctx::add_crystals(1, i32::MAX)?;
    // Logged after the grant: at the ceiling the guard line still shows the
    // ineffective discard, but no crystal was added.
    ctx::log(player_id, &Msg::new("dbg.mygo_body"));
    Ok(())
}

/// Which press effects are available right now, in rulebook order: [主动]（1）
/// move-1 and [主动]（2） draw-1. `ctx::is_placed` is true for the skill
/// press, so the instance's crystal pool is the one being spent.
fn available(player_id: i32) -> [bool; 2] {
    if bandori_std::ctx::skill_blocked(player_id, "") || !is_my_turn(player_id) {
        return [false, false];
    }
    let c = crate::cover_crystals(player_id);
    [c >= 1, c >= 2]
}

/// Combined gate: admit whenever either press effect is available. The (2)
/// move-1 costs 1 crystal and the (3) draw costs 2, so 1 crystal is already
/// enough for the move half.
fn cant_play(player_id: i32) -> Option<Msg> {
    if bandori_std::ctx::skill_blocked(player_id, "") {
        return Some(Msg::new(key!("skill_blocked")));
    }
    if !is_my_turn(player_id) {
        return Some(Msg::new(key!("mygo_not_your_turn")));
    }
    if crate::cover_crystals(player_id) < 1 {
        return Some(Msg::new(key!("mygo_no_crystal")));
    }
    None
}

/// One press = one effect. The rulebook's [主动]（1） and [主动]（2） are two
/// independent 「可」 abilities (different windows and costs), so when both
/// are available the player picks which this press activates; a single
/// available option is taken without prompting. The player can press again
/// for the other.
fn press(player_id: i32) -> card_sdk::Asked {
    let avail = available(player_id);
    let step = avail[0];
    let draw = avail[1];
    if !step && !draw {
        return Ok(());
    }
    if step && !draw {
        return step_one(player_id);
    }
    if draw && !step {
        return draw_two(player_id);
    }
    let k = ctx::ask_choice(
        player_id,
        &Msg::new(key!("mygo_press_title")),
        &Msg::new(key!("mygo_press_which")),
        &[
            Msg::new(key!("mygo_press_step")),
            Msg::new(key!("mygo_press_draw")),
        ],
    )?;
    if k == 0 {
        step_one(player_id)
    } else {
        draw_two(player_id)
    }
}

/// [主动]（1）「自己的运营阶段中：可选择使用此卡的1个[奇迹水晶]，立刻进入移动阶段并将本
/// 回合的主要移动改为“正向移动1格”」.
fn step_one(player_id: i32) -> card_sdk::Asked {
    if crate::cover_crystals(player_id) < 1 {
        return Ok(());
    }
    crate::spend_crystals(player_id, 1)?;
    // 规则书（2）: 「立刻进入移动阶段并将本回合的主要移动改为“正向移动1格”」 --
    // the press is 运营-only (`On::Play`), the walk runs now (「立刻进入移动阶段」,
    // `ctx::run_planned_move`) and 「正向」 is an explicit forward one step.
    plan::clear_dice();
    plan::set_steps(1);
    plan::set_reverse(false);
    ctx::run_planned_move(player_id);
    ctx::log(player_id, &Msg::new(key!("mygo_step")));
    Ok(())
}

/// [主动]（2）「自己的运营阶段中：可选择使用此卡的2个[奇迹水晶]，自己[抽卡]1张」.
fn draw_two(player_id: i32) -> card_sdk::Asked {
    if crate::cover_crystals(player_id) < 2 {
        return Ok(());
    }
    crate::spend_crystals(player_id, 2)?;
    ctx::draw(player_id, 1)?;
    ctx::log(player_id, &Msg::new(key!("mygo_draw")));
    Ok(())
}

fn is_my_turn(player_id: i32) -> bool {
    ctx::turn_player() == player_id
}

// （1）「取出目作为你本局游戏的起始点」 -- the opening places everyone on the
// board's own start, so the per-player start is a plain position write at the
// same moment (`teleport_to`).

/// Roster band row for this band skill (ABI v63).
pub const BAND: bandori_std::roster::GroupDef =
bandori_std::roster::GroupDef::new(r#"MyGO!!!!!"#)
    .short_name(r#"MyGO"#)
    .color(r#"#3388BB"#)
    .skill(r#"迷途之星"#)
    .text(r#"[资源]：
（1）[奇迹水晶]：初始0，上限1。
（2）来自“迷途之星”[自动]（3）的临时[奇迹水晶]：初始0，上限2。
[自动]：
（1）游戏开始时：自己[投掷]3d20，以结果对应的格子作为本局游戏的起点。
（2）自己的移动[投掷]结果至少为16时：为此卡添加1个[奇迹水晶]。
（3）自己的卡在未生效的情况下进入弃卡区时：为此卡添加1个临时[奇迹水晶]。
[主动]：
（1）自己的运营阶段中：可选择使用此卡的1个[奇迹水晶]，立刻进入移动阶段并将本回合的主要移动改为“正向移动1格”。
（2）自己的运营阶段中：可选择使用此卡的2个[奇迹水晶]，自己[抽卡]1张。"#)
    .logo(r#"045"#);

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
pub fn after_roll_kani(player_id: i32) -> card_sdk::Asked {
    after_roll(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn on_discarded_kani(player_id: i32) -> card_sdk::Asked {
    on_discarded(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn press_kani(player_id: i32) -> card_sdk::Asked {
    press(player_id)
}
