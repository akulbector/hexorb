//! Delving wells lead between the surface and Cinderdeep. A well is a ring
//! of wellstone on the cells beside one open cell, its centre, with solid
//! ground under the centre. Ringing a delving bell at a complete ring
//! lights it: the centre fills with well light. Stepping into the light
//! starts the journey (travel.rs) to the well's partner in the other realm,
//! which is built at the same direction from the centre the first time
//! anyone goes through, so each well leads to one well and back.
//!
//! `Wells` remembers every lit well and its partner. It is saved in the
//! `wells` section of players.bin: u8 version (1), u32 count, then per
//! well its place (u8 realm, u32 tile, u8 layer), a u8 that is 1 when it
//! has a partner, and the partner's place.

use super::*;
use crate::defs::blocks::{STONE_STEP, WELLSTONE, WELL_LIGHT};
use crate::defs::realms::RealmId;
use crate::world::Voxel;
use crate::net::{Msg, R, W};

pub(super) const SECTION: &str = "wells";
/// Tiles searched round the matching direction for a safe place to arrive.
const SEARCH_TILES: usize = 3000;
/// Least distance in blocks between the middles of two players standing
/// side by side; players are 0.6 blocks wide.
const ARRIVAL_ROOM: f32 = 0.9;

/// Where a well's centre is: its realm, tile and layer.
pub(super) type Spot = (RealmId, u32, i32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Well {
    pub at: Spot,
    pub partner: Option<Spot>,
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Wells {
    pub list: Vec<Well>,
}

impl Wells {
    pub fn get(&self, at: Spot) -> Option<&Well> {
        self.list.iter().find(|w| w.at == at)
    }

    /// Remember a lit well at `at`; a well relit keeps its partner.
    pub fn record(&mut self, at: Spot) {
        if self.get(at).is_none() {
            self.list.push(Well { at, partner: None });
        }
    }

    /// Pair the wells at `a` and `b`, recording either if it is new.
    pub fn link(&mut self, a: Spot, b: Spot) {
        for (x, y) in [(a, b), (b, a)] {
            self.record(x);
            if let Some(w) = self.list.iter_mut().find(|w| w.at == x) {
                w.partner = Some(y);
            }
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = W::default();
        w.u8(1);
        w.u32(self.list.len() as u32);
        let spot = |w: &mut W, s: Spot| {
            w.u8(s.0.0);
            w.u32(s.1);
            w.u8(s.2 as u8);
        };
        for well in &self.list {
            spot(&mut w, well.at);
            w.u8(well.partner.is_some() as u8);
            if let Some(p) = well.partner {
                spot(&mut w, p);
            }
        }
        w.0
    }

    /// Wells from a `wells` section; a well in a realm this version does
    /// not have is dropped, and a partner there forgotten.
    pub fn decode(data: &[u8]) -> Result<Wells, String> {
        let mut r = R::new(data);
        if r.u8()? != 1 {
            return Err("Unknown wells format".into());
        }
        let spot = |r: &mut R| -> Result<Option<Spot>, String> {
            let (realm, tile, layer) = (r.u8()?, r.u32()?, r.u8()?);
            Ok(RealmId::known(realm).map(|id| (id, tile, layer as i32)))
        };
        let mut out = Wells::default();
        // the smallest well is 7 bytes
        for _ in 0..r.count(7)? {
            let at = spot(&mut r)?;
            let partner = match r.u8()? {
                0 => None,
                1 => spot(&mut r)?,
                _ => return Err("Bad well partner".into()),
            };
            if let Some(at) = at {
                out.list.push(Well { at, partner });
            }
        }
        Ok(out)
    }
}

/// Ring stones missing round centre (t, k), or None when (t, k) cannot be
/// a centre: it must be open and stand on solid ground.
pub(super) fn missing_stones(w: &World, t: u32, k: i32) -> Option<usize> {
    let open = matches!(w.get(t, k), AIR | WELL_LIGHT);
    (open && w.get(t, k - 1).is_solid()).then(|| w.grid.neighbors(t).into_iter().filter(|&n| w.get(n, k) != WELLSTONE).count())
}

/// The centre of the ring that the targeted cell `c` is part of: the cell
/// above it when it is the centre's floor, or a cell beside it when it is a
/// ring stone. The candidate with fewest stones missing wins.
pub(super) fn centre_at(w: &World, c: Cell) -> Option<(Cell, usize)> {
    let mut best: Option<(Cell, usize)> = None;
    let mut consider = |cell: Cell| {
        if let Some(m) = missing_stones(w, cell.0, cell.1)
            && best.is_none_or(|b| m < b.1)
        {
            best = Some((cell, m));
        }
    };
    consider((c.0, c.1 + 1));
    if w.get(c.0, c.1) == WELLSTONE {
        for n in w.grid.neighbors(c.0) {
            consider((n, c.1));
        }
    }
    best.filter(|b| b.1 < w.grid.sides(b.0.0))
}

/// Whether a well can be built with its centre on tile `t`: the land there
/// and beside it is loaded, solid, level within two layers and free of
/// fluids and vents, with room above.
fn good_site(w: &World, t: u32) -> Option<i32> {
    let safe_top = |t: u32| {
        let h = w.surface_height(t);
        let top = w.get(t, h);
        (top.def().spawn_on && top.def().scalds == 0.0 && h + 4 < w.spec().layers).then_some(h)
    };
    if !w.is_loaded(t) {
        return None;
    }
    let h = safe_top(t)?;
    for n in w.grid.neighbors(t) {
        if !w.is_loaded(n) || safe_top(n).is_none_or(|hn| (hn - h).abs() > 2) {
            return None;
        }
    }
    Some(h + 1)
}

/// A centre for a new well near direction `dir`, searching the loaded land
/// outward; failing that, the tile at `dir` itself, which `build` makes
/// safe.
pub(super) fn site_near(w: &World, dir: Vec3) -> Cell {
    let start = w.grid.locate(dir);
    if let Some(t) = bfs(w, start, SEARCH_TILES, |t| good_site(w, t).is_some())
        && let Some(k) = good_site(w, t)
    {
        return (t, k);
    }
    let k = (w.surface_height(start) + 1).clamp(2, w.spec().layers - 5);
    (start, k)
}

/// The cells and blocks of a lit well with centre `c`: a full floor under the
/// centre and the ring, a half-height wellstone rim so a player can walk in
/// from any side, the light, and room above. Low ground just outside the rim
/// gets a step up, and fluids next to the room are walled off.
pub(super) fn well_cells(w: &World, c: Cell) -> Vec<(u32, i32, Voxel)> {
    let (t, k) = c;
    let ring: Vec<u32> = w.grid.neighbors(t).into_iter().collect();
    let full = Voxel::new(WELLSTONE, 2);
    let rim = Voxel::new(WELLSTONE, 0);
    let mut out = vec![(t, k - 1, full), (t, k, WELL_LIGHT.into())];
    for up in 1..=3 {
        out.push((t, k + up, AIR.into()));
    }
    let mut outer = Vec::new();
    for &n in &ring {
        if !w.get(n, k - 1).is_solid() || w.voxel(n, k - 1) == rim {
            out.push((n, k - 1, full));
        }
        out.push((n, k, rim));
        for up in 1..=2 {
            out.push((n, k + up, AIR.into()));
        }
        for m in w.grid.neighbors(n) {
            if m != t && !ring.contains(&m) && !outer.contains(&m) {
                outer.push(m);
            }
        }
    }
    let centre_dir = w.grid.center(t);
    for m in outer {
        let mut walled = false;
        for up in 0..=2 {
            if is_fluid(w.get(m, k + up)) {
                out.push((m, k + up, full));
                walled = true;
            }
        }
        if !walled
            && w.is_loaded(m)
            && w.get(m, k - 1) == AIR
            && !w.get(m, k).is_solid()
            && w.get(m, k - 2).is_solid()
            && !is_fluid(w.get(m, k - 2))
        {
            let away = w.grid.center(m) * 2.0 - centre_dir;
            let front = w.facing_edge(m, away);
            out.push((m, k - 1, Voxel::new(STONE_STEP, front)));
        }
    }
    out.retain(|&(t, k, v)| w.voxel(t, k) != v);
    out
}

/// Where a traveller arriving at the well with centre `c` stands, as a
/// direction and a layer: in the well light if no other player is there,
/// else on the first free ring stone, else on free ground just outside the
/// ring. `others` are the directions of the other players in that realm.
pub(super) fn arrival_spot(w: &World, c: Cell, others: &[Vec3]) -> (Vec3, f32) {
    let (t, k) = c;
    let spec = w.spec();
    let free = |n: u32| others.iter().all(|&o| spec.blocks_between(o, w.grid.center(n)) >= ARRIVAL_ROOM);
    if free(t) {
        return (w.grid.center(t), k as f32 + 0.01);
    }
    let ring = w.grid.neighbors(t);
    let outer = ring.iter().flat_map(|&n| w.grid.neighbors(n).into_iter()).filter(|&m| m != t && !ring.contains(&m));
    let standable = |n: u32, y: i32| w.get(n, y - 1).is_solid() && !w.get(n, y).is_solid() && !w.get(n, y + 1).is_solid();
    for n in ring.iter().copied().chain(outer) {
        if let Some(y) = (k - 1..=k + 2).find(|&y| free(n) && standable(n, y)) {
            return (w.grid.center(n), y as f32 + 0.01);
        }
    }
    (w.grid.center(t), k as f32 + 0.01)
}

/// The glow of lit wells: particles rising from those near `eye`.
fn lit_near(wells: &Wells, w: &World, realm: RealmId, eye_dir: Vec3, reach: f32) -> impl Iterator<Item = Cell> {
    wells
        .list
        .iter()
        .filter(move |x| x.at.0 == realm && w.spec().blocks_between(w.grid.center(x.at.1), eye_dir) < reach && w.get(x.at.1, x.at.2) == WELL_LIGHT)
        .map(|x| (x.at.1, x.at.2))
}

impl Game {
    /// The right button with a delving bell held, at a ring of wellstone:
    /// light the well, or say how many stones it lacks. False when the
    /// target is no ring, so the click does what it otherwise would.
    pub(super) fn ring_bell(&mut self) -> bool {
        if self.held() != craft::DELVING_BELL {
            return false;
        }
        let Some((hit, _)) = self.target else { return false };
        let Some(((t, k), missing)) = centre_at(&self.realm.world, hit) else { return false };
        if missing > 0 {
            self.say_failed(format!("Needs {missing} wellstone"));
            return true;
        }
        if self.realm.world.get(t, k) == WELL_LIGHT {
            return true;
        }
        if let Role::Guest(g) = &mut self.role {
            // the host takes the bell and lights the well
            g.conn.send(&Msg::RingBell { cell: self.realm.world.cell_index(hit.0, hit.1), slot: self.hotbar as u8 });
            self.audio.play(Sfx::WellBell);
            return true;
        }
        if !self.creative && self.inv.take_from_slot(self.hotbar, 1).is_none() {
            return true;
        }
        self.light_well(t, k);
        true
    }

    /// Light the well with centre `t`/`k` in the realm in place.
    pub(super) fn light_well(&mut self, t: u32, k: i32) {
        self.change_block(t, k, WELL_LIGHT);
        self.wells.record((self.realm.id, t, k));
        self.audio.play(Sfx::WellBell);
        let pos = self.realm.world.grid.center(t) * self.realm.world.spec().radius(k as f32 + 0.5);
        self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, t);
        self.smoke_note(|| format!("lit a well at {t}/{k}"));
    }

    /// A ring stone at `c` was broken: the well it was part of goes dark.
    pub(super) fn well_stone_broken(&mut self, c: Cell) {
        let dark: Vec<u32> = self.realm.world.grid.neighbors(c.0).into_iter().filter(|&n| self.realm.world.get(n, c.1) == WELL_LIGHT).collect();
        for n in dark {
            self.change_block(n, c.1, AIR);
        }
    }

    /// Build or repair the lit well with centre `c` in the realm in place.
    /// A gate or way home there is left as it is.
    pub(super) fn build_well(&mut self, c: Cell) {
        if self.realm.world.get(c.0, c.1).def().leads.is_some() {
            return;
        }
        for (t, k, b) in well_cells(&self.realm.world, c) {
            self.change_block(t, k, b);
        }
    }

    /// Every half second: lit wells near the player glow and hum.
    pub(super) fn well_ambience(&mut self) {
        let w = &self.realm.world;
        let eye = self.player.body.dir;
        for (t, k) in lit_near(&self.wells, w, self.realm.id, eye, 32.0) {
            let pos = w.grid.center(t) * w.spec().radius(k as f32 + 0.2);
            self.particles.emit(crate::particles::ParticleKind::WellGlow, pos, None, self.settings.particles, t);
            let d = w.spec().blocks_between(w.grid.center(t), eye);
            if d < 10.0 {
                self.audio.play(Sfx::WellHum(1.0 - d / 10.0));
            }
        }
    }

    /// Read the wells from the surface's kept sections.
    pub(super) fn load_wells(&mut self) {
        let saved = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION).map(|(_, b)| Wells::decode(b));
        self.wells = match saved {
            Some(Ok(w)) => w,
            Some(Err(e)) => {
                eprintln!("Skipped damaged wells: {e}");
                Wells::default()
            }
            None => Wells::default(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true })
    }

    /// A ring round the player's tile on the flat ground at layer 50.
    fn ring(g: &mut Game) -> u32 {
        let t = g.player.body.tile;
        let ns: Vec<u32> = g.realm.world.grid.neighbors(t).into_iter().collect();
        for n in ns {
            g.realm.world.set_edit(n, 51, WELLSTONE);
        }
        t
    }

    #[test]
    fn the_wells_section_reads_back_and_refuses_bad_input() {
        let mut wells = Wells::default();
        wells.record((RealmId::SURFACE, 7, 60));
        wells.link((RealmId::SURFACE, 9, 61), (RealmId::CORE, 300, 99));
        let bytes = wells.encode();
        assert_eq!(Wells::decode(&bytes).unwrap(), wells);
        for cut in 0..bytes.len() {
            assert!(Wells::decode(&bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut huge = vec![1u8];
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(Wells::decode(&huge).is_err(), "a count larger than the data");
        assert!(Wells::decode(&[2, 0, 0, 0, 0]).is_err(), "unknown version");
        let mut bad_flag = Wells::default().encode();
        bad_flag[1] = 1;
        bad_flag.extend_from_slice(&[0, 1, 0, 0, 0, 60, 7]);
        assert!(Wells::decode(&bad_flag).is_err(), "partner flag above 1");
        let mut gone = Wells::default();
        gone.link((RealmId(40), 1, 60), (RealmId::SURFACE, 2, 61));
        let back = Wells::decode(&gone.encode()).unwrap();
        assert_eq!(back.list, vec![Well { at: (RealmId::SURFACE, 2, 61), partner: None }]);
    }

    #[test]
    fn a_bell_lights_only_a_complete_ring_and_a_broken_stone_puts_it_out() {
        let mut g = game();
        let t = ring(&mut g);
        let n = g.realm.world.grid.neighbors(t).into_iter().next().unwrap();
        g.inv.add(craft::DELVING_BELL, 2);
        g.hotbar = (0..9).find(|&i| g.inv.hotbar_item(i) == craft::DELVING_BELL).unwrap();
        g.realm.world.set_edit(n, 51, AIR);
        g.target = Some(((t, 50), None));
        assert!(g.ring_bell());
        assert_eq!(g.realm.world.get(t, 51), AIR, "a ring with a gap stays dark");
        assert_eq!(g.message.0, "Needs 1 wellstone");
        g.realm.world.set_edit(n, 51, WELLSTONE);
        g.target = Some(((n, 51), None));
        assert!(g.ring_bell());
        assert_eq!(g.realm.world.get(t, 51), WELL_LIGHT);
        assert_eq!(g.inv.count(craft::DELVING_BELL), 1, "the bell is used up");
        assert!(g.wells.get((RealmId::SURFACE, t, 51)).is_some());
        g.realm.world.set_edit(n, 51, AIR);
        g.well_stone_broken((n, 51));
        assert_eq!(g.realm.world.get(t, 51), AIR);
        g.target = Some(((t, 50), None));
        g.hotbar = (g.hotbar + 1) % 9;
        assert!(!g.ring_bell(), "without a bell in hand the click does what it otherwise would");
    }

    #[test]
    fn a_new_well_stands_on_dry_level_ground_with_room_above() {
        let mut g = game();
        let t = g.player.body.tile;
        let dir = g.player.up();
        // a pond where the matching direction lands
        g.realm.world.set_edit(t, 50, world::WATER);
        let (c, k) = site_near(&g.realm.world, dir);
        assert_ne!(c, t, "not in the water");
        assert_eq!(k, 51);
        g.build_well((c, k));
        let w = &g.realm.world;
        assert_eq!(w.get(c, k), WELL_LIGHT);
        assert!(w.get(c, k - 1).is_solid());
        assert!((1..=3).all(|up| w.get(c, k + up) == AIR));
        assert!(w.grid.neighbors(c).into_iter().all(|n| w.get(n, k) == WELLSTONE));
        assert_eq!(missing_stones(w, c, k), Some(0));
    }

    #[test]
    fn building_a_well_in_a_lava_pool_walls_off_the_lava() {
        let mut g = game();
        let t = g.player.body.tile;
        let ring: Vec<u32> = g.realm.world.grid.neighbors(t).into_iter().collect();
        for &n in &ring {
            for m in g.realm.world.grid.neighbors(n).into_iter().collect::<Vec<_>>() {
                g.realm.world.set_edit(m, 51, world::LAVA);
            }
        }
        g.build_well((t, 51));
        let w = &g.realm.world;
        assert_eq!(w.get(t, 51), WELL_LIGHT);
        for &n in &ring {
            assert_eq!(w.get(n, 51), WELLSTONE);
            for m in w.grid.neighbors(n) {
                assert!(!is_fluid(w.get(m, 51)), "lava left beside the ring");
            }
        }
    }

    #[test]
    fn travellers_arriving_at_one_well_each_get_their_own_place() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::new(40)), 50);
        let t = 500;
        for (c, k, b) in well_cells(&w, (t, 51)) {
            w.set_edit(c, k, b);
        }
        let mut others: Vec<Vec3> = Vec::new();
        let mut spots = Vec::new();
        for _ in 0..crate::net::MAX_PLAYERS {
            let (dir, y) = arrival_spot(&w, (t, 51), &others);
            for &o in &others {
                assert!(w.spec().blocks_between(o, dir) >= ARRIVAL_ROOM, "an arrival inside another player");
            }
            let tile = w.grid.locate(dir);
            let k = y.floor() as i32;
            assert!(w.get(tile, k - 1).is_solid() && !w.get(tile, k).is_solid() && !w.get(tile, k + 1).is_solid(), "room to stand");
            others.push(dir);
            spots.push((tile, k));
        }
        assert_eq!(spots[0], (t, 51), "the first stands in the light");
        let ring = w.grid.neighbors(t);
        assert!(spots[1..=ring.len()].iter().all(|&(c, k)| ring.contains(&c) && k == 52), "then on the ring: {spots:?}");
    }

    #[test]
    fn a_player_can_walk_into_a_lit_well_from_any_side_without_jumping() {
        let mut g = game();
        let t = 500;
        let ring: Vec<u32> = g.realm.world.grid.neighbors(t).into_iter().collect();
        let ring2: Vec<u32> = g.realm.world.grid.ring(t, 2);
        let ring3: Vec<u32> = g.realm.world.grid.ring(t, 3);
        let centre = g.realm.world.grid.center(t);

        // 1. Hand-built well on flat ground: half-height rim is walkable from every side.
        for &n in &ring {
            g.realm.world.set_edit(n, 51, WELLSTONE);
        }
        g.realm.world.set_edit(t, 51, WELL_LIGHT);
        for &start in ring2.iter().filter(|&&u| u != t && !ring.contains(&u)) {
            let mut p = Player::new(&g.realm.world, g.realm.world.grid.center(start), 51.01);
            let mut entered = false;
            for _ in 0..180 {
                let to_well = (centre - p.body.dir * centre.dot(p.body.dir)).normalize_or_zero();
                p.heading = to_well;
                p.update(&g.realm.world, &player::Input { forward: 1.0, ..player::Input::none() }, STEP);
                if p.body.tile == t && p.body.y >= 50.9 {
                    entered = true;
                    break;
                }
            }
            assert!(entered, "could not walk over half-height rim from level tile {start} (ended at tile {}, y {:.2})", p.body.tile, p.body.y);
        }

        // 2. Built well surrounded by low ground one layer down: walkable from every side without jumping.
        for &u in &ring3 {
            if u != t && !ring.contains(&u) {
                g.realm.world.set_edit(u, 50, AIR);
            }
        }
        g.build_well((t, 51));
        assert!(ring.iter().all(|&n| g.realm.world.voxel(n, 51) == Voxel::new(WELLSTONE, 0)), "rim is half-height");
        for &start in ring3.iter().filter(|&&u| !ring2.contains(&u)) {
            let mut p = Player::new(&g.realm.world, g.realm.world.grid.center(start), 50.01);
            let mut entered = false;
            for _ in 0..240 {
                let to_well = (centre - p.body.dir * centre.dot(p.body.dir)).normalize_or_zero();
                p.heading = to_well;
                p.update(&g.realm.world, &player::Input { forward: 1.0, ..player::Input::none() }, STEP);
                if p.body.tile == t && p.body.y >= 50.9 {
                    entered = true;
                    break;
                }
            }
            assert!(entered, "could not walk into well from low ground tile {start} (ended at tile {}, y {:.2})", p.body.tile, p.body.y);
        }
    }
}
