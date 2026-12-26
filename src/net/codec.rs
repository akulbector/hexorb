use super::*;
use crate::craft::{Item, NOTHING};
use crate::world::{item_from_legacy, legacy_item_id, legacy_voxel, voxel_from_legacy};

#[derive(Default)]
pub struct W(pub Vec<u8>);

impl W {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    pub fn v3(&mut self, v: [f32; 3]) {
        for x in v {
            self.f32(x);
        }
    }
    pub fn str(&mut self, s: &str) {
        let b = s.as_bytes();
        let n = b.len().min(u16::MAX as usize);
        self.u16(n as u16);
        self.0.extend_from_slice(&b[..n]);
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
}

pub struct R<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> R<'a> {
        R { b, o: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.o + n > self.b.len() {
            return Err("message too short".into());
        }
        self.o += n;
        Ok(&self.b[self.o - n..self.o])
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.u32()?))
    }
    pub fn v3(&mut self) -> Result<[f32; 3], String> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }
    pub fn str(&mut self) -> Result<String, String> {
        let n = self.u16()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
    /// Element count for a list, checked against the bytes left.
    fn count(&mut self, min_size: usize) -> Result<usize, String> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_size) > self.b.len() - self.o {
            return Err("list longer than message".into());
        }
        Ok(n)
    }
    pub fn done(&self) -> bool {
        self.o == self.b.len()
    }
}

fn put_player(w: &mut W, p: &NetPlayer) {
    w.u16(p.id);
    w.v3(p.pos);
    w.v3(p.heading);
    w.f32(p.pitch);
    w.f32(p.health);
    w.u8(p.flags);
}

fn get_player(r: &mut R) -> Result<NetPlayer, String> {
    Ok(NetPlayer { id: r.u16()?, pos: r.v3()?, heading: r.v3()?, pitch: r.f32()?, health: r.f32()?, flags: r.u8()? })
}

fn put_items(w: &mut W, items: &[Item; 9]) {
    for &i in items {
        w.u8(legacy_item_id(i));
    }
}

fn get_items(r: &mut R) -> Result<[Item; 9], String> {
    let mut out = [NOTHING; 9];
    for (o, &id) in out.iter_mut().zip(r.take(9)?) {
        *o = item_from_legacy(id).unwrap_or(NOTHING);
    }
    Ok(out)
}

fn put_inventory(w: &mut W, items: &[(Item, u32)]) {
    w.u32(items.len() as u32);
    for &(i, n) in items {
        w.u8(legacy_item_id(i));
        w.u32(n);
    }
}

/// Items with ids that no item has are left out.
fn get_inventory(r: &mut R) -> Result<Vec<(Item, u32)>, String> {
    let n = r.count(5)?;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        let (id, count) = (r.u8()?, r.u32()?);
        if let Some(i) = item_from_legacy(id) {
            items.push((i, count));
        }
    }
    Ok(items)
}

pub fn put_save(w: &mut W, s: &SaveState) {
    for v in s.player {
        w.f32(v);
    }
    put_items(w, &s.hotbar);
    put_inventory(w, &s.inventory);
}

pub fn get_save(r: &mut R) -> Result<SaveState, String> {
    let mut player = [0f32; 8];
    for p in player.iter_mut() {
        *p = r.f32()?;
    }
    let hotbar = get_items(r)?;
    let inventory = get_inventory(r)?;
    Ok(SaveState { player, inventory, hotbar })
}

impl Msg {
    pub fn tag(&self) -> u8 {
        match self {
            Msg::Hello { .. } => 1,
            Msg::Refuse { .. } => 2,
            Msg::Welcome(_) => 3,
            Msg::Blocks { .. } => 4,
            Msg::InitDone => 5,
            Msg::RequestChunks { .. } => 6,
            Msg::ChunkData { .. } => 7,
            Msg::Snapshot { .. } => 8,
            Msg::PlayerJoined { .. } => 9,
            Msg::PlayerLeft { .. } => 10,
            Msg::PlayerState { .. } => 11,
            Msg::Inventory { .. } => 12,
            Msg::SetBlock { .. } => 13,
            Msg::HitMob { .. } => 14,
            Msg::HitPlayer { .. } => 15,
            Msg::Hurt { .. } => 16,
            Msg::MobSound { .. } => 17,
            Msg::Notice { .. } => 18,
            Msg::Bye => 19,
        }
    }

    /// Append this message as one frame to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&[0; 4]);
        let mut w = W(std::mem::take(out));
        w.u8(self.tag());
        match self {
            Msg::Hello { protocol, version, name, grid_hash } => {
                w.0.extend_from_slice(&MAGIC);
                w.u32(*protocol);
                w.str(version);
                w.str(name);
                w.u64(*grid_hash);
            }
            Msg::Refuse { reason } | Msg::Notice { text: reason } => w.str(reason),
            Msg::Welcome(wl) => {
                w.u16(wl.id);
                w.u64(wl.seed);
                w.f32(wl.time);
                for v in wl.spawn {
                    w.f32(v);
                }
                match &wl.saved {
                    Some(s) => {
                        w.u8(1);
                        put_save(&mut w, s);
                    }
                    None => w.u8(0),
                }
                w.u32(wl.gen_hashes.len() as u32);
                for &h in &wl.gen_hashes {
                    w.u64(h);
                }
                w.str(&wl.host_name);
                w.u8(wl.pvp as u8);
                w.u32(wl.players.len() as u32);
                for (id, name) in &wl.players {
                    w.u16(*id);
                    w.str(name);
                }
            }
            Msg::Blocks { cells } => {
                w.u32(cells.len() as u32);
                for &(c, b) in cells {
                    w.u32(c);
                    w.u8(legacy_voxel(b));
                }
            }
            Msg::InitDone | Msg::Bye => {}
            Msg::RequestChunks { ids } => {
                w.u32(ids.len() as u32);
                for &i in ids {
                    w.u32(i);
                }
            }
            Msg::ChunkData { id, data } => {
                w.u32(*id);
                w.bytes(data);
            }
            Msg::Snapshot { host_t, time, players, mobs } => {
                w.f32(*host_t);
                w.f32(*time);
                w.u32(players.len() as u32);
                for p in players {
                    put_player(&mut w, p);
                }
                w.u32(mobs.len() as u32);
                for m in mobs {
                    w.u32(m.id);
                    w.u8(m.kind);
                    w.v3(m.pos);
                    w.v3(m.heading);
                    w.f32(m.health);
                    w.f32(m.hurt);
                    w.f32(m.speed);
                }
            }
            Msg::PlayerJoined { id, name } => {
                w.u16(*id);
                w.str(name);
            }
            Msg::PlayerLeft { id, reason } => {
                w.u16(*id);
                w.str(reason);
            }
            Msg::PlayerState { t, p } => {
                w.f32(*t);
                put_player(&mut w, p);
            }
            Msg::Inventory { items, hotbar } => {
                put_inventory(&mut w, items);
                put_items(&mut w, hotbar);
            }
            Msg::SetBlock { cell, expect, block } => {
                w.u32(*cell);
                w.u8(legacy_voxel(*expect));
                w.u8(legacy_voxel(*block));
            }
            Msg::HitMob { id, damage, from } => {
                w.u32(*id);
                w.f32(*damage);
                w.v3(*from);
            }
            Msg::HitPlayer { id, damage, from } => {
                w.u16(*id);
                w.f32(*damage);
                w.v3(*from);
            }
            Msg::Hurt { damage, from } => {
                w.f32(*damage);
                match from {
                    Some(f) => {
                        w.u8(1);
                        w.v3(*f);
                    }
                    None => w.u8(0),
                }
            }
            Msg::MobSound { kind, pos } => {
                w.u8(*kind);
                w.v3(*pos);
            }
        }
        *out = w.0;
        let len = (out.len() - start - 4) as u32;
        out[start..start + 4].copy_from_slice(&len.to_le_bytes());
    }

    #[cfg(test)]
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::new();
        self.encode_into(&mut v);
        v
    }

    /// Decode one frame body (tag and fields, without the length).
    pub fn decode(body: &[u8]) -> Result<Msg, String> {
        let mut r = R::new(body);
        let tag = r.u8()?;
        let m = match tag {
            1 => {
                if r.take(4)? != MAGIC {
                    return Err("not a Hexorb client".into());
                }
                let protocol = r.u32()?;
                let version = r.str()?;
                // later fields may differ between protocol versions; the
                // host refuses on `protocol` before looking at them
                let name = r.str().unwrap_or_default();
                let grid_hash = r.u64().unwrap_or(0);
                return Ok(Msg::Hello { protocol, version, name, grid_hash });
            }
            2 => Msg::Refuse { reason: r.str()? },
            3 => {
                let id = r.u16()?;
                let seed = r.u64()?;
                let time = r.f32()?;
                let spawn = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
                let saved = if r.u8()? == 1 { Some(get_save(&mut r)?) } else { None };
                let n = r.count(8)?;
                let mut gen_hashes = Vec::with_capacity(n);
                for _ in 0..n {
                    gen_hashes.push(r.u64()?);
                }
                let host_name = r.str()?;
                let pvp = r.u8()? != 0;
                let n = r.count(4)?;
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push((r.u16()?, r.str()?));
                }
                Msg::Welcome(Box::new(Welcome { id, seed, time, spawn, saved, gen_hashes, host_name, pvp, players }))
            }
            4 => {
                let n = r.count(5)?;
                let mut cells = Vec::with_capacity(n);
                for _ in 0..n {
                    cells.push((r.u32()?, voxel_from_legacy(r.u8()?)));
                }
                Msg::Blocks { cells }
            }
            5 => Msg::InitDone,
            6 => {
                let n = r.count(4)?;
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    ids.push(r.u32()?);
                }
                Msg::RequestChunks { ids }
            }
            7 => Msg::ChunkData { id: r.u32()?, data: r.bytes()? },
            8 => {
                let host_t = r.f32()?;
                let time = r.f32()?;
                let n = r.count(35)?;
                let mut players = Vec::with_capacity(n);
                for _ in 0..n {
                    players.push(get_player(&mut r)?);
                }
                let n = r.count(41)?;
                let mut mobs = Vec::with_capacity(n);
                for _ in 0..n {
                    mobs.push(NetMob {
                        id: r.u32()?,
                        kind: r.u8()?,
                        pos: r.v3()?,
                        heading: r.v3()?,
                        health: r.f32()?,
                        hurt: r.f32()?,
                        speed: r.f32()?,
                    });
                }
                Msg::Snapshot { host_t, time, players, mobs }
            }
            9 => Msg::PlayerJoined { id: r.u16()?, name: r.str()? },
            10 => Msg::PlayerLeft { id: r.u16()?, reason: r.str()? },
            11 => Msg::PlayerState { t: r.f32()?, p: get_player(&mut r)? },
            12 => Msg::Inventory { items: get_inventory(&mut r)?, hotbar: get_items(&mut r)? },
            13 => Msg::SetBlock { cell: r.u32()?, expect: voxel_from_legacy(r.u8()?), block: voxel_from_legacy(r.u8()?) },
            14 => Msg::HitMob { id: r.u32()?, damage: r.f32()?, from: r.v3()? },
            15 => Msg::HitPlayer { id: r.u16()?, damage: r.f32()?, from: r.v3()? },
            16 => {
                let damage = r.f32()?;
                let from = if r.u8()? == 1 { Some(r.v3()?) } else { None };
                Msg::Hurt { damage, from }
            }
            17 => Msg::MobSound { kind: r.u8()?, pos: r.v3()? },
            18 => Msg::Notice { text: r.str()? },
            19 => Msg::Bye,
            t => return Err(format!("unknown message type {t}")),
        };
        if !r.done() {
            return Err(format!("message type {tag} has {} extra bytes", body.len() - r.o));
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft;
    use crate::world;

    fn every_message() -> Vec<Msg> {
        let p = NetPlayer { id: 3, pos: [1.5, -2.25, 133.0], heading: [0.0, 1.0, 0.0], pitch: -0.4, health: 17.5, flags: 5 };
        let save = SaveState { player: [1.0, 2.0, 3.0, 0.0, 0.0, 1.0, 99.5, 20.0], inventory: vec![(craft::DIRT, 7), (craft::WOOD_PICK, 1)], hotbar: [craft::DIRT, craft::WOOD_PICK, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, craft::GLIMMER] };
        vec![
            Msg::Hello { protocol: PROTOCOL, version: GAME_VERSION.into(), name: "Ada".into(), grid_hash: 0xDEAD_BEEF_1234_5678 },
            Msg::Refuse { reason: "Version mismatch".into() },
            Msg::Welcome(Box::new(Welcome {
                id: 2,
                seed: 20261225,
                time: 123.25,
                spawn: [0.0, 0.6, 0.8, 101.01],
                saved: Some(save.clone()),
                gen_hashes: vec![1, 2, u64::MAX],
                host_name: "Host".into(),
                pvp: true,
                players: vec![(0, "Host".into()), (1, "Other".into())],
            })),
            Msg::Welcome(Box::new(Welcome {
                id: 1,
                seed: 7,
                time: 0.0,
                spawn: [1.0, 0.0, 0.0, 99.0],
                saved: None,
                gen_hashes: vec![],
                host_name: String::new(),
                pvp: false,
                players: vec![],
            })),
            Msg::Blocks { cells: vec![(0, Voxel(0)), (12345678, Voxel(14)), (u32::MAX, world::water_flow(4))] },
            Msg::InitDone,
            Msg::RequestChunks { ids: vec![0, 6743] },
            Msg::ChunkData { id: 42, data: rle_encode(&[1, 1, 1, 0, 0, 5]) },
            Msg::Snapshot {
                host_t: 12.5,
                time: 240.0,
                players: vec![p.clone(), NetPlayer { id: 0, ..p.clone() }],
                mobs: vec![NetMob { id: 9, kind: 1, pos: [3.0, 4.0, 5.0], heading: [1.0, 0.0, 0.0], health: 7.0, hurt: 0.2, speed: 1.4 }],
            },
            Msg::PlayerJoined { id: 4, name: "Guest".into() },
            Msg::PlayerLeft { id: 4, reason: "quit".into() },
            Msg::PlayerState { t: 3.25, p },
            Msg::Inventory { items: vec![(craft::SAND, 64)], hotbar: [craft::SAND, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING, NOTHING] },
            Msg::SetBlock { cell: 77, expect: Voxel(3), block: Voxel(0) },
            Msg::HitMob { id: 9, damage: 4.0, from: [0.0, 1.0, 0.0] },
            Msg::HitPlayer { id: 1, damage: 2.0, from: [0.0, 0.0, 1.0] },
            Msg::Hurt { damage: 3.0, from: Some([1.0, 0.0, 0.0]) },
            Msg::Hurt { damage: 1.0, from: None },
            Msg::MobSound { kind: 0, pos: [0.5, 0.5, 0.5] },
            Msg::Notice { text: "Guest joined".into() },
            Msg::Bye,
        ]
    }

    #[test]
    fn every_message_round_trips() {
        let all = every_message();
        let mut tags: Vec<u8> = all.iter().map(|m| m.tag()).collect();
        tags.dedup();
        assert_eq!(tags.len(), 19, "a message type is missing from the test");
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
        let blocks = Msg::Blocks { cells: vec![(0x01020304, Voxel(9))] }.encode();
        assert_eq!(blocks, [10, 0, 0, 0, 4, 1, 0, 0, 0, 4, 3, 2, 1, 9]);
        let f = Msg::HitMob { id: 1, damage: 1.0, from: [0.0, -2.0, 0.5] }.encode();
        assert_eq!(&f[9..13], &[0, 0, 0x80, 0x3f]);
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
}
