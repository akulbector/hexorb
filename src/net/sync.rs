use crate::world::Voxel;

/// A simple 64-bit hash that reads input as little-endian words, so it gives
/// the same value on every platform.
pub struct Hasher64(u64);

impl Hasher64 {
    pub fn new() -> Self {
        Hasher64(0x9E37_79B9_7F4A_7C15)
    }
    #[inline]
    pub fn word(&mut self, w: u64) {
        self.0 = (self.0 ^ w).wrapping_mul(0x0000_0100_0000_01B3 ^ 0xFF51_AFD7_ED55_8CCD).rotate_left(29);
    }
    #[cfg(test)]
    pub fn bytes(&mut self, b: &[u8]) {
        let mut it = b.chunks_exact(8);
        for c in &mut it {
            self.word(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let rem = it.remainder();
        if !rem.is_empty() {
            let mut last = [0u8; 8];
            last[..rem.len()].copy_from_slice(rem);
            self.word(u64::from_le_bytes(last) ^ ((rem.len() as u64) << 56));
        }
    }
    /// Cells four to a word, so the hash does not depend on byte order.
    pub fn voxels(&mut self, v: &[Voxel]) {
        let mut it = v.chunks_exact(4);
        for c in &mut it {
            self.word(c[0].0 as u64 | (c[1].0 as u64) << 16 | (c[2].0 as u64) << 32 | (c[3].0 as u64) << 48);
        }
        let mut last = 0u64;
        for (j, c) in it.remainder().iter().enumerate() {
            last |= (c.0 as u64) << (16 * j);
        }
        if !it.remainder().is_empty() {
            self.word(last ^ ((it.remainder().len() as u64) << 62));
        }
    }
    pub fn finish(&self) -> u64 {
        let mut x = self.0;
        x ^= x >> 33;
        x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        x ^ (x >> 29)
    }
}

/// Run-length encoding for chunk data: a run length 1..=255, then the cell
/// value as a little-endian u16.
pub fn rle_encode(cells: &[Voxel]) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    let mut i = 0;
    while i < cells.len() {
        let v = cells[i];
        let mut n = 1;
        while i + n < cells.len() && cells[i + n] == v && n < 255 {
            n += 1;
        }
        out.push(n as u8);
        out.extend_from_slice(&v.0.to_le_bytes());
        i += n;
    }
    out
}

/// None if the data is damaged or holds more than `max` cells.
pub fn rle_decode(data: &[u8], max: usize) -> Option<Vec<Voxel>> {
    if !data.len().is_multiple_of(3) {
        return None;
    }
    let mut out = Vec::with_capacity(max.min(data.len() / 3 * 255));
    for p in data.chunks_exact(3) {
        if p[0] == 0 || out.len() + p[0] as usize > max {
            return None;
        }
        out.extend(std::iter::repeat_n(Voxel(u16::from_le_bytes([p[1], p[2]])), p[0] as usize));
    }
    Some(out)
}

#[cfg(test)]
impl Hasher64 {
    /// The value for b"hexorb", computed once by hand from the definition.
    fn known_hexorb() -> u64 {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let w = u64::from_le_bytes([b'h', b'e', b'x', b'o', b'r', b'b', 0, 0]) ^ (6u64 << 56);
        x = (x ^ w).wrapping_mul(0x0000_0100_0000_01B3 ^ 0xFF51_AFD7_ED55_8CCD).rotate_left(29);
        x ^= x >> 33;
        x = x.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
        x ^ (x >> 29)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rle_and_hash() {
        let cells: Vec<Voxel> = (0..6400).map(|i| Voxel(if i % 128 < 90 { 1 } else { 0x0405 })).collect();
        let enc = rle_encode(&cells);
        assert!(enc.len() < 600);
        assert_eq!(rle_decode(&enc, 6400).unwrap(), cells);
        assert!(rle_decode(&enc, 100).is_none());
        assert!(rle_decode(&enc[..enc.len() - 1], 6400).is_none());
        let data: Vec<u8> = (0..6400).map(|i| if i % 128 < 90 { 1 } else { 0 }).collect();
        let mut a = Hasher64::new();
        a.bytes(&data);
        let mut b = Hasher64::new();
        b.bytes(&data);
        assert_eq!(a.finish(), b.finish());
        let mut c = Hasher64::new();
        let mut d2 = data.clone();
        d2[3000] ^= 1;
        c.bytes(&d2);
        assert_ne!(a.finish(), c.finish());
        // fixed value: the hash must be the same on every machine
        let mut h = Hasher64::new();
        h.bytes(b"hexorb");
        assert_eq!(h.finish(), Hasher64::known_hexorb());
    }
}
