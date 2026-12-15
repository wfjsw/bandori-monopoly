//! Wire types shared by server and client: match commands, room listings,
//! room members, and the join/version protocol constants.
//!
//! Transport is HTTP + SSE: a **match command** (`POST /api/rooms/{id}/act`),
//! room listings ([`RoomInfo`]) and SSE state frames. The command is exactly
//! the fields the client sends (`webui/src/core/types.ts` `Command`) -- the old
//! join/room/match union fields are gone rather than carried as dead weight.

use serde::{Deserialize, Serialize};

use crate::scoring::ScoreWeights;
use crate::state::BotMentality;
use crate::MatchMode;

/// Game name the protocol handshake checks.
pub const GAME: &str = "monopoly";
/// Protocol version. The pre-port TCP/Steam protocol spoke `"8"`; this port
/// speaks HTTP + SSE, so it starts a new number to keep old clients from
/// half-working.
pub const VERSION: &str = "9";
/// Request body limit, bytes.
pub const MAX_MESSAGE: usize = 1_048_576;
/// Seconds a dropped player keeps their player.
pub const REJOIN_WINDOW: f32 = 120.0;
/// Seconds of silence before a client counts as dropped.
pub const TIMEOUT: f32 = 20.0;

/// Join-reject reason codes.
pub mod reject {
    pub const PASSWORD: &str = "password";
    pub const FULL: &str = "full";
    pub const PLAYING: &str = "playing";
    pub const VERSION: &str = "version";
    pub const REJOIN: &str = "rejoin";
}

/// The message for a reject reason
/// (`err.join.<reason>`; the client has one per reason code).
pub fn describe(reason: &str) -> crate::msg::Msg {
    crate::msg::Msg::new(if reason.is_empty() {
        "err.join.failed".to_string()
    } else {
        format!("err.join.{reason}")
    })
}

/// One **match command** from the client.
/// The client sends exactly these fields; `serde(default)` keeps partial
/// commands (`{"act":"diceRollBefore"}`) working and unknown fields from older clients
/// are ignored rather than rejected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetMessage {
    /// "diceRollBefore" | "buy" | "build" | "mortgage" | "redeem" | "play" | "discard" |
    /// "end" | "ban" | "pick" | "preselect" | "deck" | "answer" | "vote" | "leave" | "debug"
    /// ("debug" only in debug builds -- see `engine/debug.rs`).
    pub act: String,
    /// Console operation: money / tp / give / draw / state. Read by
    /// `engine/debug.rs`, which is compiled only under `cfg(debug_assertions)`;
    /// the field itself remains on every build so a record's `Input::Act` shape
    /// does not depend on the profile.
    pub debug: String,
    /// `ban` / `pick` / `preselect`: the persona id.
    ///
    /// Seat persona. JSON key is `persona`.
    /// `Input::Act` embeds this in `RecordBody`, and `body_check` re-serializes
    /// archived `.bdrec` bodies byte-identically. Renaming the key breaks every
    /// stored check hash (`parse_record`). Do not "neutralize" this rename.
    pub persona: String,
    /// `play` / `discard`: the card id.
    pub card: String,
    /// `deck` (the deck) / `answer` (the picked options).
    pub cards: Vec<String>,
    /// `buy`/`build`/`mortgage`/`redeem`: the tile; `roll`: the die total the
    /// client is confirming; `answer`/`vote`: the number chosen.
    pub value: i32,
    /// `answer`: the prompt id being answered.
    pub prompt: i32,
    /// `debug`: player index, -1 = the sender. `answer`: the original target
    /// player field (not currently used by the prompt handler).
    pub target: i32,
    /// Client's `clockSync.toServer(performance.now())` stamp at send. The
    /// server replaces `network_ms` with the measured one-way delay.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub client_sent_at: f64,
    /// Server-derived input latency, milliseconds. Never trust a client value
    /// when the API can measure it; zero means no usable stamp.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub network_ms: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for NetMessage {
    fn default() -> Self {
        Self {
            act: String::new(),
            debug: String::new(),
            persona: String::new(),
            card: String::new(),
            cards: Vec::new(),
            value: 0,
            prompt: 0,
            target: -1,
            client_sent_at: 0.0,
            network_ms: 0.0,
        }
    }
}

impl NetMessage {
    /// An `act` message, the common case for match input.
    pub fn act(act: impl Into<String>) -> Self {
        Self {
            act: act.into(),
            ..Self::default()
        }
    }
}

/// A room listing. Transport-only fields (lobby handle, address, port) have no
/// equivalent over HTTP and are not carried.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoomInfo {
    pub id: String,
    pub name: String,
    pub ranked: bool,
    pub max_players: i32,
    pub locked: bool,
    pub playing: bool,
    pub theme: String,
    pub weights: ScoreWeights,
    /// Match clock / timer settings (`game_core::clock::ClockSettings`), the
    /// host-editable twin of `weights`. Defaults reproduce the pre-settings
    /// constants. Nested object on the wire: `{ baseTime, bonusTime, baseRefill,
    /// banSeconds, pickSeconds, deckSeconds, bankruptAuctionTime }`.
    #[serde(default)]
    pub clock: crate::clock::ClockSettings,
    /// The rule build this room plays (`docs/SERVER.md` §Rule builds). Empty
    /// on records from before builds existed; the server resolves that to its
    /// default build.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub build: String,
    pub members: Vec<RoomMember>,
    /// Watchers with no seat: they see the public view, never act, and never
    /// count toward [`Self::is_full`] or the match's participants. Absent on
    /// the wire while empty so a room without spectators serializes as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spectators: Vec<RoomSpectator>,
    /// Commit-reveal fairness (`docs/FAIRNESS.md`). `commit` is published the
    /// moment the room is **created** -- before any entropy can be collected
    /// -- and a fresh one is drawn after every match; the openings (server
    /// seed / salt / player nonces) are **never** in here -- they reach a
    /// client only inside the sealed post-match record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fair: Option<crate::fair::FairPublic>,
}

impl RoomInfo {
    pub fn mode(&self) -> MatchMode {
        if self.ranked {
            MatchMode::Ranked
        } else {
            MatchMode::Casual
        }
    }

    /// Player counts allowed to start: Ranked 5-6, Casual 3-10 (from the game's own
    /// multiplayer guide; the host may force-start below the minimum).
    pub fn player_range(&self) -> (usize, usize) {
        if self.ranked {
            (5, 6)
        } else {
            (3, 10)
        }
    }

    pub fn host(&self) -> Option<&RoomMember> {
        self.members.iter().find(|m| m.host)
    }

    /// The spectator with this member id, if any.
    pub fn spectator(&self, id: i32) -> Option<&RoomSpectator> {
        self.spectators.iter().find(|s| s.id == id)
    }

    pub fn is_full(&self) -> bool {
        self.members.len() as i32 >= self.max_players
    }
}

/// One room seat. A client-local `local` flag is not serialized.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoomMember {
    pub id: i32,
    pub player: String,
    /// Seat persona. JSON key is `persona`.
    /// `RecordBody` embeds `MatchSetup.members`, and `body_check` re-serializes
    /// archived `.bdrec` bodies byte-identically. Do not rename the key.
    pub persona: String,
    pub cn_id: String,
    pub ready: bool,
    pub host: bool,
    pub bot: bool,
    pub away: bool,
    /// Bot decision policy (bots only). Carried on the room record so the match
    /// can apply it when it starts; serde-defaults to standard.
    pub mentality: BotMentality,
}

/// One room spectator: a watcher with no seat.
///
/// Deliberately **not** a [`RoomMember`] with a flag: `RoomMember` is embedded
/// in `MatchSetup.members` and `body_check` re-serializes archived `.bdrec`
/// bodies byte-identically (`record.rs`), so its shape must not move. Ids come
/// from the same counter as seats, so a spectator id is never a seat id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RoomSpectator {
    pub id: i32,
    pub player: String,
    /// JSON key is `persona` (same wire name as [`RoomMember::persona`]).
    pub persona: String,
    pub cn_id: String,
}

/// The next bot name not already in `taken`: the data's bot
/// name list in order, then again with a 2, 3, ... suffix.
pub fn bot_name<'a, S: AsRef<str>>(
    names: &[S],
    taken: impl Iterator<Item = &'a str> + Clone,
) -> String {
    if names.is_empty() {
        return String::new();
    }
    for round in 0.. {
        for base in names {
            let base = base.as_ref();
            let name = if round == 0 {
                base.to_string()
            } else {
                format!("{base}{}", round + 1)
            };
            if !taken.clone().any(|t| t == name) {
                return name;
            }
        }
        if round > 64 {
            break; // every name in the list is taken 65 times over
        }
    }
    String::new()
}

/// Clean a display name: trim, then cap at 16 **UTF-16 code units**. A surrogate
/// pair cut in half at the limit is dropped rather than leaving an invalid half
/// persona. May return "" (callers reject empty names).
pub fn clean_name(name: &str) -> String {
    let mut out = String::new();
    let mut units = 0;
    for ch in name.trim().chars() {
        units += ch.len_utf16();
        if units > 16 {
            break;
        }
        out.push(ch);
    }
    out
}
