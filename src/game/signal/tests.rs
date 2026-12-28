use super::parts::*;
use super::*;
use crate::game::drops::Drops;
use crate::game::storage::Storage;
use crate::planet::{Grid, PlanetSpec};
use crate::world::*;

/// The layer parts stand in, on the flat ground below it.
const K: i32 = 51;

/// `n` columns in a straight line from `start`.
pub(crate) fn line(w: &World, start: u32, n: usize) -> Vec<u32> {
    super::line(w, start, w.grid.neighbors(start)[0], n)
}

/// A column beside both `a` and `b` that is none of `not`.
fn beside(w: &World, a: u32, b: u32, not: &[u32]) -> u32 {
    let nb = w.grid.neighbors(b);
    *w.grid.neighbors(a).iter().find(|n| nb.contains(n) && !not.contains(n)).unwrap()
}

struct Rig {
    w: World,
    s: Signals,
    storage: Storage,
    drops: Drops,
    sun: Option<Vec3>,
}

impl Rig {
    fn new() -> Rig {
        let w = World::flat(Grid::new(PlanetSpec::default_size()), 50);
        Rig { w, s: Signals::default(), storage: Storage::default(), drops: Drops::default(), sun: None }
    }
    fn put(&mut self, t: u32, v: impl Into<Voxel>) {
        assert!(self.w.set_edit(t, K, v));
    }
    fn at(&self, t: u32) -> Voxel {
        self.w.voxel(t, K)
    }
    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            let mut a = Around { storage: &mut self.storage, drops: &mut self.drops, sun: self.sun };
            self.s.tick(&mut self.w, &mut a);
        }
    }
    fn line(&self, n: usize) -> Vec<u32> {
        line(&self.w, 100, n)
    }
    fn flip(&mut self, t: u32) {
        assert!(click(&mut self.w, (t, K)));
    }
    /// The ticks over `ticks` at which the cell at `t` turned into `b`.
    fn turns(&mut self, t: u32, b: Block, ticks: usize) -> Vec<u64> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            let was = self.at(t).block();
            self.run(1);
            if was != b && self.at(t).block() == b {
                out.push(self.s.now);
            }
        }
        out
    }
}

fn gaps(at: &[u64]) -> Vec<u64> {
    at.windows(2).map(|p| p[1] - p[0]).collect()
}

#[test]
fn wire_carries_a_signal_twelve_columns_losing_one_a_column() {
    let mut r = Rig::new();
    let l = r.line(15);
    r.put(l[0], Voxel::new(LEVER, 1));
    for &t in &l[1..] {
        r.put(t, WIRE);
    }
    r.run(3);
    for (i, &t) in l.iter().enumerate().skip(1) {
        let want = RANGE.saturating_sub(i as u8 - 1);
        assert_eq!(r.at(t), Voxel::new(if want > 0 { WIRE_LIT } else { WIRE }, want), "column {i}");
    }
    r.flip(l[0]);
    r.run(30);
    assert!(l[1..].iter().all(|&t| r.at(t) == WIRE.into()), "the line goes dark");
}

#[test]
fn wire_climbs_and_drops_one_layer_unless_a_block_is_over_it() {
    let mut r = Rig::new();
    let l = r.line(4);
    r.put(l[0], Voxel::new(LEVER, 1));
    r.put(l[1], WIRE);
    r.put(l[2], STONE);
    r.w.set_edit(l[2], K + 1, WIRE);
    r.put(l[3], WIRE);
    r.run(3);
    let strengths = |r: &Rig| [r.at(l[1]).state(), r.w.voxel(l[2], K + 1).state(), r.at(l[3]).state()];
    assert_eq!(strengths(&r), [12, 11, 10]);
    r.w.set_edit(l[1], K + 1, STONE);
    r.run(30);
    assert_eq!(strengths(&r), [12, 0, 0]);
}

#[test]
fn a_button_gives_a_short_pulse_and_a_plate_stays_on_while_stood_on() {
    let mut r = Rig::new();
    let l = r.line(4);
    r.put(l[0], BUTTON);
    r.put(l[1], SIGNAL_LAMP);
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]).block(), SIGNAL_LAMP_LIT);
    assert!(!click(&mut r.w, (l[0], K)), "a pressed button cannot be pressed again");
    r.run(BUTTON_TICKS as usize);
    assert_eq!((r.at(l[0]).state(), r.at(l[1]).block()), (0, SIGNAL_LAMP));
    r.put(l[3], PLATE);
    r.w.set_edit(l[2], K, SIGNAL_LAMP);
    r.s.standing = vec![(l[3], K)];
    r.run(PLATE_TICKS as usize * 3);
    assert_eq!(r.at(l[2]).block(), SIGNAL_LAMP_LIT, "still on while someone stands there");
    r.s.standing.clear();
    r.run(PLATE_TICKS as usize + 1);
    assert_eq!(r.at(l[2]).block(), SIGNAL_LAMP);
}

#[test]
fn a_light_sensor_is_on_by_day_and_a_click_makes_it_a_night_sensor() {
    let mut r = Rig::new();
    let l = r.line(2);
    let overhead = r.w.grid.center(l[0]);
    r.sun = Some(overhead);
    r.put(l[0], SENSOR);
    r.put(l[1], SIGNAL_LAMP);
    r.run(2);
    assert_eq!(r.at(l[1]).block(), SIGNAL_LAMP_LIT);
    r.sun = Some(-overhead);
    r.run(SENSOR_TICKS as usize + 1);
    assert_eq!(r.at(l[1]).block(), SIGNAL_LAMP);
    r.flip(l[0]);
    r.run(2);
    assert_eq!((r.at(l[0]).block(), r.at(l[1]).block()), (NIGHT_SENSOR, SIGNAL_LAMP_LIT));
}

#[test]
fn a_signal_torch_gives_the_opposite_of_its_input() {
    let mut r = Rig::new();
    let l = r.line(4);
    r.put(l[0], LEVER);
    r.put(l[1], WIRE);
    r.put(l[2], Voxel::new(SIGNAL_TORCH, side_to(&r.w, l[2], l[1]).unwrap()));
    r.put(l[3], SIGNAL_LAMP);
    r.run(3);
    assert_eq!(r.at(l[3]).block(), SIGNAL_LAMP_LIT, "off in, on out");
    r.flip(l[0]);
    r.run(3);
    assert_eq!((r.at(l[2]).block(), r.at(l[3]).block()), (SIGNAL_TORCH_OFF, SIGNAL_LAMP), "on in, off out");
}

/// A torch whose output comes back to it through wire and a repeater:
/// a clock. Returns the torch's column.
fn clock(r: &mut Rig) -> u32 {
    let a = 100;
    let l = line(&r.w, a, 3);
    let (rep, d) = (l[1], l[2]);
    let c = beside(&r.w, a, rep, &[]);
    let e = beside(&r.w, c, d, &[rep]);
    r.put(a, Voxel::new(SIGNAL_TORCH, side_to(&r.w, a, rep).unwrap()));
    r.put(rep, Voxel::new(REPEATER, side_to(&r.w, rep, a).unwrap()));
    for t in [c, e, d] {
        r.put(t, WIRE);
    }
    a
}

#[test]
fn a_torch_and_repeater_in_a_loop_tick_at_a_rate_the_repeater_sets() {
    let mut r = Rig::new();
    let torch = clock(&mut r);
    r.run(10);
    let lit = r.turns(torch, SIGNAL_TORCH, 60);
    assert!(lit.len() >= 8 && gaps(&lit).iter().all(|&g| g == 2 * (DELAYS[0] + TORCH_DELAY)), "{lit:?}");
    let rep = r.w.grid.neighbors(torch)[0];
    for _ in 0..3 {
        r.flip(rep);
    }
    r.run(30);
    let lit = r.turns(torch, SIGNAL_TORCH, 120);
    assert!(lit.len() >= 5 && gaps(&lit).iter().all(|&g| g == 2 * (DELAYS[3] + TORCH_DELAY)), "{lit:?}");
}

#[test]
fn a_running_clock_carries_on_after_saving_and_loading() {
    let mut r = Rig::new();
    let torch = clock(&mut r);
    r.run(23);
    let bytes = r.s.encode(&r.w);
    let queued = r.s.queued();
    r.s = Signals::decode(&bytes, &r.w).unwrap();
    assert_eq!(r.s.queued(), queued);
    let lit = r.turns(torch, SIGNAL_TORCH, 60);
    assert!(lit.len() >= 8 && gaps(&lit).iter().all(|&g| g == 6), "{lit:?}");
    // without the saved jobs the clock would stop
    r.s = Signals::default();
    assert!(r.turns(torch, SIGNAL_TORCH, 60).len() <= 1);
}

#[test]
fn damaged_signal_files_are_refused() {
    let mut r = Rig::new();
    clock(&mut r);
    r.run(5);
    r.s.look(r.w.cell_index(100, K), 5);
    let good = r.s.encode(&r.w);
    assert!(Signals::decode(&good, &r.w).is_ok());
    // magic, tick (8..16), job count (16..20), then the first job: tile
    // (20..24), layer, kind (26), voxel, ticks left (29..33)
    let spoil = |at: usize, bytes: &[u8]| {
        let mut b = good.clone();
        b[at..at + bytes.len()].copy_from_slice(bytes);
        b
    };
    let bad = [
        good[..good.len() - 1].to_vec(),
        [good.clone(), vec![0]].concat(),
        spoil(0, b"HEXZ0001"),
        spoil(16, &u32::MAX.to_le_bytes()),
        spoil(20, &u32::MAX.to_le_bytes()),
        spoil(26, &[9]),
        spoil(29, &u32::MAX.to_le_bytes()),
    ];
    for b in &bad {
        assert!(Signals::decode(b, &r.w).is_err());
    }
    let dir = std::env::temp_dir().join(format!("hexorb_signals_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("signals.bin"), &bad[0]).unwrap();
    assert!(Signals::read_file(&dir.join("signals.bin"), &r.w).is_idle());
    assert!(Signals::read_file(&dir.join("none.bin"), &r.w).is_idle());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_lever_opens_a_door_six_columns_away_and_closes_it_again() {
    let mut r = Rig::new();
    let l = r.line(8);
    r.put(l[0], LEVER);
    for &t in &l[1..7] {
        r.put(t, WIRE);
    }
    r.put(l[7], GATE);
    r.flip(l[0]);
    r.run(3);
    assert_eq!(r.at(l[7]), Voxel::new(GATE, 1));
    r.flip(l[0]);
    r.run(30);
    assert_eq!(r.at(l[7]), Voxel::new(GATE, 0));
}

/// A pusher or puller at the start of a line of `n` stones, with a lever
/// beside it. Returns the line.
fn press(r: &mut Rig, b: Block, n: usize) -> Vec<u32> {
    let l = r.line(n + 3);
    r.put(l[0], Voxel::new(b, side_to(&r.w, l[0], l[1]).unwrap()));
    for &t in &l[1..=n] {
        r.put(t, STONE);
    }
    let lever = *r.w.grid.neighbors(l[0]).iter().find(|&&t| !l.contains(&t) && !r.w.grid.neighbors(l[1]).contains(&t)).unwrap();
    r.put(lever, LEVER);
    r.flip(lever);
    r.run(2);
    let mut l = l;
    l.push(lever);
    l
}

#[test]
fn a_pusher_moves_a_row_and_refuses_one_past_its_limit() {
    let mut r = Rig::new();
    let l = press(&mut r, PUSHER, PUSH_LIMIT);
    assert_eq!(r.at(l[1]).block(), PUSH_ARM);
    assert!(l[2..=PUSH_LIMIT + 1].iter().all(|&t| r.at(t) == STONE.into()));
    let lever = *l.last().unwrap();
    r.flip(lever);
    r.run(2);
    assert_eq!(r.at(l[1]), AIR.into(), "the arm goes back, the row stays");
    assert!(l[2..=PUSH_LIMIT + 1].iter().all(|&t| r.at(t) == STONE.into()));
    let mut r = Rig::new();
    let l = press(&mut r, PUSHER, PUSH_LIMIT + 1);
    assert!(l[1..=PUSH_LIMIT + 1].iter().all(|&t| r.at(t) == STONE.into()), "too many to move");
    assert_eq!(r.at(l[PUSH_LIMIT + 2]), AIR.into());
}

/// A pusher or puller `b` at the start of a line, with honey in front
/// of it and `stack` on the honey, then the lever beside it pulled.
/// Returns the line and the lever.
fn press_honey(r: &mut Rig, b: Block, stack: &[Block]) -> (Vec<u32>, u32) {
    let l = r.line(4);
    r.put(l[0], Voxel::new(b, side_to(&r.w, l[0], l[1]).unwrap()));
    r.put(l[1], HONEY_BLOCK);
    for (i, &s) in stack.iter().enumerate() {
        assert!(r.w.set_edit(l[1], K + 1 + i as i32, s));
    }
    let lever = *r.w.grid.neighbors(l[0]).iter().find(|&&t| !l.contains(&t) && !r.w.grid.neighbors(l[1]).contains(&t)).unwrap();
    r.put(lever, LEVER);
    r.flip(lever);
    r.run(2);
    (l, lever)
}

fn column(r: &Rig, t: u32) -> [Block; 4] {
    [0, 1, 2, 3].map(|i| r.w.get(t, K + i))
}

#[test]
fn a_honey_block_carries_the_stack_on_it() {
    let mut r = Rig::new();
    let (l, _) = press_honey(&mut r, PUSHER, &[HONEY_BLOCK, PLANKS, GLASS]);
    assert_eq!(column(&r, l[2]), [HONEY_BLOCK, HONEY_BLOCK, PLANKS, AIR], "the stack goes up through honey and stops after the planks");
    assert_eq!(column(&r, l[1]), [PUSH_ARM, AIR, AIR, GLASS]);
    let mut r = Rig::new();
    let l = r.line(4);
    assert!(r.w.set_edit(l[2], K + 1, GLASS));
    let (l, _) = press_honey(&mut r, PUSHER, &[STONE]);
    assert_eq!(column(&r, l[1])[..2], [HONEY_BLOCK, STONE], "no room for the stack, so nothing moves");
    let mut r = Rig::new();
    let (l, lever) = press_honey(&mut r, PULLER, &[STONE]);
    assert_eq!(column(&r, l[2])[..2], [HONEY_BLOCK, STONE]);
    r.flip(lever);
    r.run(2);
    assert_eq!(column(&r, l[1])[..2], [HONEY_BLOCK, STONE], "a puller brings the stack back too");
    assert_eq!(column(&r, l[2])[..2], [AIR, AIR]);
}

#[test]
fn a_puller_brings_the_first_block_back() {
    let mut r = Rig::new();
    let l = press(&mut r, PULLER, 2);
    assert_eq!([r.at(l[1]).block(), r.at(l[2]).block(), r.at(l[3]).block()], [PUSH_ARM, STONE, STONE]);
    let lever = *l.last().unwrap();
    r.flip(lever);
    r.run(2);
    assert_eq!([r.at(l[1]).block(), r.at(l[2]).block(), r.at(l[3]).block()], [STONE, AIR, STONE]);
}

#[test]
fn a_dropper_throws_one_item_a_pulse_and_a_chime_rings_once_a_pulse() {
    let mut r = Rig::new();
    let l = r.line(3);
    r.put(l[0], Voxel::new(DROPPER, side_to(&r.w, l[0], l[1]).unwrap()));
    r.storage.ensure((l[0], K), 9).slots[0] = crate::craft::Stack::new(crate::craft::LOG, 2);
    r.put(l[2], LEVER);
    r.put(l[1], WIRE);
    for _ in 0..3 {
        r.flip(l[2]);
        r.run(2);
        r.flip(l[2]);
        r.run(2);
    }
    assert_eq!(r.drops.list.len(), 2);
    assert!(r.storage.boxes.is_empty());
    let mut r = Rig::new();
    let l = r.line(2);
    r.put(l[0], LEVER);
    r.put(l[1], Voxel::new(CHIME, 3));
    r.flip(l[0]);
    r.run(1);
    assert_eq!(r.s.rang, vec![(r.w.cell_index(l[1], K), 3)]);
    r.run(5);
    assert!(r.s.rang.is_empty(), "it rings once while held on");
}

#[test]
fn a_dropper_puts_plant_matter_into_a_bin_and_keeps_the_rest() {
    use crate::defs::blocks::{bin_matter, COMPOST_BIN};
    let mut r = Rig::new();
    let l = r.line(3);
    r.put(l[0], COMPOST_BIN);
    r.put(l[1], Voxel::new(DROPPER, side_to(&r.w, l[1], l[0]).unwrap()));
    let slots = &mut r.storage.ensure((l[1], K), 9).slots;
    slots[0] = crate::craft::Stack::new(crate::craft::LEAVES, 1);
    slots[1] = crate::craft::Stack::new(crate::craft::STONE, 1);
    r.put(l[2], LEVER);
    for _ in 0..2 {
        r.flip(l[2]);
        r.run(2);
        r.flip(l[2]);
        r.run(2);
    }
    assert_eq!(r.at(l[0]).state(), bin_matter(crate::craft::LEAVES).unwrap(), "the leaf went in");
    assert!(r.drops.list.is_empty(), "the stone is not thrown at the bin");
    assert_eq!(r.storage.slots_at((l[1], K), 9)[1].map(|s| s.item), Some(crate::craft::STONE));
}

#[test]
fn a_dropper_under_a_ready_bin_takes_the_compost_out() {
    use crate::defs::blocks::{BIN_GIVES, BIN_READY, COMPOST_BIN};
    let mut r = Rig::new();
    let l = r.line(2);
    r.put(l[0], Voxel::new(DROPPER, DOWN));
    assert!(r.w.set_edit(l[0], K + 1, Voxel::new(COMPOST_BIN, BIN_READY)));
    r.put(l[1], LEVER);
    r.flip(l[1]);
    r.run(2);
    assert_eq!(r.w.voxel(l[0], K + 1), Voxel::new(COMPOST_BIN, 0), "the bin is empty");
    let held = r.storage.slots_at((l[0], K), 9)[0].unwrap();
    assert_eq!((held.item, held.count), (crate::craft::COMPOST, BIN_GIVES));
}

#[test]
fn a_tick_runs_at_most_its_share_of_jobs_and_the_rest_wait() {
    let mut r = Rig::new();
    let cells: Vec<Cell> = r.w.tiles().take(TICK_WORK * 3).map(|t| r.w.cell_index(t, K)).collect();
    for &c in &cells {
        r.s.look(c, 0);
    }
    r.run(1);
    assert_eq!((r.s.work, r.s.queued()), (TICK_WORK, TICK_WORK * 2));
    r.run(2);
    assert_eq!(r.s.queued(), 0);
}

#[test]
fn a_clock_waits_while_its_region_is_away_and_runs_when_it_is_back() {
    let mut r = Rig::new();
    let torch = clock(&mut r);
    r.run(10);
    let region = Grid::region_of(torch);
    r.w.unload_region(region);
    r.run(100);
    assert!(r.s.queued() > 0 && r.s.work == 0, "the jobs wait");
    let geo = std::sync::Arc::new(crate::planet::RegionGeo::build(&r.w.grid.lat, region));
    r.w.install_region(region, Region::blank(r.w.spec().layers as usize), geo);
    let lit = r.turns(torch, SIGNAL_TORCH, 60);
    assert!(lit.len() >= 8 && gaps(&lit).iter().all(|&g| g == 6), "{lit:?}");
}

#[test]
fn tune_box_cycles_on_click_toggles_on_signal_and_reports_to_nearby_player() {
    let mut r = Rig::new();
    let l = r.line(3);
    r.put(l[0], LEVER);
    r.put(l[1], TUNE_BOX);
    // Clicking cycles Off -> piece 0..4 -> Off.
    for piece in 0..crate::sound::music::BOX_PIECE_COUNT {
        assert!(click(&mut r.w, (l[1], K)));
        assert_eq!(r.at(l[1]), Voxel::new(TUNE_BOX, piece | 8));
        assert_eq!(r.w.music_boxes.get(&(l[1], K)), Some(&(piece | 8)));
    }
    assert!(click(&mut r.w, (l[1], K)));
    assert_eq!(r.at(l[1]), Voxel::new(TUNE_BOX, 0));
    assert!(!r.w.music_boxes.contains_key(&(l[1], K)));
    // Signal rising edge turns it on, next rising edge turns it off.
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]), Voxel::new(TUNE_BOX, 8));
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]), Voxel::new(TUNE_BOX, 8), "falling edge keeps it playing");
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]), Voxel::new(TUNE_BOX, 0), "second rising edge stops it");
    // Bad voxel states are rejected.
    assert!(Voxel::new(TUNE_BOX, 7).known().is_none());
    assert!(Voxel::new(TUNE_BOX, 16).known().is_none());
    assert!(Voxel::new(TUNE_BOX, 8 + 4).known().is_some());
}

#[test]
fn signals_switch_rail_junctions_power_booster_rails_and_pulse_detectors() {
    let mut r = Rig::new();
    let l = r.line(5);
    // 1. Powered rail lights up when lever flips on, preserving its shape, and turns off when flipped off.
    r.put(l[0], LEVER);
    let shape = world::rail::flat_shape(0, 3);
    r.put(l[1], Voxel::new(POWERED_RAIL, shape));
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]), Voxel::new(POWERED_RAIL_LIT, shape));
    r.flip(l[0]);
    r.run(2);
    assert_eq!(r.at(l[1]), Voxel::new(POWERED_RAIL, shape));

    // 2. Junction track rail toggles its SWITCHED bit when powered by a lever.
    let c = l[3];
    let nb = r.w.grid.neighbors(c);
    r.put(nb[0], Voxel::new(TRACK_RAIL, 0));
    r.put(nb[1], Voxel::new(TRACK_RAIL, 0));
    r.put(nb[3], Voxel::new(TRACK_RAIL, 0));
    let j_shape = world::rail::place_state(&r.w, c, K, r.w.grid.center(c));
    r.put(c, Voxel::new(TRACK_RAIL, j_shape));
    r.put(nb[4], LEVER);
    r.flip(nb[4]);
    r.run(2);
    assert_ne!(r.at(c).state() & world::rail::SWITCHED, 0, "powered junction must switch");
    r.flip(nb[4]);
    r.run(2);
    assert_eq!(r.at(c).state() & world::rail::SWITCHED, 0, "unpowered junction must return");

    // 3. Detector rail triggered by a cart pulses adjacent wire and resets cleanly.
    let mut r2 = Rig::new();
    let d = r2.line(3);
    r2.put(d[0], Voxel::new(DETECTOR_RAIL, shape));
    r2.put(d[1], WIRE);
    r2.s.trigger_detector(&mut r2.w, (d[0], K));
    r2.run(2);
    assert_eq!(r2.at(d[0]), Voxel::new(DETECTOR_RAIL_LIT, shape));
    assert_eq!(r2.at(d[1]).block(), WIRE_LIT);
    r2.run(20);
    assert_eq!(r2.at(d[0]), Voxel::new(DETECTOR_RAIL, shape));
    assert_eq!(r2.at(d[1]).block(), WIRE);
}

#[test]
fn each_tune_box_piece_has_its_own_colour() {
    use crate::defs::blocks::TUNE_LIGHTS;
    assert_eq!(TUNE_LIGHTS.len(), crate::sound::music::BOX_PIECE_COUNT as usize);
    for (i, a) in TUNE_LIGHTS.iter().enumerate() {
        assert!(a.def().look.glow, "{} does not glow", a.name());
        for b in &TUNE_LIGHTS[i + 1..] {
            let (x, y) = (a.def().colour, b.def().colour);
            let gap: f32 = (0..3).map(|c| (x[c] - y[c]).abs()).sum();
            assert!(gap > 0.35, "{} and {} look alike", a.name(), b.name());
        }
    }
}
