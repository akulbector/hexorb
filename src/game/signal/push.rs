//! Pushers and pullers: a row of up to `PUSH_LIMIT` blocks moves one cell
//! and an arm fills the gap; when the power stops the arm goes, and a
//! puller brings the first block back. Blocks stacked on a honey block
//! move with it.
use super::parts::{ahead, opposite, side_to, side_tile, DOWN, OUT, UP};
use super::*;
use crate::defs::blocks::Signal;

/// The cell after `cur` on the straight line from `prev` through it.
fn next_on_line(w: &World, prev: (u32, i32), cur: (u32, i32)) -> Option<(u32, i32)> {
    if prev.0 == cur.0 {
        return Some((cur.0, cur.1 + (cur.1 - prev.1)));
    }
    let back = side_to(w, cur.0, prev.0)?;
    side_tile(w, cur.0, opposite(w, cur.0, back)?).map(|u| (u, cur.1))
}

fn inside(w: &World, (t, k): (u32, i32)) -> bool {
    w.is_loaded(t) && (1..w.spec().layers - 1).contains(&k)
}

/// True if a pusher may move the block in cell `c`: solid, breakable, not
/// a container and not part of another pusher.
fn movable(w: &World, (t, k): (u32, i32)) -> bool {
    let v = w.voxel(t, k);
    let d = v.block().def();
    let busy = match d.signal {
        Some(Signal::Arm) => true,
        Some(Signal::Pusher { .. }) => v.state() & OUT != 0,
        _ => false,
    };
    d.solid && d.breakable() && d.storage == 0 && !busy
}

/// A block moving from one cell to another.
type Move = ((u32, i32), (u32, i32));

/// Add to `moves` the blocks stacked on each honey block that moves
/// sideways, so they go along. A stack goes up through solid blocks that
/// can move and stops after the first one that is not honey. False if a
/// stacked block has nowhere to go or the moves pass `PUSH_LIMIT`.
fn carry(w: &World, moves: &mut Vec<Move>) -> bool {
    let base = moves.len();
    for i in 0..base {
        let ((t, k), (to, k2)) = moves[i];
        if k != k2 || w.get(t, k) != world::HONEY_BLOCK {
            continue;
        }
        let mut up = k + 1;
        while inside(w, (t, up)) && w.get(t, up).is_solid() && movable(w, (t, up)) {
            moves.push(((t, up), (to, up)));
            if w.get(t, up) != world::HONEY_BLOCK {
                break;
            }
            up += 1;
        }
    }
    let room = |&(_, to): &Move| inside(w, to) && (!w.get(to.0, to.1).is_solid() || moves.iter().any(|&(from, _)| from == to));
    moves.len() <= PUSH_LIMIT && moves[base..].iter().all(room)
}

/// Make every move at once. A cell that is left and not filled becomes air.
fn shift(w: &mut World, moves: &[Move]) {
    let blocks: Vec<Voxel> = moves.iter().map(|&(from, _)| w.voxel(from.0, from.1)).collect();
    for &(from, _) in moves {
        if !moves.iter().any(|&(_, to)| to == from) {
            w.set_edit(from.0, from.1, world::AIR);
        }
    }
    for (&(_, to), &v) in moves.iter().zip(&blocks) {
        w.set_edit(to.0, to.1, v);
    }
}

/// The state of an arm in cell `arm` that points back to the pusher at `p`.
fn arm_state(w: &World, arm: (u32, i32), p: (u32, i32)) -> u8 {
    if arm.0 == p.0 {
        if p.1 < arm.1 { DOWN } else { UP }
    } else {
        side_to(w, arm.0, p.0).unwrap_or(0)
    }
}

/// Push the row in front of the pusher at `p` facing `facing` one cell on.
/// False, with nothing moved, if the row is longer than `PUSH_LIMIT`, holds
/// a block that cannot move, or runs into a region that is not loaded.
pub(super) fn push(w: &mut World, p: (u32, i32), facing: u8) -> bool {
    let Some(front) = ahead(w, p, facing) else { return false };
    let mut row = [(0u32, 0i32); PUSH_LIMIT];
    let mut n = 0;
    let (mut prev, mut cur) = (p, front);
    loop {
        if !inside(w, cur) {
            return false;
        }
        if !w.get(cur.0, cur.1).is_solid() {
            break;
        }
        if n == PUSH_LIMIT || !movable(w, cur) {
            return false;
        }
        row[n] = cur;
        n += 1;
        let Some(next) = next_on_line(w, prev, cur) else { return false };
        (prev, cur) = (cur, next);
    }
    let mut moves: Vec<Move> = row[..n].iter().zip(row[1..n].iter().chain([&cur])).map(|(&a, &b)| (a, b)).collect();
    if !carry(w, &mut moves) {
        return false;
    }
    shift(w, &moves);
    w.set_edit(front.0, front.1, Voxel::new(world::PUSH_ARM, arm_state(w, front, p)));
    let v = w.voxel(p.0, p.1);
    w.set_edit(p.0, p.1, Voxel::new(v.block(), v.state() | OUT));
    true
}

/// Take back the arm of the pusher at `p`; a puller brings the block
/// beyond the arm with it.
pub(super) fn retract(w: &mut World, p: (u32, i32), facing: u8, pull: bool) {
    if let Some(front) = ahead(w, p, facing).filter(|&(t, k)| w.get(t, k) == world::PUSH_ARM) {
        let far = next_on_line(w, p, front).filter(|&c| pull && inside(w, c) && movable(w, c));
        match far {
            Some(far) => {
                let mut moves = vec![(far, front)];
                if !carry(w, &mut moves) {
                    moves.truncate(1);
                }
                shift(w, &moves);
            }
            None => {
                w.set_edit(front.0, front.1, world::AIR);
            }
        }
    }
    let v = w.voxel(p.0, p.1);
    w.set_edit(p.0, p.1, Voxel::new(v.block(), v.state() & !OUT));
}

/// An arm goes when the pusher behind it is gone or no longer out.
pub(super) fn check_arm(w: &mut World, arm: (u32, i32), state: u8) {
    let held = ahead(w, arm, state).is_some_and(|p| {
        let v = w.voxel(p.0, p.1);
        matches!(v.block().def().signal, Some(Signal::Pusher { .. }))
            && v.state() & OUT != 0
            && ahead(w, p, v.state() & 7) == Some(arm)
    });
    if !held {
        w.set_edit(arm.0, arm.1, world::AIR);
    }
}
