use super::*;
use crate::world::{get_slots, get_state, put_slots, put_state};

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
        if n > self.b.len() - self.o {
            return Err("message too short".into());
        }
        self.o += n;
        Ok(&self.b[self.o - n..self.o])
    }
    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        let s = self.take(N)?;
        let mut a = [0u8; N];
        a.copy_from_slice(s);
        Ok(a)
    }
    pub fn remaining(&self) -> usize {
        self.b.len() - self.o
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take_array()?))
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take_array()?))
    }
    pub fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take_array()?))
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
    pub fn count(&mut self, min_size: usize) -> Result<usize, String> {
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
    w.u8(p.slot);
    w.u8(p.activity);
    p.vitals.write(w);
    for a in p.armour {
        w.u16(a);
    }
    w.u16(p.held);
}

fn hotbar(r:&mut R)->Result<u8,String>{
    let slot=r.u8()?;
    if slot as usize >= crate::craft::HOTBAR_SLOTS {return Err("Invalid slot".into());}
    Ok(slot)
}

fn get_player(r: &mut R) -> Result<NetPlayer, String> {
    let p=NetPlayer {
        id: r.u16()?,
        pos: r.v3()?,
        heading: r.v3()?,
        pitch: r.f32()?,
        health: r.f32()?,
        flags: r.u8()?,
        slot: hotbar(r)?,
        activity: match r.u8()? {n @ 0..=15=>n,_=>return Err("Invalid activity".into())},
        vitals:crate::world::Vitals::read(r)?,
        armour: [r.u16()?, r.u16()?, r.u16()?, r.u16()?],
        held: r.u16()?,
    };
    if !p.health.is_finite() || !p.pitch.is_finite() || !p.pos.iter().chain(&p.heading).all(|x|x.is_finite()) || crate::craft::Item::known(p.held).is_none() {
        return Err("Invalid player pose".into());
    }
    Ok(p)
}

pub fn put_entity(w: &mut W, e: &NetEntity) {
    w.u32(e.id);
    w.u16(e.kind);
    w.v3(e.pos);
    w.v3(e.heading);
    w.u16(e.body.len() as u16);
    w.0.extend_from_slice(&e.body);
}

pub fn get_entity(r: &mut R) -> Result<NetEntity, String> {
    let (id, kind, pos, heading) = (r.u32()?, r.u16()?, r.v3()?, r.v3()?);
    let n = r.u16()? as usize;
    Ok(NetEntity { id, kind, pos, heading, body: r.take(n)?.to_vec() })
}

/// A cell value from the other side; both run the same version, so a block
/// id this version lacks means a damaged message.
fn get_voxel(r: &mut R) -> Result<Voxel, String> {
    Voxel(r.u16()?).known().ok_or_else(|| "unknown block".to_string())
}

fn put_welcome(w: &mut W, wl: &Welcome) {
    w.u16(wl.id);
    w.u64(wl.seed);
    w.f32(wl.time);
    for v in wl.spawn {
        w.f32(v);
    }
    match &wl.saved {
        Some(s) => {
            w.u8(1);
            put_state(w, s);
        }
        None => w.u8(0),
    }
    w.u32(wl.freq);
    w.str(&wl.host_name);
    w.u8(wl.pvp as u8);
    w.u32(wl.players.len() as u32);
    for (id, name) in &wl.players {
        w.u16(*id);
        w.str(name);
    }
}

fn get_welcome(r: &mut R) -> Result<Box<Welcome>, String> {
    let id = r.u16()?;
    let seed = r.u64()?;
    let time = r.f32()?;
    let spawn = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
    let saved = if r.u8()? == 1 { Some(get_state(r)?) } else { None };
    let freq = r.u32()?;
    let host_name = r.str()?;
    let pvp = r.u8()? != 0;
    let n = r.count(4)?;
    let mut players = Vec::with_capacity(n);
    for _ in 0..n {
        players.push((r.u16()?, r.str()?));
    }
    Ok(Box::new(Welcome { id, seed, time, spawn, saved, freq, host_name, pvp, players }))
}

fn put_snapshot(w: &mut W, host_t: f32, time: f32, players: &[NetPlayer], entities: &[NetEntity]) {
    w.f32(host_t);
    w.f32(time);
    w.u32(players.len() as u32);
    for p in players {
        put_player(w, p);
    }
    w.u32(entities.len() as u32);
    for e in entities {
        put_entity(w, e);
    }
}

fn get_snapshot(r: &mut R) -> Result<Msg, String> {
    let host_t = r.f32()?;
    let time = r.f32()?;
    let n = r.count(55)?;
    if n>MAX_PLAYERS || !host_t.is_finite() || !time.is_finite(){return Err("Invalid snapshot".into());}
    let mut players = Vec::new();
    for _ in 0..n {
        players.push(get_player(r)?);
    }
    let n = r.count(32)?;
    let mut entities = Vec::new();
    for _ in 0..n {
        entities.push(get_entity(r)?);
    }
    Ok(Msg::Snapshot { host_t, time, players, entities })
}

fn put_inv_action(w: &mut W, action: InvAction) {
    match action {
        InvAction::Barter{id,row,give}=>{w.u8(8);w.u32(id);w.u8(row);w.u8(give);}
        InvAction::Tend{slot,id}=>{w.u8(7);w.u8(slot);w.u32(id);}
        InvAction::Use {slot,cell} => { w.u8(6); w.u8(slot); w.u64(cell); }
        InvAction::Swap { a, b } => {
            w.u8(1);
            w.u8(a);
            w.u8(b);
        }
        InvAction::MoveOrSwap { from, to } => {
            w.u8(2);
            w.u8(from);
            w.u8(to);
        }
        InvAction::Split { from, to } => {
            w.u8(3);
            w.u8(from);
            w.u8(to);
        }
        InvAction::Craft { recipe } => {
            w.u8(4);
            w.u16(recipe);
        }
        InvAction::Drop { slot, all } => {
            w.u8(5);
            w.u8(slot);
            w.u8(all as u8);
        }
    }
}

fn get_inv_action(r: &mut R) -> Result<InvAction, String> {
    match r.u8()? {
        8 => {
            let (id,row,give)=(r.u32()?,r.u8()?,r.u8()?);
            if id==0 || row>3 || !(1..=32).contains(&give){return Err("Invalid barter".into())}
            Ok(InvAction::Barter{id,row,give})
        }
        7 => Ok(InvAction::Tend{slot:hotbar(r)?,id:r.u32()?}),
        6 => {
            let slot=r.u8()?;
            let cell=r.u64()?;
            // the host checks the cell is one of its world's
            if slot as usize >= crate::craft::HOTBAR_SLOTS {
                return Err("Invalid use target".into());
            }
            Ok(InvAction::Use{slot,cell})
        }
        1 => Ok(InvAction::Swap { a: r.u8()?, b: r.u8()? }),
        2 => Ok(InvAction::MoveOrSwap { from: r.u8()?, to: r.u8()? }),
        3 => Ok(InvAction::Split { from: r.u8()?, to: r.u8()? }),
        4 => Ok(InvAction::Craft { recipe: r.u16()? }),
        5 => Ok(InvAction::Drop { slot: r.u8()?, all: r.u8()? != 0 }),
        k => Err(format!("unknown inventory action {k}")),
    }
}

fn get_cells(r: &mut R) -> Result<Vec<(u64, Voxel)>, String> {
    let n = r.count(10)?;
    let mut cells = Vec::new();
    for _ in 0..n {
        cells.push((r.u64()?, get_voxel(r)?));
    }
    Ok(cells)
}

fn get_region_data(r: &mut R) -> Result<Msg, String> {
    let region = r.u32()?;
    let cells = rle_decode(&r.bytes()?, MAX_REGION_CELLS).ok_or("bad region data")?;
    if cells.iter().any(|v| v.known().is_none()) {
        return Err("unknown block".into());
    }
    Ok(Msg::RegionData { region, cells })
}

fn put_hurt(w: &mut W, damage: f32, from: Option<[f32; 3]>, knockback: f32) {
    w.f32(damage);
    match from {
        Some(f) => {
            w.u8(1);
            w.v3(f);
        }
        None => w.u8(0),
    }
    w.f32(knockback);
}

fn get_hurt(r: &mut R) -> Result<Msg, String> {
    let damage = r.f32()?;
    let from = if r.u8()? == 1 { Some(r.v3()?) } else { None };
    Ok(Msg::Hurt { damage, from, knockback: r.f32()? })
}

fn get_weather(r: &mut R) -> Result<Msg, String> {
    let wet = r.f32()?;
    let target = r.f32()?;
    if !wet.is_finite() || !target.is_finite() || !(0.0..=1.0).contains(&wet) || !(0.0..=1.0).contains(&target) {
        return Err("invalid weather".into());
    }
    Ok(Msg::Weather { wet, target })
}

impl Msg {
    pub fn tag(&self) -> u8 {
        match self {
            Msg::Hello { .. } => 1,
            Msg::Refuse { .. } => 2,
            Msg::Welcome(_) => 3,
            Msg::Cells { .. } => 4,
            Msg::InitDone => 5,
            Msg::RegionCheck { .. } => 6,
            Msg::RegionData { .. } => 7,
            Msg::RegionDone { .. } => 23,
            Msg::RegionGone { .. } => 24,
            Msg::Snapshot { .. } => 8,
            Msg::PlayerJoined { .. } => 9,
            Msg::PlayerLeft { .. } => 10,
            Msg::PlayerState { .. } => 11,
            Msg::Inventory { .. } => 12,
            Msg::SetCell { .. } => 13,
            Msg::HitEntity { .. } => 14,
            Msg::HitPlayer { .. } => 15,
            Msg::Hurt { .. } => 16,
            Msg::EntitySound { .. } => 17,
            Msg::Notice { .. } => 18,
            Msg::Bye => 19,
            Msg::InvAction { .. } => 20,
            Msg::Shoot { .. } => 21,
            Msg::Bed { .. } => 22,
            Msg::Weather { .. } => 25,
            Msg::Courts(_) => 26,
        }
    }

    fn encode_body(&self, w: &mut W) {
        match self {
            Msg::Hello { protocol, version, name, grid_hash } => {
                w.0.extend_from_slice(&MAGIC);
                w.u32(*protocol);
                w.str(version);
                w.str(name);
                w.u64(*grid_hash);
            }
            Msg::Refuse { reason } | Msg::Notice { text: reason } => w.str(reason),
            Msg::Welcome(wl) => put_welcome(w, wl),
            Msg::Cells { cells } => {
                w.u32(cells.len() as u32);
                for &(c, v) in cells {
                    w.u64(c);
                    w.u16(v.0);
                }
            }
            Msg::InitDone | Msg::Bye => {}
            Msg::RegionCheck { region, hash } => {
                w.u32(*region);
                w.u64(*hash);
            }
            Msg::RegionData { region, cells } => {
                w.u32(*region);
                w.bytes(&rle_encode(cells));
            }
            Msg::RegionDone { region } | Msg::RegionGone { region } => w.u32(*region),
            Msg::Snapshot { host_t, time, players, entities } => put_snapshot(w, *host_t, *time, players, entities),
            Msg::PlayerJoined { id, name } | Msg::PlayerLeft { id, reason: name } => {
                w.u16(*id);
                w.str(name);
            }
            Msg::PlayerState { t, p } => {
                w.f32(*t);
                put_player(w, p);
            }
            Msg::Inventory { slots } => put_slots(w, slots),
            Msg::SetCell { cell, expect, to, slot } => {
                w.u64(*cell);
                w.u16(expect.0);
                w.u16(to.0);
                w.u8(*slot);
            }
            Msg::HitEntity { id, slot, from } => {
                w.u32(*id);
                w.u8(*slot);
                w.v3(*from);
            }
            Msg::HitPlayer { id, slot, from } => {
                w.u16(*id);
                w.u8(*slot);
                w.v3(*from);
            }
            Msg::Hurt { damage, from, knockback } => put_hurt(w, *damage, *from, *knockback),
            Msg::EntitySound { kind, pos, cry } => {
                w.u16(*kind);
                w.v3(*pos);
                w.u8(*cry);
            }
            Msg::InvAction { action } => put_inv_action(w, *action),
            Msg::Shoot { slot, from, aim, power } => {
                w.u8(*slot);
                w.v3(*from);
                w.v3(*aim);
                w.f32(*power);
            }
            Msg::Bed { cell } => w.u64(*cell),
            Msg::Courts(data)=>w.bytes(data),
            Msg::Weather { wet, target } => {
                w.f32(*wet);
                w.f32(*target);
            }
        }
    }

    /// Append this message as one frame to `out`.
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&[0; 4]);
        let mut w = W(std::mem::take(out));
        w.u8(self.tag());
        self.encode_body(&mut w);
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
            3 => Msg::Welcome(get_welcome(&mut r)?),
            4 => Msg::Cells { cells: get_cells(&mut r)? },
            5 => Msg::InitDone,
            6 => Msg::RegionCheck { region: r.u32()?, hash: r.u64()? },
            7 => get_region_data(&mut r)?,
            8 => get_snapshot(&mut r)?,
            9 => Msg::PlayerJoined { id: r.u16()?, name: r.str()? },
            10 => Msg::PlayerLeft { id: r.u16()?, reason: r.str()? },
            11 => Msg::PlayerState { t: r.f32()?, p: get_player(&mut r)? },
            12 => Msg::Inventory { slots: Box::new(get_slots(&mut r)?) },
            13 => Msg::SetCell { cell: r.u64()?, expect: get_voxel(&mut r)?, to: get_voxel(&mut r)?, slot: r.u8()? },
            14 => Msg::HitEntity { id: r.u32()?, slot: r.u8()?, from: r.v3()? },
            15 => Msg::HitPlayer { id: r.u16()?, slot: r.u8()?, from: r.v3()? },
            16 => get_hurt(&mut r)?,
            17 => Msg::EntitySound { kind: r.u16()?, pos: r.v3()?, cry: r.u8()? },
            18 => Msg::Notice { text: r.str()? },
            19 => Msg::Bye,
            20 => Msg::InvAction { action: get_inv_action(&mut r)? },
            21 => Msg::Shoot { slot: r.u8()?, from: r.v3()?, aim: r.v3()?, power: r.f32()? },
            22 => Msg::Bed { cell: r.u64()? },
            23 => Msg::RegionDone { region: r.u32()? },
            24 => Msg::RegionGone { region: r.u32()? },
            25 => get_weather(&mut r)?,
            26 => Msg::Courts(r.bytes()?),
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
    use crate::world::{self, Voxel};

    #[test]
    fn bad_use_slots_are_rejected() {
        // the host checks the cell against its own world
        for bytes in [[6,9,0,0,0,0], [6,200,255,255,255,255]] {
            assert!(get_inv_action(&mut R::new(&bytes)).is_err());
        }
    }

    #[test]
    fn invalid_player_input_and_vitals_are_rejected(){
        let mut w=W::default();
        let valid=NetPlayer{slot:0,id:2,pos:[0.;3],heading:[0.;3],pitch:0.,health:10.,flags:0,activity:0,vitals:Default::default(),armour:[0;4],held:0};
        for bad in [
            NetPlayer{activity:16,..valid.clone()},
            NetPlayer{slot:9,..valid.clone()},
            NetPlayer{health:f32::NAN,..valid.clone()},
            NetPlayer{held:9999,..valid.clone()},
            NetPlayer{vitals:crate::world::Vitals{air:17.,food:5.},..valid.clone()},
            NetPlayer{vitals:crate::world::Vitals{air:5.,food:f32::INFINITY},..valid.clone()}
        ]{
            w.0.clear();
            put_player(&mut w,&bad);
            assert!(get_player(&mut R::new(&w.0)).is_err());
        }
        for bad in [[8,1,0,0,0,4,1],[8,1,0,0,0,1,0],[8,1,0,0,0,1,33]]{assert!(get_inv_action(&mut R::new(&bad)).is_err());}
        assert!(get_inv_action(&mut R::new(&[7,9,0,0,0,0])).is_err());
    }

    fn every_message() -> Vec<Msg> {
        let p = NetPlayer { vitals:Default::default(),activity:0,slot:2,id: 3, pos: [1.5, -2.25, 133.0], heading: [0.0, 1.0, 0.0], pitch: -0.4, health: 17.5, flags: 5, armour: [0, 47, 0, 54], held: 30 };
        let mut slots = [None; SLOTS];
        slots[0] = Stack::new(craft::DIRT, 7);
        slots[1] = Stack::with_durability(craft::WOOD_PICK, 1, 42);
        slots[8] = Stack::new(craft::GLIMMER, 3);
        let save = SaveState { vitals:Default::default(), player: [1.0, 2.0, 3.0, 0.0, 0.0, 1.0, 99.5, 20.0], slots, spawn: None, pitch: 0.0, hotbar: 0 };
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
                pvp: true,
                players: vec![(0, "Host".into()), (1, "Other".into())],
            })),
            Msg::Welcome(Box::new(Welcome {
                id: 1,
                seed: 7,
                time: 0.0,
                spawn: [1.0, 0.0, 0.0, 99.0],
                saved: None,
                freq: 0,
                host_name: String::new(),
                pvp: false,
                players: vec![],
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
            Msg::Weather { wet: 0.75, target: 1.0 },
            Msg::Courts(vec![1]),
            Msg::InvAction{action:InvAction::Barter{id:7,row:1,give:4}},
            Msg::InvAction{action:InvAction::Tend{slot:1,id:9}},
            Msg::InvAction { action:InvAction::Use{slot:2,cell:1 << 40} },
            Msg::InvAction { action: InvAction::Swap { a: 0, b: 9 } },
            Msg::InvAction { action: InvAction::MoveOrSwap { from: 1, to: 10 } },
            Msg::InvAction { action: InvAction::Split { from: 2, to: 11 } },
            Msg::InvAction { action: InvAction::Craft { recipe: 4 } },
            Msg::InvAction { action: InvAction::Drop { slot: 3, all: true } },
        ]
    }

    #[test]
    fn every_message_round_trips() {
        let all = every_message();
        let mut tags: Vec<u8> = all.iter().map(|m| m.tag()).collect();
        tags.dedup();
        assert_eq!(tags.len(), 26, "a message type is missing from the test");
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
        for tag in [0u8, 26, 127, 255] {
            assert!(Msg::decode(&[tag]).is_err());
            assert!(Msg::decode(&[tag, 1, 2, 3, 4]).is_err());
        }
        // invalid weather values must be rejected
        for bad in [
            Msg::Weather { wet: f32::NAN, target: 0.0 },
            Msg::Weather { wet: f32::INFINITY, target: 0.0 },
            Msg::Weather { wet: -0.1, target: 0.0 },
            Msg::Weather { wet: 1.2, target: 0.0 },
            Msg::Weather { wet: 0.5, target: 1.5 },
        ] {
            let one = bad.encode();
            assert!(Msg::decode(&one[4..]).is_err(), "accepted bad weather {bad:?}");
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
}
