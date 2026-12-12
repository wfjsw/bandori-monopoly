//! Roll transactions: one cast, its windows and its single settlement.
//!
//! A roll is a [`RollTransaction`] on [`World::open_rolls`], carrying the
//! roller, the purpose, the source and every cast. Each cast runs one fixed
//! ladder (design `docs/rulebook/spec/abi/G03-roll-and-prompts.md`):
//!
//! ```text
//! Cast -> diceRollCast -> diceRollBefore -> diceRollAdd -> diceRollValue
//!      -> [diceRollAfter -> diceRollResult] -> Settle -> diceRollSettled
//! ```
//!
//! `diceRollAdd` and `diceRollValue` fold **once**, on the chosen cast, after
//! the last window; the result is cached on the cast. A window write to the
//! running face clears the cache and is treated as a new raw value, so the
//! settle runs at most twice per cast. `diceRollSettled` fires exactly once
//! per transaction.
//!
//! Three call shapes exist: a *join* (a recast on an open move transaction), a
//! *preview* (a raw face for a later move, karaoke's candidates), and a
//! *standalone* move roll (Doll Garden's victim). Effect rolls always open a
//! child transaction and stop at the settlement -- the After/Result pair is
//! Move-only.
//!
//! The transaction stays **in the stack** throughout, because a window body can
//! join it (`roll_recast`) or pick another cast (`roll_pick`). Stages therefore
//! mutate through the stack by id between raises instead of holding a borrow
//! across `self.raise`.

use super::cx::{Flow, PlayCtx};
use super::play::{plan_dice_msg, Move};
use super::rules::{RollSource, Trigger};
use super::world::{FixedFace, RollHistoryEntry, World};
use serde::{Deserialize, Serialize};

/// `RollPurpose::Effect` (card / skill `count`d`sides`).
pub const PURPOSE_EFFECT: i32 = 0;
/// `RollPurpose::Move` (the move plan's dice tables).
pub const PURPOSE_MOVE: i32 = 1;

/// Apply the plan's `min_roll` floor to a move face. A signed roll takes a
/// direction and is never floored (`run_planned_roll`'s end clamp says so).
fn floor_move_face(m: &Move, face: i32) -> i32 {
    match m.min_roll {
        Some(floor) if !m.signed => face.max(floor),
        _ => face,
    }
}

/// One cast of a transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RollCast {
    /// The face as it stands (a window write replaces it).
    pub raw: i32,
    /// `diceRollAdd` + `diceRollValue` applied once. Cleared by a later write
    /// to `raw`.
    pub settled: Option<i32>,
    /// The source this cast was made with.
    pub source: RollSource,
    /// The face came from a fixed roll, not a throw.
    pub fixed: bool,
}

/// Where a transaction is in the ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollStage {
    Plan,
    Cast,
    Before,
    Add,
    Value,
    After,
    Result,
    /// The `diceRollSettled` window is open.
    Settling,
    /// Done; kept on the record only.
    Settled,
}

/// A roll in progress.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RollTransaction {
    pub id: i32,
    pub roller: usize,
    /// [`PURPOSE_EFFECT`] / [`PURPOSE_MOVE`].
    pub purpose: i32,
    /// The effect producer's dice counts.
    pub count: i32,
    pub sides: i32,
    /// The highest-ranked source seen.
    pub source: RollSource,
    pub stage: RollStage,
    pub casts: Vec<RollCast>,
    /// Index into `casts` of the face that will settle.
    pub chosen_index: usize,
    /// The face the latest pick did not take; `-1` when none.
    pub unused_face: i32,
    /// `diceRollAfter` / `diceRollResult` belong to this ladder.
    pub has_result_window: bool,
    /// The innermost open transaction at open time, or `-1`.
    pub parent: i32,
    /// The transaction is the turn's own main move (`move.is_main_move` on a
    /// synthesized view; false for a side move, a preview or a victim roll).
    #[serde(default)]
    pub main: bool,
    /// The dice tables of the last real cast (base, extra). A re-cast throws
    /// exactly this pool again -- `roll_move_view` reads it instead of the
    /// live plan, whose frame may already be gone and whose staging table is
    /// a bare d20. `None` before the first cast and on a fixed face.
    #[serde(default)]
    pub tables: Option<(Vec<super::move_ctx::Roll>, Vec<super::move_ctx::Roll>)>,
    /// The current cast is a fixed face; no die is thrown.
    pub fixed: bool,
    /// The running face was written after its settlement; the settle re-runs.
    pub dirty: bool,
    /// The settled face, recorded at the commit.
    pub final_face: Option<i32>,
}

impl RollTransaction {
    fn new(id: i32, roller: usize, purpose: i32, count: i32, sides: i32, parent: i32) -> Self {
        Self {
            id,
            roller,
            purpose,
            count,
            sides,
            source: RollSource::Unattributed,
            stage: RollStage::Plan,
            casts: Vec::new(),
            chosen_index: 0,
            unused_face: -1,
            has_result_window: purpose == PURPOSE_MOVE,
            parent,
            main: false,
            tables: None,
            fixed: false,
            dirty: false,
            final_face: None,
        }
    }

    /// The running face of the chosen cast.
    pub fn face(&self) -> i32 {
        self.casts
            .get(self.chosen_index)
            .map(|c| c.settled.unwrap_or(c.raw))
            .unwrap_or(0)
    }

    /// Take a window answer as the new raw face (clears the settle cache).
    ///
    /// The comparison is against the running face (the settled value once one
    /// is cached), not the raw cast: a window that writes back the folded face
    /// unchanged must not re-fold it (I3 -- once per cast).
    fn write_face(&mut self, value: i32) {
        let Some(c) = self.casts.get(self.chosen_index) else {
            return;
        };
        let v = value;
        if v == c.settled.unwrap_or(c.raw) {
            return;
        }
        let c = self
            .casts
            .get_mut(self.chosen_index)
            .expect("checked above");
        c.raw = v;
        c.settled = None;
        self.dirty = true;
    }
}

/// Transaction accessors on the **world** itself. The card rules read them
/// through the run's world copy (`CardWorld for Run`), so the lookups cannot
/// live on [`PlayCtx`] alone; the `PlayCtx` methods below delegate.
impl World {
    /// The innermost open transaction id, `-1` when none.
    pub fn open_roll_id(&self) -> i32 {
        self.open_rolls.last().map(|r| r.id).unwrap_or(-1)
    }

    /// A transaction by id.
    pub fn roll_by_id(&self, id: i32) -> Option<&RollTransaction> {
        self.open_rolls.iter().find(|r| r.id == id)
    }

    /// The innermost open move transaction id, `-1` when none.
    pub fn open_move_roll_id(&self) -> i32 {
        self.open_rolls
            .iter()
            .rev()
            .find(|r| r.has_result_window && r.stage != RollStage::Settling)
            .map(|r| r.id)
            .unwrap_or(-1)
    }

    /// The synthesized move view of a transaction, for a trigger raised
    /// outside a live move frame (a join recast or a preview): a walk that does
    /// not resolve -- the transaction's caller owns the walk and the settle.
    /// The dice are the ones the transaction last threw ([`RollTransaction::tables`]);
    /// before the first cast they come from the plan this transaction rides --
    /// the innermost frame (`plan()`), not the staging `turn.plan`: a
    /// `rollPlan` filter's `set_base_dice` / `add_base_dice` write the frame,
    /// and a join recast would otherwise throw the staged table and drop the
    /// 1d4 extras. A bare default would throw a plain d20 and drop every plan
    /// table (forced 2d20 included). Reading the cast pool back is what makes
    /// 「放弃第一次的结果重骰一次」 a re-throw of the whole set (1d20+2d20,
    /// 1d20+1d6) rather than of one base die: a re-cast can run under a frame
    /// that is not the move's (a nested side frame), where the plan no longer
    /// names the tables the first throw used.
    pub fn roll_move_view(&self, id: i32, fallback_roller: usize) -> Move {
        let roller = self
            .roll_by_id(id)
            .map(|r| r.roller)
            .unwrap_or(fallback_roller);
        let mut m = self.plan().clone();
        if let Some((base, dice)) = self.roll_by_id(id).and_then(|r| r.tables.as_ref()) {
            m.base = base.clone();
            m.dice = dice.clone();
        }
        m.player_id = roller;
        m.roller = Some(game_kinds::Seat(roller as i32));
        m.is_main_move = self.roll_by_id(id).map(|r| r.main).unwrap_or(false);
        m.settles = false;
        m
    }

    /// May a plain `roll` join a transaction? Only a windowed (real) move
    /// transaction that is not already settling -- an effect roll is always
    /// its own child, and a preview is not a join target.
    pub fn can_join(&self) -> bool {
        self.open_rolls
            .iter()
            .any(|r| r.has_result_window && r.stage != RollStage::Settling)
    }

    /// Pick a cast; the enclosing commit settles it.
    pub fn roll_pick(&mut self, id: i32, index: i32) {
        let Some(r) = self.open_rolls.iter_mut().find(|r| r.id == id) else {
            return;
        };
        let n = r.casts.len();
        if n == 0 {
            return;
        }
        let idx = (index.max(0) as usize).min(n - 1);
        // I5: the keep point is the cast of the latest pair the pick did not
        // take, so it is recorded even when the pick re-keeps the face that
        // was already chosen. A single cast has nothing unchosen. The recorded
        // face is the **raw** one: a banked die (寄于指尖的执念) is recast
        // later and re-folds the result modifiers itself, so a settled value
        // would apply them twice.
        if n >= 2 {
            let other = if idx == n - 1 { n - 2 } else { n - 1 };
            r.unused_face = r.casts[other].raw;
        }
        if idx == r.chosen_index {
            return;
        }
        r.chosen_index = idx;
        r.dirty = true;
    }

    /// The face the player did not keep, `-1` when none.
    pub fn roll_unused_face(&self, id: i32) -> i32 {
        self.roll_by_id(id).map(|r| r.unused_face).unwrap_or(-1)
    }

    /// More than one cast on the transaction?
    pub fn roll_rerolled(&self, id: i32) -> bool {
        self.roll_by_id(id)
            .map(|r| r.casts.len() > 1)
            .unwrap_or(false)
    }

    /// Every face `player` has cast this turn.
    pub fn rolls_by_player(&self, player: usize) -> Vec<i32> {
        self.turn
            .roll_history
            .iter()
            .filter(|e| e.roller == player)
            .map(|e| e.value)
            .collect()
    }
}

impl PlayCtx<'_> {
    // ---- stack ---------------------------------------------------------

    fn next_roll_id(&mut self) -> i32 {
        let id = self.w.next_roll_id;
        self.w.next_roll_id = id + 1;
        id
    }

    /// The innermost open transaction id, `-1` when none.
    pub fn open_roll_id(&self) -> i32 {
        self.w.open_roll_id()
    }

    /// A transaction by id.
    pub fn roll_by_id(&self, id: i32) -> Option<&RollTransaction> {
        self.w.roll_by_id(id)
    }

    /// The innermost open move transaction id, `-1` when none.
    pub fn open_move_roll_id(&self) -> i32 {
        self.w.open_move_roll_id()
    }

    /// The synthesized move view of a transaction, for a trigger raised
    /// outside a live move frame (a join recast or a preview): a walk that does
    /// not resolve -- the transaction's caller owns the walk and the settle.
    pub fn roll_move_view(&self, id: i32, fallback_roller: usize) -> Move {
        self.w.roll_move_view(id, fallback_roller)
    }

    /// May a plain `roll` join a transaction? Only a windowed (real) move
    /// transaction that is not already settling -- an effect roll is always
    /// its own child, and a preview is not a join target.
    pub fn can_join(&self) -> bool {
        self.w.can_join()
    }

    /// Open a move transaction at the top of the stack without casting yet
    /// (the caller raises `diceRollPlan` against the fresh move first, and may
    /// still abandon it for a teleport rewrite).
    pub fn open_move_roll(&mut self, roller: usize, source: RollSource) -> i32 {
        let id = self.next_roll_id();
        let parent = self.open_roll_id();
        let mut r = RollTransaction::new(id, roller, PURPOSE_MOVE, 0, 0, parent);
        r.source = source;
        self.w.open_rolls.push(r);
        id
    }

    /// Re-stamp an open transaction's source: a plan window can raise the
    /// move's own source (「使用火罐进行移动掷骰」 tags the plan at
    /// `diceRollPlan`, after the transaction was opened). Rank-up only.
    pub fn set_roll_source(&mut self, id: i32, source: RollSource) {
        if let Some(r) = self.tx_mut(id) {
            if source.rank() > r.source.rank() {
                r.source = source;
            }
        }
    }

    /// Drop a transaction without a settlement (a `diceRollPlan` teleport
    /// rewrite casts no dice).
    pub fn abandon_roll(&mut self, id: i32) -> Option<RollTransaction> {
        self.drop_roll(id)
    }

    fn tx_mut(&mut self, id: i32) -> Option<&mut RollTransaction> {
        self.w.open_rolls.iter_mut().find(|r| r.id == id)
    }

    fn drop_roll(&mut self, id: i32) -> Option<RollTransaction> {
        let at = self.w.open_rolls.iter().position(|r| r.id == id)?;
        Some(self.w.open_rolls.remove(at))
    }

    // ---- raises --------------------------------------------------------

    /// Build and run a roll trigger. `m` is the move view (a Move transaction
    /// only); the payload carries the transaction.
    pub fn raise_roll(
        &mut self,
        kind: &str,
        id: i32,
        m: Option<&Move>,
        value: i32,
    ) -> Flow<Trigger> {
        let Some(r) = self.roll_by_id(id) else {
            return Ok(Trigger::new(kind, 0));
        };
        let mut t = Trigger::new(kind, r.roller);
        if let Some(m) = m {
            t.with_move(m);
            // The move view carries the face the walk will take: the cast in
            // flight (a fixed count / `next_steps` still win). The local move
            // is a snapshot and does not see the cast the ladder made.
            let face = r.face();
            if let Some(mv) = t.mv.as_mut() {
                mv.effective = m.steps.or(m.next_steps).unwrap_or(face);
                // `move.roll` is the face this trigger is about: `-1` on the
                // Plan window (`null` after `fill_window`'s negative filter),
                // the cast from the Cast window on.
                mv.roll = Some(value);
            }
        }
        t.with_roll(r);
        t.value = value;
        self.raise(t)
    }

    // ---- stages --------------------------------------------------------

    /// Throw one face and log it. Returns the raw face.
    fn cast(&mut self, id: i32, m: Option<&Move>, source: RollSource, log_dice: bool) -> Flow<i32> {
        let Some(r) = self.roll_by_id(id) else {
            return Ok(0);
        };
        let (purpose, roller) = (r.purpose, r.roller);
        let view;
        let m = match m {
            Some(m) => Some(m),
            None if purpose == PURPOSE_MOVE => {
                view = self.roll_move_view(id, roller);
                Some(&view)
            }
            None => None,
        };
        let signed = m.is_some_and(|m| m.signed);
        let value = if purpose == PURPOSE_MOVE {
            let m = m.expect("filled above");
            let value = self.roll_tables(m);
            // A card-driven cast logs one `"dice"` line naming the plan's
            // dice (all rolls animate; 松原花音's second 「移动掷骰」 reads
            // 「掷 1d20 = 5」, never a bare `0d0`). The engine's own main /
            // card_move casts stay silent, as on master -- the walk's
            // `log.roll` line follows them.
            if log_dice {
                let text = plan_dice_msg(roller as i32, m, value);
                self.w.log("dice", roller as i32, text).value = value;
            }
            value
        } else {
            let (count, sides) = (r.count, r.sides);
            self.card_roll(roller, count, sides)
        };
        let Some(r) = self.tx_mut(id) else {
            return Ok(value);
        };
        if purpose == PURPOSE_MOVE {
            if let Some(m) = m {
                r.tables = Some((m.base.clone(), m.dice.clone()));
            }
        }
        if source.rank() > r.source.rank() {
            r.source = source;
        }
        let source = r.source;
        r.casts.push(RollCast {
            raw: value,
            settled: None,
            source,
            fixed: false,
        });
        r.chosen_index = r.casts.len() - 1;
        r.unused_face = -1;
        r.stage = RollStage::Cast;
        let at = r.chosen_index;
        let entry = RollHistoryEntry {
            roller: r.roller,
            value,
            purpose: r.purpose,
            source: r.source,
            fixed: r.fixed,
        };
        self.w.turn.roll_history.push(entry);
        self.w.turn.turn_rolls.push(value);
        let t = self.raise_roll("diceRollCast", id, m, value)?;
        let Some(r) = self.tx_mut(id) else {
            return Ok(if signed { t.value } else { t.value.max(0) });
        };
        r.casts[at].raw = if signed { t.value } else { t.value.max(0) };
        Ok(r.casts[at].raw)
    }

    /// Push a fixed face; no die is thrown and no `diceRollCast` opens.
    fn cast_fixed(&mut self, id: i32, fixed: FixedFace, signed: bool) {
        let Some(r) = self.tx_mut(id) else {
            return;
        };
        if fixed.source.rank() > r.source.rank() {
            r.source = fixed.source;
        }
        r.casts.push(RollCast {
            raw: if signed {
                fixed.value
            } else {
                fixed.value.max(0)
            },
            settled: None,
            source: fixed.source,
            fixed: true,
        });
        r.chosen_index = r.casts.len() - 1;
        r.unused_face = -1;
        r.fixed = true;
        let value = if signed {
            fixed.value
        } else {
            fixed.value.max(0)
        };
        let entry = RollHistoryEntry {
            roller: r.roller,
            value,
            purpose: r.purpose,
            source: r.source,
            fixed: r.fixed,
        };
        self.w.turn.roll_history.push(entry);
        self.w.turn.turn_rolls.push(value);
    }

    /// The additive + final-settlement fold, once per cast, on the chosen
    /// face. A cached face that is not dirty is left alone.
    fn settle_cast(&mut self, id: i32, m: Option<&Move>) -> Flow<()> {
        let Some(r) = self.roll_by_id(id) else {
            return Ok(());
        };
        let idx = r.chosen_index;
        if !r.dirty && r.casts[idx].settled.is_some() {
            return Ok(());
        }
        let raw = r.casts[idx].raw;
        let purpose = r.purpose;
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Add;
        }
        let mut v = self.fold_roll("diceRollAdd", id, m, raw)?;
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Value;
        }
        v = self.fold_roll("diceRollValue", id, m, v)?;
        // 规则书 「如果为0则此次移动不[结算]」 keys on the **final** figure, and
        // both folds compose several responders' deltas: a body that floors
        // its own input to 0 (不要背负期待) cannot know whether a sibling
        // writes the face back up (想要成为人类's `+N`). Decide it on the
        // composed result, after both folds, and only for a move roll.
        if purpose == PURPOSE_MOVE && v == 0 {
            self.w.plan_mut().settles = false;
        }
        if let Some(r) = self.tx_mut(id) {
            r.casts[idx].settled = Some(if m.is_some_and(|m| m.signed) {
                v
            } else {
                v.max(0)
            });
            r.dirty = false;
        }
        Ok(())
    }

    fn fold_roll(&mut self, kind: &str, id: i32, m: Option<&Move>, value: i32) -> Flow<i32> {
        let t = self.raise_roll(kind, id, m, value)?;
        let signed = m.is_some_and(|m| m.signed);
        let v = t.value;
        Ok(if signed { v } else { v.max(0) })
    }

    /// Fold a stale cast, raise `diceRollSettled`, re-fold a listener write,
    /// and finish. The fold comes **before** the raise: a join cast from
    /// `do_move_roll` writes its own raw face back, so a settle keyed on
    /// `dirty` alone would hand the window an unfiltered face (§5.2).
    fn commit_roll(&mut self, id: i32, m: Option<&Move>) -> Flow<i32> {
        self.settle_cast(id, m)?;
        let face = match self.roll_by_id(id) {
            Some(r) => r.face(),
            None => return Ok(0),
        };
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Settling;
            r.final_face = Some(face);
        }
        let t = self.raise_roll("diceRollSettled", id, m, face)?;
        if let Some(r) = self.tx_mut(id) {
            let v = t.value;
            r.write_face(v);
        }
        if self.roll_by_id(id).map(|r| r.dirty).unwrap_or(false) {
            self.settle_cast(id, m)?;
            let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
            if let Some(r) = self.tx_mut(id) {
                r.final_face = Some(face);
            }
        }
        let Some(mut r) = self.drop_roll(id) else {
            return Ok(if m.is_some_and(|m| m.signed) {
                t.value
            } else {
                t.value.max(0)
            });
        };
        let face = r.face();
        r.final_face = Some(face);
        r.stage = RollStage::Settled;
        Ok(face)
    }

    // ---- shapes --------------------------------------------------------

    /// The full ladder of a move roll that already owns its transaction (the
    /// turn's main move or a card-driven move). The caller opened it with
    /// [`Self::open_move_roll`] and raised `diceRollPlan` on the fresh move.
    pub fn run_move_roll(
        &mut self,
        id: i32,
        m: &Move,
        fixed: Option<FixedFace>,
        log_dice: bool,
    ) -> Flow<i32> {
        if let Some(r) = self.tx_mut(id) {
            r.main = m.is_main_move;
        }
        if let Some(f) = fixed {
            self.cast_fixed(id, f, m.signed);
            // A pinned face replaces the resolved face, but an extra-die term
            // is still part of this roll (「此次投掷结果减1d10」): roll it on
            // top of the pin so the After/Result floors and the walk see the
            // same figure the windows do.
            let extra = self.roll_extra_terms(m);
            if extra != 0 {
                if let Some(r) = self.tx_mut(id) {
                    if let Some(c) = r.casts.last_mut() {
                        c.raw = if m.signed {
                            c.raw + extra
                        } else {
                            (c.raw + extra).max(0)
                        };
                    }
                }
            }
        } else {
            let source = self.roll_by_id(id).map(|r| r.source).unwrap_or_default();
            self.cast(id, Some(m), source, log_dice)?;
        }
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Before;
        }
        let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        let t = self.raise_roll("diceRollBefore", id, Some(m), face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        self.settle_cast(id, Some(m))?;
        let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::After;
        }
        let t = self.raise_roll("diceRollAfter", id, Some(m), face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        if self.roll_by_id(id).map(|r| r.dirty).unwrap_or(false) {
            self.settle_cast(id, Some(m))?;
        }
        let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Result;
        }
        let t = self.raise_roll("diceRollResult", id, Some(m), face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        self.commit_roll(id, Some(m))
    }

    /// A child effect roll: the whole effect ladder, always its own
    /// transaction, even inside a move window.
    pub fn run_effect_roll(
        &mut self,
        roller: usize,
        count: i32,
        sides: i32,
        source: RollSource,
    ) -> Flow<i32> {
        let id = self.next_roll_id();
        let parent = self.open_roll_id();
        let mut r = RollTransaction::new(id, roller, PURPOSE_EFFECT, count, sides, parent);
        r.source = source;
        r.has_result_window = false;
        self.w.open_rolls.push(r);

        self.cast(id, None, source, false)?;
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Before;
        }
        let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        let t = self.raise_roll("diceRollBefore", id, None, face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        self.settle_cast(id, None)?;
        self.commit_roll(id, None)
    }

    /// A preview move roll: cast + `diceRollBefore`, committed raw. No
    /// settlement and no `diceRollSettled` -- the real move settles the face.
    pub fn run_preview_roll(&mut self, roller: usize, m: &Move, source: RollSource) -> Flow<i32> {
        let id = self.next_roll_id();
        let parent = self.open_roll_id();
        let mut r = RollTransaction::new(id, roller, PURPOSE_MOVE, 0, 0, parent);
        r.source = source;
        r.has_result_window = false;
        r.main = m.is_main_move;
        self.w.open_rolls.push(r);

        self.cast(id, Some(m), source, true)?;
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Before;
        }
        let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        let t = self.raise_roll("diceRollBefore", id, Some(m), face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        let mut face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
        // Kept on the stack for the rest of the turn: `roll_reroll`'s
        // no-open-transaction fallback picks one of these candidates by id.
        if let Some(r) = self.tx_mut(id) {
            face = r.face();
            r.final_face = Some(face);
            r.stage = RollStage::Settled;
        }
        Ok(face)
    }

    /// A standalone move roll for another seat (Doll Garden's victim): its own
    /// top-level transaction, the whole Move ladder, the plan raise against
    /// the victim's view of the shared plan.
    pub fn roll_move(&mut self, roller: usize, m: &Move, source: RollSource) -> Flow<i32> {
        let id = self.open_move_roll(roller, source);
        self.raise_roll("diceRollPlan", id, Some(m), -1)?;
        self.run_move_roll(id, m, None, true)
    }

    /// A standalone victim move roll (`ruleset_roll_move`). The caller names
    /// only the seat, so the view is a plain non-main walk that never
    /// resolves -- the card drives the walk itself with the returned face.
    ///
    /// The plan raise runs against the victim's view of the shared plan (the
    /// plan hooks are how a forced move picks up the plan's dice), and the
    /// shared plan is restored afterwards so the victim's writes do not leak
    /// into the turn player's next move.
    pub fn run_standalone_roll(&mut self, roller: usize, source: RollSource) -> Flow<i32> {
        let saved = self.w.turn.plan.clone();
        let mut m = saved.clone();
        m.player_id = roller;
        m.roller = Some(game_kinds::Seat(roller as i32));
        m.is_main_move = false;
        m.settles = false;
        self.seed_turn_plan(&m);
        let id = self.open_move_roll(roller, source);
        self.raise_roll("diceRollPlan", id, Some(&m), -1)?;
        // A plan body may have rewritten the dice for this move: take the
        // shared plan back for the cast.
        let mut m = self.w.turn.plan.clone();
        m.player_id = roller;
        m.roller = Some(game_kinds::Seat(roller as i32));
        m.is_main_move = false;
        m.settles = false;
        let face = self.run_move_roll(id, &m, None, true)?;
        self.w.turn.plan = saved;
        Ok(face)
    }

    /// A recast on an open transaction (a reroll). Raises its own
    /// `diceRollBefore` and, on a windowed move, `diceRollResult`, both with
    /// the transaction source. Returns the new raw face.
    pub fn roll_recast(&mut self, id: i32, source: RollSource, m: Option<&Move>) -> Flow<i32> {
        let Some(roll) = self.roll_by_id(id) else {
            return Ok(0);
        };
        let windowed = roll.has_result_window;
        let purpose = roll.purpose;
        let face = self.cast(id, m, source, purpose == PURPOSE_MOVE)?;
        if let Some(r) = self.tx_mut(id) {
            r.stage = RollStage::Before;
        }
        let t = self.raise_roll("diceRollBefore", id, m, face)?;
        if let Some(r) = self.tx_mut(id) {
            r.write_face(t.value);
        }
        // Every cast folds its own Add / Value (`settle_cast`): a rerolled
        // face settles through the same 「最终结算」 modifiers as its first
        // throw (G03 §2.14), and the pick only chooses *between* settled
        // faces. Position matches `run_move_roll` (Before -> settle -> After).
        self.settle_cast(id, m)?;
        if windowed {
            let face = self.roll_by_id(id).map(|r| r.face()).unwrap_or(0);
            if let Some(r) = self.tx_mut(id) {
                r.stage = RollStage::Result;
            }
            let t = self.raise_roll("diceRollResult", id, m, face)?;
            if let Some(r) = self.tx_mut(id) {
                r.write_face(t.value);
            }
        }
        Ok(self.roll_by_id(id).map(|r| r.face()).unwrap_or(0))
    }

    /// Roll only the plan's **extra-die** terms -- the base table is replaced
    /// by a pinned face. Same sign / flat handling as [`Self::roll_tables`].
    fn roll_extra_terms(&mut self, m: &Move) -> i32 {
        let mut total = 0;
        for t in m.dice.iter() {
            if t.dice.sides <= 0 {
                total += t.dice.count;
            } else {
                let sign = if t.dice.count < 0 { -1 } else { 1 };
                for _ in 0..t.dice.count.abs() {
                    total += sign * self.w.rng.d(t.dice.sides.max(1));
                }
            }
        }
        total
    }

    /// Pick a cast; the enclosing commit settles it.
    pub fn roll_pick(&mut self, id: i32, index: i32) {
        self.w.roll_pick(id, index);
    }

    /// The face the player did not keep, `-1` when none.
    pub fn roll_unused_face(&self, id: i32) -> i32 {
        self.w.roll_unused_face(id)
    }

    /// A windowless cast (`ruleset_roll_direct`): the die is thrown and logged
    /// with its source, but no window, no fold and no settlement run. On a
    /// move it joins the open transaction when there is one and otherwise
    /// burns a throwaway preview; an effect cast does the same with a
    /// throwaway transaction, so the source still reaches a later
    /// `diceRollSettled`. The face handed back carries the plan's `min_roll`
    /// floor on a move (`floor_move_face`): the body that asked sees the result
    /// its reroll loop compares against, not the raw die the floor rescues.
    pub fn run_direct_roll(
        &mut self,
        roller: usize,
        purpose: i32,
        count: i32,
        sides: i32,
        source: RollSource,
    ) -> Flow<i32> {
        // The plan's floor is part of the *result*, so it applies to the face
        // handed back to the body as well as to the face the ladder ends on
        // (`run_planned_roll`'s clamp). Without this a reroll routine that
        // reads its own throw back (「重骰移动掷骰直至结果至少为10为止」,
        // 运动的天赋) can never see the floor the same plan set and re-rolls
        // against it forever.
        if purpose == PURPOSE_MOVE {
            if let Some(id) = (self.open_move_roll_id() >= 0).then(|| self.open_move_roll_id()) {
                let view = self.roll_move_view(id, roller);
                let face = self.cast(id, Some(&view), source, true)?;
                return Ok(floor_move_face(&view, face));
            }
        }
        let id = self.next_roll_id();
        let parent = self.open_roll_id();
        let mut r = RollTransaction::new(id, roller, purpose, count, sides, parent);
        r.source = source;
        r.has_result_window = false;
        self.w.open_rolls.push(r);
        let face = if purpose == PURPOSE_MOVE {
            let view = self.roll_move_view(id, roller);
            let face = self.cast(id, Some(&view), source, true)?;
            floor_move_face(&view, face)
        } else {
            self.cast(id, None, source, false)?
        };
        self.drop_roll(id);
        Ok(face)
    }

    /// Every face this player has cast this turn, in cast order.
    pub fn rolls_by_player(&self, player: usize) -> Vec<i32> {
        self.w
            .turn
            .roll_history
            .iter()
            .filter(|e| e.roller == player)
            .map(|e| e.value)
            .collect()
    }
}
