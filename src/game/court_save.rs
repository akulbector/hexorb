//! Entity bodies already include age, pose and job. The roster slots refer
//! back to those ids and to immutable houses on the six generated spokes.
use super::*;
use crate::net::{R, W};
use court::{Court, Courts};
const SECTION: &str = "courts";
const KNOWN_SECTION: &str = "known_courts";

pub(super) fn encode_known_courts(courts: &BTreeSet<u32>) -> Vec<u8> {
    let mut w = W::default();
    w.u8(1);
    w.u32(courts.len() as u32);
    for &t in courts {
        w.u32(t);
    }
    w.0
}

pub(super) fn decode_known_courts(w: &World, data: &[u8]) -> Result<BTreeSet<u32>, String> {
    let mut r = R::new(data);
    if r.u8()? != 1 {
        return Err("Unknown known courts format".into());
    }
    let n = r.count(4)?;
    if n > 4096 {
        return Err("Too many known courts".into());
    }
    let mut out = BTreeSet::new();
    for _ in 0..n {
        let id = r.u32()?;
        if !w.grid.is_tile(id) || !out.insert(id) {
            return Err("Invalid known court site".into());
        }
    }
    if !r.done() {
        return Err("Extra known courts bytes".into());
    }
    Ok(out)
}

impl Court {
    fn write(&self, w: &mut W, guest: Option<&str>) {
        w.u8(self.biome.0);
        for id in self.people {
            w.u32(id)
        }
        for n in self.stock {
            w.u8(n)
        }
        w.u8(self.food);
        w.u8(self.lenses);
        w.f32(self.growth);
        w.f32(self.restock);
        if let Some(name) = guest {
            w.u32(1);
            w.str("");
            w.u8((self.score(name) + 12) as u8);
        } else {
            w.u32(self.standing.len() as u32);
            for (name, rep) in &self.standing {
                w.str(name);
                w.u8((rep + 12) as u8);
            }
        }
        w.f32(self.favor_timer);
        w.f32(self.rest_until);
    }

    fn read(r: &mut R, seen: &mut HashSet<u32>, ver: u8) -> Result<Court, String> {
        let biome = world::Biome(r.u8()?);
        if biome.0 as usize >= world::biomes::BIOMES.len() {
            return Err("Unknown biome".into());
        }
        let mut people = [0; 7];
        for id in people.iter_mut() {
            *id = r.u32()?;
            if *id == u32::MAX || (*id != 0 && !seen.insert(*id)) {
                return Err("Invalid resident".into());
            }
        }
        let mut stock = [0; 6];
        for n in &mut stock {
            *n = r.u8()?;
            if *n > 4 {
                return Err("Invalid stock".into());
            }
        }
        let (food, lenses, growth, restock) = (r.u8()?, r.u8()?, r.f32()?, r.f32()?);
        if lenses > 3
            || !growth.is_finite()
            || !(0. ..=31.).contains(&growth)
            || !restock.is_finite()
            || !(0. ..=90.).contains(&restock)
        {
            return Err("Invalid court state".into());
        }
        let mut standing = HashMap::new();
        for _ in 0..r.count(3)? {
            let key = r.str()?;
            let rep = r.u8()?;
            if key.len() > 256 || rep > 24 || standing.insert(key, rep as i8 - 12).is_some() {
                return Err("Invalid standing".into());
            }
        }
        let favor_timer = if ver >= 2 {
            let f = r.f32()?;
            if !f.is_finite() || !(0. ..=super::raid::FAVOR_SECS + 1.0).contains(&f) {
                return Err("Invalid favor timer".into());
            }
            f
        } else {
            0.0
        };
        let rest_until = if ver >= 4 {
            let t = r.f32()?;
            if !t.is_finite() || t < 0.0 {
                return Err("Invalid rest time".into());
            }
            t
        } else {
            0.0
        };
        Ok(Court {
            biome,
            people,
            stock,
            food,
            lenses,
            growth,
            restock,
            standing,
            alarm_timer: 0.0,
            favor_timer,
            rest_until,
        })
    }
}

impl Courts {
    pub fn encode(&self, guest: Option<(&str, &player::Body, &World)>) -> Vec<u8> {
        let mut w = W::default();
        w.u8(5);
        let records: Vec<(u32, &Court)> = self
            .records
            .iter()
            .filter(|&(&t, _)| {
                guest.is_none_or(|(_, p, world)| world.spec().blocks_between(p.dir, world.grid.center(t)) <= 36.)
            })
            .map(|(&t, c)| (t, c))
            .collect();
        w.u32(records.len() as u32);
        for (t, c) in records {
            w.u32(t);
            c.write(&mut w, guest.map(|g| g.0));
        }
        if let Some(raid) = &self.raid {
            w.u8(1);
            w.u32(raid.court);
            w.u16(raid.floor.clamp(0, u16::MAX as i32) as u16);
            w.u8(raid.wave);
            w.u8(raid.total_waves);
            w.u8(raid.wave_total);
            w.u8(raid.remaining());
            w.f32(raid.prep);
            w.f32(raid.elapsed);
            w.u32(raid.alive.len() as u32);
            for &id in &raid.alive {
                w.u32(id);
            }
            // Guests get no names of the other defenders.
            let names: &[String] = if guest.is_none() { &raid.defenders } else { &[] };
            w.u32(names.len() as u32);
            for name in names {
                w.str(name);
            }
        } else {
            w.u8(0);
        }
        w.0
    }

    pub fn decode(&mut self, w: &World, data: &[u8]) -> Result<(), String> {
        let mut input = R::new(data);
        let ver = input.u8()?;
        if !(1..=5).contains(&ver) {
            return Err("Unknown court format".into());
        }
        let mut records = HashMap::new();
        let mut seen = HashSet::new();
        if ver == 1 {
            while !input.done() {
                let id = input.u32()?;
                if !w.grid.is_tile(id) || records.contains_key(&id) {
                    return Err("Invalid court site".into());
                }
                records.insert(id, Court::read(&mut input, &mut seen, ver)?);
            }
            self.records = records;
            self.raid = None;
            return Ok(());
        }
        for _ in 0..input.count(40)? {
            let id = input.u32()?;
            if !w.grid.is_tile(id) || records.contains_key(&id) {
                return Err("Invalid court site".into());
            }
            records.insert(id, Court::read(&mut input, &mut seen, ver)?);
        }
        let raid = match input.u8()? {
            0 => None,
            1 => {
                let court = input.u32()?;
                let floor = i32::from(input.u16()?);
                let wave = input.u8()?;
                let total_waves = input.u8()?;
                let wave_total = input.u8()?;
                let remaining = input.u8()?;
                if !w.grid.is_tile(court) || !(3..=5).contains(&total_waves) {
                    return Err("Invalid raid state".into());
                }
                let mut r = super::raid::Raid::start(court, floor, total_waves);
                r.wave = wave;
                r.wave_total = wave_total;
                r.guest_remaining = remaining;
                if ver >= 3 {
                    r.prep = input.f32()?;
                    if !r.prep.is_finite() || !(0. ..=super::raid::WAVE_PREP_SECS + 1.).contains(&r.prep) {
                        return Err("Invalid raid timer".into());
                    }
                    if ver >= 5 {
                        r.elapsed = input.f32()?;
                        if !r.elapsed.is_finite() || r.elapsed < 0.0 {
                            return Err("Invalid raid timer".into());
                        }
                    }
                    for _ in 0..input.count(4)? {
                        let id = input.u32()?;
                        if r.alive.len() >= 255 || r.alive.contains(&id) {
                            return Err("Invalid raider".into());
                        }
                        r.alive.push(id);
                    }
                    for _ in 0..input.count(2)? {
                        let name = input.str()?;
                        if name.len() > 256 || r.defenders.len() >= 64 || r.defenders.contains(&name) {
                            return Err("Invalid defender".into());
                        }
                        r.defenders.push(name);
                    }
                } else if wave > 0 {
                    // Older saves lack the raider list. Fight the saved wave
                    // again instead of counting it as won.
                    r.wave = wave - 1;
                }
                Some(r)
            }
            _ => return Err("Invalid raid flag".into()),
        };
        if !input.done() {
            return Err("Extra court bytes".into());
        }
        self.records = records;
        self.raid = raid;
        Ok(())
    }
}
impl Game {
    pub(super) fn save_courts(&mut self) {
        self.save_pedlar();
        self.realm.world.kept_sections.retain(|(n, _)| n != SECTION && n != KNOWN_SECTION);
        self.realm.world
            .kept_sections
            .push((SECTION.to_string(), self.realm.courts.encode(None)));
        if !self.known_courts.is_empty() {
            self.realm.world
                .kept_sections
                .push((KNOWN_SECTION.to_string(), encode_known_courts(&self.known_courts)));
        }
    }
    pub(super) fn load_courts(&mut self) {
        self.load_pedlar();
        if let Some((_, bytes)) = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION)
            && let Err(e) = self.realm.courts.decode(&self.realm.world, bytes)
        {
            eprintln!("Skipped damaged courts: {e}");
        }
        if let Some((_, bytes)) = self.realm.world.kept_sections.iter().find(|(n, _)| n == KNOWN_SECTION) {
            match decode_known_courts(&self.realm.world, bytes) {
                Ok(known) => self.known_courts = known,
                Err(e) => eprintln!("Skipped damaged known courts: {e}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roster_and_private_standing_survive_valid_sections_only() {
        let w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let mut c = Courts::default();
        let t = w.tiles().next().unwrap();
        let p = player::Body::new(&w, w.grid.center(t), 100., 0.3, 1.8);
        c.records.insert(
            t,
            Court {
                biome: world::biomes::MEADOW,
                people: [1, 2, 3, 4, 5, 6, 0],
                stock: [3; 6],
                food: 6,
                lenses: 2,
                growth: 10.,
                restock: 12.,
                standing: HashMap::from([("ada".into(), 5), ("bob".into(), -2)]),
                alarm_timer: 0.,
                favor_timer: 0.,
            rest_until: 0.,
            },
        );
        let bytes = c.encode(None);
        let mut restored = Courts::default();
        restored.decode(&w, &bytes).unwrap();
        assert_eq!(
            restored.encode(Some(("ada", &p, &w))),
            c.encode(Some(("ada", &p, &w)))
        );
        assert_eq!(restored.records[&t].score("bob"), -2);
        for i in 2..bytes.len() {
            assert!(restored.decode(&w, &bytes[..i]).is_err())
        }
        for i in [0, 5, 34, 41, 45, 49] {
            let mut bad = bytes.clone();
            bad[i..i + 4].fill(255);
            assert!(restored.decode(&w, &bad).is_err());
        }
        restored
            .decode(&w, &c.encode(Some(("ada", &p, &w))))
            .unwrap();
        assert_eq!(restored.records[&t].score(""), 5);
        assert_eq!(restored.records[&t].standing.len(), 1);
    }

    #[test]
    fn known_courts_discover_in_sight_save_and_reject_bad_input() {
        let w = World::generate(Grid::new(planet::SIZES[0].spec()), SEED, 4);
        let site = w.loaded_regions().find_map(|r| w.region(r)?.sites.first().copied()).unwrap();
        let centre = site.tile(&w.grid.lat, (0, 0));
        let mut g = Game::new(w, GameOpts { smoke: true });
        // Move far away first: court is not yet known.
        let far = -g.realm.world.grid.center(centre);
        g.player = Player::new(&g.realm.world, far, 60.0);
        g.known_courts.clear();
        g.update_known_courts();
        assert!(!g.known_courts.contains(&centre));
        // Move within sight range: court becomes known.
        g.player = Player::new(&g.realm.world, g.realm.world.grid.center(centre), site.floor as f32 + 1.01);
        g.update_known_courts();
        assert!(g.known_courts.contains(&centre));
        // Round-trip encode/decode and bad-input rejection.
        let bytes = encode_known_courts(&g.known_courts);
        assert_eq!(decode_known_courts(&g.realm.world, &bytes).unwrap(), g.known_courts);
        for cut in 0..bytes.len() {
            assert!(decode_known_courts(&g.realm.world, &bytes[..cut]).is_err(), "cut at {cut}");
        }
        let mut bad_ver = bytes.clone();
        bad_ver[0] = 9;
        assert!(decode_known_courts(&g.realm.world, &bad_ver).is_err());
        let mut bad_tile = vec![1, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
        assert!(decode_known_courts(&g.realm.world, &bad_tile).is_err());
        bad_tile.clear();
        bad_tile.extend_from_slice(&[1, 2, 0, 0, 0]);
        bad_tile.extend_from_slice(&centre.to_le_bytes());
        bad_tile.extend_from_slice(&centre.to_le_bytes());
        assert!(decode_known_courts(&g.realm.world, &bad_tile).is_err(), "duplicate court rejected");
    }
}
