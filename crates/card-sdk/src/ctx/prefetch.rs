//! Opt-in, invocation-local state and current-instance prop prefetch.
//!
//! Each `rt::on` pushes a frame. Nested native-rules entries therefore restore
//! the caller's cache on return; an empty frame is the old-ABI fast path.

use alloc::vec::Vec;

#[cfg(test)]
use crate::abi::PrefetchRequest;
use crate::abi::{PrefetchReply, PrefetchState};
use crate::On;

struct StateEntry {
    key: &'static str,
    value: PrefetchState,
}

struct PropEntry {
    key: &'static str,
    value: i32,
}

struct CacheFrame {
    on: &'static On,
    player_id: i32,
    uid: i32,
    state: Vec<StateEntry>,
    props: Vec<PropEntry>,
    loaded: bool,
}

impl CacheFrame {
    fn empty(on: &'static On, player_id: i32) -> Self {
        let mut frame = Self {
            on,
            player_id,
            uid: i32::MIN,
            state: Vec::new(),
            props: Vec::new(),
            loaded: false,
        };
        frame.ensure_loaded();
        frame
    }

    fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        #[cfg(not(kani))]
        self.fetch();
    }

    #[cfg(not(kani))]
    fn fetch(&mut self) {
        let state = self.on.prefetch_state_of();
        let props = self.on.prefetch_props_of();
        let player_id = self.player_id;
        if state.is_empty() && props.is_empty() {
            return;
        }
        let request = postcard::to_allocvec(&(state, props)).unwrap_or_default();
        let (req_ptr, req_len) = super::in_bytes(&request);
        // A postcard i32 is at most five bytes; the two Vec lengths and uid
        // need at most another five each. One call, no sizing round trip.
        let cap = 16 + state.len() * 20 + props.len() * 5;
        let (out_ptr, scratch) = super::out_buf(cap);
        let n = unsafe { super::sys::prefetch(player_id, req_ptr, req_len, out_ptr, cap as i32) };
        if n <= 0 || n as usize > cap {
            return;
        }
        let bytes = super::out_read(out_ptr, n, scratch);
        let Ok(reply) = postcard::from_bytes::<PrefetchReply>(&bytes[..n as usize]) else {
            return;
        };
        self.uid = reply.uid;
        self.state = state
            .iter()
            .zip(reply.state)
            .map(|(&key, value)| StateEntry { key, value })
            .collect();
        self.props = props
            .iter()
            .zip(reply.props)
            .map(|(&key, value)| PropEntry { key, value })
            .collect();
    }
}

#[cfg(any(target_arch = "wasm32", kani))]
static mut FRAMES: Vec<CacheFrame> = Vec::new();

#[cfg(all(not(target_arch = "wasm32"), not(kani)))]
std::thread_local! {
    static FRAMES: std::cell::RefCell<Vec<CacheFrame>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

fn with_frames<R>(f: impl FnOnce(&mut Vec<CacheFrame>) -> R) -> R {
    #[cfg(any(target_arch = "wasm32", kani))]
    {
        // Single-threaded wasm instance / Kani proof. Avoid `static_mut_refs`.
        unsafe { f(&mut *core::ptr::addr_of_mut!(FRAMES)) }
    }
    #[cfg(all(not(target_arch = "wasm32"), not(kani)))]
    {
        FRAMES.with(|frames| f(&mut frames.borrow_mut()))
    }
}

/// One `rt::on` cache scope. Pop on every return and unwind path.
pub struct Frame;

impl Drop for Frame {
    fn drop(&mut self) {
        with_frames(|frames| {
            frames.pop();
        });
    }
}

/// Fetch an entry's declarations and push its invocation frame. Kani keeps the
/// old symbolic host paths (and its fixed 64-byte arena) rather than requiring
/// every proof to model the optional bulk import.
pub fn enter(on: &'static On, player_id: i32) -> Frame {
    let frame = CacheFrame::empty(on, player_id);
    with_frames(|frames| frames.push(frame));
    Frame
}

/// Conservative invalidation: every later read falls through to its old ABI.
pub fn invalidate() {
    with_frames(|frames| {
        if let Some(frame) = frames.last_mut() {
            frame.state.clear();
            frame.props.clear();
        }
    });
}

/// Update a cached state column after the host has committed the write.
/// Undeclared keys and invalidated frames have no entry and keep falling
/// through to the old ABI.
pub fn write_state(player_id: i32, key: &str, field: i32, value: i32) {
    with_frames(|frames| {
        let Some(frame) = frames.last_mut() else {
            return;
        };
        if frame.player_id != player_id {
            return;
        }
        if let Some(entry) = frame.state.iter_mut().find(|entry| entry.key == key) {
            match field {
                super::state::VALUE => entry.value.value = value,
                super::state::MAX => entry.value.max = value,
                super::state::EXPIRES => {
                    entry.value.expires = match value {
                        1 => 1,
                        2 => 2,
                        _ => 0,
                    };
                }
                super::state::FLAGS => entry.value.flags = value as u8 as i32,
                1 => {}
                _ => entry.value.value = value,
            }
        }
    });
}

/// Update a cached current-instance property after the host write.
pub fn write_self_prop(key: &str, value: i32) {
    with_frames(|frames| {
        let Some(frame) = frames.last_mut() else {
            return;
        };
        if frame.uid >= 0 {
            if let Some(entry) = frame.props.iter_mut().find(|entry| entry.key == key) {
                entry.value = value;
            }
        }
    });
}

/// Update a cached property when the write targets the cached instance.
pub fn write_prop(uid: i32, key: &str, value: i32) {
    with_frames(|frames| {
        let Some(frame) = frames.last_mut() else {
            return;
        };
        if uid >= 0 && frame.uid == uid {
            if let Some(entry) = frame.props.iter_mut().find(|entry| entry.key == key) {
                entry.value = value;
            }
        }
    });
}

pub fn state_get(player_id: i32, key: &str, field: i32, ptr: i32, len: i32) -> i32 {
    let hit = with_frames(|frames| {
        let frame = frames.last_mut()?;
        if frame.player_id != player_id {
            return None;
        }
        frame.ensure_loaded();
        let entry = frame.state.iter().find(|entry| entry.key == key)?;
        Some(match field {
            // Legacy MIN column: accepted by the old host import, not stored.
            1 => 0,
            2 => entry.value.max,
            3 => entry.value.expires,
            4 => entry.value.flags,
            _ => entry.value.value,
        })
    });
    hit.unwrap_or_else(|| unsafe { super::sys::state_get(player_id, ptr, len, field) })
}

pub fn self_prop(key: &str, ptr: i32, len: i32) -> i32 {
    let hit = with_frames(|frames| {
        let frame = frames.last_mut()?;
        frame.ensure_loaded();
        frame
            .props
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value)
    });
    hit.unwrap_or_else(|| unsafe { super::sys::self_prop(ptr, len) })
}

pub fn prop_at(uid: i32, key: &str, ptr: i32, len: i32) -> i32 {
    let hit = with_frames(|frames| {
        let frame = frames.last_mut()?;
        frame.ensure_loaded();
        if frame.uid != uid {
            return None;
        }
        frame
            .props
            .iter()
            .find(|entry| entry.key == key)
            .map(|entry| entry.value)
    });
    hit.unwrap_or_else(|| unsafe { super::sys::prop_at(uid, ptr, len) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::export;
    use crate::{Msg, On};
    use std::{cell::RefCell, collections::BTreeMap, vec::Vec};

    #[derive(Clone, Default)]
    struct Counts {
        prefetch: usize,
        state_get: usize,
        self_prop: usize,
        prop_at: usize,
        play_card: usize,
    }

    #[derive(Clone, Default)]
    struct Host {
        uid: i32,
        state: BTreeMap<(i32, String), PrefetchState>,
        props: BTreeMap<(i32, String), i32>,
        counts: Counts,
        prefetches: Vec<PrefetchRequest>,
        mutate_on_enter: bool,
        plan: game_core::engine::MoveCtx,
    }

    thread_local! {
        static HOST: RefCell<Host> = RefCell::new(Host::default());
        static OUT: RefCell<Vec<i32>> = RefCell::new(Vec::new());
    }

    fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
        HOST.with(|host| f(&mut host.borrow_mut()))
    }

    fn set_state(host: &mut Host, seat: i32, key: &str, value: PrefetchState) {
        host.state.insert((seat, String::from(key)), value);
    }

    fn set_prop(host: &mut Host, uid: i32, key: &str, value: i32) {
        host.props.insert((uid, String::from(key)), value);
    }

    fn reset() {
        with_host(|host| {
            *host = Host::default();
            host.uid = 7;
            set_state(
                host,
                0,
                "a",
                PrefetchState {
                    value: 11,
                    max: 22,
                    expires: 2,
                    flags: 3,
                },
            );
            set_state(
                host,
                0,
                "dynamic",
                PrefetchState {
                    value: 99,
                    ..Default::default()
                },
            );
            set_state(
                host,
                1,
                "a",
                PrefetchState {
                    value: 44,
                    ..Default::default()
                },
            );
            set_prop(host, 7, "p", 5);
            set_prop(host, 7, "dynamic", 8);
            set_prop(host, 8, "p", 6);
        });
        OUT.with(|out| out.borrow_mut().clear());
    }

    fn out() -> Vec<i32> {
        OUT.with(|out| out.borrow().clone())
    }

    fn counts() -> (usize, usize, usize, usize, usize) {
        with_host(|host| {
            let c = &host.counts;
            (c.prefetch, c.state_get, c.self_prop, c.prop_at, c.play_card)
        })
    }

    #[derive(Clone)]
    struct TestRules;

    fn test_card_info() -> &'static game_rules::CardInfo {
        static INFO: std::sync::LazyLock<game_rules::CardInfo> =
            std::sync::LazyLock::new(|| game_rules::CardInfo {
                id: String::from("TEST:child"),
                on: vec![game_rules::ManifestOn {
                    kind: game_rules::OnKind::Play as i32,
                    triggers: Vec::new(),
                    condition: None,
                    has_guard: false,
                    has_declare: false,
                    id: None,
                    messages: Vec::new(),
                    label: None,
                    presentation: Default::default(),
                    flash: Default::default(),
                    numeric: Default::default(),
                    pay_shape: Default::default(),
                    answer_effect: Default::default(),
                    all_kinds: false,
                    copies_previous: false,
                    cost: None,
                }],
                props: Default::default(),
                texts: Vec::new(),
                board_role: String::new(),
                governs: Vec::new(),
                gate_msgs: Vec::new(),
                gate_skip_msgs: Vec::new(),
                exemption_prop: String::new(),
                rule: false,
                derived: false,
            });
        &INFO
    }

    impl game_rules::RulesHandle for TestRules {
        fn by_id(&self, _id: &str) -> Option<i32> {
            Some(4)
        }

        fn card(&self, _i: i32) -> Option<&game_rules::CardInfo> {
            Some(test_card_info())
        }
    }

    #[allow(invalid_reference_casting)]
    impl game_rules::CardWorld for Host {
        fn roll(&mut self, _player_id: i32, _count: i32, _sides: i32) -> i32 {
            0
        }

        fn log(&mut self, _player_id: i32, _msg: game_rules::Msg) {}

        fn money(&self, _player_id: i32) -> i32 {
            0
        }

        fn pay(&mut self, _player_id: i32, amount: i32, _src: game_rules::Msg) -> i32 {
            amount
        }

        fn gain(&mut self, _player_id: i32, amount: i32, _src: game_rules::Msg) -> i32 {
            amount
        }

        fn state_var(&self, player_id: i32, key: &str) -> game_core::state::StateVar {
            let row = self
                .state
                .get(&(player_id, String::from(key)))
                .copied()
                .unwrap_or_default();
            game_core::state::StateVar {
                value: row.value,
                max: row.max,
                expires: match row.expires {
                    1 => Some(game_core::state::Tick::TurnStart),
                    2 => Some(game_core::state::Tick::TurnEnd),
                    _ => None,
                },
                flags: row.flags as u8,
            }
        }

        fn state_get(&self, player_id: i32, key: &str) -> i32 {
            let this = unsafe { &mut *(self as *const Host as *mut Host) };
            this.counts.state_get += 1;
            self.state_var(player_id, key).value
        }

        fn state_max(&self, player_id: i32, key: &str) -> i32 {
            self.state_var(player_id, key).max
        }

        fn state_expires(&self, player_id: i32, key: &str) -> Option<game_core::state::Tick> {
            self.state_var(player_id, key).expires
        }

        fn state_set(&mut self, player_id: i32, key: &str, value: i32) -> i32 {
            let mut row = self.state_var(player_id, key);
            row.value = value;
            set_state(
                self,
                player_id,
                key,
                PrefetchState {
                    value: row.value,
                    max: row.max,
                    expires: match row.expires {
                        Some(game_core::state::Tick::TurnStart) => 1,
                        Some(game_core::state::Tick::TurnEnd) => 2,
                        None => 0,
                    },
                    flags: row.flags as i32,
                },
            );
            value
        }

        fn state_add(&mut self, player_id: i32, key: &str, delta: i32) -> i32 {
            let value = self.state_get(player_id, key).saturating_add(delta);
            self.state_set(player_id, key, value)
        }

        fn state_set_flags(&mut self, player_id: i32, key: &str, flags: u8) {
            let mut row = self.state_var(player_id, key);
            row.flags = flags;
            self.state_set(player_id, key, row.value);
        }

        fn state_set_max(&mut self, player_id: i32, key: &str, max: i32) {
            let mut row = self.state_var(player_id, key);
            row.max = max;
            self.state_set(player_id, key, row.value);
        }

        fn state_set_expires(
            &mut self,
            player_id: i32,
            key: &str,
            expires: Option<game_core::state::Tick>,
        ) {
            let mut row = self.state_var(player_id, key);
            row.expires = expires;
            self.state_set(player_id, key, row.value);
        }

        fn tick_state(
            &mut self,
            _player_id: i32,
            _when: game_core::state::Tick,
        ) -> Vec<(String, i32)> {
            Vec::new()
        }

        fn place_card(&mut self, _player_id: i32, _card: &str, _note: game_rules::Msg) -> i32 {
            self.uid = 9;
            set_prop(self, 9, "p", 90);
            9
        }

        fn place_card_on(
            &mut self,
            player_id: i32,
            _tile: i32,
            card: &str,
            note: game_rules::Msg,
        ) -> i32 {
            self.place_card(player_id, card, note)
        }

        fn set_dest(&mut self, _dest: i32, _cause: i32) {}

        fn set_transfer_to_dest(&mut self, _to: i32, _dest: i32, _cause: i32) {}

        fn send_to_dest(&mut self, _dest: i32, _cause: i32) -> Option<i32> {
            None
        }

        fn transfer_to_dest(&mut self, _to: i32, _dest: i32, _cause: i32) -> Option<i32> {
            None
        }

        fn unplace_card(&mut self) -> i32 {
            self.uid = -1;
            0
        }

        fn shuffle_into_deck(&mut self, _player_id: i32, _hand: bool, _discard: bool) -> i32 {
            0
        }

        fn add_marker_max(&mut self, _player_id: i32, _name: &str, _n: i32) -> i32 {
            0
        }

        fn tile_count(&self) -> i32 {
            0
        }
        fn tile_named(&self, _name: &str) -> i32 {
            -1
        }
        fn tile_owner(&self, _tile: i32) -> i32 {
            -1
        }
        fn player_pos(&self, _player_id: i32) -> i32 {
            -1
        }
        fn tile_steps_ahead(&self, _player_id: i32, _steps: i32) -> i32 {
            -1
        }
        fn rent_of(&self, _tile: i32) -> i32 {
            0
        }
        fn buy_price(&self, _tile: i32) -> i32 {
            0
        }
        fn build_cost(&self, _tile: i32) -> i32 {
            0
        }
        fn mortgage_value(&self, _tile: i32) -> i32 {
            0
        }
        fn owned_count(&self, _player_id: i32) -> i32 {
            0
        }
        fn owned_at(&self, _player_id: i32, _index: i32) -> i32 {
            -1
        }
        fn tile_group(&self, _tile: i32) -> i32 {
            -1
        }
        fn tile_price(&self, _tile: i32) -> i32 {
            0
        }
        fn houses_of(&self, _tile: i32) -> i32 {
            0
        }
        fn set_houses(&mut self, _tile: i32, _n: i32) {}
        fn add_house(&mut self, _tile: i32, _n: i32) -> i32 {
            0
        }
        fn mortgaged_of(&self, _tile: i32) -> i32 {
            0
        }
        fn set_mortgaged(&mut self, _tile: i32, _v: i32) {}
        fn set_owner(&mut self, _tile: i32, _player_id: i32) {}
        fn dist(&self, _a: i32, _b: i32) -> i32 {
            0
        }
        fn tile_forward(&self, _a: i32, _b: i32) -> i32 {
            0
        }
        fn nearest(&self, _by: i32, _kind: i32) -> Vec<i32> {
            Vec::new()
        }
        fn nearest_with_prop(&self, _by: i32, _kind: i32, _key: Option<&str>) -> Vec<i32> {
            Vec::new()
        }
        fn neighbor(&self, _player_id: i32, _dir: i32) -> i32 {
            -1
        }
        fn players_on_count(&self, _tile: i32, _except: i32) -> i32 {
            0
        }
        fn players_on_at(&self, _tile: i32, _except: i32, _index: i32) -> i32 {
            -1
        }
        fn player_count(&self) -> i32 {
            4
        }
        fn player_out(&self, _player_id: i32) -> i32 {
            0
        }
        fn others_count(&self, _player_id: i32) -> i32 {
            3
        }
        fn others_at(&self, _player_id: i32, index: i32) -> i32 {
            index
        }
        fn draw(&mut self, _player_id: i32, _n: i32) -> i32 {
            0
        }
        fn add_to_dest(&mut self, _player_id: i32, _card: &str, _dest: i32, _counted: bool) {}
        fn take_card(&mut self, _player_id: i32, _card: &str, _pile: game_rules::CardPile) -> bool {
            false
        }
        fn cards_in(&self, _player_id: i32, _pile: game_rules::CardPile) -> Vec<String> {
            Vec::new()
        }
        fn to_discard(&mut self, _player_id: i32, _card: &str) {}
        fn hand_count(&self, _player_id: i32, _card: &str) -> i32 {
            0
        }
        fn hand_size(&self, _player_id: i32) -> i32 {
            0
        }
        fn discard_count(&self, _player_id: i32, _card: &str) -> i32 {
            0
        }
        fn deck_count(&self, _player_id: i32) -> i32 {
            0
        }
        fn discard_size(&self, _player_id: i32) -> i32 {
            0
        }
        fn discard_from_hand(&mut self, _player_id: i32, _card: &str) -> i32 {
            0
        }
        fn is_placed(&self) -> i32 {
            (self.uid >= 0) as i32
        }
        fn gain_marker(
            &mut self,
            _player_id: i32,
            _name: &str,
            _n: i32,
            _reason: game_rules::Msg,
        ) -> i32 {
            0
        }
        fn apply_abnormal(&mut self, _player_id: i32, _kind: i32, _from: i32, _tile: i32) {}
        fn skip_main_move(&mut self, _player_id: i32, _locked: i32) {}
        fn give_extra_turn(&mut self, _player_id: i32) {}
        fn end_turn_now(&mut self, _player_id: i32) {}
        fn teleport_as(&mut self, _player_id: i32, _tile: i32, _settles: i32, _main: i32) {}
        fn log_as(&mut self, _player_id: i32, _kind: &str, _msg: game_rules::Msg) {}
        fn can_pay(&self, _player_id: i32) -> i32 {
            1
        }
        fn cant_move_from(&self, _player_id: i32, _from: i32) -> i32 {
            0
        }
        fn spend_marker(
            &mut self,
            _player_id: i32,
            _name: &str,
            _n: i32,
            _reason: game_rules::Msg,
        ) -> i32 {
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
        fn persona_is(&self, _player_id: i32, _name: &str) -> i32 {
            0
        }
        fn set_persona(&mut self, _player_id: i32, _name: &str) {}
        fn in_group(&self, _player_id: i32, _group: &str) -> i32 {
            0
        }
        fn rent_unit_mult(&self) -> i32 {
            10
        }
        fn add_rent_unit_bonus(&mut self, _n: i32) -> i32 {
            0
        }
        fn teleport_to(&mut self, _player_id: i32, _tile: i32) {}
        fn set_trigger_move_roll(&mut self, _roll: i32) {}
        fn set_trigger_value(&mut self, _value: i32) {}
        fn set_trigger_target(&mut self, _to: i32) {}
        fn set_trigger_cancelled(&mut self) {}
        fn set_trigger_abnormal_allowed(&mut self) {}
        fn set_trigger_negate_effect(&mut self) {}
        fn set_trigger_spare(&mut self, _seat: i32) {}
        fn declare_trigger_effect(
            &mut self,
            _kind: &str,
            _target: i32,
            _from: i32,
            _tile: i32,
            _value: i32,
        ) {
        }
        fn trig_card_is(&self, _id: &str) -> i32 {
            0
        }
        fn set_trigger_price(&mut self, _value: i32) {}
        fn set_trigger_deal_owner(&mut self, _owner: Option<game_kinds::Payee>) {}
        fn set_trigger_deal_houses(&mut self, _houses: Option<i32>) {}
        fn set_trigger_deal_mortgaged(&mut self, _mortgaged: i32) {}
        fn set_trigger_reason(&mut self, _reason: &str) {}
        fn plan_mut(&mut self) -> &mut game_core::engine::MoveCtx {
            &mut self.plan
        }

        fn self_uid(&self) -> i32 {
            let this = unsafe { &mut *(self as *const Host as *mut Host) };
            this.counts.prefetch += 1;
            self.uid
        }

        fn set_self_uid(&mut self, uid: i32) {
            self.uid = uid;
        }

        fn self_prop(&self, key: &str) -> i32 {
            let this = unsafe { &mut *(self as *const Host as *mut Host) };
            this.counts.self_prop += 1;
            self.props
                .get(&(self.uid, String::from(key)))
                .copied()
                .unwrap_or(0)
        }

        fn set_self_prop(&mut self, key: &str, value: i32) -> i32 {
            self.set_prop_at(self.uid, key, value)
        }

        fn prop_at(&self, uid: i32, key: &str) -> i32 {
            let this = unsafe { &mut *(self as *const Host as *mut Host) };
            this.counts.prop_at += 1;
            self.props
                .get(&(uid, String::from(key)))
                .copied()
                .unwrap_or(0)
        }

        fn set_prop_at(&mut self, uid: i32, key: &str, value: i32) -> i32 {
            if uid >= 0 {
                set_prop(self, uid, key, value);
            }
            value
        }

        fn enter_card(&mut self, _id: &str) -> (String, i32, Option<i32>, i32) {
            self.counts.play_card += 1;
            set_state(
                self,
                0,
                "a",
                PrefetchState {
                    value: 60,
                    ..Default::default()
                },
            );
            set_prop(self, self.uid, "p", 60);
            (String::new(), 0, None, self.uid)
        }

        fn trigger(&self) -> game_rules::Trigger {
            if self.mutate_on_enter {
                // `trigger` is called by hostfns::body_enter after the bulk read.
                let this = unsafe { &mut *(self as *const Host as *mut Host) };
                this.mutate_on_enter = false;
                set_state(
                    this,
                    0,
                    "a",
                    PrefetchState {
                        value: 33,
                        ..Default::default()
                    },
                );
                set_prop(this, this.uid, "p", 55);
            }
            game_rules::Trigger::default()
        }
    }

    struct TestCtx {
        state: game_rules::HostState<Host, TestRules>,
        fuel: u64,
    }

    impl game_rules::HostCtx for TestCtx {
        type World = Host;
        type Rules = TestRules;

        fn st(&self) -> &game_rules::HostState<Host, TestRules> {
            &self.state
        }

        fn st_mut(&mut self) -> &mut game_rules::HostState<Host, TestRules> {
            &mut self.state
        }

        fn read_guest(&mut self, ptr: i32, len: i32) -> Result<Vec<u8>, game_rules::HostError> {
            let bytes = crate::native::read(ptr, len.max(0) as usize);
            if let Ok(request) = postcard::from_bytes::<PrefetchRequest>(&bytes) {
                self.state
                    .world
                    .as_mut()
                    .expect("test world installed")
                    .prefetches
                    .push(request);
            }
            Ok(bytes)
        }

        fn write_guest(&mut self, ptr: i32, bytes: &[u8]) -> Result<(), game_rules::HostError> {
            crate::native::write(ptr, bytes);
            Ok(())
        }

        fn fuel(&mut self) -> Result<u64, game_rules::HostError> {
            Ok(self.fuel)
        }

        fn set_fuel(&mut self, value: u64) -> Result<(), game_rules::HostError> {
            self.fuel = value;
            Ok(())
        }

        fn call_entry(
            &mut self,
            nested: game_rules::HostState<Host, TestRules>,
            card: i32,
            entry: i32,
            op: i32,
            player_id: i32,
            _arg: &[u8],
            _want_msg: bool,
        ) -> (
            Result<game_rules::CallOut, game_rules::HostError>,
            game_rules::HostState<Host, TestRules>,
            u64,
        ) {
            let child = TestCtx {
                state: nested,
                fuel: self.fuel,
            };
            let previous = game_rules::native_shims::install_host(Box::new(child));
            let code = crate::rt::on(BANDS, card, entry, op, player_id);
            let installed = game_rules::native_shims::take_host().expect("nested host installed");
            let child = unsafe { Box::from_raw(Box::into_raw(installed) as *mut TestCtx) };
            if let Some(previous) = previous {
                let _ = game_rules::native_shims::install_host(previous);
            }
            let fuel = child.fuel;
            (Ok(game_rules::CallOut::Code(code)), child.state, fuel)
        }
    }

    fn read_body(_player_id: i32) -> crate::Asked {
        let values = [
            crate::ctx::state::get(0, "a"),
            crate::ctx::state::get(0, "a"),
            crate::ctx::state::max(0, "a"),
            crate::ctx::state::expires(0, "a"),
            crate::ctx::state::get(0, "missing"),
            crate::ctx::state::get(0, "dynamic"),
            crate::ctx::state::get(1, "a"),
            crate::ctx::prop("p"),
            crate::ctx::prop("p"),
            crate::ctx::prop("missing"),
            crate::ctx::prop("dynamic"),
            crate::ctx::prop_at(7, "p"),
            crate::ctx::prop_at(8, "p"),
        ];
        OUT.with(|out| out.borrow_mut().extend(values));
        Ok(())
    }

    fn write_body(_player_id: i32) -> crate::Asked {
        OUT.with(|out| {
            let mut out = out.borrow_mut();
            out.extend([crate::ctx::state::get(0, "a"), crate::ctx::prop("p")]);
        });
        crate::ctx::state::set(0, "a", 12);
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(0, "a"),
                crate::ctx::state::max(0, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        crate::ctx::set_prop("p", 7);
        OUT.with(|out| out.borrow_mut().push(crate::ctx::prop("p")));
        crate::ctx::state::add(0, "a", 1);
        OUT.with(|out| out.borrow_mut().push(crate::ctx::state::get(0, "a")));
        crate::ctx::set_prop_at(7, "p", 8);
        OUT.with(|out| out.borrow_mut().push(crate::ctx::prop("p")));
        Ok(())
    }

    fn nested_body(player_id: i32) -> crate::Asked {
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        crate::ctx::play_card("TEST:child", player_id)?;
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        Ok(())
    }

    fn place_body(player_id: i32) -> crate::Asked {
        OUT.with(|out| out.borrow_mut().push(crate::ctx::prop("p")));
        let uid = crate::ctx::place_card_at(player_id, "TEST:x", &Msg::new("note"));
        OUT.with(|out| {
            out.borrow_mut()
                .extend([uid, crate::ctx::prop("p"), crate::ctx::prop_at(7, "p")]);
        });
        crate::ctx::unplace_self();
        OUT.with(|out| out.borrow_mut().push(crate::ctx::prop("p")));
        Ok(())
    }

    fn pair_body(player_id: i32) -> crate::Asked {
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        Ok(())
    }

    fn selective_body(player_id: i32) -> crate::Asked {
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::state::get(player_id, "dynamic"),
                crate::ctx::prop("p"),
                crate::ctx::prop("dynamic"),
            ]);
        });
        Ok(())
    }

    fn empty_body(_player_id: i32) -> crate::Asked {
        Ok(())
    }

    fn metadata_body(player_id: i32) -> crate::Asked {
        crate::ctx::state::set(player_id, "a", 7);
        crate::ctx::state::set_max(player_id, "a", 9);
        crate::ctx::state::set_expires(player_id, "a", 3);
        crate::ctx::state::set_flags(player_id, "a", 0x1ff);
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::state::max(player_id, "a"),
                crate::ctx::state::expires(player_id, "a"),
                super::state_get(player_id, "a", crate::ctx::state::FLAGS, 0, 0),
            ]);
        });
        Ok(())
    }

    fn card_buy_body(player_id: i32) -> crate::Asked {
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        let _ = crate::ctx::card_buy(player_id, 0);
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        Ok(())
    }

    fn negative_uid_body(_player_id: i32) -> crate::Asked {
        crate::ctx::set_prop_at(-1, "p", 7);
        crate::ctx::set_prop("p", 8);
        OUT.with(|out| out.borrow_mut().push(crate::ctx::prop("p")));
        Ok(())
    }

    fn direct_writes_body(player_id: i32) -> crate::Asked {
        crate::ctx::set_mortgaged(0, true);
        let _ = crate::ctx::set_card_face_down(player_id, "TEST:x", true);
        let _ = crate::ctx::set_card_immune(player_id, "TEST:x", true);
        let _ = crate::ctx::set_card_tile(player_id, "TEST:x", 0);
        let _ = crate::ctx::set_self_tile(0);
        let _ = crate::ctx::set_self_immune(true);
        let _ = crate::ctx::set_self_immune_except_owner(true);
        let _ = crate::ctx::set_counter("c", 1);
        let _ = crate::ctx::set_counter_max_at(7, "c", 1);
        let _ = crate::ctx::add_counter_at(7, "c", 1, 0);
        let _ = crate::ctx::add_card_counter(player_id, "TEST:x", "c", 1, 0);
        let note = Msg::new("note");
        let _ = crate::ctx::place_mark(0, "c", "", 0, 7, 1, &note, crate::abi::Stack::Fresh);
        let _ =
            crate::ctx::place_mark_pair(0, 1, "c", "", 0, 7, 1, &note, crate::abi::Stack::Fresh);
        let _ = crate::ctx::bump_mark(0, &crate::abi::MarkFilter::any(), 1);
        let _ = crate::ctx::remove_marks(0, &crate::abi::MarkFilter::any());
        let _ = crate::ctx::remove_mark(crate::abi::MarkRef::NONE);
        let _ = crate::ctx::move_units("c", -1, -1, -1, -1, 1);
        OUT.with(|out| {
            out.borrow_mut().extend([
                crate::ctx::state::get(player_id, "a"),
                crate::ctx::prop("p"),
            ]);
        });
        Ok(())
    }

    static CARDS: &[crate::CardDef] = &[
        crate::CardDef::new(
            "TEST:read",
            &[On::Play("", None, read_body).prefetch(&["a", "missing"], &["p", "missing"])],
        ),
        crate::CardDef::new(
            "TEST:write",
            &[On::Play("", None, write_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:nested",
            &[On::Play("", None, nested_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:place",
            &[On::Play("", None, place_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:pair",
            &[On::Play("", None, pair_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new("TEST:plain", &[On::Play("", None, pair_body)]),
        crate::CardDef::new(
            "TEST:selective",
            &[
                On::Play("", None, selective_body).prefetch(&["a"], &["p"]),
                On::Play("", None, selective_body).prefetch(&["dynamic"], &["dynamic"]),
            ],
        ),
        crate::CardDef::new(
            "TEST:eager",
            &[On::Play("", None, empty_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:metadata",
            &[On::Play("", None, metadata_body).prefetch(&["a"], &[])],
        ),
        crate::CardDef::new(
            "TEST:card-buy",
            &[On::Play("", None, card_buy_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:negative-uid",
            &[On::Play("", None, negative_uid_body).prefetch(&["a"], &["p"])],
        ),
        crate::CardDef::new(
            "TEST:direct-writes",
            &[On::Play("", None, direct_writes_body).prefetch(&["a"], &["p"])],
        ),
    ];
    static BANDS: &[&[crate::CardDef]] = &[CARDS];

    struct TestInline;

    impl game_rules::inline::InlineHost for TestInline {
        fn answer(&mut self, _run: &mut dyn std::any::Any, _p: game_rules::Prompt) -> Option<i32> {
            Some(1)
        }

        fn apply(
            &mut self,
            run: &mut dyn std::any::Any,
            _log: &mut game_core::engine::GuestLog,
            _start: game_core::engine::JournalStart,
            req: game_rules::HostRequest,
        ) -> Option<i32> {
            match req {
                game_rules::HostRequest::Raise { .. } => Some(1),
                game_rules::HostRequest::Buy { .. } => {
                    let host = run.downcast_mut::<Host>().unwrap();
                    set_state(
                        host,
                        0,
                        "a",
                        PrefetchState {
                            value: 60,
                            ..Default::default()
                        },
                    );
                    let uid = host.uid;
                    set_prop(host, uid, "p", 60);
                    Some(0)
                }
                game_rules::HostRequest::Leave { .. } => {
                    run.downcast_mut::<Host>().unwrap().uid = -1;
                    Some(0)
                }
                _ => Some(0),
            }
        }

        fn take_halt(&mut self) -> Option<game_core::engine::Halt> {
            None
        }
    }

    fn run(card: i32) {
        run_entry(card, 0);
    }

    fn run_entry(card: i32, entry: i32) {
        let world = with_host(|host| host.clone());
        let log = game_core::engine::GuestLog {
            answers: vec![1],
            ..Default::default()
        };
        let state = game_rules::HostState::new(TestRules, world, log, 0);
        let ctx = TestCtx {
            state,
            fuel: 100_000,
        };
        let previous = game_rules::native_shims::install_host(Box::new(ctx));
        let mut inline = TestInline;
        let result = game_rules::inline::with_inline_host(&mut inline, || {
            crate::rt::on(BANDS, card, entry, export::OP_RUN, 0)
        });
        let installed = game_rules::native_shims::take_host().expect("test host installed");
        if let Some(previous) = previous {
            let _ = game_rules::native_shims::install_host(previous);
        }
        let raw = Box::into_raw(installed);
        let mut ctx = unsafe { Box::from_raw(raw as *mut TestCtx) };
        with_host(|host| *host = ctx.state.world.take().expect("world returned"));
        assert_eq!(result, 0);
    }

    #[test]
    fn declared_reads_use_bulk_and_misses_use_old_imports() {
        reset();
        run(0);
        assert_eq!(out(), [11, 11, 22, 2, 0, 99, 44, 5, 5, 0, 8, 5, 6]);
        assert_eq!(counts(), (1, 2, 1, 3, 0));
    }

    #[test]
    fn entries_prefetch_only_their_own_keys() {
        reset();
        run_entry(6, 0);
        assert_eq!(out(), [11, 99, 5, 8]);
        assert_eq!(counts(), (1, 1, 1, 1, 0));
        assert_eq!(
            with_host(|host| host.prefetches.clone()),
            [PrefetchRequest {
                state: vec![String::from("a")],
                props: vec![String::from("p")],
            }]
        );

        reset();
        run_entry(6, 1);
        assert_eq!(out(), [11, 99, 5, 8]);
        assert_eq!(counts(), (1, 1, 1, 1, 0));
        assert_eq!(
            with_host(|host| host.prefetches.clone()),
            [PrefetchRequest {
                state: vec![String::from("dynamic")],
                props: vec![String::from("dynamic")],
            }]
        );
    }

    #[test]
    fn eager_loads_before_body_reads() {
        reset();
        run(7);
        assert!(out().is_empty());
        assert_eq!(counts(), (1, 0, 0, 1, 0));
        assert_eq!(
            with_host(|host| host.prefetches.clone()),
            [PrefetchRequest {
                state: vec![String::from("a")],
                props: vec![String::from("p")],
            }]
        );
    }

    #[test]
    fn metadata_writes_match_host_representation() {
        reset();
        run(8);
        assert_eq!(out(), [7, 9, 0, 255]);
    }

    #[test]
    fn legacy_card_buy_invalidates_inline_mutation() {
        reset();
        run(9);
        assert_eq!(out(), [11, 5, 60, 60]);
    }

    #[test]
    fn negative_uid_prop_writes_keep_old_semantics() {
        reset();
        with_host(|host| host.uid = -1);
        run(10);
        assert_eq!(out(), [0]);
    }

    #[test]
    fn direct_noncached_writes_preserve_prefetch() {
        reset();
        run(11);
        assert_eq!(out(), [11, 5]);
        assert_eq!(counts(), (1, 0, 0, 1, 0));
    }

    #[test]
    fn writes_and_nested_mutation_invalidate() {
        reset();
        run(1);
        assert_eq!(out(), [11, 5, 12, 22, 5, 7, 13, 8]);
        assert_eq!(counts(), (1, 1, 0, 1, 0));

        reset();
        run(2);
        assert_eq!(out(), [11, 5, 60, 60, 60, 60]);
        assert_eq!(counts(), (2, 1, 1, 2, 1));
    }

    #[test]
    fn uid_changes_and_new_frames_do_not_go_stale() {
        reset();
        run(3);
        assert_eq!(out(), [5, 9, 90, 5, 0]);
        assert_eq!(counts(), (3, 0, 2, 2, 0));

        reset();
        run(4);
        with_host(|host| {
            set_state(
                host,
                0,
                "a",
                PrefetchState {
                    value: 31,
                    ..Default::default()
                },
            );
            set_prop(host, 7, "p", 15);
        });
        run(4);
        assert_eq!(out(), [11, 5, 31, 15]);
        assert_eq!(counts(), (2, 0, 0, 2, 0));
    }

    #[test]
    fn body_entry_mutation_and_undeclared_cards_keep_old_behavior() {
        reset();
        with_host(|host| host.mutate_on_enter = true);
        run(4);
        assert_eq!(out(), [33, 55]);
        assert_eq!(counts(), (1, 0, 0, 1, 0));

        reset();
        run(5);
        assert_eq!(out(), [11, 5]);
        assert_eq!(counts(), (0, 1, 1, 0, 0));
    }
}
