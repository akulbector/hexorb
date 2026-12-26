//! Entity bodies already include age, pose and job. The roster slots refer
//! back to those ids and to immutable houses on the six generated spokes.
use super::*;
use crate::net::{R, W};
use court::{Court, Courts};
const SECTION: &str = "courts";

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
    }

    fn read(r: &mut R, seen: &mut HashSet<u32>) -> Result<Court, String> {
        let biome = world::Biome(r.u8()?);
        if biome.0 as usize >= world::biomes::BIOMES.len() {
            return Err("Unknown biome".into());
        }
        let mut people = [0; 7];
        for (slot, id) in people.iter_mut().enumerate() {
            *id = r.u32()?;
            if (*id == 0 && slot != 6) || *id == u32::MAX || (*id != 0 && !seen.insert(*id)) {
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
        Ok(Court {
            biome,
            people,
            stock,
            food,
            lenses,
            growth,
            restock,
            standing,
        })
    }
}

impl Courts {
    pub fn encode(&self, guest: Option<(&str, &player::Body, &World)>) -> Vec<u8> {
        let mut w = W::default();
        w.u8(1);
        for (&t, c) in &self.records {
            if let Some((_, p, world)) = guest
                && world.spec().blocks_between(p.dir, world.grid.center(t)) > 36.
            {
                continue;
            }
            w.u32(t);
            c.write(&mut w, guest.map(|g| g.0));
        }
        w.0
    }

    pub fn decode(&mut self, w: &World, data: &[u8]) -> Result<(), String> {
        let mut input = R::new(data);
        if input.u8()? != 1 {
            return Err("Unknown court format".into());
        }
        let mut records = HashMap::new();
        let mut seen = HashSet::new();
        while !input.done() {
            let id = input.u32()?;
            if !w.grid.is_tile(id) || records.contains_key(&id) {
                return Err("Invalid court site".into());
            }
            records.insert(id, Court::read(&mut input, &mut seen)?);
        }
        self.records = records;
        Ok(())
    }
}
impl Game {
    pub(super) fn save_courts(&mut self) {
        self.realm.world.kept_sections.retain(|(n, _)| n != SECTION);
        self.realm.world
            .kept_sections
            .push((SECTION.to_string(), self.realm.courts.encode(None)));
    }
    pub(super) fn load_courts(&mut self) {
        if let Some((_, bytes)) = self.realm.world.kept_sections.iter().find(|(n, _)| n == SECTION)
            && let Err(e) = self.realm.courts.decode(&self.realm.world, bytes)
        {
            eprintln!("Skipped damaged courts: {e}");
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
}
