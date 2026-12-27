//! `signals.bin`: the jobs still due and the responders that were
//! powered, so a running clock carries on after a reload.
use super::*;
use crate::net::{R, W};
use crate::planet::Grid;
use std::path::Path;

const MAGIC: &[u8; 8] = b"HEXG0001";
/// Bytes of one saved job and one powered cell.
const JOB_SIZE: usize = 13;
const CELL_SIZE: usize = 6;
/// Longest wait a saved job may have, in ticks.
const MOST_LEFT: u32 = 1 << 16;

impl Signals {
    pub fn is_idle(&self) -> bool {
        self.queued() == 0 && self.powered.is_empty()
    }

    pub fn encode(&self, w: &World) -> Vec<u8> {
        let mut jobs: Vec<(Cell, Job, u64)> = self.queue.iter().map(|(&(due, _), &(c, j))| (c, j, due.saturating_sub(self.now))).collect();
        jobs.extend(self.parked.values().flatten().copied());
        let mut out = W(MAGIC.to_vec());
        out.u64(self.now);
        out.u32(jobs.len() as u32);
        for (c, job, left) in jobs {
            let (t, k) = w.cell_of(c);
            out.u32(t);
            out.u16(k as u16);
            let (kind, v) = match job {
                Job::Look => (0, 0),
                Job::Set(v) => (1, v.0),
            };
            out.u8(kind);
            out.u16(v);
            out.u32(left.min(MOST_LEFT as u64) as u32);
        }
        let mut powered: Vec<Cell> = self.powered.iter().copied().collect();
        powered.sort_unstable();
        out.u32(powered.len() as u32);
        for c in powered {
            let (t, k) = w.cell_of(c);
            out.u32(t);
            out.u16(k as u16);
        }
        out.0
    }

    pub fn decode(data: &[u8], w: &World) -> Result<Signals, String> {
        let (magic, body) = data.split_at_checked(MAGIC.len()).ok_or("Signal file too short")?;
        if magic != MAGIC {
            return Err("Unknown signal format".into());
        }
        let mut r = R::new(body);
        let mut s = Signals { now: r.u64()?, ..Signals::default() };
        let cell = |r: &mut R, grid: &Grid| -> Result<Cell, String> {
            let (t, k) = (r.u32()?, r.u16()? as i32);
            if !grid.is_tile(t) || !(0..grid.spec.layers).contains(&k) {
                return Err("Signal cell off the world".into());
            }
            Ok(w.cell_index(t, k))
        };
        for _ in 0..r.count(JOB_SIZE)? {
            let c = cell(&mut r, &w.grid)?;
            let (kind, v, left) = (r.u8()?, r.u16()?, r.u32()?);
            let job = match kind {
                0 => Job::Look,
                1 => Job::Set(Voxel(v).known().ok_or("Unknown block in a signal job")?),
                _ => return Err("Unknown signal job".into()),
            };
            if left > MOST_LEFT {
                return Err("Signal job too far off".into());
            }
            s.add(c, job, s.now + left as u64);
        }
        for _ in 0..r.count(CELL_SIZE)? {
            let c = cell(&mut r, &w.grid)?;
            s.powered.insert(c);
        }
        if !r.done() {
            return Err("Extra signal bytes".into());
        }
        Ok(s)
    }

    pub fn write_file(&self, path: &Path, w: &World) -> std::io::Result<()> {
        if self.is_idle() {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        world::write_atomic(path, &self.encode(w))
    }

    /// The signals saved at `path`; none if there is no file, and none
    /// with a note if it is damaged.
    pub fn read_file(path: &Path, w: &World) -> Signals {
        let Ok(bytes) = std::fs::read(path) else { return Signals::default() };
        Signals::decode(&bytes, w).unwrap_or_else(|e| {
            eprintln!("Skipped damaged signal file {}: {e}", path.display());
            Signals::default()
        })
    }
}
