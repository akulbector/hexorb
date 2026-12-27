use super::*;
use crate::net::{R, W};
use std::path::Path;

pub fn valid_sign(s: &str) -> bool {
    s.split('\n').count() <= 4 && s.split('\n').all(|l| l.len() <= 12 && l.bytes().all(|c| (32..127).contains(&c)))
}

impl World {
    pub fn set_sign(&mut self, cell: Cell, line: String) {
        if !self.is_cell(cell) || self.voxel_at(cell).block() != SIGN || !valid_sign(&line) { return; }
        if line.is_empty() { self.signs.remove(&cell); } else { self.signs.insert(cell, line); }
        self.changed.push(self.cell_of(cell));
        if let Some(d) = &mut self.net_dirty { d.push(cell); }
    }

    fn sign_bytes(&self) -> Vec<u8> {
        let mut w = W(b"HXS1".to_vec());
        w.u32(self.signs.len() as u32);
        for (&cell, line) in &self.signs { w.u64(cell); w.str(line); }
        w.0
    }

    fn parse_signs(&self, bytes: &[u8]) -> Result<BTreeMap<Cell,String>,String> {
        let mut r = R::new(bytes.strip_prefix(b"HXS1").ok_or("Invalid signs")?);
        let mut signs = BTreeMap::new();
        for _ in 0..r.count(10)? {
            let cell = r.u64()?;
            let line = r.str()?;
            if !self.is_cell(cell) || !valid_sign(&line) { return Err("Invalid sign".into()); }
            if self.edits.get(&cell).is_some_and(|v| v.block() == SIGN) { signs.insert(cell, line); }
        }
        if !r.done() { return Err("Extra sign data".into()); }
        Ok(signs)
    }

    pub fn save_signs(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::write(dir.join("signs.tmp"), self.sign_bytes())?;
        std::fs::rename(dir.join("signs.tmp"), dir.join("signs.bin"))
    }

    pub fn load_signs(&mut self, dir: &Path) {
        if let Ok(data) = std::fs::read(dir.join("signs.bin")) && let Ok(signs) = self.parse_signs(&data) {
            self.signs = signs;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Msg;
    #[test]
    fn signs_survive_disk_and_wire_and_leave_with_the_post() {
        let mut w = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 50);
        let t = w.grid.locate(glam::Vec3::Y);
        let k = 51;
        let c = w.cell_index(t,k);
        w.set_edit(t,k,Voxel::new(SIGN,7));
        let text = "West\nPier\n5\nkm";
        w.set_sign(c,text.into());
        let data = w.sign_bytes();
        assert_eq!(w.parse_signs(&data).unwrap().get(&c).unwrap(), text);
        assert!(w.parse_signs(&data[..data.len()-1]).is_err());
        assert!(matches!(Msg::decode(&Msg::Sign(c,text.into()).encode()[4..]), Ok(Msg::Sign(i,l)) if i==c && l==text));
        for bad in ["1234567890123","a\nb\nc\nd\ne","a\tb"] {
            assert!(Msg::decode(&Msg::Sign(c,bad.into()).encode()[4..]).is_err());
        }
        w.set_edit(t,k,AIR);
        assert!(w.signs.is_empty());
    }
}
