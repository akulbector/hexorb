//! Tossed items, crafting, sling stones, armour, the creative palette and
//! shared containers between a host and its guests.

use super::tests::*;
use super::*;
use crate::game::STEP;

#[test]
fn guests_see_tosses_and_the_host_awards_each_stack_once() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Ada", flat_world());
    let cid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(cid, craft::WOOL, 6);
    step_all(&mut [&mut h, &mut g], 15);
    g.hotbar = g.inv.find_in_hotbar(craft::WOOL).unwrap();
    g.drop_held(true);
    step_all(&mut [&mut h, &mut g], 20);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(craft::WOOL), 0);
    assert_eq!(h.realm.drops.list.len(), 1);
    assert_eq!(g.realm.drops.list[0].id, h.realm.drops.list[0].id);
    assert_eq!(g.realm.drops.list[0].state.stack.count, 6);
    let d = &mut h.realm.drops.list[0];
    d.body.vel = Vec3::ZERO;
    let dir = d.body.dir;
    g.player = crate::player::Player::new(&g.realm.world, dir, 101.01);
    // Establish an authoritative guest pose before allowing either pickup.
    d.state.delay = 0.45;
    step_all(&mut [&mut h, &mut g], 15);
    h.player = crate::player::Player::new(&h.realm.world, (dir + planet::tangent_frame(dir).0 / h.realm.world.spec().r_sea).normalize(), 101.01);
    step_all(&mut [&mut h, &mut g], 30);
    settle(&mut [&mut h, &mut g]);
    assert_eq!((g.inv.count(craft::WOOL), h.inv.count(craft::WOOL)), (6, 0));
    assert!(h.realm.drops.list.is_empty() && g.realm.drops.list.is_empty());
    // With a full guest inventory the same pickup goes to the host.
    if let Role::Host(h) = &mut h.role {
        h.clients[0].inv = craft::Inventory::new();
        h.clients[0].inv.add(craft::SAND, 64 * craft::INV_SLOTS as u32);
    }
    h.realm.drops.spawn(&h.realm.world, g.player.feet_world(h.realm.world.spec()), craft::Stack::new(craft::WOOL, 2).unwrap());
    h.update_drops(STEP);
    assert_eq!(h.inv.count(craft::WOOL), 2);
    assert!(h.realm.drops.list.is_empty());
}

#[test]
fn host_checks_recipe_id_materials_and_furnace_before_crafting() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Tess", flat_world());
    let id = match &h.role {
        Role::Host(host) => host.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(id, craft::RAW_IRON, 1);
    h.give_guest_item(id, craft::PLANKS, 1);
    h.give_guest_item(id, craft::LOG, 1);
    settle(&mut [&mut h, &mut g]);
    let before = g.inv.clone();
    for recipe in [u16::MAX, 2, 16] {
        g.send_inv_action(net::InvAction::Craft { recipe });
    }
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv, before);
    g.open_inventory(crate::game::inv_ui::InvFocus::Craft);
    g.choose_pattern(0);
    g.inv_key(winit::keyboard::KeyCode::Enter);
    settle(&mut [&mut h, &mut g]);
    let Role::Host(host) = &h.role else { unreachable!() };
    assert_eq!(host.clients[0].inv, g.inv);
    assert_eq!(g.inv.count(craft::LOG), 0);
    assert_eq!(g.inv.count(craft::PLANKS), 5);
}

#[test]
fn the_host_checks_and_moves_a_guests_sling_stones() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g1 = join(&mut h, &addr, "Alice", flat_world());
    step_all(&mut [&mut h, &mut g1], 20);
    let gid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(gid, craft::SLING, 1);
    h.give_guest_item(gid, craft::SLING_STONE, 2);
    let up = g1.player.up();
    let ahead = (up + planet::tangent_frame(up).0 * 0.025).normalize();
    let mi = h.realm.mobs.spawn(&h.realm.world, Kind::Cow, ahead, 101.01);
    let mid = h.realm.mobs.list[mi].id;
    step_all(&mut [&mut h, &mut g1], 20);
    let send = |g: &mut Game, h: &Game, slot: u8, from: Vec3| {
        let m = &h.realm.mobs.list[h.realm.mobs.index_of(mid).unwrap()];
        let aim = m.body.world_at(h.realm.world.spec(), m.body.height * 0.5) - from;
        if let Role::Guest(c) = &mut g.role {
            c.conn.send(&Msg::Shoot { slot, from: from.into(), aim: aim.into(), power: 1.0 });
        }
    };
    let eye = g1.player.eye_world(h.realm.world.spec());
    // refused: an empty slot, and a start far from the guest
    send(&mut g1, &h, 5, eye);
    send(&mut g1, &h, 0, eye + up * 20.0);
    step_all(&mut [&mut h, &mut g1], 30);
    assert_eq!(mob_health(&h, mid), Some(Kind::Cow.def().health));
    assert_eq!(g1.inv.count(craft::SLING_STONE), 2);
    // a real throw: the host takes the stone and decides the hit
    send(&mut g1, &h, 0, eye);
    step_all(&mut [&mut h, &mut g1], 40);
    let hit = Kind::Cow.def().health - crate::defs::shots::Shot::SlingStone.def().damage;
    assert_eq!(mob_health(&h, mid), Some(hit));
    // guests draw creatures a little behind the host, by the clock
    let t = Instant::now();
    while mob_health(&g1, mid) != Some(hit) && t.elapsed() < Duration::from_secs(3) {
        step_all(&mut [&mut h, &mut g1], 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(mob_health(&g1, mid), Some(hit), "the guest sees the host's result");
    assert_eq!(g1.inv.count(craft::SLING_STONE), 1);
    assert!(h.realm.shots.list.is_empty() && g1.realm.shots.list.is_empty());
}

#[test]
fn the_host_applies_a_guests_armour_and_everyone_sees_it_worn() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g1 = join(&mut h, &addr, "Alice", flat_world());
    step_all(&mut [&mut h, &mut g1], 20);
    let gid = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(gid, craft::IRON_CUIRASS, 1);
    h.inv.add(craft::GLIMMER_HELM, 1);
    step_all(&mut [&mut h, &mut g1], 10);
    // the guest puts it on with the right button; the host keeps the inventory
    g1.hotbar = 0;
    g1.pending_place = true;
    h.hotbar = h.inv.find_in_hotbar(craft::GLIMMER_HELM).unwrap();
    h.pending_place = true;
    step_all(&mut [&mut h, &mut g1], 20);
    let body = craft::armour_slot(craft::ArmourSlot::Body);
    let host_copy = |h: &Game| match &h.role {
        Role::Host(x) => x.clients[0].inv.clone(),
        _ => unreachable!(),
    };
    assert_eq!(host_copy(&h).worn()[1], craft::IRON_CUIRASS);
    assert_eq!(g1.inv.worn()[1], craft::IRON_CUIRASS);
    // a hit on the guest is reduced and wears the cuirass
    let before = g1.player.health;
    h.hurt_guest(gid, combat::Blow { damage: 10.0, knockback: 0.0, from: h.player.up() });
    step_all(&mut [&mut h, &mut g1], 20);
    let cut = 6.0 * combat::RULES.armour_per_point;
    assert!((before - g1.player.health - 10.0 * (1.0 - cut)).abs() < 1e-3, "took {}", before - g1.player.health);
    let full = craft::IRON_CUIRASS.def().durability;
    assert_eq!(host_copy(&h).slot(body).unwrap().durability, full - 1);
    assert_eq!(g1.inv.slot(body).unwrap().durability, full - 1, "the guest's copy follows");
    // each sees the other's armour on their figure
    let t = Instant::now();
    let seen = |g: &Game, id: u16| g.remotes.iter().find(|r| r.id == id).map(|r| r.armour);
    while (seen(&h, gid).map(|a| a[1]) != Some(craft::IRON_CUIRASS) || seen(&g1, 0).map(|a| a[0]) != Some(craft::GLIMMER_HELM))
        && t.elapsed() < Duration::from_secs(3)
    {
        step_all(&mut [&mut h, &mut g1], 1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(seen(&h, gid).unwrap()[1], craft::IRON_CUIRASS);
    assert_eq!(seen(&g1, 0).unwrap()[0], craft::GLIMMER_HELM);
}

#[test]
fn only_a_creative_host_grants_palette_stacks() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for creative in [false, true] {
        let (mut h, addr) = host();
        h.creative = creative;
        let mut g = join(&mut h, &addr, "Builder", flat_world());
        assert_eq!(g.creative, creative);
        settle(&mut [&mut h, &mut g]);
        g.send_inv_action(net::InvAction::Stock { slot: 4, item: craft::BRICK.0 });
        settle(&mut [&mut h, &mut g]);
        assert_eq!(g.inv.slot(4).is_some(), creative);
        use winit::keyboard::KeyCode::{KeyG, KeyI};
        assert!(!g.creative_key(KeyG));
        assert!(!g.creative_key(KeyI));
        if creative {
            step_all(&mut [&mut h, &mut g], 12);
            let tile = g.realm.world.grid.locate(g.ahead(3., 0.));
            g.hotbar = 4;
            g.target = Some(((tile, 100), Some((tile, 101))));
            g.pending_place = true;
            g.place_block();
            settle(&mut [&mut h, &mut g]);
            assert_eq!(h.realm.world.get(tile, 101), world::BRICK);
            assert_eq!(g.inv.slot(4), craft::Stack::new(craft::BRICK, 64));
            g.target = Some(((tile, 101), None));
            g.pending_attack = true;
            g.attack(crate::game::STEP);
            settle(&mut [&mut h, &mut g]);
            assert_eq!(h.realm.world.get(tile, 101), world::AIR);
            assert!(h.realm.drops.list.is_empty());
            g.send_inv_action(net::InvAction::Stock { slot: 4, item: craft::CALL_CINDERMITE.0 });
            settle(&mut [&mut h, &mut g]);
            g.target = Some(((tile, 100), Some((tile, 101))));
            g.pending_place = true;
            g.place_block();
            settle(&mut [&mut h, &mut g]);
            assert!(h.realm.mobs.list.iter().any(|m| m.state.kind == Kind::Cindermite));
            assert!(h.creative_key(KeyI));
            settle(&mut [&mut h, &mut g]);
            assert_eq!(g.realm.weather.forced, Some(world::weather::Precip::Snow));
        }
        assert!(h.creative_key(KeyG));
        settle(&mut [&mut h, &mut g]);
        assert_eq!(g.creative, !creative);
    }
}

#[test]
fn shared_container_syncs_between_host_and_guest_checks_reach_and_drops_on_break() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Keeper", flat_world());
    settle(&mut [&mut h, &mut g]);
    let near = g.realm.world.grid.locate(g.ahead(2.0, 0.0));
    let far = g.realm.world.grid.locate(g.ahead(18.0, 0.0));
    h.realm.world.set_edit(near, 101, world::CRATE);
    h.realm.world.set_edit(far, 101, world::CRATE);
    h.give_guest_item(1, craft::IRON_BAR, 6);
    settle(&mut [&mut h, &mut g]);
    // Guest cannot open a crate out of reach.
    g.open_storage((far, 101));
    settle(&mut [&mut h, &mut g]);
    assert!(g.inv_ui.store.is_none(), "far container must stay closed");
    // Both host and guest open the near crate.
    h.open_storage((near, 101));
    g.open_storage((near, 101));
    settle(&mut [&mut h, &mut g]);
    assert!(h.inv_ui.store.is_some() && g.inv_ui.store.is_some());
    // Guest quick-moves 6 iron bars into the crate; host sees them live.
    let slot = g.inv.find_in_hotbar(craft::IRON_BAR).unwrap();
    assert!(g.store_op(net::StoreOp::QuickMove { slot: slot as u8 }));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.inv_ui.store.as_ref().unwrap().slots[0], craft::Stack::new(craft::IRON_BAR, 6));
    assert_eq!(g.inv.count(craft::IRON_BAR), 0);
    // Host splits 3 iron bars into its own inventory; guest sees 3 remaining.
    let b0 = craft::SLOTS as u8;
    assert!(h.store_op(net::StoreOp::Split { from: b0, to: 0 }));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.inv.count(craft::IRON_BAR), 3);
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[0], craft::Stack::new(craft::IRON_BAR, 3));
    // Breaking the crate drops the remaining 3 iron bars and closes both UIs.
    h.drop_storage((near, 101), world::CRATE, h.player.up());
    h.realm.world.set_edit(near, 101, world::AIR);
    settle(&mut [&mut h, &mut g]);
    assert!(h.inv_ui.store.is_none() && g.inv_ui.store.is_none());
    assert!(h.realm.drops.list.iter().any(|d| d.state.stack == craft::Stack::new(craft::IRON_BAR, 3).unwrap()));
}

#[test]
fn guests_receive_world_rules_on_join_and_change() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    h.set_rules(255);
    h.stats.add("Mira",0,9);
    let mut g = join(&mut h,&addr,"Mira",flat_world());
    settle(&mut [&mut h,&mut g]);
    assert!(g.pvp && !g.rules.hostiles());
    assert_eq!(g.stats.for_name("")[0],9);
    h.set_rules(127 | 3<<8);
    settle(&mut [&mut h,&mut g]);
    assert!(!g.pvp && g.rules.damage()>1.);
    h.admin("/kick Mira");
    assert!(matches!(&h.role,Role::Host(h) if h.clients.is_empty()));
}
