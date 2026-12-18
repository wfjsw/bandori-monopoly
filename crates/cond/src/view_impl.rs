//! [`CondView`] over the eager snapshot ([`WindowCtx`] + [`CandidateCtx`]).
//!
//! This is the reference implementation: the tests and the precompiled-conds
//! runtime evaluate against a pre-filled snapshot. A live host (`game-rules`'s
//! `LiveSnap`) can implement [`CondView`] directly and skip the eager fill.

use crate::ctx::{CandidateCtx, WindowCtx};
use crate::view::CondView;

/// The view a condition evaluates against: window + candidate overlay.
pub struct SnapshotView<'a> {
    pub win: &'a WindowCtx,
    pub cand: &'a CandidateCtx,
}

impl CondView for SnapshotView<'_> {
    fn kind(&self) -> std::borrow::Cow<'_, str> {
        std::borrow::Cow::Borrowed(&self.win.kind)
    }
    fn actor(&self) -> i64 {
        self.win.actor
    }
    fn target(&self) -> i64 {
        self.win.target
    }
    fn tile_id(&self) -> i64 {
        self.win.tile.id
    }
    fn tile_position(&self) -> i64 {
        self.win.tile.position
    }
    fn tile_owner(&self) -> i64 {
        self.win.tile.owner
    }
    fn tile_houses(&self) -> i64 {
        self.win.tile.houses
    }
    fn tile_mortgaged(&self) -> i64 {
        self.win.tile.mortgaged
    }
    fn tile_price(&self) -> i64 {
        self.win.tile.price
    }
    fn value(&self) -> i64 {
        self.win.value
    }
    fn step(&self) -> i64 {
        self.win.step
    }
    fn by(&self) -> i64 {
        self.win.by
    }
    fn pay_is_rent(&self) -> bool {
        self.win.pay_is_rent
    }
    fn pay_kind(&self) -> i64 {
        self.win.pay_kind
    }
    fn pay_is_fixed(&self) -> i64 {
        self.win.pay_is_fixed
    }
    fn pay_total_stage(&self) -> bool {
        self.win.pay_total_stage
    }
    fn pay_split_total(&self) -> bool {
        self.win.pay_split_total
    }
    fn charge_is_skill(&self) -> bool {
        self.win.charge_is_skill
    }
    fn subject_range_card(&self) -> bool {
        self.win.subject_range_card
    }
    fn extreme_armed(&self) -> bool {
        self.win.extreme_armed
    }
    fn pending_negation(&self) -> i64 {
        self.win.pending_negation
    }
    fn chain_depth(&self) -> i64 {
        self.win.chain_depth
    }
    fn settle_tile(&self) -> i64 {
        self.win.settle_tile
    }
    fn settle_owner(&self) -> i64 {
        self.win.settle_owner
    }
    fn settle_houses(&self) -> i64 {
        self.win.settle_houses
    }
    fn settle_mortgaged(&self) -> bool {
        self.win.settle_mortgaged
    }
    fn settle_outcome(&self) -> i64 {
        self.win.settle_outcome
    }
    fn move_roll(&self) -> i64 {
        self.win.mv.roll.unwrap_or(-1)
    }
    fn move_kind(&self) -> i64 {
        self.win.mv.kind.unwrap_or(-1)
    }
    fn move_remaining(&self) -> i64 {
        self.win.mv.remaining
    }
    fn move_main(&self) -> bool {
        self.win.mv.is_main_move
    }
    fn move_by_skill(&self) -> bool {
        self.win.mv.by_skill
    }
    fn move_rolled(&self) -> bool {
        self.win.mv.rolled
    }
    fn move_effective(&self) -> i64 {
        self.win.mv.effective
    }
    fn move_from(&self) -> i64 {
        self.win.mv.from
    }
    fn move_dir(&self) -> i64 {
        self.win.mv.dir
    }
    fn move_tag_named(&self, name: &str) -> i64 {
        self.win
            .mv
            .tags
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| *v)
            .unwrap_or(0)
    }
    fn move_tag_table(&self) -> Vec<(String, i64)> {
        self.win.mv.tags.clone()
    }
    fn resolving_table(&self) -> Vec<(String, i64)> {
        self.win.resolving.clone()
    }
    fn roll_source(&self) -> i64 {
        self.win.roll_source
    }
    fn roll_purpose(&self) -> i64 {
        self.win.roll_purpose
    }
    fn roll_rerolled(&self) -> bool {
        self.win.roll_rerolled
    }
    fn roll_unused_face(&self) -> i64 {
        self.win.roll_unused_face
    }
    fn abnormal(&self) -> bool {
        self.win.abnormal
    }
    fn turn_player(&self) -> i64 {
        self.win.turn_player
    }
    fn turn_key(&self) -> i64 {
        self.win.turn_key
    }
    fn chain_count(&self) -> i64 {
        self.win.chain.len() as i64
    }
    fn chain_kinds(&self) -> Vec<String> {
        self.win.chain.iter().map(|l| l.kind.clone()).collect()
    }
    fn chain_hits(&self) -> Vec<i64> {
        self.win.chain.iter().map(|l| l.hits).collect()
    }
    fn trigger_card(&self) -> i64 {
        self.win.trigger_card
    }
    fn trigger_card_is_skill(&self) -> bool {
        self.win.trigger_card_is_skill
    }
    fn counter_name(&self) -> i64 {
        if self.win.name.is_empty() {
            0
        } else {
            crate::id_of(&self.win.name)
        }
    }
    fn owner(&self) -> i64 {
        self.cand.owner
    }
    fn owner_money(&self) -> i64 {
        self.cand.owner_money
    }
    fn owner_hand(&self) -> i64 {
        self.cand.owner_hand
    }
    fn owner_pos(&self) -> i64 {
        self.cand.owner_pos
    }
    fn owner_out(&self) -> i64 {
        self.cand.owner_out
    }
    fn owner_stay(&self) -> i64 {
        self.cand.owner_stay
    }
    fn owner_stun(&self) -> i64 {
        self.cand.owner_stun
    }
    fn owner_exile(&self) -> i64 {
        self.cand.owner_exile
    }
    fn owner_tiles(&self) -> i64 {
        self.cand.owner_tiles
    }
    fn card_id(&self) -> i64 {
        self.cand.card_id
    }
    fn card_placed(&self) -> bool {
        self.cand.card_placed
    }
    fn card_counter(&self, name: &str) -> i64 {
        self.cand.card_counter(name)
    }
    fn slot(&self, name: &str) -> i64 {
        self.cand.slot(name)
    }
    fn held_named(&self, name: &str) -> i64 {
        self.cand.held_named(name)
    }
    fn cand_set(&self, key: &str) -> Vec<i64> {
        match key {
            "blocked" => self.cand.blocked_groups.clone(),
            _ => Vec::new(),
        }
    }
    fn money(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.money).unwrap_or(0)
    }
    fn hand(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.hand).unwrap_or(0)
    }
    fn pos(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.pos).unwrap_or(0)
    }
    fn out(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.out).unwrap_or(0)
    }
    fn state(&self, seat: i64, key: &str) -> i64 {
        let Some(p) = self.win.player(seat) else {
            return 0;
        };
        p.state.get(key).copied().unwrap_or(0)
    }
    fn state_table(&self) -> Vec<(i64, String, i64)> {
        let mut rows = Vec::new();
        for (s, p) in self.win.players.iter().enumerate() {
            for (k, v) in &p.state {
                rows.push((s as i64, k.clone(), *v));
            }
        }
        rows
    }
    fn tiles(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.tiles).unwrap_or(0)
    }
    fn seat_count(&self) -> i64 {
        self.win.seat_count()
    }
    fn tile_named(&self, name: &str) -> i64 {
        self.win.tile_ids.get(name).copied().unwrap_or(-1)
    }
    fn tile_is(&self, tile: i64, kind: &str) -> bool {
        self.win
            .tile_kinds
            .get(tile as usize)
            .map(|k| k == kind)
            .unwrap_or(false)
    }
    fn tile_attr(&self, tile: i64, attr: &str) -> i64 {
        self.win
            .tile_attrs
            .get(&(tile, attr.to_string()))
            .copied()
            .unwrap_or(match attr {
                "group" | "tier" | "area" | "index" => -1,
                _ => 0,
            })
    }
    fn tile_in(&self, player: i64, tile: i64, class: &str) -> bool {
        self.win
            .tile_classes
            .iter()
            .any(|&(p, t, ref c)| p == player && t == tile && c == class)
    }
    fn tile_in_rows(&self) -> Vec<(i64, i64, String)> {
        self.win.tile_classes.clone()
    }
    fn tile_class_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .win
            .tile_classes
            .iter()
            .map(|(_, _, c)| c.clone())
            .collect();
        names.sort();
        names.dedup();
        names
    }
    fn slot_table(&self) -> Vec<(String, i64)> {
        self.cand
            .slots
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }
    fn held_named_table(&self) -> Vec<(String, i64)> {
        self.cand
            .held_names
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }
    fn card_counter_table(&self) -> Vec<(String, i64)> {
        self.cand
            .card_counters
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }
    fn tile_id_table(&self) -> Vec<(String, i64)> {
        self.win
            .tile_ids
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect()
    }
    fn tile_kind_list(&self, kind: &str) -> Vec<i64> {
        self.win
            .tile_kinds
            .iter()
            .enumerate()
            .filter(|(_, k)| k.as_str() == kind)
            .map(|(i, _)| i as i64)
            .collect()
    }
    fn tile_kind_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .win
            .tile_kinds
            .iter()
            .filter(|k| !k.is_empty())
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    // -- turn plan / counters ----------------------------------------------
    fn plan_fixed_roll(&self) -> i64 {
        self.win.plan_fixed_roll.unwrap_or(-1)
    }
    fn gains_this_turn(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.gains).unwrap_or(0)
    }
    fn targeted_count(&self, seat: i64) -> i64 {
        self.win.player(seat).map(|p| p.targeted).unwrap_or(0)
    }

    // -- candidate instance -------------------------------------------------
    fn card_tile(&self) -> i64 {
        // Raw `ctx::self_tile()` host value: -2 = not placed, -1 = with owner.
        self.cand.card_tile.unwrap_or(-2)
    }

    // -- board geometry ----------------------------------------------------
    fn tile_count(&self) -> i64 {
        self.win.tile_count
    }
    fn dist(&self, a: i64, b: i64) -> i64 {
        let n = self.win.tile_count;
        if n <= 0 {
            return 0;
        }
        let d = ((b - a) % n + n) % n;
        d.min(n - d)
    }
    fn players_on(&self, tile: i64, except: i64) -> i64 {
        // `ctx::players_on` counts present (`!out && exile == 0`) standers.
        // The argument is a **tile**; a stander's slot resolves through the
        // snapshot's `tile_at` so a swap moves the count with the tile.
        let at = |position: i64| {
            self.win
                .tile_at
                .get(position.max(0) as usize)
                .copied()
                .unwrap_or(position)
        };
        (0..self.win.seat_count())
            .filter(|&s| {
                s != except && self.out(s) == 0 && self.exile(s) == 0 && at(self.pos(s)) == tile
            })
            .count() as i64
    }
    fn next_dist(&self, p: i64, dir: i64) -> i64 {
        // meet_again's `next_dist`: `ctx::others` = `!out` (exiled still in).
        let n = self.win.tile_count;
        let pos = self.pos(p);
        if n <= 0 || pos < 0 {
            return -1;
        }
        let mut best = i64::MAX;
        for o in 0..self.win.seat_count() {
            if o == p || self.out(o) != 0 {
                continue;
            }
            let q = self.pos(o);
            if q < 0 {
                continue;
            }
            // Steps from `pos` to `q` along `dir`: forward wraps, backward
            // mirrors the same measurement.
            let fwd = {
                let f = ((q - pos) % n + n) % n;
                if dir >= 0 {
                    f
                } else {
                    ((pos - q) % n + n) % n
                }
            };
            if fwd > 0 && fwd < best {
                best = fwd;
            }
        }
        if best == i64::MAX {
            -1
        } else {
            best
        }
    }
    fn others_within(&self, p: i64, radius: i64) -> i64 {
        // haruhikage's `within5`: `ctx::others` (`!out`), `d > 0 && d <= r`.
        let pos = self.pos(p);
        if pos < 0 {
            return 0;
        }
        (0..self.win.seat_count())
            .filter(|&o| {
                if o == p || self.out(o) != 0 {
                    return false;
                }
                let d = self.dist(pos, self.pos(o));
                d > 0 && d <= radius
            })
            .count() as i64
    }
    fn owned_within(&self, p: i64, radius: i64) -> i64 {
        // council_check's `near`: the seat's deeds within `radius` of its pos.
        let pos = self.pos(p);
        if pos < 0 {
            return 0;
        }
        (0..self.win.tile_count)
            .filter(|&t| {
                self.win.tile_owners.get(t as usize).copied().unwrap_or(-1) == p
                    && self.dist(pos, t) <= radius
            })
            .count() as i64
    }
    fn on_path(&self, me: i64, them: i64) -> i64 {
        // repaint's `on_path`: my deeds on `them`'s 1..=|move.roll| forward path.
        let Some(roll) = (self.move_roll() >= 0).then_some(self.move_roll()) else {
            return 0;
        };
        let steps = roll.abs();
        let n = self.win.tile_count;
        let pos = self.pos(them);
        if n <= 0 || pos < 0 {
            return 0;
        }
        (1..=steps)
            .filter(|i| {
                let t = ((pos + i) % n + n) % n;
                self.win.tile_owners.get(t as usize).copied().unwrap_or(-1) == me
            })
            .count() as i64
    }
    fn between(&self, p: i64) -> i64 {
        // misaki_card's `between`: rivals in the move span along `move.dir`.
        let Some(roll) = (self.move_roll() >= 0).then_some(self.move_roll()) else {
            return 0;
        };
        let roll = roll.abs();
        // G04 item 12: the planned start, when one is stamped.
        let start = if self.move_from() >= 0 {
            self.move_from()
        } else {
            self.pos(p)
        };
        let n = self.win.tile_count;
        if n <= 0 || start < 0 {
            return 0;
        }
        let backward = self.move_dir() < 0;
        (0..self.win.seat_count())
            .filter(|&o| {
                if o == p || self.out(o) != 0 {
                    return false;
                }
                let q = self.pos(o);
                if q < 0 {
                    return false;
                }
                let fwd = ((q - start) % n + n) % n;
                let d = if backward { (n - fwd) % n } else { fwd };
                // C-Q66: both the start and planned end are excluded.
                (1..roll).contains(&d)
            })
            .count() as i64
    }
}
