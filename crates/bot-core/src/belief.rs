//! A compact, history-conditioned sampling seed for determinization.
//!
//! This is deliberately not a full Bayesian belief model: the public summary
//! only gives the sampler a stable seed. [`BeliefState`] is cheap to copy and
//! contains no information that is not already present in the seat view.

use crate::view::SeatView;

/// Public information used to condition a determinization seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistorySummary {
    pub public_events: u64,
    pub played_cards: u64,
    pub own_money: i64,
    pub own_assets: i64,
    pub opponent_money: i64,
    pub opponent_assets: i64,
    pub seed: u64,
}

impl HistorySummary {
    /// Summarize a view using only its public match history and player records.
    pub fn from_view(view: &SeatView) -> Self {
        let own = usize::try_from(view.player_id)
            .ok()
            .filter(|&seat| seat < view.state.players.len());
        let mut own_money = 0;
        let mut own_assets = 0;
        let mut opponent_money = 0;
        let mut opponent_assets = 0;
        for (seat, player) in view.state.players.iter().enumerate() {
            if own == Some(seat) {
                own_money = i64::from(player.money);
                own_assets = i64::from(player.assets);
            } else {
                opponent_money += i64::from(player.money);
                opponent_assets += i64::from(player.assets);
            }
        }

        // Older frames can carry only playedCount. In current frames the two
        // agree; taking the maximum preserves the known count in either case.
        let played_cards = view
            .played
            .len()
            .max(view.state.played_count.max(0) as usize) as u64;
        let mut history = Self {
            public_events: view.state.events.len() as u64,
            played_cards,
            own_money,
            own_assets,
            opponent_money,
            opponent_assets,
            seed: 0,
        };
        history.seed = stable_seed(view, &history);
        history
    }
}

/// The history-conditioned state used by `determinize_with_belief`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeliefState {
    pub history: HistorySummary,
    pub seed: u64,
}

impl BeliefState {
    pub fn from_view(view: &SeatView) -> Self {
        let history = HistorySummary::from_view(view);
        Self {
            history,
            seed: history.seed,
        }
    }
}

/// FNV-1a over an explicit little-endian, length-prefixed encoding. Unlike
/// `DefaultHasher`, this is stable across processes and platforms.
fn stable_seed(view: &SeatView, history: &HistorySummary) -> u64 {
    let mut hash = Fnv1a::new();
    hash.bytes(b"bot-core/history/v1");
    hash.u64(history.public_events);
    hash.u64(history.played_cards);
    hash.i64(history.own_money);
    hash.i64(history.own_assets);
    hash.i64(history.opponent_money);
    hash.i64(history.opponent_assets);

    // Counts alone would collapse equal-length but different public histories.
    // Mix the event values as well, without exposing any hidden state.
    hash.bytes(b"events");
    for event in view.state.events.iter() {
        hash.i64(i64::from(event.id));
        hash.i64(i64::from(event.player_id));
        hash.i64(i64::from(event.other));
        hash.i64(i64::from(event.value));
        hash.i64(i64::from(event.from));
        hash.i64(i64::from(event.to));
        hash.i64(i64::from(event.dice));
        hash.bytes(event.r#type.as_bytes());
        hash.bytes(event.card.as_bytes());
        hash.bytes(event.kind.as_bytes());
        hash.u64(u64::from(event.negated));
        let msg = serde_json::to_vec(&event.msg).expect("match event message serializes");
        hash.bytes(&msg);
    }
    hash.bytes(b"played");
    for card in &view.played {
        hash.bytes(card.as_bytes());
    }
    hash.finish()
}

struct Fnv1a(u64);

impl Fnv1a {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    fn u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    fn i64(&mut self, value: i64) {
        self.write(&value.to_le_bytes());
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.u64(bytes.len() as u64);
        self.write(bytes);
    }

    fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use game_core::data::{GameData, Roster};
    use game_core::engine::{CardRules, Match, StubRules};
    use game_core::net::RoomMember;
    use game_core::scoring::ScoreWeights;
    use game_core::state::{BotMentality, MatchEvent, MatchPlayer};
    use game_core::MatchMode;

    use super::{BeliefState, HistorySummary};
    use crate::determinize::{determinize_with_belief, DeterminizerRng};
    use crate::SeatView;

    fn view() -> SeatView {
        let mut view = SeatView {
            player_id: 0,
            played: vec!["card-a".into()],
            ..SeatView::default()
        };
        view.state.players = vec![
            MatchPlayer {
                money: 1200,
                assets: 3400,
                ..MatchPlayer::default()
            },
            MatchPlayer {
                money: 800,
                assets: 2000,
                ..MatchPlayer::default()
            },
            MatchPlayer {
                money: -100,
                assets: 500,
                ..MatchPlayer::default()
            },
        ];
        view.state.events = Arc::new(vec![MatchEvent {
            id: 7,
            r#type: "card".into(),
            card: "card-a".into(),
            ..MatchEvent::default()
        }]);
        view
    }

    #[test]
    fn same_public_view_has_same_summary_and_belief() {
        let view = view();
        let first = HistorySummary::from_view(&view);
        let second = HistorySummary::from_view(&view);
        assert_eq!(first, second);
        assert_eq!(first.public_events, 1);
        assert_eq!(first.played_cards, 1);
        assert_eq!(first.own_money, 1200);
        assert_eq!(first.own_assets, 3400);
        assert_eq!(first.opponent_money, 700);
        assert_eq!(first.opponent_assets, 2500);

        let belief = BeliefState::from_view(&view);
        assert_eq!(belief.history, first);
        assert_eq!(belief.seed, first.seed);
        assert_eq!(belief, BeliefState::from_view(&view));
    }

    #[test]
    fn different_public_history_has_different_seed() {
        let view = view();
        let original = HistorySummary::from_view(&view);

        let mut different_event = view.clone();
        Arc::make_mut(&mut different_event.state.events)[0].card = "card-b".into();
        let event_summary = HistorySummary::from_view(&different_event);
        assert_eq!(event_summary.public_events, original.public_events);
        assert_ne!(event_summary.seed, original.seed);

        let mut different_play = view.clone();
        different_play.played.push("card-b".into());
        let play_summary = HistorySummary::from_view(&different_play);
        assert_ne!(play_summary.played_cards, original.played_cards);
        assert_ne!(play_summary.seed, original.seed);
    }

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
                |file| std::fs::read_to_string(dir.join(file)).map_err(|e| e.to_string()),
                roster,
            )
            .unwrap(),
        )
    }

    #[test]
    fn same_belief_seed_reproduces_saved_world_for_two_through_ten_players() {
        let data = data();
        let rules: Arc<dyn CardRules> = Arc::new(StubRules);
        for n in 2..=10 {
            let members: Vec<RoomMember> = (1..=n)
                .map(|id| RoomMember {
                    id: id as i32,
                    player: format!("Bot{id}"),
                    bot: true,
                    mentality: BotMentality::Standard,
                    ..Default::default()
                })
                .collect();
            let mut m = Match::new(
                data.clone(),
                rules.clone(),
                &members,
                17,
                MatchMode::Casual,
                ScoreWeights::default(),
            );
            m.quick_start();
            let member = m.state().players[0].member;
            let view = SeatView::from_match(&m, member);
            let belief = BeliefState::from_view(&view);

            let (first, _) = determinize_with_belief(
                &view,
                &data,
                &rules,
                &mut DeterminizerRng::new(99),
                &belief,
            )
            .unwrap_or_else(|e| panic!("{n} players, first determinization: {e}"));
            let (second, _) = determinize_with_belief(
                &view,
                &data,
                &rules,
                &mut DeterminizerRng::new(99),
                &belief,
            )
            .unwrap_or_else(|e| panic!("{n} players, second determinization: {e}"));
            assert_eq!(first.save(), second.save(), "{n} players");
            assert_eq!(first.state().players.len(), n);
        }
    }
}
