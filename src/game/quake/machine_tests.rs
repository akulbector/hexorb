use super::*;

const DT: f32 = 1.0 / 60.0;
const NEAR: Sense = Sense { near: 1, dist: Some(10.0) };

/// Step until a step gives an event that `want` accepts, at most a minute.
fn until(q: &mut Quake, s: Sense, want: impl Fn(Event) -> bool) -> Event {
    for _ in 0..60 * 60 {
        if let Some(e) = q.step(DT, s)
            && want(e)
        {
            return e;
        }
    }
    panic!("no such event; phase {:?}", q.phase);
}

fn walking() -> Quake {
    let mut q = Quake::new(1);
    until(&mut q, NEAR, |e| e == Event::Walking);
    q
}

#[test]
fn it_rouses_comes_up_and_walks() {
    let mut q = Quake::new(1);
    assert_eq!(q.phase, Phase::Rousing);
    assert!(!q.up() && !q.open(), "nothing to hit under the ground");
    let mut t = 0.0;
    while q.step(DT, NEAR) != Some(Event::Roused) {
        t += DT;
    }
    assert!((t - ROUSE_SECS).abs() < 0.05, "it rouses for {ROUSE_SECS} s, took {t}");
    assert_eq!(q.phase, Phase::Emerging);
    assert_eq!(q.hurt(50.0), Event::Glanced, "it cannot be hurt while it climbs out");
    until(&mut q, NEAR, |e| e == Event::Walking);
    assert_eq!(q.phase, Phase::Walk);
}

#[test]
fn every_attack_warns_for_long_enough_before_it_lands() {
    for stage in 0..3 {
        for a in ATTACKS {
            let w = tell(a, stage);
            assert!((0.75..=1.2).contains(&w), "{a:?} at stage {stage} warns for {w} s");
        }
    }
    // a far target draws a charge; a near one a stomp
    let mut q = walking();
    assert_eq!(until(&mut q, NEAR, |e| matches!(e, Event::Told(_))), Event::Told(Attack::Charge));
    let mut t = 0.0;
    while q.step(DT, NEAR) != Some(Event::Rushed) {
        t += DT;
    }
    assert!(t >= 0.95, "the charge set off after {t} s of warning");
    let close = Sense { near: 1, dist: Some(3.0) };
    let mut q = walking();
    assert_eq!(until(&mut q, close, |e| matches!(e, Event::Told(_))), Event::Told(Attack::Stomp));
    let mut t = 0.0;
    while q.step(DT, close) != Some(Event::Landed(Attack::Stomp)) {
        t += DT;
    }
    assert!(t >= 0.9 + 0.25, "the stomp landed {t} s after its warning began");
}

#[test]
fn it_hurls_from_the_second_stage_and_charges_wind_it() {
    assert_eq!(Quake::pick(1, 0, 10.0), Attack::Charge, "no hurl at the first stage");
    assert_eq!(Quake::pick(1, 1, 10.0), Attack::Hurl);
    assert_eq!(Quake::pick(2, 1, 10.0), Attack::Charge);
    assert_eq!(Quake::pick(1, 2, 3.0), Attack::Stomp, "a player close by is stomped");
    let mut q = walking();
    until(&mut q, NEAR, |e| e == Event::Rushed);
    assert_eq!(until(&mut q, NEAR, |_| true), Event::Winded, "a charge ends winded");
    // a wall it cannot break stops the next charge at once
    until(&mut q, NEAR, |e| e == Event::Rushed);
    assert_eq!(q.stopped(), Some(Event::Winded));
    assert_eq!(q.phase, Phase::Winded);
    assert_eq!(q.stopped(), None, "only a charge stops");
}

#[test]
fn plates_soften_blows_and_a_winded_back_takes_double() {
    let mut q = walking();
    q.hurt(10.0);
    assert_eq!(q.health, BASE_HEALTH - 5.0, "half gets through its plates");
    q.phase = Phase::Winded;
    q.hurt(10.0);
    assert_eq!(q.health, BASE_HEALTH - 15.0, "winded, the full blow and as much again");
    assert_eq!(q.hurt(f32::NAN), Event::Glanced);
    assert_eq!(q.hurt(-4.0), Event::Glanced);
}

#[test]
fn it_cracks_at_each_third_of_its_health_and_falls_at_none() {
    let mut q = walking();
    // 66 % of its health left: still the first stage
    q.health = BASE_HEALTH * 0.68;
    assert_eq!(q.hurt(1.0), Event::Hurt);
    assert_eq!(q.stage(), 0);
    let e = q.hurt(BASE_HEALTH * 0.04 / 0.5);
    assert_eq!(e, Event::Cracked(1), "under two thirds it cracks");
    assert_eq!((q.phase, q.stage()), (Phase::Crack, 1));
    assert_eq!(q.hurt(100.0), Event::Glanced, "it cannot be hurt while it cracks");
    until(&mut q, NEAR, |e| e == Event::Walking);
    q.health = BASE_HEALTH / 3.0 + 1.0;
    assert_eq!(q.hurt(4.0), Event::Cracked(2), "under a third it cracks again");
    until(&mut q, NEAR, |e| e == Event::Walking);
    assert_eq!(q.hurt(1000.0), Event::Fell);
    assert_eq!(q.phase, Phase::Dying);
    assert_eq!(until(&mut q, NEAR, |_| true), Event::Died);
}

#[test]
fn with_nobody_near_it_burrows_away() {
    let mut q = walking();
    let alone = Sense::default();
    let mut t = 0.0;
    while q.step(DT, alone) != Some(Event::Burrowing) {
        t += DT;
        assert_eq!(q.phase, Phase::Walk, "with nobody to go for it walks on");
    }
    assert!((t - ALONE_SECS).abs() < 0.1, "it waits {ALONE_SECS} s, waited {t}");
    assert!(!q.fighting() && !q.open());
    assert_eq!(until(&mut q, alone, |_| true), Event::Gone);
    // a player coming back in time keeps it
    let mut q = walking();
    for _ in 0..60 * 10 {
        q.step(DT, alone);
    }
    q.step(DT, NEAR);
    assert_eq!(q.alone, 0.0);
}

#[test]
fn more_players_make_it_tougher() {
    assert_eq!(Quake::new(1).max_health, BASE_HEALTH);
    assert_eq!(Quake::new(3).max_health, BASE_HEALTH * 2.0);
    assert_eq!(Quake::new(0).fighters, 1);
}
