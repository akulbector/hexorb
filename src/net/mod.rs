//! LAN protocol and transport.
//!
//! Every message is a frame: a little-endian u32 length, then a one-byte tag,
//! then the fields. All numbers are little-endian, floats are sent as their
//! IEEE-754 bits, and strings are a u16 length plus UTF-8 bytes, so nothing
//! depends on byte order, pointer size or the platform's float formatting.
//!
//! The first two messages (Hello, tag 1, and Refuse, tag 2) keep the same
//! layout in every version, so two different versions can always tell each
//! other that they do not match.
//!
//! Protocol 8 includes field and animal requests, selected slots, activity,
//! host-computed food and air, livestock timers and fishing floats.
//! Protocol 4 adds knockback to hits on players and the kind of sound to
//! entity sounds. Protocol 3 sends cells as u16 values (block id and state bits, see
//! `world::Voxel`), items as u16 ids, and authoritative 36-slot inventories
//! (item, count, durability) from host to guest while guests send inventory,
//! crafting, block and hit actions with their selected hotbar slot. Creatures
//! travel as `NetEntity`: a kind id and a body whose layout belongs to that
//! kind, so new kinds of entity need no change to the message layout; a guest
//! skips bodies of kinds it does not draw.
//!
//! Sockets are non-blocking and polled once per frame from the game thread,
//! so the network never needs threads of its own and the game never waits
//! on it. Only the first TCP connect runs on a short-lived thread.

use crate::craft::{Stack, SLOTS};
use crate::world::{SaveState, Voxel};
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

mod codec;
mod discovery;
mod socket;
mod sync;

pub use codec::{get_entity, put_entity, R, W};
pub use discovery::*;
pub use socket::*;
pub use sync::*;

pub const MAGIC: [u8; 4] = *b"HXRB";
/// Bump when any message layout or game rule that both sides must share changes.
pub const PROTOCOL: u32 = 55;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StoreKey {
    Block((u32, i32)),
    Creature(u32),
    /// the carrysack in this slot of the player's own pack
    Sack(u8),
}

impl From<(u32, i32)> for StoreKey {
    fn from(cell: (u32, i32)) -> Self { Self::Block(cell) }
}

impl StoreKey {
    pub fn write(self, w: &mut W) {
        match self {
            Self::Block((t, k)) => { w.u8(0); w.u32(t); w.u16(k as u16); }
            Self::Creature(id) => { w.u8(1); w.u32(id); }
            Self::Sack(slot) => { w.u8(2); w.u8(slot); }
        }
    }

    pub fn read(r: &mut R) -> Result<Self, String> {
        match r.u8()? {
            0 => Ok(Self::Block((r.u32()?, i32::from(r.u16()?)))),
            1 => Ok(Self::Creature(r.u32()?)),
            2 => Ok(Self::Sack(r.u8()?)),
            _ => Err("Unknown storage key".into()),
        }
    }
}
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PORT: u16 = 47800;
pub const DISCOVERY_PORT: u16 = 47801;
pub const DISCOVERY_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 71, 80);
pub const MAX_FRAME: usize = 32 << 20;
/// Cells in one region; a longer region message is damaged.
pub const MAX_REGION_CELLS: usize = crate::planet::SLOTS * crate::planet::LAYERS as usize;
pub const MAX_PLAYERS: usize = 8;
/// A connection that has sent nothing for this long is treated as gone.
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// Drop a client whose unsent data grows past this (it stopped reading).
pub const MAX_BACKLOG: usize = 48 << 20;
const BEACON_TAG: &[u8; 8] = b"HXRB-LAN";

#[derive(Clone, Debug, PartialEq)]
pub struct NetPlayer {
    pub vitals:crate::world::Vitals,
    pub activity:u8,
    pub slot:u8,
    pub id: u16,
    /// feet position in world space
    pub pos: [f32; 3],
    pub heading: [f32; 3],
    pub pitch: f32,
    pub health: f32,
    /// bit 0 flying, bit 1 in water, bit 2 just hurt
    pub flags: u8,
    /// item ids of the armour worn, in `ArmourSlot` order (0 for none)
    pub armour: [u16; crate::craft::ARMOUR_SLOTS],
    /// item id currently held in the player's selected hotbar slot (0 for empty hand)
    pub held: u16,
    pub off_hand: u16,
    pub draw: u8,
    pub look: u32,
}

/// One moving thing in the world, as the host sends it in snapshots.
#[derive(Clone, Debug, PartialEq)]
pub struct NetEntity {
    pub id: u32,
    /// what it is; says how to read `body`
    pub kind: u16,
    /// feet position in world space
    pub pos: [f32; 3],
    pub heading: [f32; 3],
    /// kind-specific state, at most 65535 bytes
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Welcome {
    pub id: u16,
    pub seed: u64,
    pub time: f32,
    /// spawn direction xyz and feet layer
    pub spawn: [f32; 4],
    /// this player's state from an earlier visit
    pub saved: Option<SaveState>,
    /// planet size (subdivisions along each icosahedron edge); the guest
    /// generates the same world from it and `seed`
    pub freq: u32,
    pub host_name: String,
    pub pvp: bool,
    pub creative: bool,
    pub players: Vec<(u16, String)>,
    /// the realm the guest starts in; `spawn` is a place in it
    pub realm: u8,
    /// terrain generator version of the host's world
    pub gen_version: u32,
}

/// An inventory or crafting request sent from a guest to the authoritative host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvAction {
    WriteBook { slot: u8, book: crate::craft::book::Book },
    Stock { slot: u8, item: u16 },
    Imprint { cell: u64, slot: u8, offer: u8 },
    /// work slot `a` with slot `b` at the mending bench in `cell`
    Mend { cell: u64, a: u8, b: u8 },
    /// upgrade slot `a` with an ingot in slot `b` at the tempering bench in `cell`
    Upgrade { cell: u64, a: u8, b: u8 },
    /// name the item in `slot` at the mending bench in `cell`
    NameItem { cell: u64, slot: u8, name: crate::craft::mend::ItemName },
    Beacon { cell: u64, effect: u8, slot: u8 },
    Barter {id:u32,row:u8,give:u8},
    Tend {slot:u8,id:u32},
    /// name creature `id` with the name tag in hotbar `slot`
    Name { slot: u8, id: u32, name: crate::mobs::Name },
    Use { slot:u8, cell:u64 },
    /// take what the display block in `cell` shows (game::display)
    Take { cell: u64 },
    /// swap worn armour and the tool in hotbar `slot` with the gear stand in `cell`
    Dress { slot: u8, cell: u64 },
    Drop { slot: u8, all: bool },
    Swap { a: u8, b: u8 },
    MoveOrSwap { from: u8, to: u8 },
    Split { from: u8, to: u8 },
    Craft { recipe: u16 },
}

/// Largest number of slots in a placed storage container.
pub const MAX_STORE_SLOTS: usize = 36;

/// One slot edit between a player's inventory (0..SLOTS) and an open
/// storage container (SLOTS..SLOTS + cap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreOp {
    MoveOrSwap { from: u8, to: u8 },
    Split { from: u8, to: u8 },
    QuickMove { slot: u8 },
}

/// Guest action on something that carries players: a raft, whose id has
/// `RAFT_ID_BIT` set, or a mount, which has a creature id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaftAction {
    Place { cell: u64, slot: u8 },
    Board { id: u32 },
    Leave,
    Steer { id: u32, forward: i8, turn: i8 },
    Break { id: u32 },
    /// a mount's jump, `power` of 255 being a full charge
    Leap { id: u32, power: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BedResult { Sleep, Day, Taken, Unsafe }

#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    Hello { protocol: u32, version: String, name: String, grid_hash: u64 },
    Refuse { reason: String },
    Welcome(Box<Welcome>),
    /// cells the host changed: cell index and new value
    Cells { cells: Vec<(u64, Voxel)> },
    InitDone,
    /// guest -> host: the guest generated this region, with this hash of
    /// its cells; the host answers with the region's edits, and its cells
    /// first if the hash differs
    RegionCheck { region: u32, hash: u64 },
    /// host -> guest: every cell of a region the guest generated differently
    RegionData { region: u32, cells: Vec<Voxel> },
    /// host -> guest: everything about this region has been sent
    RegionDone { region: u32 },
    /// guest -> host: the guest dropped this region; send no more of its changes
    RegionGone { region: u32 },
    Snapshot { host_t: f32, time: f32, players: Vec<NetPlayer>, entities: Vec<NetEntity> },
    PlayerJoined { id: u16, name: String },
    PlayerLeft { id: u16, reason: String },
    PlayerState { t: f32, p: NetPlayer },
    /// host -> guest authoritative slot inventory
    Inventory { slots: Box<[Option<Stack>; SLOTS]> },
    /// guest -> host block dig or place using hotbar `slot`
    SetCell { cell: u64, expect: Voxel, to: Voxel, slot: u8 },
    /// guest -> host entity hit using hotbar `slot`
    HitEntity { id: u32, slot: u8, from: [f32; 3] },
    /// guest -> host player hit using hotbar `slot`
    HitPlayer { id: u16, slot: u8, from: [f32; 3] },
    Hurt { damage: f32, from: Option<[f32; 3]>, knockback: f32 },
    /// sound `cry` (see `mobs::Cry`) of an entity kind, heard at `pos`
    EntitySound { kind: u16, pos: [f32; 3], cry: u8 },
    Roster([(u16,u8); MAX_PLAYERS]),
    Sign(u64, String),
    Chat(String),
    Notice { text: String },
    Bye,
    /// guest -> host slot swap/merge/split or craft request
    InvAction { action: InvAction },
    /// guest -> host: throw from the launcher in hotbar `slot`, drawn to
    /// `power` (0..1); the host checks it and moves the projectile
    Shoot { slot: u8, from: [f32; 3], aim: [f32; 3], power: f32 },
    /// guest -> host: the guest reels in its fishing line
    Reel,
    /// guest -> host: the guest used the bed in `cell`, which is now their
    /// spawn point
    Bed { cell: u64 },
    BedReply { cell: u64, result: BedResult },
    Wake,
    /// host -> guest: authoritative planet weather intensity and target (0..=1)
    Courts(Vec<u8>),
    Mode(bool),
    Rules(u16),
    Stats([u64;8]),
    Launch(u8),
    Burst([f32;3],u8),
    /// host -> guest: authoritative planet weather intensity, storm, drift and override
    Weather {
        wet: f32,
        target: f32,
        storm: f32,
        storm_target: f32,
        drift: f32,
        forced: Option<crate::world::weather::Precip>,
        forced_storm: bool,
    },
    /// guest -> host: the guest stepped into the well light in `cell`
    EnterWell { cell: u64 },
    /// guest -> host: the guest rang the delving bell in hotbar `slot` at
    /// the ring round the well centre `cell`
    RingBell { cell: u64, slot: u8 },
    /// host -> guest: the guest now stands in `realm` at direction `dir`
    /// and layer `y`
    Moved { realm: u8, dir: [f32; 3], y: f32 },
    /// guest -> host: the guest died and now stands at its spawn point on
    /// the surface
    Respawned,
    /// host -> guest: the Heartkeeper fell; show the ending
    Ending,
    /// guest -> host: open the storage container at `cell`
    OpenStore { cell: StoreKey },
    /// guest -> host: closed the open storage container
    CloseStore,
    /// host -> guest: contents of the container at `cell` (empty closes it)
    StoreContents { cell: StoreKey, slots: Vec<Option<Stack>> },
    /// guest -> host: move, split or quick-move inside the open container at `cell`
    StoreAction { cell: StoreKey, op: StoreOp },
    /// guest -> host: place, board, steer, leave or break a water raft
    RaftAction { action: RaftAction },
    /// host -> guest: tile ids of Hexfolk courts discovered so far (shown on the wayglass)
    KnownCourts { courts: Vec<u32> },
    /// host -> guest: full serialized chart (`Chart::write`)
    MapData { data: Vec<u8> },
    /// host -> guest: newly explored pixels on chart `id`
    MapPatch { id: u16, pixels: Vec<(u16, [u8; 3])> },
    /// host -> guest: lightning bolt strike from `top` down to `pos`
    Lightning { pos: [f32; 3], top: [f32; 3], rod: bool },
    /// host -> guest: earned progression goals bitmask
    Goals { bits: u64 },
    /// host -> guest: active Heartspire beacons in the guest's realm
    Beacons(Vec<u8>),
    /// host -> guest: the visiting wayfarer's stall (`game::pedlar`)
    Pedlar(Vec<u8>),
    /// both ways: a player's tutorial steps, seen hints and guide pages
    /// (`game::tutorial`); the host sends the saved record on joining and
    /// the guest sends it whenever it changes
    Guide { steps: u32, hints: u64, pages: u64, unread: u64, flags: u8 },
}
