//! Shared test world + ruleset loaders for the `ruleset` / `pre_conditions`
//! integration tests. Included via `#[path = "testworld.rs"] mod testworld;`
//! so each test binary compiles its own copy (integration tests are separate
//! crates) without dragging in `common/mod.rs`'s full-match harness.
//!
//! The world is a minimal [`CardWorld`]: an RNG, per-seat money, marks and an
//! event log, plus the one [`Trigger`] the guard-condition tests inspect.

#![allow(unused_variables, unused_imports, unused_must_use, unused_parens, non_snake_case, clippy::duplicated_attributes)]
#![allow(clippy::needless_range_loop, clippy::if_same_then_else, clippy::collapsible_if, clippy::nonminimal_bool, clippy::identity_op, clippy::unnecessary_cast, clippy::redundant_closure_for_method_calls, clippy::or_fun_call)]

#![allow(dead_code)]

#[allow(unused_imports)] // each test binary uses a different subset
pub use game_rules::{
    Call, CardWorld, Msg, Outcome, PromptKind, PromptOption, RuleError, Ruleset, Trigger,
    TriggerKind,
};

pub fn dist(dir: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../dist")
        .join(dir)
}

/// Every module listed in `dist/<dir>/index.json`, in index order.
pub fn modules(dir: &str) -> Vec<Vec<u8>> {
    let index = dist(dir).join("index.json");
    let text = std::fs::read_to_string(&index)
        .unwrap_or_else(|_| panic!("{} missing -- run tools/build-ruleset.sh", index.display()));
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| std::fs::read(dist(dir).join(m["file"].as_str().unwrap())).unwrap())
        .collect()
}

pub fn load(sets: &[&str]) -> Ruleset {
    let mut b = Ruleset::builder();
    for dir in sets {
        for m in modules(dir) {
            b.add(&m).expect("module should load");
        }
    }
    b.build().expect("ruleset should build")
}

/// Shipped cards only.
pub fn ruleset() -> Ruleset {
    load(&["cards"])
}

/// Minimal world. The RNG lives here so replays draw the same numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct TestWorld {
    pub rng: u64,
    pub money: Vec<i32>,
    pub marks: Vec<(i32, i32, Msg)>,
    pub events: Vec<String>,
    pub trigger: Trigger,
    /// Per-seat board position. Empty -> `player_pos` answers -1.
    pub pos: Vec<i32>,
    /// Per-tile owner seat (-1 = unowned). Empty -> `tile_owner` answers -1.
    pub owners: Vec<i32>,
    /// Per-seat out flag. Empty -> nobody is out.
    pub out: Vec<bool>,
    /// Per-seat exile flag. Empty -> nobody is exiled.
    pub exile: Vec<bool>,
    /// Per-seat money-ins this turn (`gains_this_turn`).
    pub gains: Vec<i32>,
    /// Per-seat hostile targetings this turn (`targeted_count`).
    pub targeted: Vec<i32>,
    /// This turn's fixed main-move roll (`fixed_roll`); `None` = unset.
    pub fixed_roll: Option<i32>,
    /// Field instances as `(card id, tile)`; `-2` = not placed. Backs
    /// `field_instances` / `tile_at` so `card_tile` resolves.
    pub field: Vec<(String, i32)>,
    /// The live move plan (`plan_mut`); the stub keeps one bare staging plan.
    pub plan: game_core::engine::MoveCtx,
    /// Per-seat 「是否触发结算」 answer (`resolveOverride`; 0 = unanswered).
    pub move_settle: Vec<i32>,
    /// The turn-end half, per seat (0 = unanswered).
    pub turn_end_settle: Vec<i32>,
    /// Name-keyed held counters as `(player_id, name, value, max)` -- backs
    /// `held_names` / `held_count` / `set_held` / `add_held` so a card body
    /// that reads its 模仿标记 can run.
    pub held: Vec<(i32, String, i32, i32)>,
}

impl TestWorld {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: seed,
            money: vec![10_000; 4],
            marks: vec![],
            events: vec![],
            trigger: Trigger::default(),
            pos: vec![],
            owners: vec![],
            out: vec![],
            exile: vec![],
            gains: vec![],
            targeted: vec![],
            fixed_roll: None,
            field: vec![],
            plan: game_core::engine::MoveCtx::default(),
            move_settle: vec![],
            turn_end_settle: vec![],
            held: vec![],
        }
    }
    fn held_row(&self, player_id: i32, name: &str) -> Option<usize> {
        self.held
            .iter()
            .position(|(p, n, _, _)| *p == player_id && n == name)
    }
    pub fn d(&mut self, sides: i32) -> i32 {
        self.rng = self
            .rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.rng >> 33) % sides as u64) as i32 + 1
    }
}

impl CardWorld for TestWorld {
    fn place_card_on(&mut self, _: i32, _: i32, _: &str, _: Msg) -> i32 {
        -1
    }
    // held counters: a plain name-keyed row list (no instance stamping).
    fn held_names(&self, player_id: i32, prefix: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .held
            .iter()
            .filter(|(p, n, v, _)| *p == player_id && *v != 0 && n.starts_with(prefix))
            .map(|(_, n, _, _)| n.clone())
            .collect();
        names.dedup();
        names
    }
    fn count_held(&self, name: &str, player_id: i32) -> i32 {
        self.held_row(player_id, name)
            .map(|k| self.held[k].2)
            .unwrap_or(0)
    }
    fn held_max(&self, player_id: i32, name: &str) -> i32 {
        self.held_row(player_id, name)
            .map(|k| self.held[k].3)
            .unwrap_or(0)
    }
    fn set_held_name(&mut self, name: &str, player_id: i32, v: i32, max: i32, _: i32) {
        match self.held_row(player_id, name) {
            Some(k) => {
                self.held[k].2 = v;
                self.held[k].3 = max;
            }
            None => self.held.push((player_id, name.into(), v, max)),
        }
    }
    fn add_held(&mut self, name: &str, player_id: i32, n: i32, max: i32) -> i32 {
        let cur = self.held_count(player_id, name);
        // `max` 0 = uncapped (the ceiling here is cosmetic).
        let next = if max > 0 { (cur + n).min(max) } else { cur + n };
        self.set_held_name(name, player_id, next, max, -1);
        next - cur
    }
    // keyed state: the stub holds nothing, so every column reads 0 and writes
    // go nowhere. The real storage lives on `MatchPlayer::state`.
    fn state_var(&self, _: i32, _: &str) -> game_core::state::StateVar {
        game_core::state::StateVar::default()
    }
    fn state_get(&self, player_id: i32, key: &str) -> i32 {
        if key == bandori_std::state_key::EXILE {
            return self
                .exile
                .get(player_id.max(0) as usize)
                .copied()
                .unwrap_or(false) as i32;
        }
        0
    }
    fn state_min(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn state_max(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn state_expires(&self, _: i32, _: &str) -> Option<game_core::state::Tick> {
        None
    }
    fn state_set(&mut self, _: i32, _: &str, value: i32) -> i32 {
        value
    }
    fn state_add(&mut self, _: i32, _: &str, delta: i32) -> i32 {
        delta
    }
    fn state_set_bounds(&mut self, _: i32, _: &str, _: i32, _: i32) {}
    fn state_set_expires(&mut self, _: i32, _: &str, _: Option<game_core::state::Tick>) {}
    fn state_set_flags(&mut self, _: i32, _: &str, _: u8) {}
    fn tick_state(&mut self, _: i32, _: game_core::state::Tick) -> Vec<(String, i32)> {
        Vec::new()
    }
    fn set_move_settle_answer(&mut self, player_id: i32, answer: i32) {
        let i = player_id.max(0) as usize;
        if self.move_settle.len() <= i {
            self.move_settle.resize(i + 1, 0);
        }
        self.move_settle[i] = answer;
    }
    fn move_settle_answer(&self, player_id: i32) -> i32 {
        self.move_settle
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }
    fn set_turn_end_settle_answer(&mut self, player_id: i32, answer: i32) {
        let i = player_id.max(0) as usize;
        if self.turn_end_settle.len() <= i {
            self.turn_end_settle.resize(i + 1, 0);
        }
        self.turn_end_settle[i] = answer;
    }
    fn turn_end_settle_answer(&self, player_id: i32) -> i32 {
        self.turn_end_settle
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    fn roll(&mut self, player_id: i32, count: i32, sides: i32) -> i32 {
        let t = (0..count).map(|_| self.d(sides)).sum();
        self.events
            .push(format!("dice player_id={player_id} {count}d{sides}={t}"));
        t
    }
    fn log(&mut self, player_id: i32, msg: Msg) {
        self.events.push(format!("log player_id={player_id} {msg}"));
    }
    fn tile_count(&self) -> i32 {
        if !self.owners.is_empty() {
            self.owners.len() as i32
        } else {
            60
        }
    }
    fn place_mark(
        &mut self,
        tile: i32,
        _kind: &str,
        _category: &str,
        owner: i32,
        _src: i32,
        _count: i32,
        note: Msg,
        _fresh: bool,
    ) -> i32 {
        self.marks.push((tile, owner, note));
        // Return a plausible mark uid (the mock does not track real rows).
        1
    }
    fn money(&self, player_id: i32) -> i32 {
        self.money[player_id as usize]
    }
    fn gain(&mut self, player_id: i32, amount: i32, _: Msg) -> i32 {
        self.money[player_id as usize] += amount;
        self.gains.resize(player_id.max(0) as usize + 1, 0);
        self.gains[player_id as usize] += 1;
        amount
    }
    fn pay(&mut self, player_id: i32, amount: i32, _: Msg) -> i32 {
        self.money[player_id as usize] -= amount;
        amount
    }
    fn tile_named(&self, _: &str) -> i32 {
        -1
    }
    fn tile_owner(&self, tile: i32) -> i32 {
        self.owners.get(tile.max(0) as usize).copied().unwrap_or(-1)
    }
    fn player_pos(&self, player_id: i32) -> i32 {
        self.pos
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(-1)
    }
    fn tile_steps_ahead(&self, _: i32, _: i32) -> i32 {
        -1
    }
    fn rent_of(&self, _: i32) -> i32 {
        0
    }
    fn buy_price(&self, _: i32) -> i32 {
        0
    }
    fn build_cost(&self, _: i32) -> i32 {
        0
    }
    fn mortgage_value(&self, _: i32) -> i32 {
        0
    }
    fn owned_count(&self, _: i32) -> i32 {
        0
    }
    fn owned_at(&self, _: i32, _: i32) -> i32 {
        -1
    }
    fn player_count(&self) -> i32 {
        4
    }
    fn player_out(&self, player_id: i32) -> i32 {
        self.out
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(false) as i32
    }
    fn others_count(&self, player_id: i32) -> i32 {
        (0..self.money.len() as i32)
            .filter(|&i| i != player_id && self.player_out(i) == 0)
            .count() as i32
    }
    fn others_at(&self, player_id: i32, index: i32) -> i32 {
        (0..self.money.len() as i32)
            .filter(|&i| i != player_id && self.player_out(i) == 0)
            .nth(index.max(0) as usize)
            .unwrap_or(-1)
    }
    fn draw(&mut self, _: i32, _: i32) -> i32 {
        0
    }
    fn add_to_dest(&mut self, _: i32, _: &str, _: i32, _: bool) {}
    fn to_discard(&mut self, _: i32, _: &str) {}
    fn place_card(&mut self, _: i32, _: &str, _: game_core::msg::Msg) -> i32 {
        -1
    }
    fn set_dest(&mut self, _: i32, _: i32) {}
    fn set_transfer_to_dest(&mut self, _: i32, _: i32, _: i32) {}
    fn send_to_dest(&mut self, _: i32, _: i32) -> Option<i32> {
        None
    }
    fn transfer_to_dest(&mut self, _: i32, _: i32, _: i32) -> Option<i32> {
        None
    }
    fn rent_unit_mult(&self) -> i32 {
        10
    }
    fn add_rent_unit_bonus(&mut self, _: i32) -> i32 {
        0
    }
    fn teleport_to(&mut self, _: i32, _: i32) {}
    fn unplace_card(&mut self) -> i32 {
        0
    }
    fn is_placed(&self) -> i32 {
        0
    }
    fn count_marks(&self, _: i32, _: &game_core::state::MarkFilter<'_>) -> i32 {
        0
    }
    fn remove_marks(&mut self, _: i32, _: &game_core::state::MarkFilter<'_>) -> i32 {
        0
    }
    fn group_pool(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn add_group_pool(&mut self, _: i32, _: &str, _: i32, _: i32) -> i32 {
        0
    }
    fn gain_marker(&mut self, _: i32, _: &str, _: i32, _: Msg) -> i32 {
        0
    }
    fn apply_abnormal(&mut self, _: i32, _: i32, _: i32, _: i32) {}
    fn skip_main_move(&mut self, _: i32, _: i32) {}
    fn give_extra_turn(&mut self, _: i32) {}
    fn end_turn_now(&mut self, _: i32) {}
    fn teleport_as(&mut self, _: i32, _: i32, _: i32, _: i32) {}
    fn log_as(&mut self, _: i32, _: &str, _: Msg) {}
    fn trigger(&self) -> Trigger {
        self.trigger.clone()
    }
    fn set_trigger_move_roll(&mut self, roll: i32) {
        if let Some(m) = &mut self.trigger.mv {
            m.roll = Some(roll);
        } else {
            self.trigger.value = roll;
        }
    }
    fn set_trigger_value(&mut self, value: i32) {
        self.trigger.value = value;
    }
    fn take_card(&mut self, _: i32, _: &str, _: game_rules::CardPile) -> bool {
        false
    }
    fn cards_in(&self, _: i32, _: game_rules::CardPile) -> Vec<String> {
        Vec::new()
    }
    fn set_trigger_target(&mut self, to: i32) {
        self.trigger.target = to;
    }
    fn set_trigger_cancelled(&mut self) {
        self.trigger.negate_activation();
    }
    fn set_trigger_negate_effect(&mut self) {
        self.trigger.negate_effect();
    }
    fn set_trigger_abnormal_allowed(&mut self) {
        self.trigger.abnormal_allowed = true;
    }
    fn set_trigger_spare(&mut self, seat: i32) {
        self.trigger.spare(seat);
    }
    fn declare_trigger_effect(
        &mut self,
        kind: &str,
        target: i32,
        from: i32,
        tile: i32,
        value: i32,
    ) {
        self.trigger.declare(game_core::engine::rules::Effect {
            kind: kind.to_string(),
            target,
            from,
            tile,
            value,
        });
    }
    fn trig_card_is(&self, id: &str) -> i32 {
        (self.trigger.card.as_deref() == Some(id)) as i32
    }
    fn set_trigger_price(&mut self, v: i32) {
        if let Some(b) = &mut self.trigger.buy {
            b.price = v;
        }
    }
    fn set_trigger_deal_owner(&mut self, v: Option<game_core::engine::rules::Payee>) {
        if let Some(b) = &mut self.trigger.buy {
            b.deal_owner = v;
        }
    }
    fn set_trigger_deal_houses(&mut self, v: Option<i32>) {
        if let Some(b) = &mut self.trigger.buy {
            b.deal_houses = v;
        }
    }
    fn set_trigger_deal_mortgaged(&mut self, v: i32) {
        if let Some(b) = &mut self.trigger.buy {
            b.deal_mortgaged = v != 0;
        }
    }
    fn set_trigger_reason(&mut self, reason: &str) {
        self.trigger.reason = Some(reason.to_string());
    }
    // The test world models money, marks and dice only -- board/hand queries are
    // neutral until a test needs them. (`tile_is` / `tile_attr` / `tile_in`
    // default safely.)
    fn tile_group(&self, _: i32) -> i32 {
        -1
    }
    fn tile_price(&self, _: i32) -> i32 {
        0
    }
    fn houses_of(&self, _: i32) -> i32 {
        0
    }
    fn set_houses(&mut self, _: i32, _: i32) {}
    fn add_house(&mut self, _: i32, _: i32) -> i32 {
        0
    }
    fn mortgaged_of(&self, _: i32) -> i32 {
        0
    }
    fn set_mortgaged(&mut self, _: i32, _: i32) {}
    fn set_owner(&mut self, _: i32, _: i32) {}
    fn dist(&self, _: i32, _: i32) -> i32 {
        0
    }
    fn tile_forward(&self, _: i32, _: i32) -> i32 {
        0
    }
    fn nearest(&self, _: i32, _: i32) -> Vec<i32> {
        Vec::new()
    }
    fn nearest_with_prop(&self, _: i32, _: i32, _: Option<&str>) -> Vec<i32> {
        Vec::new()
    }
    fn neighbor(&self, _: i32, _: i32) -> i32 {
        -1
    }
    fn players_on_count(&self, _: i32, _: i32) -> i32 {
        0
    }
    fn players_on_at(&self, _: i32, _: i32, _: i32) -> i32 {
        -1
    }
    fn hand_count(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn hand_size(&self, _: i32) -> i32 {
        0
    }
    fn discard_count(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn deck_count(&self, _: i32) -> i32 {
        0
    }
    fn discard_size(&self, _: i32) -> i32 {
        0
    }
    fn discard_from_hand(&mut self, _: i32, _: &str) -> i32 {
        0
    }
    fn shuffle_into_deck(&mut self, _: i32, _: bool, _: bool) -> i32 {
        0
    }
    fn can_pay(&self, _: i32) -> i32 {
        1
    }
    fn cant_move_from(&self, _: i32, _: i32) -> i32 {
        0
    }
    fn spend_marker(&mut self, _: i32, _: &str, _: i32, _: Msg) -> i32 {
        0
    }
    fn add_marker_max(&mut self, _: i32, _: &str, _: i32) -> i32 {
        0
    }
    fn turn_player(&self) -> i32 {
        0
    }
    fn round_no(&self) -> i32 {
        0
    }
    fn turn_key(&self) -> i32 {
        1
    }
    fn persona_is(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn set_persona(&mut self, _: i32, _: &str) {}
    fn in_group(&self, _: i32, _: &str) -> i32 {
        0
    }
    fn fixed_roll(&self) -> i32 {
        self.fixed_roll.unwrap_or(-1)
    }
    fn gains_this_turn(&self, player_id: i32) -> i32 {
        self.gains
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }
    fn targeted_count(&self, player_id: i32) -> i32 {
        self.targeted
            .get(player_id.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }
    fn field_instances(&self, _: i32) -> Vec<(i32, String)> {
        self.field
            .iter()
            .enumerate()
            .map(|(uid, (id, _))| (uid as i32, id.clone()))
            .collect()
    }
    fn tile_at(&self, uid: i32) -> i32 {
        self.field
            .get(uid.max(0) as usize)
            .map(|(_, t)| *t)
            .unwrap_or(-2)
    }
    fn plan_mut(&mut self) -> &mut game_core::engine::MoveCtx {
        &mut self.plan
    }
}
