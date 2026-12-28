//! Arrows stay in the shot list after impact so snapshots and region
//! transfers keep the shaft, its direction and any remaining effect.
use super::*;
use crate::defs::looks;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Impact {
    Stuck,
    Burning(Owner),
    Light,
}

impl Impact {
    pub(super) fn write(self, w: &mut W) {
        match self {
            Self::Stuck => w.u8(1),
            Self::Light => w.u8(2),
            Self::Burning(Owner::Player(id)) => { w.u8(3); w.u16(id); }
            Self::Burning(Owner::Creature(id)) => { w.u8(4); w.u32(id); }
        }
    }

    pub(super) fn read(r: &mut R, kind: Shot) -> Option<Self> {
        let d = kind.def();
        match r.u8().ok()? {
            1 if d.arrow.is_some() => Some(Self::Stuck),
            2 if d.glow => Some(Self::Light),
            3 if d.burn => Some(Self::Burning(Owner::Player(r.u16().ok()?))),
            4 if d.burn => Some(Self::Burning(Owner::Creature(r.u32().ok()?))),
            _ => None,
        }
    }
}

impl Flying {
    pub(super) fn lifetime(&self) -> f32 {
        match self.impact {
            None => self.kind.def().lifetime,
            Some(Impact::Stuck) => 90.,
            Some(Impact::Light) => 20.,
            Some(Impact::Burning(_)) => 3.1,
        }
    }

    pub(super) fn draw_arrow(&self, out: &mut Vec<mesh::Vertex>, f: Vec3, x: Vec3, h: f32) {
        let y = x.cross(f);
        let cube = |out: &mut Vec<_>, pos, a, b, c, look| {
            mesh::push_cube(out, pos, [f * h * a, x * h * b, y * h * c], look);
        };
        match self.impact {
            Some(Impact::Light) => cube(out, self.pos, 2., 2., 2., looks::SHARD_GLOW),
            Some(Impact::Burning(_)) => {
                let up = self.pos.normalize();
                for i in 0..5 {
                    let phase = (self.age * 2. + i as f32 * 0.21).fract();
                    let p = self.pos + (up * (phase * 27. - 10.) + x * (i as f32 - 2.) * 3.) * h;
                    cube(out, p, 2., 2., 3., looks::CINDER_GLOW);
                }
            }
            _ => {
                cube(out, self.pos - f * h * 9., 9., 0.72, 0.72, looks::LEATHER_WORN);
                cube(out, self.pos, 2., 1.45, 1.45, self.kind.def().look);
                cube(out, self.pos - f * h * 16., 2.5, 0.55, 2.2, looks::CREAM);
            }
        }
    }

    pub(super) fn draw_spear(&self, out: &mut Vec<mesh::Vertex>, f: Vec3, x: Vec3, h: f32) {
        let y = x.cross(f);
        let cube = |out: &mut Vec<_>, pos, a, b, c, look| {
            mesh::push_cube(out, pos, [f * h * a, x * h * b, y * h * c], look);
        };
        cube(out, self.pos - f * h * 10., 11., 0.75, 0.75, looks::LEATHER_WORN);
        cube(out, self.pos + f * h * 0.5, 1.2, 2.3, 1.0, looks::IRON_WORN);
        cube(out, self.pos + f * h * 3.5, 3.0, 0.75, 0.75, self.kind.def().look);
        for side in [-1.6, 1.6] {
            cube(out, self.pos + f * h * 2.5 + x * h * side, 2.2, 0.55, 0.55, self.kind.def().look);
        }
    }
}

impl Shots {
    pub(in crate::game) fn lights(&self) -> [[f32; 4]; 8] {
        let mut lights = [[0.; 4]; 8];
        for (dst, s) in lights.iter_mut().zip(self.list.iter().rev().filter(|s|
            s.kind.def().glow && s.impact.is_some() && s.age < 20.
        )) {
            *dst = s.pos.extend((20. - s.age).min(1.) * 13.).to_array();
        }
        lights
    }
}

impl Game {
    fn leave_arrow(&mut self, s: &Flying, pos: Vec3, impact: Impact) {
        self.realm.shots.list.push(Flying { impact: Some(impact), age: 0., pos, ..s.clone() });
    }

    pub(super) fn embed(&mut self, s: &Flying, at: Vec3) {
        if !s.no_stick && s.kind.def().arrow.is_some() { self.leave_arrow(s, at, Impact::Stuck); }
    }

    pub(super) fn arrow_effect(&mut self, s: &Flying, at: Vec3, target: Owner) {
        if s.kind.def().burn {
            self.leave_arrow(s, at, Impact::Burning(target));
        } else if s.kind.def().glow {
            self.leave_arrow(s, at, Impact::Light);
        }
    }

    fn recover_arrow(&mut self, s: &Flying) -> bool {
        let Some(item) = s.kind.def().arrow else { return false };
        let spec = self.realm.world.spec();
        let close = |b: &player::Body| b.world_at(spec, 0.85).distance(s.pos) < 1.65 * block_size(spec, s.pos);
        if self.here() && close(&self.player.body) && self.inv.add(item, 1) == 0 { return true; }
        if let Role::Host(h) = &mut self.role {
            for c in &mut h.clients {
                if c.realm == self.realm.id && c.body.as_ref().is_some_and(close) && c.inv.add(item, 1) == 0 {
                    c.sync_inventory();
                    return true;
                }
            }
        }
        false
    }

    fn burning_target(&mut self, target: Owner, pulse: bool) -> Option<Vec3> {
        let spec = self.realm.world.spec();
        let pos = match target {
            Owner::Creature(id) => {
                let i = self.realm.mobs.index_of(id)?;
                let m = &mut self.realm.mobs.list[i];
                if m.body.in_water { return None; }
                if pulse { m.state.health -= 1.; }
                m.body.world_at(spec, m.body.height * 0.5)
            }
            Owner::Player(0) if self.here() && !self.player.body.in_water => {
                let at = self.player.body.world_at(spec, 0.85);
                if pulse { self.hurt(1., None); }
                at
            }
            Owner::Player(id) => {
                let Role::Host(h) = &mut self.role else { return None };
                let c = h.clients.iter_mut().find(|c| c.id == id && c.realm == self.realm.id)?;
                let body = c.body.as_ref().filter(|b| !b.in_water)?;
                if pulse { c.conn.send(&crate::net::Msg::Hurt { damage: 1., from: None, knockback: 0. }); }
                body.world_at(spec, 0.85)
            }
        };
        Some(pos)
    }

    pub(super) fn step_impacts(&mut self, dt: f32) {
        for i in (0..self.realm.shots.list.len()).rev() {
            let s = &mut self.realm.shots.list[i];
            let Some(impact) = s.impact else { continue };
            let before = s.age;
            s.age += dt;
            if s.age >= s.lifetime() {
                self.realm.shots.list.swap_remove(i);
                continue;
            }
            match impact {
                Impact::Burning(target) => {
                    let pulse = before.floor() < s.age.floor();
                    if let Some(pos) = self.burning_target(target, pulse) {
                        self.realm.shots.list[i].pos = pos;
                    } else {
                        self.realm.shots.list.swap_remove(i);
                    }
                }
                Impact::Stuck if s.age >= 0.4 => {
                    let arrow = s.clone();
                    if self.recover_arrow(&arrow) {
                        if arrow.kind.def().glow && arrow.age < 20. {
                            self.realm.shots.list[i].impact = Some(Impact::Light);
                        } else {
                            self.realm.shots.list.swap_remove(i);
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
