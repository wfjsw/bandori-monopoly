//! Persona playbooks and small, multiplicative action priors.
//!
//! A playbook uses only the public [`SeatView`]: persona, cards already played
//! this turn, and the current hand. It never inspects a hidden game state.

use serde::Deserialize;

use crate::{Action, SeatView};

const MIN_PRIOR: f64 = 1e-6;

/// A collection of persona playbooks.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PlaybookSet {
    pub playbooks: Vec<Playbook>,
}

/// Action preferences for one or more personas.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Playbook {
    /// An empty list is a wildcard.
    pub personas: Vec<String>,
    pub combos: Vec<ComboRule>,
    pub action_weights: Vec<ActionWeight>,
}

/// A bonus for the next card in a public sequence.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ComboRule {
    pub name: String,
    pub sequence: Vec<String>,
    pub weight: f64,
}

/// A bonus for an action kind, optionally restricted to one card.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ActionWeight {
    pub kind: String,
    pub card: Option<String>,
    pub weight: f64,
}

impl PlaybookSet {
    /// Parse a playbook set and validate every configured weight.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let set: Self = serde_json::from_str(json)
            .map_err(|error| format!("invalid playbook JSON: {error}"))?;
        for playbook in &set.playbooks {
            for combo in &playbook.combos {
                validate_weight(combo.weight, &combo.name)?;
            }
            for action in &playbook.action_weights {
                validate_weight(action.weight, &action.kind)?;
            }
        }
        Ok(set)
    }

    /// Select the first persona-specific playbook, then the first wildcard.
    pub fn for_view(&self, view: &SeatView) -> Option<&Playbook> {
        let persona = &view.me().persona;
        self.playbooks
            .iter()
            .find(|playbook| playbook.personas.iter().any(|p| p == persona))
            .or_else(|| {
                self.playbooks
                    .iter()
                    .find(|playbook| playbook.personas.is_empty())
            })
    }

    /// The multiplicative prior for one action, or `1.0` when no rule matches.
    pub fn prior(&self, view: &SeatView, action: &Action) -> f64 {
        let Some(playbook) = self.for_view(view) else {
            return 1.0;
        };

        let kind = action_kind(action);
        let card = action_card(action);
        let mut prior = 1.0;
        for weight in &playbook.action_weights {
            if weight.kind.eq_ignore_ascii_case(kind)
                && weight
                    .card
                    .as_deref()
                    .is_none_or(|expected| card == Some(expected))
            {
                prior *= weight.weight;
            }
        }

        if let Action::Play { card } = action {
            if view.hand.iter().any(|held| held == card) {
                for combo in &playbook.combos {
                    let Some(next) = combo
                        .sequence
                        .strip_prefix(view.played.as_slice())
                        .and_then(|remaining| remaining.first())
                    else {
                        continue;
                    };
                    if next == card {
                        prior *= combo.weight;
                    }
                }
            }
        }

        // Keep direct construction (without from_json) useful as well, and
        // prevent underflow from turning a tiny but valid preference into zero.
        prior.max(MIN_PRIOR).min(f64::MAX)
    }

    /// Priors for every action, in the same order as `actions`.
    pub fn priors(&self, view: &SeatView, actions: &[Action]) -> Vec<f64> {
        actions
            .iter()
            .map(|action| self.prior(view, action))
            .collect()
    }
}

fn validate_weight(weight: f64, label: &str) -> Result<(), String> {
    if weight.is_finite() && weight > 0.0 {
        Ok(())
    } else {
        Err(format!("invalid playbook weight for {label}: {weight}"))
    }
}

fn action_kind(action: &Action) -> &'static str {
    match action {
        Action::Play { .. } => "play",
        Action::Decline => "decline",
        Action::Answer { .. } => "answer",
        Action::Bid { .. } => "bid",
        Action::Counteract { .. } => "counteract",
        Action::Pick { .. } => "pick",
        Action::Mortgage { .. } => "mortgage",
        Action::Roll => "roll",
        Action::Discard { .. } => "discard",
        Action::Skill { .. } => "skill",
        Action::Redeem { .. } => "redeem",
        Action::Vote { .. } => "vote",
        Action::Money { .. } => "money",
    }
}

fn action_card(action: &Action) -> Option<&str> {
    match action {
        Action::Play { card } | Action::Discard { card } | Action::Skill { card } => Some(card),
        Action::Counteract { card: Some(card) } => Some(card),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(persona: &str) -> SeatView {
        let mut view = SeatView::default();
        view.state.players.push(Default::default());
        view.state.players[0].persona = persona.to_owned();
        view.player_id = 0;
        view
    }

    fn set(playbooks: Vec<Playbook>) -> PlaybookSet {
        PlaybookSet { playbooks }
    }

    fn weight(kind: &str, weight: f64) -> ActionWeight {
        ActionWeight {
            kind: kind.to_owned(),
            card: None,
            weight,
        }
    }

    #[test]
    fn wildcard_and_persona_match() {
        let playbooks = set(vec![
            Playbook {
                personas: vec![],
                action_weights: vec![weight("decline", 0.5)],
                ..Default::default()
            },
            Playbook {
                personas: vec!["specific".into()],
                action_weights: vec![weight("decline", 2.0)],
                ..Default::default()
            },
        ]);
        let wildcard = view("other");
        let specific = view("specific");
        assert!(playbooks.for_view(&wildcard).is_some());
        assert_eq!(playbooks.prior(&wildcard, &Action::Decline), 0.5);
        assert_eq!(playbooks.prior(&specific, &Action::Decline), 2.0);
        assert_eq!(set(vec![]).prior(&wildcard, &Action::Decline), 1.0);
    }

    #[test]
    fn sequence_requires_public_prefix_and_next_card_in_hand() {
        let playbooks = set(vec![Playbook {
            combos: vec![ComboRule {
                name: "combo".into(),
                sequence: vec!["first".into(), "second".into()],
                weight: 3.0,
            }],
            ..Default::default()
        }]);
        let mut current = view("any");
        current.played = vec!["first".into()];
        current.hand = vec!["second".into()];
        let second = Action::Play {
            card: "second".into(),
        };
        assert_eq!(playbooks.prior(&current, &second), 3.0);
        assert_eq!(
            playbooks.priors(&current, &[Action::Decline, second.clone()]),
            vec![1.0, 3.0]
        );

        current.hand.clear();
        assert_eq!(playbooks.prior(&current, &second), 1.0);
        current.played.push("unexpected".into());
        current.hand.push("second".into());
        assert_eq!(playbooks.prior(&current, &second), 1.0);
    }

    #[test]
    fn non_play_action_and_card_restriction() {
        let playbooks = set(vec![Playbook {
            action_weights: vec![
                weight("answer", 0.25),
                ActionWeight {
                    kind: "play".into(),
                    card: Some("chosen".into()),
                    weight: 4.0,
                },
            ],
            ..Default::default()
        }]);
        let current = view("any");
        assert_eq!(
            playbooks.prior(&current, &Action::Answer { index: 1 }),
            0.25
        );
        assert_eq!(
            playbooks.prior(
                &current,
                &Action::Play {
                    card: "chosen".into()
                }
            ),
            4.0
        );
        assert_eq!(
            playbooks.prior(
                &current,
                &Action::Play {
                    card: "other".into()
                }
            ),
            1.0
        );
    }

    #[test]
    fn invalid_weights_are_rejected() {
        for json in [
            r#"{"playbooks":[{"action_weights":[{"kind":"play","weight":0.0}]}]}"#,
            r#"{"playbooks":[{"action_weights":[{"kind":"play","weight":-1.0}]}]}"#,
            r#"{"playbooks":[{"combos":[{"name":"bad","weight":1e400}]}]}"#,
        ] {
            assert!(PlaybookSet::from_json(json).is_err(), "{json}");
        }
        assert!(PlaybookSet::from_json(
            r#"{"playbooks":[{"action_weights":[{"kind":"play","weight":1.0}]}]}"#
        )
        .is_ok());
    }

    #[test]
    fn prior_uses_no_hidden_state() {
        let playbooks = set(vec![Playbook {
            combos: vec![ComboRule {
                name: "combo".into(),
                sequence: vec!["a".into(), "b".into()],
                weight: 2.0,
            }],
            ..Default::default()
        }]);
        let mut first = view("any");
        first.played = vec!["a".into()];
        first.hand = vec!["b".into()];
        let mut second = first.clone();
        second.draw = vec!["hidden".into(), "different".into()];
        assert_eq!(
            playbooks.prior(&first, &Action::Play { card: "b".into() }),
            2.0
        );
        assert_eq!(
            playbooks.prior(&first, &Action::Play { card: "b".into() }),
            playbooks.prior(&second, &Action::Play { card: "b".into() })
        );
    }
}
