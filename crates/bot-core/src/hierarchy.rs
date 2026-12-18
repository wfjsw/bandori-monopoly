//! Hierarchical action descriptors shared by policy features and tooling.
//!
//! The engine still owns legality. This module only describes an action as
//! kind, object, parameter and target; it never invents a new command.

use crate::action::Action;

pub const HIERARCHY_FEATURE_WIDTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Play,
    Decline,
    Answer,
    Bid,
    Counteract,
    Pick,
    Mortgage,
    Roll,
    Discard,
    Skill,
    Redeem,
    Vote,
    Money,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDescriptor {
    pub kind: ActionKind,
    pub object: Option<String>,
    pub parameter: i32,
    pub target: Option<usize>,
}

pub fn descriptor(action: &Action) -> ActionDescriptor {
    match action {
        Action::Play { card } => ActionDescriptor {
            kind: ActionKind::Play,
            object: Some(card.clone()),
            parameter: 0,
            target: None,
        },
        Action::Decline => ActionDescriptor {
            kind: ActionKind::Decline,
            object: None,
            parameter: 0,
            target: None,
        },
        Action::Answer { index } => ActionDescriptor {
            kind: ActionKind::Answer,
            object: None,
            parameter: *index,
            target: Some(*index as usize),
        },
        Action::Bid { amount } => ActionDescriptor {
            kind: ActionKind::Bid,
            object: None,
            parameter: *amount,
            target: None,
        },
        Action::Counteract { card } => ActionDescriptor {
            kind: ActionKind::Counteract,
            object: card.clone(),
            parameter: 0,
            target: None,
        },
        Action::Pick { index } => ActionDescriptor {
            kind: ActionKind::Pick,
            object: None,
            parameter: *index,
            target: Some(*index as usize),
        },
        Action::Mortgage { tiles } => ActionDescriptor {
            kind: ActionKind::Mortgage,
            object: None,
            parameter: tiles.len() as i32,
            target: tiles.first().copied(),
        },
        Action::Roll => ActionDescriptor {
            kind: ActionKind::Roll,
            object: None,
            parameter: 0,
            target: None,
        },
        Action::Discard { card } => ActionDescriptor {
            kind: ActionKind::Discard,
            object: Some(card.clone()),
            parameter: 0,
            target: None,
        },
        Action::Skill { card } => ActionDescriptor {
            kind: ActionKind::Skill,
            object: Some(card.clone()),
            parameter: 0,
            target: None,
        },
        Action::Redeem { tile } => ActionDescriptor {
            kind: ActionKind::Redeem,
            object: None,
            parameter: *tile as i32,
            target: Some(*tile),
        },
        Action::Vote { yes } => ActionDescriptor {
            kind: ActionKind::Vote,
            object: None,
            parameter: i32::from(*yes),
            target: None,
        },
        Action::Money { amount } => ActionDescriptor {
            kind: ActionKind::Money,
            object: None,
            parameter: *amount,
            target: None,
        },
    }
}

/// [object type, object identity, parameter, target] in fixed-width form.
pub fn hierarchy_features(action: &Action) -> [f64; HIERARCHY_FEATURE_WIDTH] {
    let descriptor = descriptor(action);
    let object_type = if descriptor.object.is_some() {
        1.0
    } else if descriptor.target.is_some() {
        2.0
    } else {
        0.0
    };
    let object = descriptor
        .object
        .as_deref()
        .map(crate::model::card_number)
        .or_else(|| descriptor.target.map(|target| target as f64 / 60.0))
        .unwrap_or(0.0);
    [
        object_type,
        object,
        descriptor.parameter as f64 / 10_000.0,
        descriptor.target.map_or(0.0, |target| target as f64 / 60.0),
    ]
}

/// Search only the actions that can materially change the game state.
pub fn high_value_action(action: &Action) -> bool {
    matches!(
        action,
        Action::Play { .. }
            | Action::Answer { .. }
            | Action::Bid { .. }
            | Action::Counteract { .. }
            | Action::Pick { .. }
            | Action::Mortgage { .. }
            | Action::Skill { .. }
            | Action::Redeem { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_cover_card_and_target_actions() {
        let play = descriptor(&Action::Play {
            card: "card".into(),
        });
        assert_eq!(play.kind, ActionKind::Play);
        assert_eq!(play.object.as_deref(), Some("card"));
        let answer = descriptor(&Action::Answer { index: 2 });
        assert_eq!(answer.target, Some(2));
        assert_eq!(hierarchy_features(&Action::Answer { index: 2 }).len(), 4);
    }

    #[test]
    fn search_gate_delegates_routine_actions() {
        assert!(high_value_action(&Action::Play {
            card: "card".into()
        }));
        assert!(high_value_action(&Action::Redeem { tile: 2 }));
        assert!(!high_value_action(&Action::Roll));
        assert!(!high_value_action(&Action::Decline));
    }
}
