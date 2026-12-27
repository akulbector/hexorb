//! Creatures a player rides. A mount with a rider takes the rider's steer
//! instead of its own behaviour. A wild one bolts and, every second or two,
//! either throws its rider or gives in and is tame; each throw makes giving
//! in likelier. A tame one goes only where it is steered, and only with a
//! saddle on.
use super::*;
use super::companion::CHEER;

/// Seconds a wild mount carries its rider before it next tries to throw them.
const BUCK_AFTER: f32 = 1.5;

/// Who rides a creature and what they ask of it. Not saved: nobody is
/// riding when a world is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ride {
    /// player id of the rider
    pub rider: Option<u16>,
    /// 1 forward, -1 back, 0 stand still
    pub forward: i8,
    /// the way the rider looks; zero before the first steer
    pub toward: Vec3,
    /// a jump the rider asked for, as a share of a full charge
    pub leap: f32,
    buck: f32,
}

impl Mob {
    /// How much faster and higher this one animal runs and jumps than
    /// others of its kind, from its gait byte: up to a tenth either way.
    pub fn stride(&self) -> (f32, f32) {
        let g = self.state.bond.gait;
        (0.9 + 0.2 * f32::from(g & 15) / 15., 0.9 + 0.2 * f32::from(g >> 4) / 15.)
    }

    /// How fast a ridden mount moves this step; None without a rider.
    pub(super) fn ridden(&mut self, dt: f32, swerve: f32) -> Option<f32> {
        let mount = self.state.kind.def().mount.as_ref()?;
        self.state.ride.rider?;
        self.state.charge = 0.;
        self.state.waypoint = None;
        let (pace, spring) = self.stride();
        let ride = &mut self.state.ride;
        let speed = if self.state.bond.owner.is_none() {
            ride.buck -= dt;
            let q = Quat::from_axis_angle(self.body.dir, (swerve - 0.5) * 5. * dt);
            self.state.heading = q * self.state.heading;
            mount.gallop * 0.6
        } else if !self.state.bond.saddle {
            0.
        } else {
            if ride.toward != Vec3::ZERO {
                self.state.heading = self.state.heading.lerp(ride.toward, (dt * 6.).min(1.));
            }
            if ride.leap > 0. && self.body.on_ground {
                self.body.vy = crate::player::JUMP_VY * (1. + (mount.leap - 1.) * ride.leap) * spring;
            }
            ride.leap = 0.;
            match ride.forward {
                1 => mount.gallop,
                -1 => -1.5,
                _ => 0.,
            }
        };
        Some(if self.body.swimming() { speed * mount.swim } else { speed } * pace)
    }
}

impl Mobs {
    /// The index of the creature player `pid` rides.
    pub fn mount_of(&self, pid: u16) -> Option<usize> {
        self.list.iter().position(|m| m.state.ride.rider == Some(pid))
    }

    /// Seats player `pid`, with bond key `key` and standing at `player`, on
    /// mount `id`, which is wild or theirs.
    pub fn board(&mut self, w: &World, player: &Body, (pid, key): (u16, OwnerKey), id: u32) -> bool {
        if self.mount_of(pid).is_some() {
            return false;
        }
        let Some(i) = self.in_reach(w, player, id) else { return false };
        let buck = BUCK_AFTER + self.rand();
        let m = &mut self.list[i];
        if m.state.kind.def().mount.is_none() || m.state.ride.rider.is_some() || m.state.bond.owner.is_some_and(|k| k != key) {
            return false;
        }
        m.state.ride = Ride { rider: Some(pid), buck, ..Default::default() };
        m.state.bond.lead = Lead::Loose;
        true
    }

    /// Takes player `pid` off their mount; the mount's place, if they rode one.
    pub fn unseat(&mut self, pid: u16) -> Option<(Vec3, f32)> {
        let i = self.mount_of(pid)?;
        let m = &mut self.list[i];
        m.state.ride = Ride::default();
        Some((m.body.dir, m.body.y))
    }

    /// Each step: a rider who is gone gets off, and a wild mount whose
    /// time is up throws its rider or gives in to them. `ids` and `keys`
    /// are those of the players passed to the update.
    pub(super) fn settle_mounts(&mut self, ids: &[u16], keys: &[OwnerKey]) {
        for i in 0..self.list.len() {
            let Some(rider) = self.list[i].state.ride.rider else { continue };
            let Some(j) = ids.iter().position(|&p| p == rider) else {
                self.list[i].state.ride = Ride::default();
                continue;
            };
            if self.list[i].state.bond.owner.is_some() || self.list[i].state.ride.buck > 0. {
                continue;
            }
            let (roll, next) = (self.rand(), BUCK_AFTER + self.rand());
            let m = &mut self.list[i];
            let Some(mount) = m.state.kind.def().mount.as_ref() else { continue };
            let bond = &mut m.state.bond;
            if roll < mount.settle.0 + mount.settle.1 * f32::from(bond.temper) {
                bond.owner = Some(keys[j]);
                bond.cheer = CHEER;
            } else {
                bond.temper = bond.temper.saturating_add(1);
                bond.cheer = -CHEER;
                m.state.ride = Ride::default();
                m.body.vy = 5.;
            }
            m.state.ride.buck = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::companion::tests::{away, field};

    fn ride(mobs: &mut Mobs, w: &World, rider: &Body, steps: usize) {
        mobs.keys[0] = 7;
        for _ in 0..steps {
            mobs.update_safe(w, &[rider], &[], rider.dir, &Spawning::OFF, 1. / 60.);
        }
    }

    #[test]
    fn a_wild_mount_throws_its_rider_until_it_gives_in() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(3);
        let i = mobs.spawn(&w, Kind::Horse, dir, 51.01);
        let id = mobs.list[i].id;
        let me = Body::new(&w, away(&w, dir, 1.), 51.01, 0.3, 1.8);
        let mut throws = 0;
        for _ in 0..40 {
            if mobs.list[0].state.ride.rider.is_none() {
                let me = Body::new(&w, mobs.list[0].body.dir, 51.01, 0.3, 1.8);
                assert!(mobs.board(&w, &me, (0, 7), id));
            }
            ride(&mut mobs, &w, &me, 200);
            if mobs.list[0].state.bond.owner.is_some() {
                break;
            }
            throws += 1;
        }
        let m = &mobs.list[0];
        assert_eq!(m.state.bond.owner, Some(7), "it gave in to its rider");
        assert_eq!(m.state.ride.rider, Some(0), "and still carries them");
        assert_eq!(m.state.bond.temper as usize, throws.min(255), "each throw raised its temper");
        let by = Body::new(&w, m.body.dir, 51.01, 0.3, 1.8);
        assert!(!mobs.board(&w, &by, (0, 7), id), "a rider sits on one mount at a time");
        mobs.unseat(0);
        assert!(!mobs.board(&w, &by, (1, 8), id), "only its owner rides a tame mount");
        assert!(mobs.board(&w, &by, (0, 7), id));
    }

    #[test]
    fn a_saddled_mount_outruns_a_sprint_jumps_higher_and_swims_slowly() {
        let (w, dir) = field();
        let mut mobs = Mobs::new(3);
        mobs.spawn(&w, Kind::Horse, dir, 51.01);
        let m = &mut mobs.list[0];
        m.state.bond.owner = Some(7);
        m.state.ride = Ride { rider: Some(0), forward: 1, toward: tangent_frame(dir).0, ..Default::default() };
        let rider = Body::new(&w, dir, 51.01, 0.3, 1.8);
        ride(&mut mobs, &w, &rider, 60);
        assert!(w.spec().blocks_between(mobs.list[0].body.dir, dir) < 0.1, "without a saddle it will not go");
        mobs.list[0].state.bond.saddle = true;
        ride(&mut mobs, &w, &rider, 30);
        let start = mobs.list[0].body.dir;
        ride(&mut mobs, &w, &rider, 60);
        let run = w.spec().blocks_between(start, mobs.list[0].body.dir);
        assert!(run > crate::player::SPRINT_SPEED * 1.2, "{run} blocks in a second");
        mobs.list[0].state.ride.forward = 0;
        ride(&mut mobs, &w, &rider, 60);
        mobs.list[0].state.ride.leap = 1.;
        let mut top: f32 = 0.;
        for _ in 0..90 {
            ride(&mut mobs, &w, &rider, 1);
            top = top.max(mobs.list[0].body.y - 51.01);
        }
        let player_jump = crate::player::JUMP_VY.powi(2) / 56.;
        assert!(top > player_jump * 1.8, "a full jump rose {top} blocks");
    }

    #[test]
    fn a_ridden_mount_steps_up_a_block_without_jumping() {
        let (mut w, dir) = field();
        let ahead = tangent_frame(dir).0;
        for d in 2..6 {
            let t = w.grid.locate(away(&w, dir, d as f32));
            w.set_edit(t, 51, crate::world::STONE);
        }
        let mut mobs = Mobs::new(3);
        mobs.spawn(&w, Kind::Horse, dir, 51.01);
        let m = &mut mobs.list[0];
        m.state.bond = Bond { owner: Some(7), saddle: true, ..Default::default() };
        m.state.ride = Ride { rider: Some(0), forward: 1, toward: ahead, ..Default::default() };
        let rider = Body::new(&w, dir, 51.01, 0.3, 1.8);
        let mut highest: f32 = 0.;
        for _ in 0..40 {
            ride(&mut mobs, &w, &rider, 1);
            highest = highest.max(mobs.list[0].body.y);
        }
        assert!((52.0..52.6).contains(&mobs.list[0].body.y), "it stands on the step at {}", mobs.list[0].body.y);
        assert!(highest < 52.6, "it never jumped: {highest}");
    }
}
