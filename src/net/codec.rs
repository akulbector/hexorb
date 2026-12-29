use super::*;
use crate::world::{get_slots, get_state, put_slots, put_state};

mod bytes;
pub use bytes::{R, W};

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
    w.u16(p.off_hand);
    w.u8(p.draw);
    w.u32(p.look);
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
        off_hand: r.u16()?,
        draw: r.u8()?,
        look: r.u32()?,
    };
    if p.off_hand != 0 && !crate::craft::Item::known(p.off_hand).is_some_and(|i| i.def().off_hand) {
        return Err("Invalid off hand".into());
    }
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
    w.u8(wl.realm);
    w.u32(wl.gen_version);
    w.u8(wl.creative as u8);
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
    let realm = r.u8()?;
    let gen_version = r.u32()?;
    let creative = match r.u8()? {
        0 => false,
        1 => true,
        _ => return Err("Unknown world mode".into()),
    };
    Ok(Box::new(Welcome { creative, id, seed, time, spawn, saved, freq, host_name, pvp, players, realm, gen_version }))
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
        InvAction::WriteBook { slot, book } => { w.u8(12); w.u8(slot); book.write(w); }
        InvAction::Stock { slot, item } => { w.u8(9); w.u8(slot); w.u16(item); }
        InvAction::Imprint{cell,slot,offer} => { w.u8(10); w.u64(cell); w.u8(slot); w.u8(offer); }
        InvAction::Mend { cell, a, b } => { w.u8(16); w.u64(cell); w.u8(a); w.u8(b); }
        InvAction::Upgrade { cell, a, b } => { w.u8(18); w.u64(cell); w.u8(a); w.u8(b); }
        InvAction::NameItem { cell, slot, name } => { w.u8(17); w.u64(cell); w.u8(slot); w.str(name.as_str()); }
        InvAction::Beacon { cell, effect, slot } => { w.u8(15); w.u64(cell); w.u8(effect); w.u8(slot); }
        InvAction::Barter{id,row,give}=>{w.u8(8);w.u32(id);w.u8(row);w.u8(give);}
        InvAction::Tend{slot,id}=>{w.u8(7);w.u8(slot);w.u32(id);}
        InvAction::Name { slot, id, name } => { w.u8(11); w.u8(slot); w.u32(id); w.str(name.as_str()); }
        InvAction::Use {slot,cell} => { w.u8(6); w.u8(slot); w.u64(cell); }
        InvAction::Take { cell } => { w.u8(13); w.u64(cell); }
        InvAction::Dress { slot, cell } => { w.u8(14); w.u8(slot); w.u64(cell); }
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
    use crate::craft::{mend, SLOTS};
    match r.u8()? {
        18 => {
            let (cell, a, b) = (r.u64()?, r.u8()?, r.u8()?);
            if a as usize >= SLOTS || b as usize >= SLOTS || a == b { return Err("Invalid upgrade slots".into()); }
            Ok(InvAction::Upgrade { cell, a, b })
        }
        17 => {
            let (cell, slot) = (r.u64()?, r.u8()?);
            let name = mend::item_name(r.ascii(mend::ITEM_NAME_MAX)?).ok_or("Invalid item name")?;
            if slot as usize >= SLOTS { return Err("Invalid named slot".into()); }
            Ok(InvAction::NameItem { cell, slot, name })
        }
        16 => {
            let (cell, a, b) = (r.u64()?, r.u8()?, r.u8()?);
            if a as usize >= SLOTS || b as usize >= SLOTS || a == b { return Err("Invalid mending slots".into()); }
            Ok(InvAction::Mend { cell, a, b })
        }
        15 => {
            let (cell, effect, slot) = (r.u64()?, r.u8()?, r.u8()?);
            if slot as usize >= crate::craft::SLOTS || effect >= 6 { return Err("Invalid beacon action".into()); }
            Ok(InvAction::Beacon { cell, effect, slot })
        }
        14 => Ok(InvAction::Dress { slot: hotbar(r)?, cell: r.u64()? }),
        13 => Ok(InvAction::Take { cell: r.u64()? }),
        12 => Ok(InvAction::WriteBook { slot: hotbar(r)?, book: crate::craft::book::Book::read(r)? }),
        11 => {
            let (slot, id) = (hotbar(r)?, r.u32()?);
            let name = crate::mobs::Name::new(&r.str()?).ok_or("Invalid name")?;
            Ok(InvAction::Name { slot, id, name })
        }
        10 => {
            let (cell,slot,offer) = (r.u64()?,r.u8()?,r.u8()?);
            if slot as usize >= crate::craft::SLOTS || offer >= 3 { return Err("Invalid offer".into()); }
            Ok(InvAction::Imprint{cell,slot,offer})
        }
        9 => {
            let (slot, item) = (hotbar(r)?, r.u16()?);
            if crate::craft::Item::known(item).is_none() || item == 0 { return Err("Invalid palette item".into()); }
            Ok(InvAction::Stock { slot, item })
        }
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
    let storm = r.f32()?;
    let storm_target = r.f32()?;
    let drift = r.f32()?;
    if ![wet, target, storm, storm_target, drift].iter().all(|v| v.is_finite())
        || !(0.0..=1.0).contains(&wet)
        || !(0.0..=1.0).contains(&target)
        || !(0.0..=1.0).contains(&storm)
        || !(0.0..=1.0).contains(&storm_target)
    {
        return Err("invalid weather".into());
    }
    use crate::world::weather::Precip;
    let forced = match r.u8()? {
        0 => None, 1 => Some(Precip::Rain), 2 => Some(Precip::Snow), 3 => Some(Precip::None),
        _ => return Err("Invalid precipitation".into()),
    };
    let forced_storm = match r.u8()? {
        0 => false,
        1 => true,
        _ => return Err("Invalid storm flag".into()),
    };
    Ok(Msg::Weather { wet, target, storm, storm_target, drift, forced, forced_storm })
}

fn get_lightning(r: &mut R) -> Result<Msg, String> {
    let pos = r.v3()?;
    let top = r.v3()?;
    let rod = match r.u8()? {
        0 => false,
        1 => true,
        _ => return Err("Invalid lightning flag".into()),
    };
    if !pos.iter().all(|v| v.is_finite()) || !top.iter().all(|v| v.is_finite()) {
        return Err("Invalid lightning coordinates".into());
    }
    Ok(Msg::Lightning { pos, top, rod })
}

fn get_moved(r: &mut R) -> Result<Msg, String> {
    let (realm, dir, y) = (r.u8()?, r.v3()?, r.f32()?);
    let d = glam::Vec3::from(dir);
    if !y.is_finite() || !d.is_finite() || d.length_squared() < 0.25 {
        return Err("Invalid move".into());
    }
    Ok(Msg::Moved { realm, dir, y })
}

fn put_store_contents(w: &mut W, cell: StoreKey, slots: &[Option<Stack>]) {
    cell.write(w);
    w.u8(slots.len() as u8);
    for s in slots {
        match s {
            Some(st) => st.write(w),
            None => {
                w.u16(0);
                w.u16(0);
                w.u16(0);
            }
        }
    }
}

fn get_store_contents(r: &mut R) -> Result<Msg, String> {
    let cell = StoreKey::read(r)?;
    let n = r.u8()? as usize;
    if n > MAX_STORE_SLOTS || n.saturating_mul(6) > r.remaining() {
        return Err("Invalid container slot count".into());
    }
    let mut slots = Vec::with_capacity(n);
    for _ in 0..n {
        slots.push(Stack::read(r)?);
    }
    Ok(Msg::StoreContents { cell, slots })
}

fn put_store_op(w: &mut W, op: StoreOp) {
    match op {
        StoreOp::MoveOrSwap { from, to } => { w.u8(1); w.u8(from); w.u8(to); }
        StoreOp::Split { from, to } => { w.u8(2); w.u8(from); w.u8(to); }
        StoreOp::QuickMove { slot } => { w.u8(3); w.u8(slot); }
    }
}

fn get_store_op(r: &mut R) -> Result<StoreOp, String> {
    let max = (SLOTS + MAX_STORE_SLOTS) as u8;
    match r.u8()? {
        1 => {
            let (from, to) = (r.u8()?, r.u8()?);
            if from >= max || to >= max { return Err("Invalid store slot".into()); }
            Ok(StoreOp::MoveOrSwap { from, to })
        }
        2 => {
            let (from, to) = (r.u8()?, r.u8()?);
            if from >= max || to >= max { return Err("Invalid store slot".into()); }
            Ok(StoreOp::Split { from, to })
        }
        3 => {
            let slot = r.u8()?;
            if slot >= max { return Err("Invalid store slot".into()); }
            Ok(StoreOp::QuickMove { slot })
        }
        _ => Err("Unknown store action".into()),
    }
}

fn put_raft_action(w: &mut W, action: RaftAction) {
    match action {
        RaftAction::Place { cell, slot } => { w.u8(1); w.u64(cell); w.u8(slot); }
        RaftAction::Board { id } => { w.u8(2); w.u32(id); }
        RaftAction::Leave => { w.u8(3); }
        RaftAction::Steer { id, forward, turn } => { w.u8(4); w.u32(id); w.u8(forward as u8); w.u8(turn as u8); }
        RaftAction::Break { id } => { w.u8(5); w.u32(id); }
        RaftAction::Leap { id, power } => { w.u8(6); w.u32(id); w.u8(power); }
    }
}

fn get_raft_action(r: &mut R) -> Result<RaftAction, String> {
    match r.u8()? {
        1 => Ok(RaftAction::Place { cell: r.u64()?, slot: hotbar(r)? }),
        2 => Ok(RaftAction::Board { id: r.u32()? }),
        3 => Ok(RaftAction::Leave),
        4 => {
            let id = r.u32()?;
            let forward = r.u8()? as i8;
            let turn = r.u8()? as i8;
            if !(-1..=1).contains(&forward) || !(-1..=1).contains(&turn) {
                return Err("Invalid raft steering".into());
            }
            Ok(RaftAction::Steer { id, forward, turn })
        }
        5 => Ok(RaftAction::Break { id: r.u32()? }),
        6 => Ok(RaftAction::Leap { id: r.u32()?, power: r.u8()? }),
        _ => Err("Unknown raft action".into()),
    }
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
            Msg::Roster(_) => 41,
            Msg::Sign(..) => 40,
            Msg::Chat(_) => 39,
            Msg::Notice { .. } => 18,
            Msg::Bye => 19,
            Msg::InvAction { .. } => 20,
            Msg::Shoot { .. } => 21,
            Msg::Bed { .. } => 22,
            Msg::BedReply { .. } => 37,
            Msg::Wake => 38,
            Msg::Weather { .. } => 25,
            Msg::Courts(_) => 26,
            Msg::EnterWell { .. } => 27,
            Msg::RingBell { .. } => 28,
            Msg::Moved { .. } => 29,
            Msg::Respawned => 30,
            Msg::Mode(_) => 31,
            Msg::Rules(_) => 51,
            Msg::Stats(_) => 54,
            Msg::Launch(_) => 52, Msg::Burst(..) => 53,
            Msg::OpenStore { .. } => 32,
            Msg::CloseStore => 33,
            Msg::StoreContents { .. } => 34,
            Msg::StoreAction { .. } => 35,
            Msg::RaftAction { .. } => 36,
            Msg::KnownCourts { .. } => 42,
            Msg::MapData { .. } => 43,
            Msg::MapPatch { .. } => 44,
            Msg::Ending => 45,
            Msg::Lightning { .. } => 46,
            Msg::Reel => 47,
            Msg::Goals { .. } => 48,
            Msg::Beacons(_) => 49,
            Msg::Pedlar(_) => 50,
            Msg::Guide { .. } => 55,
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
            Msg::Roster(rows) => for &(id,hp) in rows { w.u16(id); w.u8(hp); },
            Msg::Sign(cell, line) => { w.u64(*cell); w.str(line); }
            Msg::Chat(reason) | Msg::Refuse { reason } | Msg::Notice { text: reason } => w.str(reason),
            Msg::Welcome(wl) => put_welcome(w, wl),
            Msg::Cells { cells } => {
                w.u32(cells.len() as u32);
                for &(c, v) in cells {
                    w.u64(c);
                    w.u16(v.0);
                }
            }
            Msg::InitDone | Msg::Bye | Msg::Respawned | Msg::CloseStore | Msg::Ending | Msg::Reel => {}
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
            Msg::BedReply { cell, result } => {
                w.u64(*cell);
                w.u8(*result as u8);
            }
            Msg::Wake => {}
            Msg::Courts(data)=>w.bytes(data),
            Msg::EnterWell { cell } => w.u64(*cell),
            Msg::OpenStore { cell } => cell.write(w),
            Msg::StoreContents { cell, slots } => put_store_contents(w, *cell, slots),
            Msg::StoreAction { cell, op } => {
                cell.write(w);
                put_store_op(w, *op);
            }
            Msg::RaftAction { action } => put_raft_action(w, *action),
            Msg::KnownCourts { courts } => {
                w.u32(courts.len() as u32);
                for &t in courts {
                    w.u32(t);
                }
            }
            Msg::MapData { data } => w.bytes(data),
            Msg::MapPatch { id, pixels } => {
                w.u16(*id);
                w.u16(pixels.len() as u16);
                for &(idx, rgb) in pixels {
                    w.u16(idx);
                    w.u8(rgb[0]);
                    w.u8(rgb[1]);
                    w.u8(rgb[2]);
                }
            }
            Msg::RingBell { cell, slot } => {
                w.u64(*cell);
                w.u8(*slot);
            }
            Msg::Mode(creative) => w.u8(*creative as u8),
            Msg::Rules(bits) => w.u16(*bits),
            Msg::Stats(v) => for n in v { w.u64(*n); },
            Msg::Launch(slot) => w.u8(*slot),
            Msg::Burst(pos,code) => { w.v3(*pos); w.u8(*code); }
            Msg::Moved { realm, dir, y } => {
                w.u8(*realm);
                w.v3(*dir);
                w.f32(*y);
            }
            Msg::Weather { wet, target, storm, storm_target, drift, forced, forced_storm } => {
                w.f32(*wet);
                w.f32(*target);
                w.f32(*storm);
                w.f32(*storm_target);
                w.f32(*drift);
                use crate::world::weather::Precip;
                w.u8(match forced {
                    None => 0, Some(Precip::Rain) => 1, Some(Precip::Snow) => 2, Some(Precip::None) => 3,
                });
                w.u8(*forced_storm as u8);
            }
            Msg::Lightning { pos, top, rod } => {
                w.v3(*pos);
                w.v3(*top);
                w.u8(*rod as u8);
            }
            Msg::Goals { bits } => w.u64(*bits),
            Msg::Guide { steps, hints, pages, unread, flags } => { w.u32(*steps); w.u64(*hints); w.u64(*pages); w.u64(*unread); w.u8(*flags); }
            Msg::Beacons(bytes) | Msg::Pedlar(bytes) => w.bytes(bytes),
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
            41 => {
                let mut rows = [(0,0); MAX_PLAYERS];
                for row in &mut rows { *row = (r.u16()?,r.u8()?); }
                Msg::Roster(rows)
            }
            40 => {
                let cell = r.u64()?;
                let line = r.str()?;
                if !crate::world::valid_sign(&line) { return Err("Invalid sign".into()); }
                Msg::Sign(cell, line)
            }
            39 => {
                let line = r.str()?;
                if line.len() > 118 || !line.is_ascii() { return Err("Invalid chat".into()); }
                Msg::Chat(line)
            }
            18 => Msg::Notice { text: r.str()? },
            19 => Msg::Bye,
            20 => Msg::InvAction { action: get_inv_action(&mut r)? },
            21 => Msg::Shoot { slot: r.u8()?, from: r.v3()?, aim: r.v3()?, power: r.f32()? },
            22 => Msg::Bed { cell: r.u64()? },
            37 => Msg::BedReply { cell: r.u64()?, result: match r.u8()? {
                0 => BedResult::Sleep,
                1 => BedResult::Day,
                2 => BedResult::Taken,
                3 => BedResult::Unsafe,
                _ => return Err("Unknown bed result".into()),
            }},
            38 => Msg::Wake,
            23 => Msg::RegionDone { region: r.u32()? },
            24 => Msg::RegionGone { region: r.u32()? },
            25 => get_weather(&mut r)?,
            26 => Msg::Courts(r.bytes()?),
            27 => Msg::EnterWell { cell: r.u64()? },
            28 => Msg::RingBell { cell: r.u64()?, slot: r.u8()? },
            29 => get_moved(&mut r)?,
            30 => Msg::Respawned,
            45 => Msg::Ending,
            47 => Msg::Reel,
            31 => match r.u8()? {
                0 => Msg::Mode(false),
                1 => Msg::Mode(true),
                _ => return Err("Unknown world mode".into()),
            },
            32 => Msg::OpenStore { cell: StoreKey::read(&mut r)? },
            33 => Msg::CloseStore,
            34 => get_store_contents(&mut r)?,
            35 => Msg::StoreAction { cell: StoreKey::read(&mut r)?, op: get_store_op(&mut r)? },
            36 => Msg::RaftAction { action: get_raft_action(&mut r)? },
            42 => {
                let n = r.count(4)?;
                if n > 4096 {
                    return Err("Too many known courts".into());
                }
                let mut courts = Vec::with_capacity(n);
                for _ in 0..n {
                    courts.push(r.u32()?);
                }
                Msg::KnownCourts { courts }
            }
            43 => {
                let data = r.bytes()?;
                if data.len() > 32_768 {
                    return Err("Chart data too large".into());
                }
                Msg::MapData { data }
            }
            44 => {
                let id = r.u16()?;
                let n = r.u16()? as usize;
                let max_px = crate::world::maps::MAP_PIXELS;
                if id == 0 || n > max_px || n.saturating_mul(5) > r.remaining() {
                    return Err("Invalid chart patch".into());
                }
                let mut pixels = Vec::with_capacity(n);
                for _ in 0..n {
                    let idx = r.u16()?;
                    if idx as usize >= max_px {
                        return Err("Chart pixel out of bounds".into());
                    }
                    pixels.push((idx, [r.u8()?, r.u8()?, r.u8()?]));
                }
                Msg::MapPatch { id, pixels }
            }
            46 => get_lightning(&mut r)?,
            48 => Msg::Goals { bits: r.u64()? },
            55 => Msg::Guide { steps: r.u32()?, hints: r.u64()?, pages: r.u64()?, unread: r.u64()?, flags: r.u8()? },
            51 => Msg::Rules(r.u16()?),
            54 => { let mut v=[0;8]; for n in &mut v { *n=r.u64()?; } Msg::Stats(v) },
            52 => Msg::Launch(r.u8()?), 53 => Msg::Burst(r.v3()?,r.u8()?),
            49 => {
                let data = r.bytes()?;
                if data.len() > 32_768 {
                    return Err("Beacon data too large".into());
                }
                Msg::Beacons(data)
            }
            50 => {
                let data = r.bytes()?;
                if data.len() > 256 {
                    return Err("Stall data too large".into());
                }
                Msg::Pedlar(data)
            }
            t => return Err(format!("unknown message type {t}")),
        };
        if !r.done() {
            return Err(format!("message type {tag} has {} extra bytes", r.remaining()));
        }
        Ok(m)
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
