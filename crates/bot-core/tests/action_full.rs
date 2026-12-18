use std::sync::Arc;

use bot_core::action::{self, Action};
use bot_core::SeatView;
use game_core::data::{GameData, Roster};
use game_core::msg::Msg;
use game_core::net::NetMessage;
use game_core::state::{key, stage, MatchPlayer, MatchPrompt, MatchState, SkillAction};

fn data() -> Arc<GameData> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let roster = Roster::from_fixture(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../game-core/tests/fixtures/roster.json"),
        )
        .expect("roster fixture"),
    )
    .expect("roster fixture parses");
    Arc::new(
        GameData::load(
            |f| std::fs::read_to_string(dir.join(f)).map_err(|e| e.to_string()),
            roster,
        )
        .unwrap(),
    )
}

fn play_view() -> SeatView {
    let mut state = MatchState::default();
    state.phase = "play".into();
    state.turn = 0;
    state.step = stage::OPS;
    state.players = vec![MatchPlayer::default()];
    SeatView {
        state,
        you: 1,
        player_id: 0,
        ..Default::default()
    }
}

fn prompt_view(kind: &str) -> SeatView {
    let mut view = play_view();
    view.state.prompt = MatchPrompt {
        id: 9,
        kind: kind.into(),
        players: vec![0],
        answers: vec![-1],
        ..Default::default()
    };
    view
}

#[test]
fn full_turn_has_roll_and_each_overhand_discard() {
    let mut view = play_view();
    view.state.can_roll_here = true;
    view.state.players[0].state_set(key::HAND_LIMIT, 1);
    view.hand = vec!["card.a".into(), "card.b".into()];
    view.playable = vec![false, false];

    let actions = action::legal_actions_full(&view, 0);
    assert!(actions.contains(&Action::Roll), "roll: {actions:?}");
    assert!(actions.contains(&Action::Discard {
        card: "card.a".into()
    }));
    assert!(actions.contains(&Action::Discard {
        card: "card.b".into()
    }));
    assert!(!actions.contains(&Action::Play {
        card: "card.a".into()
    }));
    assert_eq!(
        action::to_net_message(&Action::Roll, &view.state, 0).act,
        "roll"
    );
    assert_eq!(
        action::to_net_message(
            &Action::Discard {
                card: "card.a".into()
            },
            &view.state,
            0,
        )
        .act,
        "discard"
    );
}

#[test]
fn full_turn_has_enabled_skill_and_redeem() {
    let mut view = play_view();
    let skill = "skill:hero:charge".to_string();
    view.skills = vec![SkillAction {
        id: skill.clone(),
        enabled: true,
        ..Default::default()
    }];
    view.state.owners = vec![0];
    view.state.mortgaged = vec![true];
    view.redeemable = Some(vec![0]);

    let actions = action::legal_actions_full(&view, 0);
    assert!(actions.contains(&Action::Skill {
        card: skill.clone()
    }));
    assert!(actions.contains(&Action::Redeem { tile: 0 }));
    let skill_msg = action::to_net_message(
        &Action::Skill {
            card: skill.clone(),
        },
        &view.state,
        0,
    );
    assert_eq!(skill_msg.act, "skill");
    assert_eq!(skill_msg.card, skill);
    let redeem_msg = action::to_net_message(&Action::Redeem { tile: 0 }, &view.state, 0);
    assert_eq!(redeem_msg.act, "redeem");
    assert_eq!(redeem_msg.value, 0);
}

#[test]
fn full_play_ignores_estimated_cost_reserve() {
    let data = data();
    let mut view = play_view();
    view.hand = vec!["expensive".into()];
    view.playable = vec![true];
    view.estimated_cost = vec![10_000];
    view.state.players[0].money = 0;

    let search = action::legal_actions_with_cost(
        &data,
        &view.state,
        &view.hand,
        &view.playable,
        &view.estimated_cost,
        0,
    );
    assert!(!search.contains(&Action::Play {
        card: "expensive".into()
    }));
    let full = action::legal_actions_full(&view, 0);
    assert!(full.contains(&Action::Play {
        card: "expensive".into()
    }));
}

#[test]
fn full_money_and_mulligan_are_not_folded() {
    let mut money = prompt_view("money");
    money.state.prompt.price = 3;
    let money_actions = action::legal_actions_full(&money, 0);
    assert_eq!(
        money_actions
            .iter()
            .filter(|a| matches!(a, Action::Money { .. }))
            .collect::<Vec<_>>(),
        vec![
            &Action::Money { amount: 0 },
            &Action::Money { amount: 1 },
            &Action::Money { amount: 2 },
            &Action::Money { amount: 3 },
        ]
    );
    assert!(action::legal_actions(&data(), &money.state, &[], &[], 0).is_empty());

    let mut mulligan = prompt_view("mulligan");
    mulligan.state.prompt.options = vec![Msg::new("keep"), Msg::new("redo")];
    let mulligan_actions = action::legal_actions_full(&mulligan, 0);
    assert!(mulligan_actions.contains(&Action::Answer { index: 0 }));
    assert!(mulligan_actions.contains(&Action::Answer { index: 1 }));
    assert!(action::legal_actions(&data(), &mulligan.state, &[], &[], 0).is_empty());
}

#[test]
fn full_open_vote_has_yes_and_no() {
    let mut view = play_view();
    view.state.vote.id = 1;
    view.state.vote.players = vec![0];
    view.state.vote.answers = vec![-1];
    let actions = action::legal_actions_full(&view, 0);
    assert!(actions.contains(&Action::Vote { yes: true }));
    assert!(actions.contains(&Action::Vote { yes: false }));
}

#[test]
fn from_net_message_roundtrips_direct_actions_and_prompt_answers() {
    let mut state = play_view().state;
    let direct = [
        Action::Play {
            card: "card.a".into(),
        },
        Action::Roll,
        Action::Discard {
            card: "card.a".into(),
        },
        Action::Skill {
            card: "skill:hero:charge".into(),
        },
        Action::Redeem { tile: 4 },
        Action::Vote { yes: true },
        Action::Vote { yes: false },
    ];
    for action in direct {
        let msg = action::to_net_message(&action, &state, 0);
        assert_eq!(action::from_net_message(&msg, &state, 0), Some(action));
    }

    state.prompt = MatchPrompt {
        id: 12,
        kind: "auction".into(),
        players: vec![0],
        answers: vec![-1],
        ..Default::default()
    };
    let bid = NetMessage {
        act: "answer".into(),
        prompt: 12,
        value: 250,
        ..Default::default()
    };
    assert_eq!(
        action::from_net_message(&bid, &state, 0),
        Some(Action::Bid { amount: 250 })
    );

    state.prompt.kind = "choice".into();
    state.prompt.options = vec![Msg::new("yes"), Msg::new("no")];
    let answer = NetMessage {
        act: "answer".into(),
        prompt: 12,
        value: 1,
        ..Default::default()
    };
    assert_eq!(
        action::from_net_message(&answer, &state, 0),
        Some(Action::Answer { index: 1 })
    );

    state.prompt.kind = "money".into();
    state.prompt.price = 3;
    assert_eq!(
        action::from_net_message(&answer, &state, 0),
        Some(Action::Money { amount: 1 })
    );

    state.prompt.kind = "pick".into();
    state.prompt.items = vec!["card.a".into(), "card.b".into()];
    let pick = NetMessage {
        act: "answer".into(),
        prompt: 12,
        cards: vec!["card.b".into()],
        ..Default::default()
    };
    assert_eq!(
        action::from_net_message(&pick, &state, 0),
        Some(Action::Pick { index: 1 })
    );
}
