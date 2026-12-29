//! Tests of the message encoding.

use super::*;
use crate::craft;
use crate::world::{self, Voxel};

#[test]
fn bad_bed_replies_are_rejected() {
    assert!(Msg::decode(&[37,0,0,0,0,0,0,0,0,4]).is_err());
    assert!(Msg::decode(&[38,1]).is_err());
}

#[test]
fn bad_use_slots_are_rejected() {
    for bytes in [[9, 9, 1, 0], [9, 0, 255, 255], [9, 0, 0, 0]] {
        assert!(get_inv_action(&mut R::new(&bytes)).is_err());
    }
    // the host checks the cell against its own world
    for bytes in [[6,9,0,0,0,0], [6,200,255,255,255,255]] {
        assert!(get_inv_action(&mut R::new(&bytes)).is_err());
    }
}

#[test]
fn bad_names_are_rejected() {
    for name in ["", "   ", "a name far too long", "caf\u{e9}"] {
        let mut w = W::default();
        w.u8(11);
        w.u8(0);
        w.u32(9);
        w.str(name);
        assert!(get_inv_action(&mut R::new(&w.0)).is_err(), "{name:?}");
    }
    assert!(get_inv_action(&mut R::new(&[11, 9, 9, 0, 0, 0, 0, 0])).is_err(), "a slot past the hotbar");
    assert!(get_inv_action(&mut R::new(&[11, 0, 9, 0, 0, 0, 5, 0, 80])).is_err(), "a cut name");
}

#[test]
fn invalid_player_input_and_vitals_are_rejected(){
    let mut w=W::default();
    let valid=NetPlayer{slot:0,id:2,pos:[0.;3],heading:[0.;3],pitch:0.,health:10.,flags:0,activity:0,vitals:Default::default(),armour:[0;4],held:0,off_hand:0,draw:0,look:0};
    for bad in [
        NetPlayer{activity:32,..valid.clone()},
        NetPlayer{slot:9,..valid.clone()},
        NetPlayer{health:f32::NAN,..valid.clone()},
        NetPlayer{off_hand:9999,..valid.clone()},
        NetPlayer{held:9999,..valid.clone()},
        NetPlayer{vitals:crate::world::Vitals{xp:0,air:17.,food:5.,..Default::default()},..valid.clone()},
        NetPlayer{vitals:crate::world::Vitals{xp:0,air:5.,food:f32::INFINITY,..Default::default()},..valid.clone()}
    ]{
        w.0.clear();
        put_player(&mut w,&bad);
        assert!(get_player(&mut R::new(&w.0)).is_err());
    }
    for bad in [[8,1,0,0,0,4,1],[8,1,0,0,0,1,0],[8,1,0,0,0,1,33]]{assert!(get_inv_action(&mut R::new(&bad)).is_err());}
    assert!(get_inv_action(&mut R::new(&[7,9,0,0,0,0])).is_err());
}

fn every_message() -> Vec<Msg> {
    let p = NetPlayer { vitals:Default::default(),activity:16,slot:2,id: 3, pos: [1.5, -2.25, 133.0], heading: [0.0, 1.0, 0.0], pitch: -0.4, health: 17.5, flags: 5, armour: [0, 47, 0, 54], held: 30, off_hand: craft::PITCH_TORCH.0, draw: 210, look: 0x1234 };
    let mut slots = [None; SLOTS];
    slots[0] = Stack::new(craft::DIRT, 7);
    slots[1] = Stack::with_durability(craft::WOOD_PICK, 1, 42);
    slots[8] = Stack::new(craft::GLIMMER, 3);
    let save = SaveState { vitals:Default::default(), player: [1.0, 2.0, 3.0, 0.0, 0.0, 1.0, 99.5, 20.0], slots, spawn: None, pitch: 0.0, hotbar: 0, look: 0 };
    vec![
        Msg::Hello { protocol: PROTOCOL, version: GAME_VERSION.into(), name: "Ada".into(), grid_hash: 0xDEAD_BEEF_1234_5678 },
        Msg::Refuse { reason: "Version mismatch".into() },
        Msg::Welcome(Box::new(Welcome {
            id: 2,
            seed: 20261225,
            time: 123.25,
            spawn: [0.0, 0.6, 0.8, 101.01],
            saved: Some(save.clone()),
            freq: 2560,
            host_name: "Host".into(),
            pvp: true, creative: true,
            players: vec![(0, "Host".into()), (1, "Other".into())],
            realm: 1,
            gen_version: world::GENERATOR_VERSION,
        })),
        Msg::Welcome(Box::new(Welcome {
            id: 1,
            seed: 7,
            time: 0.0,
            spawn: [1.0, 0.0, 0.0, 99.0],
            saved: None,
            freq: 0,
            host_name: String::new(),
            pvp: false, creative: false,
            players: vec![],
            realm: 0,
            gen_version: 6,
        })),
        Msg::Cells { cells: vec![(0, Voxel(0)), (12345678, Voxel(14)), (u64::MAX, world::water_flow(4))] },
        Msg::InitDone,
        Msg::RegionCheck { region: 41_599, hash: u64::MAX - 3 },
        Msg::RegionData { region: 42, cells: vec![Voxel(1), Voxel(1), Voxel(1), Voxel(0), Voxel(0), world::lava_flow(2)] },
        Msg::RegionDone { region: 7 },
        Msg::RegionGone { region: 0 },
        Msg::Snapshot {
            host_t: 12.5,
            time: 240.0,
            players: vec![p.clone(), NetPlayer { id: 0, ..p.clone() }],
            entities: vec![
                NetEntity { id: 9, kind: 1, pos: [3.0, 4.0, 5.0], heading: [1.0, 0.0, 0.0], body: vec![1, 2, 3, 4] },
                NetEntity { id: 10, kind: 900, pos: [0.0; 3], heading: [0.0, 0.0, 1.0], body: vec![] },
            ],
        },
        Msg::PlayerJoined { id: 4, name: "Guest".into() },
        Msg::PlayerLeft { id: 4, reason: "quit".into() },
        Msg::PlayerState { t: 3.25, p },
        Msg::Inventory { slots: Box::new(slots) },
        Msg::SetCell { cell: 77, expect: Voxel(3), to: world::water_flow(1), slot: 2 },
        Msg::HitEntity { id: 9, slot: 1, from: [0.0, 1.0, 0.0] },
        Msg::HitPlayer { id: 1, slot: 0, from: [0.0, 0.0, 1.0] },
        Msg::Hurt { damage: 3.0, from: Some([1.0, 0.0, 0.0]), knockback: 7.0 },
        Msg::Hurt { damage: 1.0, from: None, knockback: 0.0 },
        Msg::EntitySound { kind: 0, pos: [0.5, 0.5, 0.5], cry: 1 },
        Msg::Notice { text: "Guest joined".into() },
        Msg::Bye,
        Msg::Shoot { slot: 2, from: [1.0, 2.0, 3.0], aim: [0.0, 1.0, 0.0], power: 0.5 },
        Msg::Bed { cell: 9_000_000_000 },
        Msg::BedReply { cell: 55, result: BedResult::Sleep },
        Msg::Wake,
        Msg::Weather {
            forced: Some(world::weather::Precip::Snow),
            wet: 0.75,
            target: 1.0,
            storm: 0.4,
            storm_target: 1.0,
            drift: 1.25,
            forced_storm: true,
        },
        Msg::Lightning { pos: [10.0, 20.0, 30.0], top: [10.0, 64.0, 30.0], rod: true },
        Msg::Courts(vec![1]),
        Msg::KnownCourts { courts: vec![42, 1234, 98765] },
        Msg::MapData { data: vec![1, 0, 0, 0, 0, 128, 63] },
        Msg::MapPatch { id: 3, pixels: vec![(0, [10, 20, 30]), (4095, [200, 180, 120])] },
        Msg::EnterWell { cell: 1 << 35 },
        Msg::RingBell { cell: 12, slot: 8 },
        Msg::Moved { realm: 1, dir: [0.0, 0.6, 0.8], y: 98.01 },
        Msg::Respawned,
        Msg::Ending,
        Msg::Reel,
        Msg::Mode(true),
        Msg::Rules(987),
        Msg::Stats([123;8]),
        Msg::Launch(1),Msg::Burst([1.,2.,3.],9),
        Msg::InvAction { action: InvAction::Stock { slot: 4, item: craft::BRICK.0 } },
        Msg::InvAction { action: InvAction::Beacon { cell: 42, effect: 2, slot: 1 } },
        Msg::InvAction{action:InvAction::Barter{id:7,row:1,give:4}},
        Msg::InvAction{action:InvAction::Tend{slot:1,id:9}},
        Msg::InvAction { action: InvAction::Name { slot: 2, id: 9, name: crate::mobs::Name::new("Pip").unwrap() } },
        Msg::InvAction { action:InvAction::Use{slot:2,cell:1 << 40} },
        Msg::InvAction { action: InvAction::Take { cell: 1 << 33 | 7 } },
        Msg::InvAction { action: InvAction::Dress { slot: 4, cell: 1 << 34 | 9 } },
        Msg::InvAction { action: InvAction::Swap { a: 0, b: 9 } },
        Msg::InvAction { action: InvAction::MoveOrSwap { from: 1, to: 10 } },
        Msg::InvAction { action: InvAction::Split { from: 2, to: 11 } },
        Msg::InvAction { action: InvAction::Craft { recipe: 4 } },
        Msg::InvAction { action: InvAction::Drop { slot: 3, all: true } },
        Msg::OpenStore { cell: StoreKey::Block((42, 5)) },
        Msg::CloseStore,
        Msg::StoreContents { cell: StoreKey::Block((42, 5)), slots: vec![Stack::new(craft::STONE, 5), None, Stack::with_durability(craft::WOOD_PICK, 1, 20)] },
        Msg::StoreContents { cell: StoreKey::Block((42, 5)), slots: vec![] },
        Msg::StoreAction { cell: StoreKey::Block((42, 5)), op: StoreOp::MoveOrSwap { from: 0, to: SLOTS as u8 } },
        Msg::StoreAction { cell: StoreKey::Block((42, 5)), op: StoreOp::Split { from: SLOTS as u8, to: 1 } },
        Msg::StoreAction { cell: StoreKey::Block((42, 5)), op: StoreOp::QuickMove { slot: SLOTS as u8 } },
        Msg::RaftAction { action: RaftAction::Place { cell: 99, slot: 1 } },
        Msg::RaftAction { action: RaftAction::Board { id: 1 << 30 | 7 } },
        Msg::RaftAction { action: RaftAction::Leave },
        Msg::RaftAction { action: RaftAction::Steer { id: 1 << 30 | 7, forward: 1, turn: -1 } },
        Msg::RaftAction { action: RaftAction::Break { id: 1 << 30 | 7 } },
        Msg::RaftAction { action: RaftAction::Leap { id: 7, power: 200 } },
        Msg::Goals { bits: 0x55AA_0001 },
        Msg::Guide { steps: 0x1_0003, hints: 0x40_0001, pages: 0x7, unread: 0x4, flags: 1 },
        Msg::Beacons(vec![b'H', b'X', b'B', b'C', 1, 0, 0]),
        Msg::Pedlar(vec![7, 0, 0, 0, 0, 0, 0, 0]),
    ]
}

#[test]
fn bad_raft_messages_are_rejected() {
    for bytes in [
        &[36u8, 0][..],
        &[36, 1, 0, 0, 0, 0, 0, 0, 0, 0, 9],
        &[36, 4, 1, 0, 0, 0, 2, 0],
        &[36, 4, 1, 0, 0, 0, 0, 254],
        &[36, 6, 7, 0, 0, 0],
        &[36, 7],
    ] {
        assert!(Msg::decode(bytes).is_err());
    }
}

#[test]
fn bad_store_messages_are_rejected() {
    for tag in [32, 34, 35] {
        assert!(Msg::decode(&[tag, 2, 0, 0, 0, 0]).is_err());
        assert!(Msg::decode(&[tag, 1, 0]).is_err());
    }
    // StoreContents with slot count > MAX_STORE_SLOTS.
    let mut bad = vec![34];
    bad.extend_from_slice(&[0, 42, 0, 0, 0, 5, 0]);
    bad.push((MAX_STORE_SLOTS + 1) as u8);
    assert!(Msg::decode(&bad).is_err());
    // StoreAction with out-of-range slots or unknown op.
    let bad_slot = (SLOTS + MAX_STORE_SLOTS) as u8;
    for op in [&[0u8][..], &[1, bad_slot, 0], &[2, 0, bad_slot], &[3, bad_slot]] {
        let mut bytes = vec![35];
        bytes.extend_from_slice(&[0, 42, 0, 0, 0, 5, 0]);
        bytes.extend_from_slice(op);
        assert!(Msg::decode(&bytes).is_err());
    }
}

#[test]
fn bad_map_messages_are_rejected() {
    // MapPatch with id=0
    assert!(Msg::decode(&[44, 0, 0, 0, 0]).is_err());
    // MapPatch with pixel index >= MAP_PIXELS (4096)
    let mut bad_idx = vec![44, 1, 0, 1, 0];
    bad_idx.extend_from_slice(&(crate::world::maps::MAP_PIXELS as u16).to_le_bytes());
    bad_idx.extend_from_slice(&[1, 2, 3]);
    assert!(Msg::decode(&bad_idx).is_err());
    // MapPatch with count > MAP_PIXELS
    let mut bad_cnt = vec![44, 1, 0];
    bad_cnt.extend_from_slice(&((crate::world::maps::MAP_PIXELS + 1) as u16).to_le_bytes());
    assert!(Msg::decode(&bad_cnt).is_err());
    // MapData larger than 32768 bytes
    let mut big = W::default();
    big.u8(43);
    big.bytes(&vec![0u8; 32_769]);
    assert!(Msg::decode(&big.0).is_err());
    // a cut-off guide record
    let mut guide = Msg::Guide { steps: 3, hints: 1, pages: 1, unread: 0, flags: 1 }.encode();
    guide.pop();
    assert!(Msg::decode(&guide).is_err());
}

#[test]
fn every_message_round_trips() {
    let all = every_message();
    let mut tags: Vec<u8> = all.iter().map(|m| m.tag()).collect();
    tags.dedup();
    assert_eq!(tags.len(), 52, "a message type is missing from the test");
    for m in &all {
        if matches!(m, Msg::Weather { .. } | Msg::Lightning { .. } | Msg::Welcome(_) | Msg::Mode(_)) {
            let mut bytes = m.encode();
            *bytes.last_mut().unwrap() = 255;
            assert!(Msg::decode(&bytes[4..]).is_err());
        }
    }
    let mut stream = Vec::new();
    for m in &all {
        let one = m.encode();
        let len = u32::from_le_bytes(one[..4].try_into().unwrap()) as usize;
        assert_eq!(len + 4, one.len());
        assert_eq!(&Msg::decode(&one[4..]).unwrap(), m);
        stream.extend_from_slice(&one);
    }
    // truncated frames are errors, not panics
    for m in &all {
        let one = m.encode();
        for cut in 5..one.len() {
            let _ = Msg::decode(&one[4..cut]);
        }
    }
    // known bytes: the layout must not depend on the platform
    let hello = Msg::Hello { protocol: 1, version: "v".into(), name: "n".into(), grid_hash: 2 }.encode();
    assert_eq!(hello, [23, 0, 0, 0, 1, b'H', b'X', b'R', b'B', 1, 0, 0, 0, 1, 0, b'v', 1, 0, b'n', 2, 0, 0, 0, 0, 0, 0, 0]);
    let cells = Msg::Cells { cells: vec![(0x01020304, Voxel::new(world::WATER, 3))] }.encode();
    assert_eq!(cells, [15, 0, 0, 0, 4, 1, 0, 0, 0, 4, 3, 2, 1, 0, 0, 0, 0, 5, 12]);
    let f = Msg::HitEntity { id: 1, slot: 3, from: [0.0, -2.0, 0.5] }.encode();
    assert_eq!(f[9], 3);
}

/// A whole region, even one with no two cells alike, fits one message;
/// a cell more is refused.
#[test]
fn a_whole_region_fits_a_region_message() {
    let cells: Vec<Voxel> = (0..MAX_REGION_CELLS).map(|i| Voxel((i % 2) as u16)).collect();
    let one = Msg::RegionData { region: 3, cells: cells.clone() }.encode();
    assert!(one.len() <= MAX_FRAME);
    assert_eq!(Msg::decode(&one[4..]), Ok(Msg::RegionData { region: 3, cells: cells.clone() }));
    let mut more = cells;
    more.push(Voxel(0));
    let one = Msg::RegionData { region: 3, cells: more }.encode();
    assert!(Msg::decode(&one[4..]).is_err());
}

/// Cells with block ids this version lacks are refused, not stored.
#[test]
fn unknown_blocks_are_refused() {
    for m in [
        Msg::Cells { cells: vec![(5, Voxel(999))] },
        Msg::SetCell { cell: 5, expect: Voxel(0), to: Voxel(999), slot: 0 },
        Msg::RegionData { region: 1, cells: vec![Voxel(0), Voxel(999)] },
    ] {
        let one = m.encode();
        assert_eq!(Msg::decode(&one[4..]), Err("unknown block".to_string()), "{m:?}");
    }
}

#[test]
fn hello_from_a_future_version_still_decodes_its_version() {
    let mut body = vec![1u8];
    body.extend_from_slice(&MAGIC);
    body.extend_from_slice(&99u32.to_le_bytes());
    body.extend_from_slice(&[3, 0, b'9', b'.', b'9']);
    body.extend_from_slice(&[0xFF; 3]); // fields this version does not know
    match Msg::decode(&body).unwrap() {
        Msg::Hello { protocol, version, .. } => {
            assert_eq!(protocol, 99);
            assert_eq!(version, "9.9");
        }
        m => panic!("{m:?}"),
    }
}

#[test]
fn truncated_and_garbage_packets_are_refused() {
    assert!(Msg::decode(&[]).is_err());
    // unknown message tags
    for tag in [0u8, 31, 127, 255] {
        assert!(Msg::decode(&[tag]).is_err());
        assert!(Msg::decode(&[tag, 1, 2, 3, 4]).is_err());
    }
    // invalid weather values must be rejected
    for bad in [
        Msg::Weather { forced: None, wet: f32::NAN, target: 0.0, storm: 0.0, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: f32::INFINITY, target: 0.0, storm: 0.0, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: -0.1, target: 0.0, storm: 0.0, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: 1.2, target: 0.0, storm: 0.0, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: 0.5, target: 1.5, storm: 0.0, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: 0.5, target: 0.5, storm: 1.2, storm_target: 0.0, drift: 0.0, forced_storm: false },
        Msg::Weather { forced: None, wet: 0.5, target: 0.5, storm: 0.0, storm_target: 0.0, drift: f32::NAN, forced_storm: false },
        Msg::Lightning { pos: [f32::NAN, 0.0, 0.0], top: [0.0, 10.0, 0.0], rod: false },
        Msg::Lightning { pos: [0.0, 0.0, 0.0], top: [0.0, f32::INFINITY, 0.0], rod: true },
    ] {
        let one = bad.encode();
        assert!(Msg::decode(&one[4..]).is_err(), "accepted bad weather {bad:?}");
    }
    for bad in [
        Msg::Moved { realm: 1, dir: [f32::NAN, 0.0, 1.0], y: 90.0 },
        Msg::Moved { realm: 1, dir: [0.0, 0.0, 0.0], y: 90.0 },
        Msg::Moved { realm: 1, dir: [0.0, 1.0, 0.0], y: f32::INFINITY },
    ] {
        assert!(Msg::decode(&bad.encode()[4..]).is_err(), "accepted bad move {bad:?}");
    }
    // extra trailing bytes on valid messages (except Hello which allows forward fields)
    for m in every_message() {
        if matches!(m, Msg::Hello { .. }) {
            continue;
        }
        let mut body = m.encode()[4..].to_vec();
        body.push(0);
        assert!(Msg::decode(&body).is_err(), "trailing byte accepted for {m:?}");
    }
    // bogus huge list counts must be rejected without allocating
    let max = u32::MAX.to_le_bytes();
    let huge_cases: &[Vec<u8>] = &[
        [&[4u8][..], &max].concat(),                             // Cells
        vec![6, 1, 0, 0, 0, 9, 9],                               // short RegionCheck
        [&[7u8, 0, 0, 0, 0][..], &max].concat(),                 // RegionData
        vec![23, 1, 0],                                          // short RegionDone
        vec![24],                                                // empty RegionGone
        vec![27, 1, 2, 3],                                       // short EnterWell
        vec![28, 1, 0, 0, 0, 0, 0, 0, 0],                        // RingBell without a slot
        vec![29, 1, 0, 0, 0, 0],                                 // short Moved
        vec![30, 0],                                             // Respawned with a body
        [&[8u8][..], &[0; 8], &max].concat(),                    // Snapshot players
        [&[8u8][..], &[0; 8], &[0; 4], &max].concat(),           // Snapshot entities
        vec![12, 0xFF, 0xFF],                                    // Inventory huge slot count
        vec![20, 99],                                            // unknown InvAction
        vec![7, 0, 0, 0, 0, 3, 0, 0, 0, 0, 1, 0],                // zero RLE run
        vec![7, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0],                   // unaligned RLE bytes
        vec![1, b'B', b'A', b'D', b'!', 0, 0, 0, 0, 0, 0],       // bad Hello magic
    ];
    for pkt in huge_cases {
        assert!(Msg::decode(pkt).is_err(), "accepted bad packet {pkt:?}");
    }
    // deterministic garbage bytes of various lengths never panic
    let mut s = 0x5EED_CAFE_1234_5678u64;
    for len in 0..=64 {
        let mut buf = Vec::with_capacity(len);
        for _ in 0..len {
            s = crate::noise::splitmix(s);
            buf.push((s >> 56) as u8);
        }
        let _ = Msg::decode(&buf);
    }
}

#[test]
fn book_edits_require_a_hotbar_slot_and_bounded_printable_pages() {
    let mut book = crate::craft::book::Book::BLANK;
    assert!(book.write_page(0, "Hello"));
    let mut w = W::default();
    put_inv_action(&mut w, InvAction::WriteBook { slot: 0, book });
    assert_eq!(get_inv_action(&mut R::new(&w.0)), Ok(InvAction::WriteBook { slot: 0, book }));
    for (byte, value) in [(1, 9), (2, 255), (4, 0), (4, 128)] {
        let mut bad = w.0.clone();
        bad[byte] = value;
        assert!(get_inv_action(&mut R::new(&bad)).is_err());
    }
}
