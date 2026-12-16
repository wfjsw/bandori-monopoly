//! park on another player; their buys pay the user and pass the card along.
//!
//! 规则书（docs/rulebook/cards.json, id `RAS:（chuchu）演奏我的音乐吧`）:
//! > （chuchu）演奏我的音乐吧：
//! > 将此卡放置于你以外1名玩家的场上，并为此卡添加3个[奇迹水晶]。那名玩家的每个回合结束时，失去此卡的1个[奇迹水晶]。
//! > 场上存在此卡的玩家下次购买地契时，依次进行以下操作：
//! > 1. [使用者]获得100资金。
//! > 2. 将此卡移至除[使用者]外行动序列下一名玩家的场上，并将此卡的[奇迹水晶]补充至3个。
//! > 此卡进入弃卡区前，每触发1次上述效果，此卡获得资金时额外获得100资金，上限500。
//! > 此卡的[奇迹水晶]为0时：将此卡放入[使用者]的弃卡区，并使[使用者]抽1张卡。
//!

use bandori_std::counter;
use bandori_std::ctx::{self, trigger};
use card_sdk::abi::prop;
use card_sdk::CardText;
use card_sdk::{key, para, sec, steps, Action, CardDef, Msg, On};

pub const CHUCHU_MUSIC: CardDef = CardDef::new(
    "RAS:（chuchu）演奏我的音乐吧",
    &[
        On::Play("", Some(cant_play), play),
        On::Action(Action::TurnEnd("card.placed", Some(turn_end_guard), turn_end)),
        // 规则书: 「此卡奇迹水晶为0时」 -- a state clause on the count, so it rides
        // `CounterChanged` (any write that empties it), not the decay tick.
        On::Action(Action::CounterChanged("actor == owner && card.placed && counter_is('crystals') && card.counter('crystals') == 0 && value <= 0", Some(crystals_empty_guard), crystals_empty)),
        On::Action(Action::Bought("card.placed", Some(buy_after_guard), buy_after)),
    ],
)
// 规则书「将此卡放置于你以外的一名玩家场上」: one named player, so the play has a
// [指定] target and 网络链接异常 clause 1 applies.
// 规则书「添加3个奇迹水晶」: the `⌛3` marker the client shows.
.props(&[
    (bandori_std::marker::TURNS_LEFT, 3),
    (prop::DESIGNATES, 1),
])
.meta(&card_sdk::meta::CardMeta::new()
        .name(r#"演奏我的音乐吧"#)
        .raw_name(r#"[珠手知由]演奏我的音乐吧"#)
        .tags(&[])
        .text(CardText::of(&[sec(r#""#, &[para(r#"将此卡放置于你以外1名玩家的场上，并为此卡添加3个[奇迹水晶]。那名玩家的每个回合结束时，失去此卡的1个[奇迹水晶]。"#), para(r#"场上存在此卡的玩家下次购买地契时，依次进行以下操作："#), steps(&[r#"[使用者]获得100资金。"#, r#"将此卡移至除[使用者]外行动序列下一名玩家的场上，并将此卡的[奇迹水晶]补充至3个。"#]), para(r#"此卡进入弃卡区前，每触发1次上述效果，此卡获得资金时额外获得100资金，上限500。"#), para(r#"此卡的[奇迹水晶]为0时：将此卡放入[使用者]的弃卡区，并使[使用者]抽1张卡。"#)])]))
        // sheet cell H12
        .fields(&[("group", r#"RAISE A SUILEN"#), ("owner", r#"珠手知由"#)]));

const ID: &str = "RAS:（chuchu）演奏我的音乐吧";

/// A prop on the instance: two copies can lie at once.
const PROP_USER: &str = "chuchu_music.user";
const PROP_HITS: &str = "chuchu_music.hits";

fn cant_play(player_id: i32) -> Option<Msg> {
    if ctx::others(player_id).is_empty() {
        return Some(Msg::new(key!("chuchu_music_no_others")));
    }
    None
}

fn play(player_id: i32) -> card_sdk::Asked {
    let others = ctx::others(player_id);
    if others.is_empty() {
        return Ok(());
    }
    let who = ctx::ask_player(
        player_id,
        &Msg::new(key!("chuchu_music_title")),
        &Msg::new(key!("chuchu_music_ask")).card("card", ID),
        &others,
    )?;
    let hit = match ctx::target(who) {
        Some(h) => h,
        None => return Ok(()),
    };
    // 规则书: 「将此卡放置于你以外的一名玩家场上」
    ctx::set_dest(ctx::Dest::Field, card_sdk::abi::ZoneChangeCause::Play);
    ctx::place_card(hit, ID, &Msg::new(key!("chuchu_music_note")));
    ctx::set_crystals(3);
    // 规则书: 「[使用者]获得100资金」
    ctx::set_prop(PROP_USER, player_id + 1);
    // 规则书: 「此卡进入弃牌堆前每触发一次该效果，此卡获得资金时额外获得100（上限500）」
    ctx::set_prop(PROP_HITS, 0);
    ctx::log(
        player_id,
        &Msg::new(key!("chuchu_music_placed"))
            .player_id("who", player_id)
            .player_id("target", hit),
    );
    Ok(())
}

/// Pure guard for [`turn_end`] -- the activation gate. `false` means the card is
/// not activated at all.
fn turn_end_guard(player_id: i32) -> bool {
    ctx::is_placed() && trigger::player_id() == player_id
}

fn turn_end(_player_id: i32) -> card_sdk::Asked {
    // 「那名玩家的每个回合结束时失去一个」 -- the tick.
    ctx::dec_turns_left();
    // The zero test is not re-checked here: the write raises `CounterChanged` and
    // [`crystals_empty`] owns it (a clause on the count, not on the tick).
    ctx::add_crystals(-1, 0)?;
    Ok(())
}

/// Listens to this card's own [`ActionKind::CounterChanged`] (name-filtered to
/// `counter::CRYSTALS`), so a count emptied by any write trips it. Pure guard for
/// [`crystals_empty`] -- the activation gate.
fn crystals_empty_guard(_player_id: i32) -> bool {
    trigger::card_is(ID) && trigger::name() == counter::CRYSTALS
}

fn crystals_empty(player_id: i32) -> card_sdk::Asked {
    let user = ctx::prop(PROP_USER) - 1;
    let to = if user >= 0 { user } else { player_id };
    // 规则书: 「放入[使用者]的弃牌堆」 -- `transfer_to_dest` files it *now*, so the
    // user's draw can reshuffle it (the book's order is discard, then draw).
    ctx::transfer_to_dest(
        to,
        ctx::Dest::Graveyard,
        card_sdk::abi::ZoneChangeCause::Effect,
    );
    if user >= 0 && !ctx::player_out(user) {
        ctx::draw(user, 1)?;
    }
    ctx::log(
        player_id,
        &Msg::new(key!("chuchu_music_empty")).player_id("who", to),
    );
    Ok(())
}

/// Pure guard for [`buy_after`] -- the activation gate. `false` means the card is
/// not activated at all.
fn buy_after_guard(player_id: i32) -> bool {
    ctx::is_placed() && trigger::player_id() == player_id
}

fn buy_after(player_id: i32) -> card_sdk::Asked {
    let user = ctx::prop(PROP_USER) - 1;
    if user < 0 {
        return Ok(());
    }
    // TODO(规则书)（此卡获得资金时）: 规则书: 「此卡进入弃牌堆前每触发一次该效果，此卡获得资金时额外获得100（上限500）」 -- the cap
    // rides the **extra**, not the whole payout (base 100 stays).
    let hits = ctx::prop(PROP_HITS);
    let pay = 100 + (100 * hits).min(500);
    ctx::set_prop(PROP_HITS, hits + 1);
    // Only the money needs a live user; the hop and the refill do not.
    if !ctx::player_out(user) {
        ctx::gain(
            user,
            pay,
            &Msg::new(key!("chuchu_music_gain")).i("n", pay as i64),
        )?;
    }
    let n = ctx::player_count();
    let mut to = -1;
    for i in 1..n {
        let cand = (player_id + i) % n;
        if cand != user && !ctx::player_out(cand) {
            to = cand;
            break;
        }
    }
    if to < 0 {
        // Nobody to hop to (2p, or every other seat out): the card stays and still
        // refills -- the refill is not conditional on the move.
        ctx::set_crystals(3);
        return Ok(());
    }
    ctx::unplace_self();
    ctx::place_card(to, ID, &Msg::new(key!("chuchu_music_note")));
    // Carry the user/hits props across the hop; the instance is the new one now
    // (a fresh instance starts from the card's declared props, not the old
    // instance's).
    ctx::set_prop(PROP_USER, user + 1);
    ctx::set_prop(PROP_HITS, hits + 1);
    // A fresh countdown starts on the new holder.
    ctx::set_crystals(3);
    ctx::set_turns_left(3);
    ctx::log(
        user,
        &Msg::new(key!("chuchu_music_moved"))
            .player_id("who", to)
            .i("n", pay as i64),
    );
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
pub fn turn_end_kani(player_id: i32) -> card_sdk::Asked {
    turn_end(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn buy_after_kani(player_id: i32) -> card_sdk::Asked {
    buy_after(player_id)
}

#[cfg(kani)]
#[inline(always)]
pub fn crystals_empty_kani(player_id: i32) -> card_sdk::Asked {
    crystals_empty(player_id)
}
