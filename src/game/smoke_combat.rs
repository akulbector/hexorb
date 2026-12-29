//! The combat part of `--smoke-test`, after every older check and
//! screenshot so those stay as they were. On a meadow the player throws a
//! sling stone at a cow while a Cinderstilt spits an ember at them in iron
//! armour. Then 40 creatures and 20 projectiles are timed, and the last
//! screenshots show the new creatures winding up, each armour tier and
//! projectiles in flight.
use super::gallery::Stage;
use super::shots::{Flying, Owner};
use super::*;
use crate::defs::shots::Shot;

/// Frames after `SMOKE_FRAMES` the combat part runs for.
pub(super) const COMBAT_LENGTH: u32 = 300;
/// The crowd is timed over these frames of the combat part.
const TIMED: std::ops::Range<u32> = 240..300;
const IRON: [Item; 4] = [craft::IRON_HELM, craft::IRON_CUIRASS, craft::IRON_GREAVES, craft::IRON_BOOTS];

impl Game {
    /// One step of the combat part, `k` frames after it started.
    pub(super) fn combat_script(&mut self, k: u32) {
        match k {
            0 => self.combat_scene(),
            2 => {
                self.hotbar = 0;
                self.mouse_right = true;
            }
            54 => self.mouse_right = false,
            58 => self.smoke_state.shot = Some("smoke_sling.png"),
            200 => self.combat_report(),
            210 => self.crowd_scene(),
            230 => self.smoke_state.shot = Some("smoke_combat_crowd.png"),
            _ => {}
        }
        if (1..200).contains(&k) && self.realm.shots.list.iter().any(|s| matches!(s.owner, Owner::Creature(_)) && s.age > 0.3) && !self.smoke_state.ember_shot {
            self.smoke_state.ember_shot = true;
            self.smoke_state.shot = Some("smoke_ember.png");
            self.smoke_state.log.push("an ember is in flight".into());
        }
        if k >= 210 {
            self.keep_crowd();
        }
    }

    fn combat_scene(&mut self) {
        self.realm.mobs.list.clear();
        self.realm.drops.list.clear();
        self.realm.shots.list.clear();
        self.message.1 = 0.;
        self.safe = 0.;
        self.smoke_state.combat_log = self.smoke_state.log.len();
        let w = &self.realm.world;
        let t = bfs(w, self.player.body.tile, self.realm.world.spec().tile_count(), |t| {
            let h = w.surface_height(t);
            // gentle grass with no trees blocking the sightline
            let open = |n: u32| {
                let nh = w.surface_height(n);
                (nh - h).abs() <= 1 && w.get(n, nh) == world::GRASS && !w.get(n, nh + 1).is_solid()
            };
            open(t) && w.grid.ring(t, 3).into_iter().all(open)
        })
        .expect("open meadow");
        let dir = w.grid.center(t);
        let y = w.surface_height(t) as f32 + 1.01;
        self.player = Player::new(w, dir, y);
        self.time = noon_at(dir) - DAY_LENGTH * 0.06;
        // aim a little down at the cow's middle, allowing for the stone's drop
        self.player.pitch = -0.11;
        self.inv = Inventory::new();
        self.inv.add(craft::SLING, 1);
        self.inv.add(craft::SLING_STONE, 16);
        for item in IRON {
            self.inv.add(item, 1);
            let slot = (0..craft::INV_SLOTS).find(|&i| self.inv.hotbar_item(i) == item).unwrap();
            self.inv.equip(slot);
        }
        let cow = self.ahead(6., 0.);
        let stilt = self.ahead(11., 2.5);
        let w = &self.realm.world;
        let i = self.realm.mobs.spawn(w, Kind::Cow, cow, y);
        self.realm.mobs.list[i].state.heading = self.player.right();
        self.realm.mobs.spawn(w, Kind::Cinderstilt, stilt, y);
        self.smoke_state.log.push(format!("combat scene: wearing {:?}", self.inv.worn().map(Item::name)));
    }

    fn combat_report(&mut self) {
        let body = self.inv.slot(craft::armour_slot(craft::ArmourSlot::Body)).map_or(0, |s| s.durability);
        let full = craft::IRON_CUIRASS.def().durability;
        self.smoke_state.log.push(format!(
            "after the fight: health {:.1}, cuirass durability {body} of {full}, sling stones left {}",
            self.player.health,
            self.inv.count(craft::SLING_STONE)
        ));
    }

    /// 40 creatures on the meadow, watched from above.
    fn crowd_scene(&mut self) {
        self.realm.mobs.list.clear();
        self.realm.shots.list.clear();
        self.smoke_state.crowd_y = self.player.body.y;
        self.keep_crowd();
        self.player.flying = true;
        self.player.body.y += 6.;
        self.player.pitch = -0.6;
        self.safe = mobs::SAFE_TIME;
    }

    /// Keep 40 creatures and 20 embers arcing high over the far side of
    /// them. Daylight burns the night creatures, so they are replaced.
    fn keep_crowd(&mut self) {
        let kinds = [Kind::Cow, Kind::Sheep, Kind::Pig, Kind::Chicken, Kind::Mirehulk, Kind::Shardbloom, Kind::Cinderstilt, Kind::Mossback];
        for i in self.realm.mobs.list.len()..40 {
            let a = i as f32 * 2.4;
            let r = 3. + (i % 10) as f32 * 0.9;
            let dir = self.ahead(8. + r * a.cos(), r * a.sin());
            self.realm.mobs.spawn(&self.realm.world, kinds[i % kinds.len()], dir, self.smoke_state.crowd_y);
        }
        let mut n = self.realm.shots.list.len() as u32;
        while n < 20 {
            let from = self.ahead(30., (n as f32 - 10.) * 1.5) * self.realm.world.spec().radius(self.player.body.y + 2.);
            let away = (from.normalize() * 3. + self.player.heading).normalize();
            self.realm.shots.fire(self.realm.world.spec(), Shot::Ember, from, away, 1.0, Owner::Creature(u32::MAX));
            n += 1;
        }
    }

    /// Print what the combat part found and take its last screenshots.
    pub(super) fn combat_results(&mut self, renderer: &mut Renderer) {
        println!("--- combat checks ---");
        for l in &self.smoke_state.log[self.smoke_state.combat_log.min(self.smoke_state.log.len())..] {
            println!("{l}");
        }
        let start = (SMOKE_FRAMES + TIMED.start) as usize;
        let mut ms = self.smoke_state.frame_times.get(start..).unwrap_or(&[]).to_vec();
        ms.sort_by(f32::total_cmp);
        let avg = ms.iter().sum::<f32>() / ms.len().max(1) as f32;
        let p95 = ms.get(ms.len() * 95 / 100).copied().unwrap_or(0.);
        println!(
            "{} creatures + {} projectiles: {} frames avg {avg:.2} ms p95 {p95:.2} ms, {} calls, {} drawn quads, peak {:.0} MB",
            self.realm.mobs.list.len(),
            self.realm.shots.list.len(),
            ms.len(),
            renderer.draw_calls,
            renderer.drawn_quads,
            smoke::footprint_mb().1
        );
        let path = "smoke_shots_test.bin";
        let saved = self.realm.entities(true);
        self.realm.world.save(path, &self.save_state(), &[], &saved).unwrap();
        let file = World::read_save(path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(file.entities, saved);
        println!("save/load with {} projectiles in flight: entities match", saved.iter().filter_map(|e| shots::read_shot(self.realm.world.spec(), e)).count());
        self.combat_gallery(renderer);
    }

    fn combat_gallery(&self, renderer: &mut Renderer) {
        let st = self.stage();
        for kind in [Kind::Mirehulk, Kind::Shardbloom, Kind::Cinderstilt] {
            let mut v = vec![];
            self.figures(&mut v, kind, &st, 1.0);
            st.shoot(renderer, v, &format!("smoke_windup_{}.png", kind.name()));
        }
        let tiers: [(&str, [Item; 4]); 3] = [
            ("leather", [craft::LEATHER_HOOD, craft::LEATHER_JERKIN, craft::LEATHER_LEGGINGS, craft::LEATHER_BOOTS]),
            ("iron", IRON),
            ("glimmer", [craft::GLIMMER_HELM, craft::GLIMMER_CUIRASS, craft::GLIMMER_GREAVES, craft::GLIMMER_BOOTS]),
        ];
        for (name, armour) in tiers {
            let mut v = vec![];
            for (i, (dir, feet, heading, walking)) in st.spots().into_iter().enumerate() {
                // the middle one guards with its sword up
                let outfit = mobs::Outfit { shirt: 1, hurt: false, armour, guard: i == 1, held: craft::NOTHING, off_hand: craft::NOTHING, draw: 0., look: crate::player::PlayerLook::DEFAULT };
                let walk = if walking { 1.5 } else { 0. };
                mobs::mesh_player_into(self.realm.world.spec(), &mut v, mobs::Posture { feet, up: dir, heading, pitch: 0.25, walk, swim: 0., glide: 0. }, outfit);
            }
            st.shoot(renderer, v, &format!("smoke_armour_{name}.png"));
        }
        st.shoot(renderer, flying_shots(&st), "smoke_shots.png");
    }
}

/// One of each projectile in the air over the stage, with a short trail of
/// where it was to show its arc.
fn flying_shots(st: &Stage) -> Vec<mesh::Vertex> {
    let mut shots = super::shots::Shots::default();
    for (i, &kind) in Shot::ALL.iter().enumerate() {
        let x = (i as f32 - 1.) * 1.6;
        let at = (st.base + st.side * x * st.s).normalize() * st.spec.radius(st.y + 1.2);
        let vel = (st.side * 0.6 + st.up * 0.25).normalize() * kind.def().speed * st.s;
        // space the trail by the shot's size so the copies never overlap
        let gap = vel.normalize() * kind.def().size * st.s * 5.;
        for back in 0..4 {
            shots.restore(Flying { tonic: None, impact: None, id: 0, kind, pos: at - gap * back as f32, vel, owner: Owner::Player(0), damage: 1., age: 0., pierce: 0, hit_mobs: Vec::new(), no_stick: false, spear: None });
        }
    }
    let mut v = vec![];
    shots.mesh(&st.spec, &mut v);
    v
}
