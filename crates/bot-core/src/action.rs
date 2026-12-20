//! Action abstraction (`docs/BOT.md` §3.4): what the search branches on.
//!
//! Searched decisions only -- card plays, settle buy / build / force-buy
//! offers, auctions, counteract offers, agent picks. Everything else (roll,
//! end, discard, trivial prompts) is delegated to the heuristic: an empty
//! action list means "not a tree decision" and the caller answers it with the
//! engine's own `aiAnswer` / step machine.

use game_core::data::GameData;
use game_core::engine::purchase;
use game_core::state::{stage, MatchPrompt, MatchState};

// ------------------------------------------------------------ A/B knobs
//
// Measurement-only switches for the `ismcts_vs_bots` strength cells
// (`docs/BOT.md` §5 C1). Read once, from the environment; the shipped
// behaviour is whatever happens when they are absent. Never set in
// production -- they exist so one piece of C1 can be isolated at a time.

/// `BOT_STRENGTH_AB_*` knob: is this measurement switch on?
pub fn ab_on(key: &str) -> bool {
    use std::sync::OnceLock;
    static ON: OnceLock<std::collections::HashSet<&'static str>> = OnceLock::new();
    ON.get_or_init(|| {
        [
            "BOT_STRENGTH_AB_NO_DECLINE",
            "BOT_STRENGTH_AB_NO_FASTPATH",
            "BOT_STRENGTH_AB_NO_LOWSTAKES",
            "BOT_STRENGTH_AB_NO_GATES",
        ]
        .into_iter()
        .filter(|k| std::env::var(k).is_ok())
        .collect()
    })
    .contains(key)
}

/// One abstracted action at a decision.
///
/// `Ord` is a stable total order used as the final tie-break when the search
/// merges root statistics (root-parallel ISMCTS must be deterministic given
/// the seed and thread count).
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Play a hand card.
    Play { card: String },
    /// End the turn (`act: "end"` at 结束). Buy / build are no longer turn
    /// acts -- they happen only by answering a settle Ask (`Action::Answer`).
    Decline,
    /// A buy / build / force-buy offer prompt: option index.
    Answer { index: i32 },
    /// An auction bid (`amount < 0` = pass).
    Bid { amount: i32 },
    /// A counteraction offer: declare a card, or skip (`None`).
    Counteract { card: Option<String> },
    /// An agent / tile pick: option index into the prompt's `items`
    /// (`items.len()` = "none").
    Pick { index: i32 },
    /// A mortgage selection, in the heuristic's order (most valuable first).
    Mortgage { tiles: Vec<usize> },
    /// Roll the turn's dice.
    Roll,
    /// Discard one card while over the hand limit.
    Discard { card: String },
    /// Activate a placed skill.
    Skill { card: String },
    /// Redeem one mortgaged deed.
    Redeem { tile: usize },
    /// Start or answer the end-match vote.
    Vote { yes: bool },
    /// Answer a free-form money prompt with an amount.
    Money { amount: i32 },
}

/// The decision surface: a prompt answer, or a turn-surface command.
#[derive(Debug, Clone, PartialEq)]
pub enum Surface {
    /// The open prompt, waiting on the searching seat.
    Prompt(MatchPrompt),
    /// The open end-match vote, waiting on the searching seat.
    Vote,
    /// The turn surface: 运营 (card plays) or 结束 (decline / end).
    Turn,
}

/// Is this seat at a decision right now (searchable or not)?
pub fn surface(st: &MatchState, seat: usize) -> Option<Surface> {
    if st.phase != "play" {
        return None;
    }
    if st.prompt.id > 0 {
        if st.prompt.waiting(seat as i32) {
            return Some(Surface::Prompt(st.prompt.clone()));
        }
        if st.vote.id > 0 && st.vote.waiting(seat as i32) {
            return Some(Surface::Vote);
        }
        return None;
    }
    if st.vote.id > 0 && st.vote.waiting(seat as i32) {
        return Some(Surface::Vote);
    }
    if st.busy {
        return None;
    }
    match st.step {
        s if s == stage::OPS && st.turn == seat as i32 => Some(Surface::Turn),
        s if s == stage::END && st.turn == seat as i32 => Some(Surface::Turn),
        _ => None,
    }
}

/// The abstracted action list at `st` for `seat`.
///
/// An empty list means "nothing worth searching here" -- the caller applies
/// the heuristic and moves on. Searched set: card plays, settle buy / build /
/// force-buy offers, auction bids, counteract offers, agent picks.
pub fn legal_actions(
    data: &GameData,
    st: &MatchState,
    hand: &[String],
    playable: &[bool],
    seat: usize,
) -> Vec<Action> {
    legal_actions_with_cost(data, st, hand, playable, &[], seat)
}

/// [`legal_actions`] plus the per-card bot-only **estimated execution cost**
/// (`prop::EST_COST`, user ruling 2026-10-07). A card whose estimate would dip
/// below [`crate::ai_reserve`] is dropped from the candidate set -- this is a
/// search policy, never legality (`cant_play` is the only legality gate).
pub fn legal_actions_with_cost(
    data: &GameData,
    st: &MatchState,
    hand: &[String],
    playable: &[bool],
    estimated_cost: &[i32],
    seat: usize,
) -> Vec<Action> {
    match surface(st, seat) {
        None => Vec::new(),
        Some(Surface::Turn) => turn_actions(data, st, hand, playable, estimated_cost, seat),
        Some(Surface::Prompt(p)) => prompt_actions(data, st, &p, seat),
        Some(Surface::Vote) => Vec::new(),
    }
}

/// The complete in-game action list for a seat view.
///
/// Unlike [`legal_actions`], this is not a search policy: card plays do not
/// use `estCost` reserves, and roll / discard / mulligan / money / vote are
/// represented as actions rather than delegated to the heuristic. Setup
/// `deck` / `ban` / `pick` commands remain outside this first surface.
pub fn legal_actions_full(view: &crate::view::SeatView, seat: usize) -> Vec<Action> {
    let st = &view.state;
    let mut out = match surface(st, seat) {
        None => Vec::new(),
        Some(Surface::Turn) => full_turn_actions(view, seat),
        Some(Surface::Prompt(p)) => full_prompt_actions(st, &p, seat),
        Some(Surface::Vote) => full_vote_actions(st, seat),
    };
    // Starting a vote is legal throughout play, but only the no-vote case
    // needs the affirmative command; a negative answer starts nothing.
    if st.phase == "play" && st.vote.id == 0 && !out.is_empty() {
        out.push(Action::Vote { yes: true });
    }
    out
}

fn full_vote_actions(st: &MatchState, seat: usize) -> Vec<Action> {
    if st.vote.id == 0 {
        return vec![Action::Vote { yes: true }];
    }
    if st.vote.waiting(seat as i32) {
        vec![Action::Vote { yes: true }, Action::Vote { yes: false }]
    } else {
        Vec::new()
    }
}

fn full_turn_actions(view: &crate::view::SeatView, seat: usize) -> Vec<Action> {
    let st = &view.state;
    let mut out = Vec::new();
    if st.can_roll_here {
        out.push(Action::Roll);
    }
    if st.step == stage::OPS {
        for (i, card) in view.hand.iter().enumerate() {
            if view.playable.get(i).copied().unwrap_or(true) {
                out.push(Action::Play { card: card.clone() });
            }
        }
        out.extend(
            view.skills
                .iter()
                .filter(|s| s.enabled)
                .map(|s| Action::Skill { card: s.id.clone() }),
        );
        if st.turn == seat as i32 && !st.busy {
            for tile in 0..st.owners.len() {
                let can_redeem = view.redeemable.as_ref().map_or_else(
                    || stake_mortgaged(st, tile, seat),
                    |tiles| tiles.contains(&tile),
                );
                if can_redeem {
                    // Older views have no price table, so fall back to the
                    // ownership/stake gate and let `Match::act` validate the
                    // final affordability. Live views carry the exact gate.
                    out.push(Action::Redeem { tile });
                }
                let can_mortgage = view.mortgageable.as_ref().map_or_else(
                    || stake_can_mortgage(st, tile, seat),
                    |tiles| tiles.contains(&tile),
                );
                if can_mortgage {
                    out.push(Action::Mortgage { tiles: vec![tile] });
                }
            }
        }
    }
    if st.can_end_here {
        out.push(Action::Decline);
    }
    if st
        .players
        .get(seat)
        .is_some_and(|p| p.over_hand(view.hand.len()))
    {
        out.extend(
            view.hand
                .iter()
                .cloned()
                .map(|card| Action::Discard { card }),
        );
    }
    out
}

fn owns(st: &MatchState, tile: usize, seat: usize) -> bool {
    st.owners.get(tile).copied() == Some(seat as i32)
        || st
            .co_owners
            .get(tile)
            .is_some_and(|owners| owners.contains(&(seat as i32)))
}

fn stake_mortgaged(st: &MatchState, tile: usize, seat: usize) -> bool {
    if !owns(st, tile, seat) {
        return false;
    }
    if st
        .co_owners
        .get(tile)
        .is_some_and(|owners| !owners.is_empty())
    {
        st.co_mortgaged
            .get(tile)
            .is_some_and(|owners| owners.contains(&(seat as i32)))
    } else {
        st.mortgaged.get(tile).copied().unwrap_or(false)
    }
}

fn stake_can_mortgage(st: &MatchState, tile: usize, seat: usize) -> bool {
    if !owns(st, tile, seat) {
        return false;
    }
    if st
        .co_owners
        .get(tile)
        .is_some_and(|owners| !owners.is_empty())
    {
        !st.co_mortgaged
            .get(tile)
            .is_some_and(|owners| owners.contains(&(seat as i32)))
    } else {
        !st.mortgaged.get(tile).copied().unwrap_or(false)
    }
}

fn full_prompt_actions(st: &MatchState, p: &MatchPrompt, seat: usize) -> Vec<Action> {
    let mut out = Vec::new();
    match p.kind.as_str() {
        "auction" => {
            out.push(Action::Bid { amount: -1 });
            if p.bidder == seat as i32 {
                return out;
            }
            let min = if p.bid <= 0 { 100 } else { p.bid + 100 };
            let money = st.players.get(seat).map_or(0, |p| p.money);
            for amount in (min..=money).step_by(100) {
                out.push(Action::Bid { amount });
            }
        }
        "money" => {
            out.extend((0..=p.price.max(0)).map(|amount| Action::Money { amount }));
        }
        "mortgage" => {
            if !p.options.is_empty() {
                // The optional mortgage's cancel answer is value 1; the
                // selected-deed answers use value 0 and `cards`.
                out.push(Action::Answer { index: 1 });
            }
            let deeds: Vec<usize> = p
                .items
                .iter()
                .filter_map(|s| s.parse::<usize>().ok())
                .filter(|&t| owns(st, t, seat))
                .collect();
            let n = deeds.len();
            let Some(limit) = 1u128.checked_shl(n as u32) else {
                return out;
            };
            for mask in 0..limit {
                let tiles: Vec<usize> = deeds
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| mask & (1u128 << i) != 0)
                    .map(|(_, tile)| *tile)
                    .collect();
                // The view has no price table; the engine checks the final
                // mortgage sum. Do not invent prices or apply a bot reserve.
                if !tiles.is_empty() || p.bid <= 0 {
                    out.push(Action::Mortgage { tiles });
                }
            }
        }
        "tile" => {
            out.extend((0..p.items.len()).map(|index| Action::Pick {
                index: index as i32,
            }));
            out.push(Action::Pick {
                index: p.items.len() as i32,
            });
        }
        "pick" => {
            out.extend((0..p.items.len()).map(|index| Action::Pick {
                index: index as i32,
            }));
        }
        "mulligan" | "choice" => {
            if p.kind == "choice" && p.title.key.as_ref() == "ask.counteract.title" {
                out.extend((0..p.options.len()).map(|index| counteract_action(p, index as i32)));
                if out.is_empty() {
                    out.push(Action::Counteract { card: None });
                }
            } else {
                out.extend((0..p.options.len()).map(|index| Action::Answer {
                    index: index as i32,
                }));
            }
        }
        "multi" => {
            let n = p.options.len().min(31);
            let want = p.count.max(0) as usize;
            if n == 0 || want > n {
                return out;
            }
            let mut mask = if want == 0 { 0 } else { (1u32 << want) - 1 };
            let limit = 1u32 << n;
            while mask < limit {
                out.push(Action::Answer { index: mask as i32 });
                let c = mask & mask.wrapping_neg();
                let r = mask.wrapping_add(c);
                if r == 0 || r >= limit {
                    break;
                }
                mask = (((r ^ mask) >> 2) / c) | r;
            }
        }
        _ => {}
    }
    out
}

/// Is this prompt's kind one the search branches on?
pub fn searchable_prompt(p: &MatchPrompt) -> bool {
    match p.kind.as_str() {
        "auction" | "mortgage" | "tile" | "pick" | "multi" => true,
        "choice" => {
            let n = p.options.len();
            if n <= 1 {
                return false;
            }
            let title = p.title.key.as_ref();
            // Force-buy / buy / build offers, counteraction chains, and non-trivial
            // choices (pay / target / card-rule prompts) are all searched.
            // Mulligan and other 2-option defaults fall out via the caller's
            // heuristic when the list comes back empty... they don't: keep
            // mulligan out explicitly.
            if title == "ask.mulligan.title" {
                return false;
            }
            true
        }
        _ => false,
    }
}

fn turn_actions(
    data: &GameData,
    st: &MatchState,
    hand: &[String],
    playable: &[bool],
    estimated_cost: &[i32],
    seat: usize,
) -> Vec<Action> {
    let mut out = Vec::new();
    if st.step == stage::OPS {
        // Card plays only; the roll / end is the heuristic's one sensible move.
        let money = st.players.get(seat).map(|p| p.money).unwrap_or(0);
        // The seat's `StrategyParams` (`docs/BOT.md` §3.8): the card-play
        // reserve is the default `BUY_RESERVE`, or the card's own floor.
        let params = game_core::strategy::for_seat(data, st, seat);
        for (i, c) in hand.iter().enumerate() {
            if !playable.get(i).copied().unwrap_or(true) {
                continue;
            }
            let est = estimated_cost.get(i).copied().unwrap_or(0);
            if est > 0 && money - est < params.play_card_reserve_for(c) {
                continue;
            }
            out.push(Action::Play { card: c.clone() });
        }
        return out;
    }
    if st.step == stage::END {
        // Buy / build are settle-prompt answers (`Action::Answer` via
        // `prompt_actions`), never turn acts. The END surface is just end.
        //
        // A/B: `BOT_STRENGTH_AB_NO_DECLINE` drops the option entirely;
        // `BOT_STRENGTH_AB_NO_GATES` drops the `can_end_here` half of the gate
        // (it also drops the roll/end gates -- see [`ab_on`]).
        if !ab_on("BOT_STRENGTH_AB_NO_DECLINE")
            && (st.can_end_here || ab_on("BOT_STRENGTH_AB_NO_GATES"))
        {
            out.push(Action::Decline);
        }
    }
    out
}

/// The card id a counteraction offer option declares (`Arg::Card` on the option's
/// `ask.counteract.play` label -- the same read `cx::option_card` makes).
/// `MatchPrompt::card` is the *answered* link's card, not the offered one, so
/// the per-option label is the only place an offered card id lives.
pub fn option_card_id(m: &game_core::msg::Msg) -> Option<String> {
    match m.args.get("card") {
        Some(game_core::msg::Arg::Card(id)) => Some(id.clone()),
        _ => None,
    }
}

/// The abstracted action for a counteraction offer's option index (`None` = the
/// fallback's skip). One action per offered card, so the search can branch on
/// *which* card to declare.
pub fn counteract_action(p: &MatchPrompt, index: i32) -> Action {
    // Sayo's distance choice carries source metadata for the heuristic, but
    // +1 and +2 must remain separate choices before a source is declared.
    if p.text.key() == "ask.counteract.move_extension" {
        return Action::Answer {
            index: if index < 0 { p.fallback } else { index },
        };
    }
    if index < 0 || index == p.fallback {
        return Action::Counteract { card: None };
    }
    match p.options.get(index as usize).and_then(option_card_id) {
        Some(id) => Action::Counteract { card: Some(id) },
        // An option with no card id cannot name a declaration; treat it as the
        // skip rather than inventing a card.
        None => Action::Counteract { card: None },
    }
}

/// The `act` option index for a counteraction declaration: the offer whose label names
/// `card`, else the first non-fallback option, else the fallback.
fn counteract_option_index(p: &MatchPrompt, card: &str) -> i32 {
    if !card.is_empty() {
        if let Some(i) = p
            .options
            .iter()
            .position(|o| option_card_id(o).as_deref() == Some(card))
        {
            return i as i32;
        }
    }
    (0..p.options.len() as i32)
        .find(|&i| i != p.fallback)
        .unwrap_or(p.fallback)
}

fn prompt_actions(data: &GameData, st: &MatchState, p: &MatchPrompt, seat: usize) -> Vec<Action> {
    if !searchable_prompt(p) {
        return Vec::new();
    }
    let mut out = Vec::new();
    match p.kind.as_str() {
        "auction" => {
            out.push(Action::Bid { amount: -1 }); // pass
                                                  // The engine refuses any positive bid from the current top
                                                  // bidder (`err.already_top_bid`, `mod.rs` place_bid): when the
                                                  // auction's `bidder` is us the only legal answer is pass.
            if p.bidder == seat as i32 {
                return out;
            }
            let min = if p.bid <= 0 { 100 } else { p.bid + 100 };
            let money = st.players.get(seat).map(|x| x.money).unwrap_or(0);
            // A few bid levels as fractions of the quoted worth / price
            // (`docs/BOT.md` §3.4). Own worth is hidden in `aiAnswer.worth`;
            // the quoted price is the public scale. The engine floors bids to
            // 100 (`place_bid`), so generate round levels only. The 3/4 level
            // and the cash margin are the seat's `StrategyParams`
            // (`docs/BOT.md` §3.8, defaults `750` / `1000` = the old literals).
            let params = game_core::strategy::for_seat(data, st, seat);
            let frac = params.bid_frac_milli as i64;
            let base = if p.tile >= 0 {
                purchase::quote_native(data, st, p.tile as usize).max(0)
            } else {
                // No tile on the prompt: the quoted price the engine put on
                // the ask (MatchPrompt::price), else 0.
                p.price.max(0)
            };
            for a in [
                min,
                min + 100,
                ((base as i64 * frac / 1000) as i32 / 100 * 100).max(min / 100 * 100),
                (base / 100 * 100).max(min / 100 * 100),
                money.saturating_sub(params.auction_cash_margin.max(0)),
            ] {
                let a = (a / 100 * 100).max(min);
                if a >= min && a <= money {
                    out.push(Action::Bid { amount: a });
                }
            }
            out.sort_by_key(|a| match a {
                Action::Bid { amount } => *amount,
                _ => 0,
            });
            out.dedup();
        }
        "mortgage" => {
            // Subsets via the heuristic's order (most valuable deeds first).
            let mut deeds: Vec<(usize, i32)> = p
                .items
                .iter()
                .filter_map(|s| s.parse::<usize>().ok())
                .filter(|&t| st.owners.get(t).copied().unwrap_or(-1) == seat as i32)
                .map(|t| {
                    let price = data.tiles.get(t).map(|x| x.price).unwrap_or(0);
                    (t, price)
                })
                .collect();
            deeds.sort_by_key(|&(_, price)| std::cmp::Reverse(price));
            let need = p.bid;
            let mut acc = Vec::new();
            let mut sum = 0;
            for (t, price) in deeds {
                acc.push(t);
                sum += price / 2;
                if sum >= need {
                    out.push(Action::Mortgage { tiles: acc.clone() });
                    if out.len() >= 3 {
                        break;
                    }
                }
            }
            // No subset reaches the need: offer nothing rather than a set the
            // engine would refuse (`err.mortgage_short`) -- the heuristic /
            // engine's auto-mortgage path handles a raise the deeds cannot
            // cover.
        }
        "tile" => {
            // Agent picks (and plain tile picks): one action per item + none.
            for i in 0..p.items.len() {
                out.push(Action::Pick { index: i as i32 });
            }
            out.push(Action::Pick {
                index: p.items.len() as i32,
            });
        }
        "pick" => {
            for i in 0..p.items.len() {
                out.push(Action::Pick { index: i as i32 });
            }
        }
        "choice" => {
            let title = p.title.key.as_ref();
            if title == "ask.counteract.title" {
                // counteraction offer: one declaration per offered card (the option
                // label names it -- `MatchPrompt::card` is the answered link,
                // not the offer), plus the fallback's skip.
                for i in 0..p.options.len() {
                    out.push(counteract_action(p, i as i32));
                }
                if out.is_empty() {
                    out.push(Action::Counteract { card: None });
                }
            } else {
                // buy / build / force-buy offers and other non-trivial choices.
                for i in 0..p.options.len() {
                    out.push(Action::Answer { index: i as i32 });
                }
            }
        }
        "multi" => {
            // One action per valid bitmask of exactly `count` options. The
            // answer is the mask itself (`Action::Answer` already sends it as
            // `value`). Cap the fan-out so a wide multi cannot explode the
            // search -- past the cap just offer the valid fallback mask.
            let n = p.options.len().min(31) as u32;
            let want = (p.count as u32).clamp(1, n.max(1));
            let mut emitted = 0usize;
            if n > 0 && want <= n {
                // Enumerate masks with popcount == want, lowest first
                // (Gosper's hack).
                let mut mask = (1u32 << want) - 1;
                let limit = 1u32 << n;
                while mask < limit && emitted < 32 {
                    out.push(Action::Answer { index: mask as i32 });
                    emitted += 1;
                    let c = mask & mask.wrapping_neg();
                    let r = mask.wrapping_add(c);
                    if r == 0 || r >= limit {
                        break;
                    }
                    mask = (((r ^ mask) >> 2) / c) | r;
                }
            }
            if emitted == 0 {
                out.push(Action::Answer {
                    index: p.fallback.max(0),
                });
            }
        }
        _ => {}
    }
    out
}

/// Hand cards the engine would let `seat` play right now (from the view's
/// `playable` flags, parallel to `hand`).
pub fn playable_cards(hand: &[String], playable: &[bool]) -> Vec<String> {
    hand.iter()
        .enumerate()
        .filter(|(i, _)| playable.get(*i).copied().unwrap_or(true))
        .map(|(_, c)| c.clone())
        .collect()
}

/// Turn the abstracted action into the public `act` command.
pub fn to_net_message(action: &Action, st: &MatchState, seat: usize) -> game_core::net::NetMessage {
    use game_core::net::NetMessage;
    match action {
        Action::Play { card } => NetMessage {
            act: "play".into(),
            card: card.clone(),
            ..Default::default()
        },
        Action::Decline => NetMessage::act("end"),
        Action::Answer { index } => NetMessage {
            act: "answer".into(),
            prompt: st.prompt.id,
            value: *index,
            ..Default::default()
        },
        Action::Bid { amount } => NetMessage {
            act: "answer".into(),
            prompt: st.prompt.id,
            value: *amount,
            ..Default::default()
        },
        Action::Counteract { card } => {
            let p = &st.prompt;
            let value = match card {
                None => p.fallback,
                // The offer whose label names this card -- never "whichever
                // declaration happens to be first".
                Some(id) => counteract_option_index(p, id),
            };
            NetMessage {
                act: "answer".into(),
                prompt: p.id,
                value,
                cards: card.clone().into_iter().collect(),
                ..Default::default()
            }
        }
        Action::Pick { index } => {
            let p = &st.prompt;
            if p.kind == "pick" || p.kind == "mortgage" {
                // A single-item pick for the `pick` surface: the card list.
                let mut cards = Vec::new();
                if let Some(c) = p.items.get(*index as usize) {
                    cards.push(c.clone());
                }
                NetMessage {
                    act: "answer".into(),
                    prompt: p.id,
                    value: 0,
                    cards,
                    ..Default::default()
                }
            } else {
                NetMessage {
                    act: "answer".into(),
                    prompt: p.id,
                    value: *index,
                    ..Default::default()
                }
            }
        }
        Action::Mortgage { tiles } => {
            if st.prompt.id == 0 {
                NetMessage {
                    act: "mortgage".into(),
                    value: tiles.first().copied().unwrap_or(0) as i32,
                    ..Default::default()
                }
            } else {
                NetMessage {
                    act: "answer".into(),
                    prompt: st.prompt.id,
                    value: 0,
                    cards: tiles.iter().map(|t| t.to_string()).collect(),
                    ..Default::default()
                }
            }
        }
        Action::Roll => NetMessage::act("roll"),
        Action::Discard { card } => NetMessage {
            act: "discard".into(),
            card: card.clone(),
            ..Default::default()
        },
        Action::Skill { card } => NetMessage {
            act: "skill".into(),
            card: card.clone(),
            ..Default::default()
        },
        Action::Redeem { tile } => NetMessage {
            act: "redeem".into(),
            value: *tile as i32,
            ..Default::default()
        },
        Action::Vote { yes } => NetMessage {
            act: "vote".into(),
            value: i32::from(*yes),
            ..Default::default()
        },
        Action::Money { amount } => NetMessage {
            act: "answer".into(),
            prompt: st.prompt.id,
            value: *amount,
            ..Default::default()
        },
    }
    .with_seat(seat)
}

/// Map a recorded public command back to an action. Prompt answers are
/// interpreted using the prompt that was live when the command was recorded;
/// in particular, `Answer` and `Pick` are not guessed from `value` alone.
pub fn from_net_message(
    msg: &game_core::net::NetMessage,
    st: &MatchState,
    seat: usize,
) -> Option<Action> {
    let _ = seat;
    match msg.act.as_str() {
        "play" => Some(Action::Play {
            card: msg.card.clone(),
        }),
        "roll" | "diceRollBefore" => Some(Action::Roll),
        "end" => Some(Action::Decline),
        "discard" => Some(Action::Discard {
            card: msg.card.clone(),
        }),
        "skill" => Some(Action::Skill {
            card: msg.card.clone(),
        }),
        "redeem" => Some(Action::Redeem {
            tile: usize::try_from(msg.value).ok()?,
        }),
        "mortgage" => Some(Action::Mortgage {
            tiles: vec![usize::try_from(msg.value).ok()?],
        }),
        "vote" => Some(Action::Vote {
            yes: msg.value == 1,
        }),
        "answer" => {
            let p = &st.prompt;
            if p.id == 0 || msg.prompt != p.id {
                return None;
            }
            match p.kind.as_str() {
                "auction" => Some(Action::Bid { amount: msg.value }),
                "money" => Some(Action::Money { amount: msg.value }),
                "mortgage" => {
                    if msg.value == 1 && !p.options.is_empty() {
                        Some(Action::Answer { index: 1 })
                    } else {
                        Some(Action::Mortgage {
                            tiles: msg
                                .cards
                                .iter()
                                .filter_map(|s| s.parse::<usize>().ok())
                                .collect(),
                        })
                    }
                }
                "pick" => {
                    let index = msg
                        .cards
                        .first()
                        .and_then(|card| p.items.iter().position(|item| item == card))
                        .or_else(|| usize::try_from(msg.value).ok())?;
                    Some(Action::Pick {
                        index: index as i32,
                    })
                }
                "tile" => Some(Action::Pick {
                    index: if msg.value < 0 {
                        p.items.len() as i32
                    } else {
                        msg.value
                    },
                }),
                "choice" if p.title.key.as_ref() == "ask.counteract.title" => {
                    Some(counteract_action(p, msg.value))
                }
                "choice" | "mulligan" | "multi" => Some(Action::Answer { index: msg.value }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `NetMessage` has no seat field; the engine takes the seat from `act`'s
/// caller. This trait method keeps the call sites tidy.
trait WithSeat {
    fn with_seat(self, seat: usize) -> Self;
}

impl WithSeat for game_core::net::NetMessage {
    fn with_seat(self, _seat: usize) -> Self {
        self
    }
}

/// Progressive-bias prior per action, in `[0, 1]` (`docs/BOT-RESEARCH` #3).
///
/// Folds the engine's own heuristic signals -- the live prompt's `aiAnswer` /
/// `ai_picked`, the settle-offer thresholds, and the bot-only `estCost` -- into
/// one preference number per abstracted action. The heuristic's own choice
/// gets `1.0`; alternatives get a kind-specific base (card plays are cheaper =
/// better, a counteraction skip is the default). This is *search* guidance only
/// -- never legality, never the answer. `hand` / `estimated_cost` are parallel view
/// columns.
pub fn action_priors(
    data: &GameData,
    st: &MatchState,
    hand: &[String],
    estimated_cost: &[i32],
    ai_answer: Option<&crate::view::AiAnswer>,
    seat: usize,
    actions: &[Action],
) -> Vec<f64> {
    // The seat's `StrategyParams` (`docs/BOT.md` §3.8): the prior constants
    // all read them. Defaults are the old f64s (`800/1000.0 == 0.8` exactly).
    let params = game_core::strategy::for_seat(data, st, seat);
    let preferred = heuristic_preferred(data, st, ai_answer, seat, &params);
    let est_of = |card: &str| -> Option<i32> {
        hand.iter()
            .position(|c| c == card)
            .and_then(|i| estimated_cost.get(i).copied())
    };
    // Cheapest known estCost among the playable cards in this action list.
    let cheapest = actions
        .iter()
        .filter_map(|a| match a {
            Action::Play { card } => est_of(card),
            _ => None,
        })
        .filter(|&c| c > 0)
        .min();
    actions
        .iter()
        .map(|a| {
            if Some(a) == preferred.as_ref() {
                return 1.0;
            }
            match a {
                Action::Decline => {
                    // The heuristic's default at 结束; the settle buy / build
                    // offers are `Action::Answer`, answered at the prompt.
                    if preferred.is_none() {
                        1.0
                    } else {
                        params.prior_alt()
                    }
                }
                Action::Play { card } => {
                    // `ai_picked` / `aiAnswer.picked` marks the heuristic's
                    // preferred cards; cheaper execution cost is better.
                    if ai_answer
                        .map(|a| a.picked.iter().any(|p| p == card))
                        .unwrap_or(false)
                    {
                        return 1.0;
                    }
                    let mut base = params.prior_play_base();
                    match (est_of(card), cheapest) {
                        (Some(c), _) if c <= 0 => base += params.prior_play_bonus(),
                        (Some(c), Some(best)) if best > 0 => {
                            base +=
                                params.prior_play_bonus() * (1.0 - (c as f64 / best.max(c) as f64));
                        }
                        _ => {}
                    }
                    base
                }
                Action::Answer { index } | Action::Pick { index } => {
                    if ai_answer.map(|a| a.answer) == Some(*index) {
                        1.0
                    } else {
                        params.prior_alt()
                    }
                }
                Action::Bid { amount } => {
                    // Closest to the heuristic's auction ceiling (`worth`).
                    let worth = ai_answer.map(|a| a.worth).unwrap_or(0);
                    if worth <= 0 {
                        return params.prior_bid_neutral();
                    }
                    if *amount == worth {
                        return 1.0;
                    }
                    if *amount < 0 {
                        return params.prior_alt(); // pass
                    }
                    let d = (*amount - worth).abs() as f64 / (worth.abs() as f64).max(1.0);
                    (1.0 - d).clamp(params.prior_bid_floor(), params.prior_bid_ceil())
                }
                Action::Counteract { card } => match card {
                    // Skip is the heuristic default unless aiAnswer declares.
                    None => {
                        if ai_answer.is_none()
                            || ai_answer.map(|a| a.answer) == Some(st.prompt.fallback)
                        {
                            params.prior_counter_skip()
                        } else {
                            params.prior_alt()
                        }
                    }
                    Some(_) => {
                        if ai_answer
                            .map(|a| a.picked.iter().any(|p| !p.is_empty()))
                            .unwrap_or(false)
                        {
                            1.0
                        } else {
                            params.prior_counter_declare()
                        }
                    }
                },
                Action::Mortgage { tiles } => {
                    let picked: Vec<String> = tiles.iter().map(|t| t.to_string()).collect();
                    if let Some(a) = ai_answer {
                        if a.picked == picked {
                            return 1.0;
                        }
                    }
                    params.prior_alt()
                }
                Action::Roll
                | Action::Discard { .. }
                | Action::Skill { .. }
                | Action::Redeem { .. }
                | Action::Vote { .. }
                | Action::Money { .. } => params.prior_alt(),
            }
        })
        .collect()
}

/// The engine's own heuristic choice at this decision (the progressive-bias
/// anchor): `aiAnswer` mapped onto an abstracted action for prompts; at 结束
/// the only turn action is Decline (buy / build ride settle `Action::Answer`).
fn heuristic_preferred(
    _data: &GameData,
    st: &MatchState,
    ai_answer: Option<&crate::view::AiAnswer>,
    seat: usize,
    _params: &game_core::strategy::StrategyParams,
) -> Option<Action> {
    if st.prompt.id > 0 && st.prompt.waiting(seat as i32) {
        let a = ai_answer?;
        // A counteraction offer maps through the per-option card label; the generic
        // path only sees `MatchPrompt::card` (the answered link).
        if st.prompt.title.key.as_ref() == "ask.counteract.title" {
            return Some(counteract_action(&st.prompt, a.answer));
        }
        return crate::sim::ai_answer_to_action(st, a, seat);
    }
    if st.step == stage::END {
        return Some(Action::Decline);
    }
    None
}

/// What to answer without searching (`docs/BOT.md` §3.4, "trivial decisions").
#[derive(Debug, Clone, PartialEq)]
pub enum Trivial {
    /// Exactly one legal action -- it is forced, so the search cannot improve
    /// on it. Answer it directly.
    Forced(Action),
    /// A low-stakes menu (see [`is_low_stakes`]); the engine's heuristic
    /// answers, same as an empty action list.
    LowStakes,
}

/// Should the search skip this root entirely? Conservative importance test
/// (`docs/BOT.md` §3.4):
///
/// * **one legal action** -- the choice is forced; searching only re-discovers
///   it. This alone is 27–34% of searched bot CPU (`bot_cpu` §6).
/// * **no money / ownership / card-cost consequence** -- every candidate is a
///   decline / auction pass / counteraction skip. The search cannot buy anything the
///   heuristic does not already know. (The "all priors identical" alternative
///   is deliberately *not* used on its own: two equal-prior card plays still
///   differ tactically, so it is only a skip when the menu is already free.)
///
/// Always keeps the full search for settle buy / build / force-buy offers /
/// auctions with a real bid / counteraction declarations / card plays / agent picks /
/// tile choices / mortgages -- anything that moves money, ownership or cards.
pub fn trivial_decision(actions: &[Action]) -> Option<Trivial> {
    // A/B: `BOT_STRENGTH_AB_NO_FASTPATH` turns the whole skip off (the pre-C1
    // behaviour: every root with ≥1 action is searched);
    // `BOT_STRENGTH_AB_NO_LOWSTAKES` keeps only the forced single-action skip.
    if ab_on("BOT_STRENGTH_AB_NO_FASTPATH") {
        return match actions.len() {
            0 => Some(Trivial::LowStakes), // the empty list is not a search
            _ => None,
        };
    }
    match actions.len() {
        0 => Some(Trivial::LowStakes), // caller answers with the heuristic
        1 => Some(Trivial::Forced(actions[0].clone())),
        _ if !ab_on("BOT_STRENGTH_AB_NO_LOWSTAKES") && is_low_stakes(actions) => {
            Some(Trivial::LowStakes)
        }
        _ => None,
    }
}

/// Does this abstracted action move money, ownership, or spend a card?
fn has_stakes(a: &Action) -> bool {
    match a {
        Action::Decline => false,
        Action::Bid { amount } => *amount > 0,
        Action::Counteract { card: None } => false,
        Action::Counteract { card: Some(_) } => true,
        // Offers (settle buy / build / force-buy) commit money on the
        // non-fallback option; treat any offer as staked -- the fallback alone
        // would have been a 1-action root.
        Action::Answer { .. } => true,
        // Agent picks and tile choices are searched by design.
        Action::Pick { .. } => true,
        // A card play moves the board even at estCost 0.
        Action::Play { .. } => true,
        Action::Mortgage { .. } => true,
        Action::Roll => false,
        Action::Discard { .. } => true,
        Action::Skill { .. } => true,
        Action::Redeem { .. } => true,
        Action::Vote { .. } => false,
        Action::Money { .. } => true,
    }
}

fn is_low_stakes(actions: &[Action]) -> bool {
    !actions.is_empty() && actions.iter().all(|a| !has_stakes(a))
}
