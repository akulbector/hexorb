//! Callstones: creative items that call a creature, pictured by it.
use super::*;


/// Most faces a callstone picture draws; every model has far fewer.
const PICTURE_FACES: usize = 96;
/// The turn of the three-quarter view, in radians.
const PICTURE_TURN: f32 = 0.19;

/// One face of a model box on a callstone picture: its depth toward the
/// eye, its left, right, bottom and top in model units, and its colour.
type Face = (f32, [f32; 4], [f32; 4]);

/// The colour of figure material `mat`.
fn figure_colour(mat: crate::defs::looks::Material) -> [f32; 3] {
    crate::defs::looks::FIGURE_LOOKS.iter().find(|(m, _)| *m == mat).map_or([0.5; 3], |(_, look)| look.a)
}

// Lift dark cloth and fur above the charcoal background. Keep the eyes
// dark so they still stand out against the brighter face.
fn picture_colour(mat: crate::defs::looks::Material) -> [f32; 3] {
    let rgb = figure_colour(mat);
    if mat == crate::defs::looks::EYE {
        return rgb;
    }
    let [r, g, b] = rgb;
    let light = 0.3 * r + 0.6 * g + 0.1 * b;
    let lift = (0.44 - light).max(0.) * 0.78;
    rgb.map(|c| (c + lift).min(1.))
}

/// The front and right faces of every box of creature `kind`'s model, seen
/// from the front and a little to the right; the count is returned.
fn picture_faces(kind: Kind, faces: &mut [Face; PICTURE_FACES]) -> usize {
    let (sin, cos) = PICTURE_TURN.sin_cos();
    let mut n = 0;
    for p in kind.def().model {
        let sides: &[f32] = if p.pair { &[1., -1.] } else { &[1.] };
        for &side in sides {
            let (c, h) = ([p.center[0] * side, p.center[1], p.center[2]], p.half);
            let [r, g, b] = picture_colour(p.look);
            let sx = c[0] * cos - c[2] * sin;
            let depth = c[0] * sin + c[2] * cos;
            let (front, right) = (sx - h[2] * sin, sx + h[0] * cos);
            let (y0, y1) = (c[1] - h[1], c[1] + h[1]);
            // the front of a box is drawn over its side
            for face in [(right, h[2] * sin, 0.7, 0.0), (front, h[0] * cos, 1.0, 1e-4)] {
                if n < PICTURE_FACES {
                    let (mid, half, shade, nearer) = face;
                    faces[n] = (depth + nearer, [mid - half, mid + half, y0, y1], [r * shade, g * shade, b * shade, 1.]);
                    n += 1;
                }
            }
        }
    }
    // far faces first; an unstable sort needs no buffer
    faces[..n].sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    n
}

/// The portrait includes the ears, face and top of the collar.
const CROP: f32 = 0.91;

pub(super) fn picture(hud: &mut Hud, x: f32, y: f32, size: f32, kind: Kind) {
    let (cx, cy) = (x + size * 0.5, y + size * 0.5);
    hud.hex(cx, cy, size * 0.50, [0.36, 0.39, 0.44, 1.]);
    hud.hex(cx, cy, size * 0.46, [0.17, 0.19, 0.23, 1.]);
    if let Some(face) = crate::defs::sprites::portraits::portrait(kind) {
        super::hud::draw_sprite(hud, x, y, size, &face);
        return;
    }
    let mut faces = [(0.0, [0.0; 4], [0.0; 4]); PICTURE_FACES];
    let n = picture_faces(kind, &mut faces);
    let (lo, hi) = window(kind, &faces[..n]);
    let scale = size * 0.77 / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-3);
    let (mx, my) = ((lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5);
    for (_, [l, r, b, t], colour) in &faces[..n] {
        if *t <= lo[1] || *b >= hi[1] || *r <= lo[0] || *l >= hi[0] {
            continue;
        }
        let (sl, sr) = (cx + (l.max(lo[0]) - mx) * scale, cx + (r.min(hi[0]) - mx) * scale);
        let (st, sb) = (cy - (t.min(hi[1]) - my) * scale, cy - (b.max(lo[1]) - my) * scale);
        hud.rect(sl, st, sr.max(sl + 1.), sb.max(st + 1.), *colour);
    }
}

/// Short animals carry their faces forward, on the left of this view.
fn window(kind: Kind, faces: &[Face]) -> ([f32; 2], [f32; 2]) {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for (_, [l, r, b, t], _) in faces {
        (lo[0], hi[0], lo[1], hi[1]) = (lo[0].min(*l), hi[0].max(*r), lo[1].min(*b), hi[1].max(*t));
    }
    let width = hi[0] - lo[0];
    let height = hi[1] - lo[1];
    if kind == Kind::Wayfarer { hi[1] = 1.58; }
    if kind == Kind::Murkbrewer { hi[1] = 1.02; }
    if kind == Kind::RaidCaptain {
        hi[1] = hi[1].min(1.84);
    }
    let span = match kind {
        Kind::Gloomstalker | Kind::Hexreaver | Kind::Slingraider => width * 0.75,
        Kind::Wayfarer | Kind::Haulhorn | Kind::Murkbrewer => width * 0.78,
        _ => (height * 0.73).min(width).max(width * 0.66),
    };
    let left = (width - span) * if height > width * 1.2 { 0.5 } else { 0.25 };
    lo[0] += left;
    hi[0] = lo[0] + span;
    lo[1] = lo[1].max(hi[1] - span * CROP);
    (lo, hi)
}

impl Game {
    pub(super) fn use_callstone(&mut self) -> bool {
        let pail = self.held() == craft::POOLSKIP_PAIL;
        let Some(kind) = self.held().def().summons.or(pail.then_some(Kind::Poolskip)) else { return false };
        if !self.creative && !pail { return true; }
        if let Some((_, Some(at))) = self.target {
            if self.role.is_guest() {
                self.send_inv_action(crate::net::InvAction::Use {
                    slot: self.hotbar as u8, cell: self.realm.world.cell_index(at.0, at.1),
                });
                return true;
            }
            if self.realm.summon(kind, &self.player.body, at) {
                if pail { self.inv.replace_single(self.hotbar, craft::BUCKET); }
                self.audio.play(Sfx::Place);
                return true;
            }
        }
        self.say_failed("Cannot place here");
        true
    }
}

impl realm::Realm {
    pub(super) fn summon(&mut self, kind: Kind, body: &player::Body, (t,k): Cell) -> bool {
        let w = &self.world;
        let top = k + kind.def().height.ceil() as i32;
        if self.mobs.list.len() >= 128 || !w.grid.is_tile(t) || !w.is_loaded(t)
            || k < 1 || top > w.spec().layers || (k..top).any(|y| w.get(t,y).is_solid())
            || body.intersects_cell(w,t,k) || self.mobs.list.iter().any(|m| m.body.intersects_cell(w,t,k)) {
            return false;
        }
        let dir = w.grid.center(t);
        let reach = 7. * (w.spec().radius(body.y + 1.) - w.spec().radius(body.y));
        if body.world_at(w.spec(), player::EYE).distance(dir*w.spec().radius(k as f32 + 0.5)) > reach {
            return false;
        }
        self.mobs.spawn(w, kind, dir, k as f32 + 0.01);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_creatures_stand_out_on_callstones() {
        for kind in [Kind::Gloomstalker, Kind::Mirehulk, Kind::Cinderstilt, Kind::BloomDyer] {
            for part in kind.def().model {
                if part.look != crate::defs::looks::EYE {
                    let [r, g, b] = picture_colour(part.look);
                    assert!(0.3 * r + 0.6 * g + 0.1 * b > 0.34);
                }
            }
        }
    }

    #[test]
    fn portraits_crop_the_body_and_stay_inside_the_stone() {
        for kind in [Kind::Hexreaver, Kind::Slingraider, Kind::RaidCaptain, Kind::FlaskSteeper, Kind::CordSpinner] {
            let mut hud = Hud::from_buf(Vec::new(), 800., 600.);
            picture(&mut hud, 0., 0., 48., kind);
            // every box stays inside the picture after the crop
            for v in &hud.v {
                let [px, py] = [(v.pos[0] + 1.) * 400., (1. - v.pos[1]) * 300.];
                assert!((-0.01..=48.01).contains(&px) && (-0.01..=48.01).contains(&py), "{kind:?} draws outside");
            }
            // the picture shows only the top of the model, so the head is big
            let mut faces = [(0.0, [0.0; 4], [0.0; 4]); PICTURE_FACES];
            let n = picture_faces(kind, &mut faces);
            let (lo, hi) = window(kind, &faces[..n]);
            let full = faces[..n].iter().fold(f32::MAX, |b, f| b.min(f.1[2]));
            assert!(lo[1] > full && hi[1] - lo[1] <= (hi[0] - lo[0]) * CROP * 1.5 + 1e-4, "{kind:?} is not cropped");
        }
    }

    #[test]
    fn every_callstone_picture_differs_and_shows_its_creature() {
        let draw = |kind: Kind| {
            let mut hud = Hud::from_buf(Vec::new(), 800., 600.);
            picture(&mut hud, 0., 0., 48., kind);
            hud.v.iter().map(|v| (v.pos.map(f32::to_bits), v.color.map(f32::to_bits))).collect::<Vec<_>>()
        };
        let pictures: Vec<_> = Kind::ALL.iter().map(|&k| draw(k)).collect();
        for (i, p) in pictures.iter().enumerate() {
            for (j, q) in pictures[..i].iter().enumerate() {
                assert_ne!(p, q, "{:?} and {:?} look the same", Kind::ALL[i], Kind::ALL[j]);
            }
        }
        // a resident's picture shows its job's cloth
        let mut hud = Hud::from_buf(Vec::new(), 800., 600.);
        picture(&mut hud, 0., 0., 48., Kind::CordSpinner);
        let rose = figure_colour(crate::defs::looks::ROSE);
        assert!(hud.v.iter().any(|v| v.color[..3] == rose), "the cord spinner wears rose");
    }

    #[test]
    fn every_kind_has_a_creative_only_callstone_and_sellers_trade() {
        let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::default_size()), 50), GameOpts { smoke: true });
        g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
        let t = g.realm.world.grid.locate(g.ahead(2.5, 0.));
        g.target = Some(((t,50),Some((t,51))));
        for &kind in Kind::ALL {
            if let Some(sprite) = crate::defs::sprites::portraits::portrait(kind) { sprite.check().unwrap(); }
            let i = craft::ITEMS.iter().position(|d| d.summons == Some(kind)).unwrap();
            g.inv.stock(0, Item(i as u16));
            g.creative = false;
            g.pending_place = true;
            g.place_block();
            assert!(g.realm.mobs.list.is_empty());
            g.creative = true;
            g.pending_place = true;
            g.place_block();
            let m = &g.realm.mobs.list[0];
            assert_eq!(m.state.kind, kind);
            if kind == Kind::CordSpinner {
                let d = barter::Deal { id: m.id, row: 0, give: 4 };
                g.inv.add(craft::WOOL, 4);
                assert!(g.realm.trade(true, &g.player.body, &mut g.inv, d, ""));
                assert_eq!(g.inv.count(craft::LOOP_LINE), 1);
            }
            g.realm.mobs.list.clear();
        }
    }
}
