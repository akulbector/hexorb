//! Rigpoles, rigplanks and hexcanvases as a player uses them.
use super::*;
use crate::defs::blocks::{canvas_picture, canvas_upper, HEXCANVAS, RIGPLANK, RIGPOLE, TALL_HEXCANVAS};

fn game() -> Game {
    let mut g = Game::new(World::flat(Grid::new(planet::PlanetSpec::new(40)), 50), GameOpts { smoke: true });
    g.player = Player::new(&g.realm.world, g.player.up(), 51.01);
    g
}

/// Right-click `hit` with hotbar slot `slot`, placing into `cell`.
fn click(g: &mut Game, slot: usize, hit: Cell, cell: Option<Cell>) {
    g.hotbar = slot;
    g.target = Some((hit, cell));
    g.pending_place = true;
    g.place_block();
}

fn dropped(g: &Game, item: Item) -> usize {
    g.realm.drops.list.iter().filter(|d| d.state.stack.item == item).count()
}

#[test]
fn a_rig_built_by_hand_falls_from_the_bottom_up_and_drops_its_parts() {
    let mut g = game();
    let t = g.realm.world.grid.ring(g.player.body.tile, 2)[3];
    let side = g.realm.world.grid.neighbors(t).into_iter().find(|&n| n != g.player.body.tile).unwrap();
    g.inv.add(craft::RIGPOLE, 4);
    g.inv.add(craft::RIGPLANK, 1);
    click(&mut g, 0, (t, 50), Some((t, 51)));
    for _ in 0..3 {
        click(&mut g, 0, (t, 51), None);
    }
    assert!((51..=54).all(|k| g.realm.world.get(t, k) == RIGPOLE), "clicking the column stacks rigpoles on top");
    click(&mut g, 1, (t, 54), Some((side, 54)));
    assert_eq!(g.realm.world.voxel(side, 54), world::Voxel::new(RIGPLANK, 1));
    for _ in 0..30 {
        g.tick_realm(STEP);
    }
    assert_eq!(g.realm.world.get(t, 54), RIGPOLE, "a held rig stands");
    g.change_block(t, 50, AIR);
    let mut order = Vec::new();
    for _ in 0..80 {
        g.tick_realm(STEP);
        let up = (51..=54).take_while(|&k| g.realm.world.get(t, k) == AIR).count();
        if order.last() != Some(&up) {
            order.push(up);
        }
    }
    assert_eq!(order, [0, 1, 2, 3, 4], "one rigpole falls at a time, the lowest first");
    assert_eq!(g.realm.world.get(side, 54), AIR);
    assert_eq!((dropped(&g, craft::RIGPOLE), dropped(&g, craft::RIGPLANK)), (4, 1), "each part drops");
}

/// A stone wall two cells high beside the player's tile; returns the
/// wall tile and the open cell in front of it at the player's feet.
fn wall(g: &mut Game) -> (u32, Cell) {
    let at = g.player.body.tile;
    let wall = g.realm.world.grid.neighbors(at)[0];
    for k in 51..=52 {
        g.realm.world.set_edit(wall, k, world::STONE);
    }
    (wall, (at, 51))
}

#[test]
fn a_hexcanvas_hangs_a_picture_that_fits_and_cycles_on_a_right_click() {
    let mut g = game();
    let (wall, at) = wall(&mut g);
    g.inv.add(craft::HEXCANVAS, 2);
    click(&mut g, 0, (wall, 51), Some(at));
    let v = g.realm.world.voxel(at.0, at.1);
    assert!(v.block() == HEXCANVAS || v.block() == TALL_HEXCANVAS, "a canvas hangs");
    assert_eq!(g.inv.count(craft::HEXCANVAS), 1);
    let tall = v.block() == TALL_HEXCANVAS;
    if tall {
        assert!(canvas_upper(g.realm.world.voxel(at.0, at.1 + 1).state()));
    }
    let first = canvas_picture(v.state());
    click(&mut g, 1, at, None);
    let now = g.realm.world.voxel(at.0, at.1);
    assert_eq!((now.block(), canvas_picture(now.state())), (v.block(), (first + 1) % 4), "a right-click shows the next picture of that size");
    assert_eq!(g.inv.count(craft::HEXCANVAS), 1, "cycling spends nothing");
    // breaking it gives one hexcanvas back, whatever its size
    g.inv = Inventory::new();
    g.target = Some((at, None));
    g.mouse_left = true;
    g.dig_block(60.);
    assert_eq!((g.realm.world.get(at.0, at.1), g.realm.world.get(at.0, at.1 + 1)), (AIR, AIR));
    assert_eq!(dropped(&g, craft::HEXCANVAS), 1);
}

#[test]
fn a_hexcanvas_and_its_picture_survive_save_and_load() {
    let dir = std::env::temp_dir().join(format!("hexorb-canvas-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut g = game();
    g.place = Some(Place { dir: dir.clone(), about: world::About::new("Canvas", 40, g.world_seed), old_file: None });
    let (wall, at) = wall(&mut g);
    let tall = g.realm.world.canvas_for(at, (wall, 51), 0).unwrap();
    let tall = (0..8).filter_map(|r| g.realm.world.canvas_for(at, (wall, 51), r)).find(|v| v.block() == TALL_HEXCANVAS).unwrap_or(tall);
    g.realm.world.set_edit(at.0, at.1, tall);
    g.realm.world.set_edit(at.0, at.1, g.realm.world.canvas_cycled(at.0, at.1).unwrap());
    let (low, high) = (g.realm.world.voxel(at.0, at.1), g.realm.world.voxel(at.0, at.1 + 1));
    g.write_place().unwrap();
    let mut back = game();
    back.open_place(Place::at(dir.clone()).unwrap());
    assert_eq!((back.realm.world.voxel(at.0, at.1), back.realm.world.voxel(at.0, at.1 + 1)), (low, high));
    assert_eq!(low.block(), TALL_HEXCANVAS);
    std::fs::remove_dir_all(&dir).unwrap();
}
