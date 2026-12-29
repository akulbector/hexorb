//! Beds, farming, eating, light and barter between a host and its guests.

use super::tests::*;
use super::*;

#[test]
fn beds_set_spawn_points_and_the_night_passes_when_everyone_sleeps() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Erin", flat_world());
    let ring = h.realm.world.grid.ring(h.player.body.tile, 3);
    let (hb, gb) = ((ring[8], 101), (ring[12], 101));
    h.change_block(hb.0, hb.1, world::BED);
    h.change_block(gb.0, gb.1, world::BED);
    h.time = crate::game::noon_at(h.spawn.0) + crate::game::DAY_LENGTH * 0.5;
    step_all(&mut [&mut h, &mut g], 30);
    assert!(h.is_night() && g.is_night());
    // the host alone in bed: the night goes on
    h.use_bed(hb);
    assert!(h.sleeping);
    step_all(&mut [&mut h, &mut g], 150);
    assert!(h.sleeping && h.is_night(), "one of two asleep");
    assert_eq!(h.sleep_count(), (1, 2));
    let old = g.spawn;
    g.use_bed(hb);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.message.0, "Bed taken");
    assert_eq!(g.spawn, old);
    // both asleep: morning comes for both and they wake
    g.use_bed(gb);
    let t = Instant::now();
    while (h.is_night() || g.is_night()) && t.elapsed() < Duration::from_secs(5) {
        step_all(&mut [&mut h, &mut g], 1);
        std::thread::sleep(Duration::from_millis(2));
    }
    step_all(&mut [&mut h, &mut g], 2);
    assert!(!h.is_night() && !g.is_night(), "morning for everyone");
    assert!(!h.sleeping && !g.sleeping);
    // each comes back at their own bed
    let top = |w: &World, (t, k): (u32, i32)| (w.grid.center(t), k as f32 + 1.01);
    assert_eq!(h.spawn, top(&h.realm.world, hb));
    assert_eq!(g.spawn, top(&g.realm.world, gb));
    h.respawn();
    assert!(h.realm.world.spec().blocks_between(h.player.body.dir, top(&h.realm.world, hb).0) < 0.01);
    // the host keeps the guest's bed for when they come back
    g.guest_leave();
    drop(g);
    step_all(&mut [&mut h], 5);
    let g = join(&mut h, &addr, "erin", flat_world());
    assert_eq!(g.spawn, top(&g.realm.world, gb));
    assert!(h.all_player_saves().iter().any(|(n, s)| n == "Erin" && s.spawn.is_some()));
}

#[test]
fn only_the_host_can_till_and_sow_with_real_tools_and_seeds() {
    let _lock = NET_LOCK.lock().unwrap();
    let (mut h,addr)=host();
    let mut g=join(&mut h,&addr,"Grower",flat_world());
    step_all(&mut [&mut h,&mut g],5);
    let t=g.player.body.tile;
    let cell=g.realm.world.cell_index(t,100);
    let use_at=|g:&mut Game,slot|g.send_inv_action(net::InvAction::Use{slot,cell});
    use_at(&mut g,0);
    settle(&mut [&mut h,&mut g]);
    assert_eq!(h.realm.world.get(t,100),world::GRASS);
    h.give_guest_item(1,craft::WOOD_HOE,1);
    h.give_guest_item(1,craft::SEEDS,1);
    settle(&mut [&mut h,&mut g]);
    use_at(&mut g,0);
    use_at(&mut g,1);
    assert_eq!(g.realm.world.get(t,100),world::GRASS);
    settle(&mut [&mut h,&mut g]);
    for game in [&h,&g] {
        assert_eq!(game.realm.world.get(t,100),world::TILLED);
        assert_eq!(game.realm.world.get(t,101),world::GRAIN);
    }
    assert_eq!(g.inv.count(craft::SEEDS),0);
    h.realm.world.set_edit(t,101,world::Voxel::new(world::GRAIN,3));
    settle(&mut [&mut h,&mut g]);
    assert_eq!(g.realm.world.voxel(t,101).state(),3);
    g.change_block(t,101,world::AIR);
    settle(&mut [&mut h,&mut g]);
    assert!(h.realm.drops.list.iter().any(|d|d.state.stack.item==craft::GRAIN));
    assert!(h.realm.drops.list.iter().any(|d|d.state.stack.item==craft::SEEDS));
}

#[test]
fn the_host_times_eating_and_ignores_claimed_food() {
    let _lock=NET_LOCK.lock().unwrap();
    let (mut h,addr)=host();
    let mut g=join(&mut h,&addr,"Hungry",flat_world());
    h.give_guest_item(1,craft::LOAF,2);
    if let Role::Host(host)=&mut h.role {host.clients[0].needs.vitals.food=36.;}
    g.needs.vitals.food=98.;
    g.mouse_right=true;
    step_all(&mut [&mut h,&mut g],30);
    assert_eq!(g.inv.count(craft::LOAF),2);
    assert!(g.needs.vitals.food<37.);
    step_all(&mut [&mut h,&mut g],40);
    assert_eq!(g.inv.count(craft::LOAF),1);
    assert!((56. ..58.).contains(&g.needs.vitals.food));
}

#[test]
fn a_guest_works_out_the_same_light_as_the_host() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let lit = || {
        let mut w = flat_world();
        w.relight();
        w
    };
    let (mut h, addr) = host_of(lit());
    let t0 = h.player.body.tile;
    let ring = h.realm.world.grid.ring(t0, 9);
    // a roofed hall with a lamp in it, built before the guest joins
    for &t in &ring[30..] {
        h.realm.world.set_edit(t, 104, world::STONE);
    }
    h.realm.world.set_edit(ring[40], 101, world::LAMP);
    let mut g = join(&mut h, &addr, "Alice", lit());
    step_all(&mut [&mut h, &mut g], 20);
    // then a torch the guest puts on the floor and a hole the host opens in the roof
    let id = match &h.role {
        Role::Host(x) => x.clients[0].id,
        _ => unreachable!(),
    };
    h.give_guest_item(id, craft::PITCH_TORCH, 1);
    step_all(&mut [&mut h, &mut g], 10);
    g.hotbar = 0;
    g.inv.take_from_slot(0, 1);
    g.change_block(ring[70], 101, world::Voxel::new(world::PITCH_TORCH, 0));
    h.change_block(ring[100], 104, world::AIR);
    step_all(&mut [&mut h, &mut g], 30);
    settle(&mut [&mut h, &mut g]);
    step_all(&mut [&mut h, &mut g], 5);
    assert_eq!(g.realm.world.get(ring[70], 101), world::PITCH_TORCH);
    assert_eq!(g.realm.world.block_light(ring[70], 101), 13);
    assert_eq!((h.realm.world.light_pending(), g.realm.world.light_pending()), (0, 0));
    assert!(ring[30..].iter().any(|&t| h.realm.world.sky_light(t, 101) < 14), "the roof shades the hall");
    for t in h.realm.world.grid.ring(t0, 14) {
        for k in 96..110 {
            assert_eq!(h.realm.world.light(t, k), g.realm.world.light(t, k), "cell ({t}, {k})");
        }
    }
}

#[test]
fn host_requotes_each_guest_offer_before_moving_goods(){
    let _lock=NET_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    let (mut h,addr)=host();
    let mut g=join(&mut h,&addr,"Tess",flat_world());
    let Role::Host(host)=&h.role else{unreachable!()};
    let player=host.clients[0].id;
    let p=&g.player.body;
    let i=h.realm.mobs.spawn(&h.realm.world,Kind::CordSpinner,p.dir,p.y);
    let id=h.realm.mobs.list[i].id;
    let t=p.tile;
    h.realm.courts.records.insert(t,crate::game::court::Court{
        people:[id,100,101,102,103,104,0],food:3,lenses:0,stock:[4;6],restock:0.,growth:0.,
        standing:Default::default(),biome:world::biomes::MEADOW,alarm_timer:0.,favor_timer:0.,rest_until:0.
    });
    h.give_guest_item(player,craft::WOOL,8);
    settle(&mut [&mut h,&mut g]);
    for (id,give) in [(999,4),(id,1),(id,4),(id,4)]{
        g.send_inv_action(net::InvAction::Barter{id,row:0,give});
    }
    // the guest watches for the goods, which arrive with the host's answer
    g.inv_ui.deal_watch=Some((craft::LOOP_LINE,0,3.0));
    settle(&mut [&mut h,&mut g]);
    g.step_deal(crate::game::STEP);
    assert!(g.inv_ui.deal_flash>0.,"the guest sees the trade go through");
    assert_eq!(g.inv.count(craft::LOOP_LINE),1);
    assert_eq!(g.inv.count(craft::WOOL),4);
    assert_eq!(g.realm.courts.records[&t].stock[0],3);
    assert_eq!(h.realm.courts.records[&t].score("tess"),1);
}

#[test]
fn guest_sprint_costs_food_and_the_host_checks_the_threshold() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Runner", flat_world());
    g.grabbed = true;
    step_all(&mut [&mut h, &mut g], 10);
    let start = g.player.up();
    g.keys.extend([winit::keyboard::KeyCode::KeyW, winit::keyboard::KeyCode::ControlLeft]);
    step_all(&mut [&mut h, &mut g], 120);
    settle(&mut [&mut h, &mut g]);
    let Role::Host(host) = &mut h.role else { unreachable!() };
    let c = &mut host.clients[0];
    let dir = c.body.as_ref().unwrap().dir;
    let radius = h.realm.world.spec().r_sea;
    assert!((dir - start).length() * radius > 10.);
    assert!((dir - g.player.up()).length() * radius < 0.3);
    assert!(c.needs.vitals.food < 99.6);
    c.needs.vitals.food = 70.;
    let mut forged = g.net_player(c.id);
    forged.activity |= crate::game::survival::RUN;
    assert!(c.accept_movement(&h.realm.world, &mut forged, dir, false, false));
    assert_eq!(forged.activity & crate::game::survival::RUN, 0);
    assert!(!c.accept_movement(&h.realm.world, &mut forged, -dir, false, false));
}

#[test]
fn guest_wakes_a_resident_counts_sleepers_and_keeps_the_bed() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Visitor", flat_world());
    let ring = h.realm.world.grid.ring(h.player.body.tile, 3);
    let bed = (ring[9], 101);
    let other = (ring[14], 101);
    for (t, k) in [bed, other] { h.change_block(t, k, world::BED); }
    h.time = crate::game::noon_at(h.player.up());
    step_all(&mut [&mut h, &mut g], 15);
    g.use_bed(other);
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.message.0, "Not night yet");
    assert_eq!(g.spawn.0, h.realm.world.grid.center(other.0));
    h.time += crate::game::DAY_LENGTH * 0.5;
    step_all(&mut [&mut h, &mut g], 15);
    let w = &h.realm.world;
    let i = h.realm.mobs.spawn(w, crate::defs::creatures::JOBS[0], w.grid.center(bed.0), 102.);
    h.realm.mobs.list[i].state.charge = 1.;
    settle(&mut [&mut h, &mut g]);
    g.target_mob = g.realm.mobs.index_of(h.realm.mobs.list[i].id);
    assert_eq!(g.resident_bed(), Some(bed));
    g.pending_place = true;
    g.place_block();
    assert!(!g.sleeping);
    settle(&mut [&mut h, &mut g]);
    assert!(g.sleeping && !h.realm.mobs.list[i].asleep());
    assert_ne!(h.realm.mobs.list[i].body.tile, bed.0);
    step_all(&mut [&mut h, &mut g], 15);
    assert_eq!(g.sleep_count(), (1, 2));
    assert_eq!(h.sleep_count(), (1, 2));
    let old = h.spawn;
    h.use_bed(bed);
    assert_eq!(h.message.0, "Bed taken");
    assert_eq!(h.spawn, old);
    h.use_bed(other);
    step_all(&mut [&mut h, &mut g], 115);
    assert!(!h.sleeping && !g.sleeping && !h.is_night() && !g.is_night());
}

#[test]
fn remote_legs_swing_faster_over_the_same_time_when_sprinting() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(flat_world(), opts());
    let world = &game.realm.world;
    let swing = |speed: f32| {
        let mut view = RemoteView::new(1, "Runner");
        let mut pose = Pose::of_player(&game.net_player(1));
        pose.pos = Vec3::Y * world.spec().r_sea;
        view.update(world, &pose);
        pose.pos.x += speed * 0.1;
        view.update(world, &pose);
        view.walk
    };
    let walk = swing(crate::player::WALK_SPEED);
    let sprint = swing(crate::player::SPRINT_SPEED);
    assert!(walk > 0. && (sprint / walk - 1.3).abs() < 0.01);
}

#[test]
fn a_remote_player_moving_in_water_swims_and_one_on_land_stands() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(flat_world(), opts());
    let world = &game.realm.world;
    let swim = |flags: u8| {
        let mut view = RemoteView::new(1, "Swimmer");
        let mut pose = Pose::of_player(&game.net_player(1));
        pose.pos = Vec3::Y * world.spec().r_sea;
        pose.flags = flags;
        for _ in 0..40 {
            view.update(world, &pose);
            pose.pos.x += 0.05;
        }
        view.swim
    };
    assert!(swim(1 << super::WATER_BIT) > 0.9);
    assert!(swim(0) < 0.01);
}

#[test]
fn a_remote_player_gliding_spreads_the_sailwing_and_one_falling_does_not() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let game = Game::new(flat_world(), opts());
    let world = &game.realm.world;
    let glide = |activity: u8| {
        let mut p = game.net_player(1);
        p.activity = activity;
        let frame = crate::net::Msg::PlayerState { t: 0., p }.encode();
        let Ok(crate::net::Msg::PlayerState { p, .. }) = crate::net::Msg::decode(&frame[4..]) else {
            panic!("a gliding player's state decodes");
        };
        let mut view = RemoteView::new(1, "Glider");
        let pose = Pose::of_player(&p);
        for _ in 0..40 {
            view.update(world, &pose);
        }
        view.glide
    };
    assert!(glide(crate::game::survival::GLIDE) > 0.9);
    assert!(glide(0) < 0.01);
}

#[test]
fn a_crate_stack_two_players_pick_at_once_goes_to_one_and_the_other_lets_go() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Racer", flat_world());
    settle(&mut [&mut h, &mut g]);
    let near = g.realm.world.grid.locate(g.ahead(2.0, 0.0));
    h.realm.world.set_edit(near, 101, world::CRATE);
    h.realm.storage.ensure((near, 101), 18).slots[0] = craft::Stack::new(craft::IRON_BAR, 5);
    settle(&mut [&mut h, &mut g]);
    h.open_storage((near, 101));
    g.open_storage((near, 101));
    settle(&mut [&mut h, &mut g]);
    assert!(h.inv_ui.store.is_some() && g.inv_ui.store.is_some());
    let first = craft::SLOTS;
    let hx = (0..craft::INV_SLOTS).find(|&i| h.inv.slot(i).is_none()).unwrap();
    let gx = (0..craft::INV_SLOTS).find(|&i| g.inv.slot(i).is_none()).unwrap();
    // Both pick the stack, then both put it in their pack in the same frame.
    h.inv_ui.held = Some((first, false));
    g.inv_ui.held = Some((first, false));
    h.store_op(net::StoreOp::MoveOrSwap { from: first as u8, to: hx as u8 });
    g.store_op(net::StoreOp::MoveOrSwap { from: first as u8, to: gx as u8 });
    assert_eq!(g.inv.count(craft::IRON_BAR), 0, "the guest shows nothing before the host answers");
    settle(&mut [&mut h, &mut g]);
    assert_eq!(h.inv.count(craft::IRON_BAR), 5);
    assert_eq!(g.inv.count(craft::IRON_BAR), 0);
    assert_eq!(g.inv_ui.store.as_ref().unwrap().slots[0], None);
    // A guest still holding the stack when it went lets go of it.
    h.realm.storage.ensure((near, 101), 18).slots[1] = craft::Stack::new(craft::COPPER_BAR, 2);
    h.store_op(net::StoreOp::QuickMove { slot: hx as u8 });
    settle(&mut [&mut h, &mut g]);
    g.inv_ui.held = Some((first, false));
    h.store_op(net::StoreOp::QuickMove { slot: first as u8 });
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv_ui.held, None);
}

#[test]
fn pause_menu_keeps_lan_running_closes_on_hit_and_host_shutdown_disconnects_guest() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Bob", flat_world());
    h.safe = 0.0;
    g.safe = 0.0;

    h.open_pause();
    g.open_pause();
    assert!(!h.is_paused() && !g.is_paused(), "LAN host and guest never pause");
    let ht0 = h.time;
    let gt0 = g.time;
    step_all(&mut [&mut h, &mut g], 20);
    assert!(h.time > ht0 && g.time > gt0, "LAN world keeps running with pause menu open");

    h.hurt(2.0, None);
    assert!(!h.pause_open && h.regrab, "hit closes host pause menu");
    g.hurt(2.0, None);
    assert!(!g.pause_open && g.regrab, "hit closes guest pause menu");

    h.host_shutdown();
    settle(&mut [&mut h, &mut g]);
    assert!(g.lost_reason().is_some(), "guest sees disconnected screen when host leaves");
}

#[test]
fn a_guest_flips_a_lever_and_both_see_the_door_it_is_wired_to_open() {
    let _l = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Wren", flat_world());
    settle(&mut [&mut h, &mut g]);
    let start = g.realm.world.grid.locate(g.ahead(2.0, 0.0));
    let l = crate::game::signal::tests::line(&h.realm.world, start, 6);
    h.realm.world.set_edit(l[0], 101, world::LEVER);
    for &t in &l[1..5] {
        h.realm.world.set_edit(t, 101, world::WIRE);
    }
    h.realm.world.set_edit(l[5], 101, world::GATE);
    settle(&mut [&mut h, &mut g]);
    g.target = Some(((l[0], 101), None));
    assert!(g.use_field());
    step_all(&mut [&mut h, &mut g], 10);
    settle(&mut [&mut h, &mut g]);
    let open = world::Voxel::new(world::GATE, 1);
    assert_eq!((h.realm.world.voxel(l[5], 101), g.realm.world.voxel(l[5], 101)), (open, open));
    assert_eq!(g.realm.world.voxel(l[0], 101), world::Voxel::new(world::LEVER, 1));
}

#[test]
fn bench_spending_uses_the_hosts_points_and_gear() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h,addr) = host();
    let mut g = join(&mut h,&addr,"Jo",flat_world());
    let t = g.player.body.tile;
    h.change_block(t,101,world::FACET_BENCH);
    let cell = h.realm.world.cell_index(t,101);
    let action = net::InvAction::Imprint{cell,slot:0,offer:0};
    let Role::Host(host) = &mut h.role else { unreachable!() };
    let c = &mut host.clients[0];
    c.inv = craft::Inventory::new();
    c.inv.add(craft::IRON_PICK,1);
    c.inv.add(craft::STAR_GRIT,2);
    c.sync_inventory();
    g.needs.vitals.xp = 500;
    g.send_inv_action(action);
    settle(&mut [&mut h,&mut g]);
    assert!(g.inv.slot(0).unwrap().mark.is_none());
    let Role::Host(host) = &mut h.role else { unreachable!() };
    host.clients[0].needs.vitals.xp = 120;
    g.send_inv_action(action);
    g.send_inv_action(action);
    settle(&mut [&mut h,&mut g]);
    let mark = g.inv.slot(0).unwrap().mark.unwrap();
    assert_eq!(g.needs.vitals.xp,120-24*mark.cost());
    assert_eq!(g.inv.count(craft::STAR_GRIT),1);
    let bad = Msg::InvAction{action:net::InvAction::Imprint{cell,slot:255,offer:3}};
    assert!(Msg::decode(&bad.encode()[4..]).is_err());
}

#[test]
fn mending_and_naming_happen_on_the_host_and_reach_the_guest() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h,addr) = host();
    let mut g = join(&mut h,&addr,"Jo",flat_world());
    let t = g.player.body.tile;
    h.change_block(t,101,world::MENDING_BENCH);
    let cell = h.realm.world.cell_index(t,101);
    let Role::Host(host) = &mut h.role else { unreachable!() };
    let c = &mut host.clients[0];
    c.inv = craft::Inventory::new();
    c.inv.add_stack(craft::Stack::with_durability(craft::IRON_SWORD,1,20).unwrap());
    c.inv.add_stack(craft::Stack::with_durability(craft::IRON_SWORD,1,30).unwrap());
    c.sync_inventory();
    let name = craft::mend::item_name("Ember tooth").unwrap();
    g.send_inv_action(net::InvAction::NameItem{cell:cell+1,slot:0,name});
    settle(&mut [&mut h,&mut g]);
    assert!(g.inv.slot(0).unwrap().name.is_empty(), "no bench in that cell");
    g.send_inv_action(net::InvAction::NameItem{cell,slot:0,name});
    g.send_inv_action(net::InvAction::Mend{cell,a:0,b:1});
    settle(&mut [&mut h,&mut g]);
    let sword = g.inv.slot(0).unwrap();
    assert_eq!((sword.name, sword.durability, g.inv.slot(1)), (name, 50+13, None));
    for action in [net::InvAction::NameItem{cell,slot:3,name}, net::InvAction::Mend{cell,a:2,b:40}] {
        let msg = Msg::InvAction{action};
        assert!(matches!(Msg::decode(&msg.encode()[4..]), Ok(Msg::InvAction{action:a}) if a == action));
    }
    for bad in [net::InvAction::NameItem{cell,slot:41,name}, net::InvAction::Mend{cell,a:2,b:2}] {
        assert!(Msg::decode(&Msg::InvAction{action:bad}.encode()[4..]).is_err());
    }
    let mut long = Msg::InvAction{action:net::InvAction::NameItem{cell,slot:0,name}}.encode();
    let at = long.len()-name.as_str().len()-2;
    long.truncate(at);
    long.extend_from_slice(&21u16.to_le_bytes());
    long.extend_from_slice(&[b'a';21]);
    assert!(Msg::decode(&long[4..]).is_err(), "names longer than 20 are refused");
}

#[test]
fn host_relays_clean_chat_once_and_denies_guest_commands() {
    use winit::keyboard::KeyCode;
    use crate::text::Hud;
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h,addr) = host();
    let mut g = join(&mut h,&addr,"Jo",flat_world());
    settle(&mut [&mut h,&mut g]);
    let Role::Guest(client) = &mut g.role else { unreachable!() };
    client.conn.send(&Msg::Chat("Hello\nworld".into()));
    client.conn.send(&Msg::Chat("spam".into()));
    settle(&mut [&mut h,&mut g]);
    for player in [&mut h,&mut g] {
        player.open_chat();
        let mut hud = Hud::from_buf(Vec::new(),800.,600.);
        hud.labels = Some(Vec::new());
        player.paint_hud(&mut hud);
        let labels = hud.labels.unwrap();
        assert!(labels.iter().any(|(_,s)| s=="Jo: Helloworld"));
        assert!(!labels.iter().any(|(_,s)| s.contains("spam")));
    }
    g.creative = true;
    let before = g.time;
    g.type_line(KeyCode::Slash,"/time night");
    g.type_line(KeyCode::Enter,"");
    assert_eq!(g.time,before);
}

#[test]
fn known_courts_sync_to_guests_on_join_and_discovery() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let t0 = h.realm.world.tiles().next().unwrap();
    h.known_courts.insert(t0);
    let mut g = join(&mut h, &addr, "Mara", flat_world());
    settle(&mut [&mut h, &mut g]);
    assert!(g.known_courts.contains(&t0), "guest receives known courts on join");
    let w = World::generate(crate::planet::Grid::new(crate::planet::PlanetSpec::default_size()), crate::game::SEED, 4);
    let site = w.loaded_regions().find_map(|r| w.region(r)?.sites.first().copied()).unwrap();
    let t1 = site.tile(&w.grid.lat, (0, 0));
    let r = crate::planet::Grid::region_of(t1);
    h.realm.world.region_mut(r).unwrap().sites.push(site);
    h.player = crate::player::Player::new(&h.realm.world, h.realm.world.grid.center(t1), 101.0);
    h.update_known_courts();
    settle(&mut [&mut h, &mut g]);
    assert!(h.known_courts.contains(&t1));
    assert!(g.known_courts.contains(&t1), "guest receives newly discovered court");
}

#[test]
fn charts_sync_to_guests_on_join_explore_and_copy() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    h.inv.add(craft::CHART, 1);
    h.hotbar = 0;
    h.step_held_maps();
    let id = h.inv.slot(0).unwrap().map_id;
    assert_ne!(id, 0, "holding a chart binds a chart id");
    let before = h.realm.world.maps.get(id).unwrap().explored_count();
    assert!(before > 0);

    // Guest joins and receives the existing chart.
    let mut g = join(&mut h, &addr, "Nora", flat_world());
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.realm.world.maps.get(id).map(|c| c.explored_count()), Some(before));

    // Host moves slightly and explores more; guest receives the live patch.
    let next_dir = (h.player.up() + h.player.right() * 0.08).normalize();
    h.player = crate::player::Player::new(&h.realm.world, next_dir, h.player.body.y);
    for _ in 0..4 {
        h.step_held_maps();
    }
    settle(&mut [&mut h, &mut g]);
    let after = h.realm.world.maps.get(id).unwrap().explored_count();
    assert!(after > before, "host explored additional chart pixels");
    assert_eq!(g.realm.world.maps.get(id).map(|c| c.explored_count()), Some(after), "guest synced chart patches");

    // Copying a chart with Reed paper preserves its chart id for both copies.
    h.inv.add(craft::REED_PAPER, 1);
    let copy_idx = craft::RECIPES
        .iter()
        .position(|r| r.output.0 == craft::CHART && r.output.1 == 2)
        .expect("copy recipe for Waychart");
    assert!(h.inv.craft_with(&craft::RECIPES[copy_idx], |_| true).is_ok());
    let copies: Vec<u16> = h
        .inv
        .slots()
        .iter()
        .flatten()
        .filter(|s| s.item == craft::CHART)
        .map(|s| s.map_id)
        .collect();
    assert_eq!(copies, vec![id, id]);
}

#[test]
fn the_host_times_a_drink_and_sends_the_dose_and_empty_flask() {
    use crate::effects::Effect::Spring;
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Brewer", flat_world());
    let tonic = craft::tonics::plain(Spring);
    h.give_guest_item(1, tonic, 1);
    settle(&mut [&mut h, &mut g]);
    g.mouse_right = true;
    step_all(&mut [&mut h, &mut g], 30);
    assert_eq!(g.inv.count(tonic), 1);
    step_all(&mut [&mut h, &mut g], 50);
    assert_eq!(g.inv.count(craft::FLASK_EMPTY), 1);
    assert!(g.needs.vitals.effects.dose(Spring).left > 38.);
}

#[test]
fn guests_can_publish_and_share_a_book_but_cannot_rewrite_it() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Reader", flat_world());
    let book = crate::defs::loot::notes::note(1);
    let send = |g: &mut Game, book| g.send_inv_action(net::InvAction::WriteBook { slot: 0, book });
    h.give_guest_item(1, craft::BOOK, 1);
    settle(&mut [&mut h, &mut g]);
    send(&mut g, book);
    settle(&mut [&mut h, &mut g]);
    assert!(!g.inv.slot(0).unwrap().book.signed());
    h.give_guest_item(1, craft::QUILL, 1);
    settle(&mut [&mut h, &mut g]);
    send(&mut g, book);
    settle(&mut [&mut h, &mut g]);
    send(&mut g, crate::defs::loot::notes::note(2));
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.slot(0).unwrap().book, book);
    let cell = (g.realm.world.grid.locate(g.ahead(2., 0.)), 101);
    for block in [world::SHELF, world::READING_STAND] {
        h.realm.world.set_edit(cell.0, cell.1, block);
        settle(&mut [&mut h, &mut g]);
        h.open_storage(cell);
        g.open_storage(cell);
        settle(&mut [&mut h, &mut g]);
        assert!(!g.store_op(net::StoreOp::QuickMove { slot: 1 }));
        assert!(g.store_op(net::StoreOp::QuickMove { slot: 0 }));
        settle(&mut [&mut h, &mut g]);
        for game in [&h, &g] {
            let open = game.inv_ui.store.as_ref().unwrap();
            assert_eq!(open.slots.len(), block.def().storage as usize);
            assert_eq!(open.slot(0).unwrap().book, book);
            assert_eq!(game.inv_ui.reader.is_some(), block == world::READING_STAND);
        }
        assert!(g.store_op(net::StoreOp::QuickMove { slot: craft::SLOTS as u8 }));
        settle(&mut [&mut h, &mut g]);
        assert_eq!(g.inv.slot(0).unwrap().book, book);
        assert!(h.inv_ui.reader.is_none());
        h.close_craft();
        g.close_craft();
        settle(&mut [&mut h, &mut g]);
    }
}

#[test]
fn a_guest_sees_the_wayfarers_stall_and_trades_with_it() {
    let _lock = NET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut h, addr) = host();
    let mut g = join(&mut h, &addr, "Wren", flat_world());
    let Role::Host(host) = &h.role else { unreachable!() };
    let player = host.clients[0].id;
    let p = &g.player.body;
    let i = h.realm.mobs.spawn(&h.realm.world, Kind::Wayfarer, p.dir, p.y);
    let id = h.realm.mobs.list[i].id;
    let wares = crate::game::pedlar::wares(h.realm.world.seed, 0, world::biomes::MEADOW);
    h.realm.pedlar = crate::game::pedlar::Visit { next: Some(h.time + 4000.), visitor: id, packs: Vec::new(), leave_at: h.time + 400., goal: p.tile, exit: p.tile, wares };
    let ware = h.realm.pedlar.wares[0];
    h.give_guest_item(player, craft::GLIMMER, 20);
    step_all(&mut [&mut h, &mut g], 35);
    assert_eq!((g.realm.pedlar.visitor, &g.realm.pedlar.wares), (id, &h.realm.pedlar.wares), "the guest gets the stall");
    let d = crate::game::barter::Deal { id, row: 0, give: ware.price };
    assert_eq!(g.deal_quote(d).map(|q| q.offer), Some(ware.item), "and can price a deal");
    g.send_inv_action(net::InvAction::Barter { id, row: 0, give: ware.price });
    settle(&mut [&mut h, &mut g]);
    assert_eq!(g.inv.count(ware.item), u32::from(ware.count));
    assert_eq!(g.inv.count(craft::GLIMMER), 20 - u32::from(ware.price));
    assert_eq!(g.realm.pedlar.wares[0].left, ware.left - 1, "the guest sees one fewer left");
}
