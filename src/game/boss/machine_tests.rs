use super::*;

const DT: f32 = 1.0 / 30.0;
const ONE: Sense = Sense { in_keep: 1, summoned: false, tethered: false };

/// Step until an event comes or `secs` pass.
fn run(k: &mut Keeper, s: Sense, secs: f32) -> Vec<Event> {
    let mut out = Vec::new();
    for _ in 0..(secs / DT).ceil() as usize {
        out.extend(k.step(DT, s));
    }
    out
}

/// Step until the keeper is in `phase`, collecting the events on the way.
fn until(k: &mut Keeper, phase: Phase) -> Vec<Event> {
    let mut out = Vec::new();
    for _ in 0..3000 {
        if k.phase == phase {
            return out;
        }
        out.extend(k.step(DT, ONE));
    }
    panic!("never reached {phase:?} from {:?}", k.phase);
}

fn awake() -> Keeper {
    let mut k = Keeper::default();
    until(&mut k, Phase::Hover);
    k
}

#[test]
fn it_wakes_when_a_player_steps_on_the_floor_and_after_a_win_only_when_summoned() {
    let mut k = Keeper::default();
    assert!(run(&mut k, Sense::default(), 5.0).is_empty(), "nobody there, it rests");
    assert_eq!(k.step(DT, ONE), Some(Event::Woke));
    assert_eq!(k.phase, Phase::Waking);
    let mut beaten = Keeper { wins: 1, ..Keeper::default() };
    assert!(run(&mut beaten, ONE, 5.0).is_empty(), "a beaten keeper waits for a key in the altar");
    assert_eq!(beaten.step(DT, Sense { summoned: true, ..ONE }), Some(Event::Woke));
}

#[test]
fn the_fight_loops_volley_volley_slam_then_brings_in_the_wave() {
    let mut k = awake();
    assert_eq!(until(&mut k, Phase::Tell(Attack::Volley)), [Event::Told(Attack::Volley)]);
    let shards = until(&mut k, Phase::Hover);
    assert_eq!(shards, [Event::Shard; 3], "three shards at the first stage");
    assert_eq!(until(&mut k, Phase::Strike(Attack::Volley)), [Event::Told(Attack::Volley), Event::Shard]);
    until(&mut k, Phase::Hover);
    assert_eq!(until(&mut k, Phase::Strike(Attack::Slam)), [Event::Told(Attack::Slam)]);
    assert_eq!(until(&mut k, Phase::Stunned), [Event::Landed], "the slam sticks it in the ground");
    assert!(k.open() && k.low());
    until(&mut k, Phase::Hover);
    assert_eq!(Keeper::pick(1, 0), Attack::Volley, "no wave at the first stage");
    assert_eq!(Keeper::pick(1, 1), Attack::Wave);
    assert_eq!(Keeper::pick(2, 2), Attack::Slam);
}

#[test]
fn every_attack_is_warned_long_enough_to_answer() {
    for a in [Attack::Volley, Attack::Slam, Attack::Wave] {
        assert!(length(Phase::Tell(a)) >= 1.0, "{a:?} is warned of for a second at least");
    }
}

#[test]
fn closed_plates_turn_blows_aside_and_an_open_core_takes_them() {
    let mut k = awake();
    let full = k.health;
    for by in [Hit::Sword, Hit::Arrow, Hit::Sling] {
        assert_eq!(k.hurt(9.0, by), Event::Glanced, "{by:?} on closed plates");
    }
    assert_eq!(k.hurt(9.0, Hit::Shard), Event::Hurt, "its own shard always bites");
    assert_eq!(k.health, full - 9.0);
    until(&mut k, Phase::Tell(Attack::Volley));
    assert_eq!(k.hurt(9.0, Hit::Arrow), Event::Hurt, "an arrow into the bright core");
    assert_eq!(k.hurt(9.0, Hit::Sword), Event::Glanced, "too high for a sword");
    assert_eq!(k.phase, Phase::Tell(Attack::Volley));
    let before = k.health;
    assert_eq!(k.hurt(9.0, Hit::Sling), Event::Stunned, "a sling stone breaks the volley off");
    assert_eq!(k.phase, Phase::Stunned);
    assert!(k.health < before);
    let before = k.health;
    assert_eq!(k.hurt(8.0, Hit::Sword), Event::Hurt);
    assert_eq!(before - k.health, 8.0 * SWORD_BONUS, "the sword does most to a stunned keeper");
}

#[test]
fn nothing_hurts_it_while_it_rests_wakes_or_sheds() {
    let mut k = Keeper::default();
    assert_eq!(k.hurt(50.0, Hit::Shard), Event::Glanced);
    k.step(DT, ONE);
    assert_eq!(k.hurt(50.0, Hit::Shard), Event::Glanced, "waking");
    assert_eq!(k.hurt(f32::NAN, Hit::Shard), Event::Glanced);
    assert_eq!(k.health, k.max_health);
}

#[test]
fn it_sheds_two_plates_at_each_third_and_falls_at_none() {
    let mut k = awake();
    assert_eq!(k.plates(), 6);
    assert_eq!(k.hurt(k.max_health * 0.4, Hit::Shard), Event::Shed(1));
    assert_eq!((k.phase, k.plates()), (Phase::Shed, 4));
    assert_eq!(k.hurt(10.0, Hit::Shard), Event::Glanced, "shedding, it cannot be hurt");
    until(&mut k, Phase::Hover);
    assert_eq!(k.hurt(k.max_health * 0.3, Hit::Shard), Event::Shed(2));
    assert_eq!(k.plates(), 2);
    until(&mut k, Phase::Hover);
    assert_eq!(k.hurt(k.max_health, Hit::Shard), Event::Fell);
    assert_eq!(k.phase, Phase::Dying);
    let events = until(&mut k, Phase::Dormant);
    assert_eq!(events, [Event::Died], "it dies once");
    assert_eq!(k.wins, 1);
    assert!(run(&mut k, ONE, 3.0).is_empty(), "and stays down");
}

#[test]
fn volleys_grow_with_the_stage() {
    let mut k = awake();
    k.hurt(k.max_health * 0.7, Hit::Shard);
    until(&mut k, Phase::Hover);
    assert_eq!(k.stage(), 2);
    until(&mut k, Phase::Tell(Attack::Volley));
    let shards = until(&mut k, Phase::Hover).iter().filter(|e| **e == Event::Shard).count();
    assert_eq!(shards, 7);
}

#[test]
fn a_pulled_tether_drags_it_down_when_it_is_up() {
    let pull = Sense { tethered: true, ..ONE };
    let mut k = awake();
    assert_eq!(k.step(DT, pull), Some(Event::Stunned));
    assert_eq!(k.phase, Phase::Stunned);
    assert_eq!(k.step(DT, pull), None, "already down");
    let mut resting = Keeper::default();
    assert_eq!(resting.step(DT, Sense { in_keep: 0, ..pull }), None);
    assert_eq!(resting.phase, Phase::Dormant);
}

#[test]
fn it_scales_mildly_with_the_players_and_grows_when_more_come() {
    assert_eq!(Keeper::scaled(1), BASE_HEALTH);
    assert_eq!(Keeper::scaled(3), BASE_HEALTH * 2.0);
    assert_eq!(Keeper::scaled(0), BASE_HEALTH);
    let mut k = Keeper::default();
    k.step(DT, Sense { in_keep: 2, ..ONE });
    assert_eq!(k.max_health, BASE_HEALTH * 1.5);
    until(&mut k, Phase::Hover);
    k.hurt(k.max_health * 0.1, Hit::Shard);
    k.step(DT, Sense { in_keep: 4, ..ONE });
    assert_eq!(k.max_health, BASE_HEALTH * 2.5);
    assert!((k.health / k.max_health - 0.9).abs() < 1e-4, "it keeps its share of health");
    k.step(DT, Sense { in_keep: 1, ..ONE });
    assert_eq!(k.max_health, BASE_HEALTH * 2.5, "it does not shrink when players leave");
}

#[test]
fn it_rests_at_once_when_its_realm_empties_but_still_falls_if_it_was_falling() {
    let mut k = awake();
    k.hurt(30.0, Hit::Shard);
    k.rest();
    assert_eq!((k.phase, k.health), (Phase::Dormant, k.max_health));
    let mut falling = awake();
    falling.hurt(falling.max_health, Hit::Shard);
    falling.rest();
    assert_eq!(falling.phase, Phase::Dying);
}

#[test]
fn it_recovers_when_the_keep_empties() {
    let mut k = awake();
    k.hurt(30.0, Hit::Shard);
    let nobody = Sense::default();
    assert!(!run(&mut k, nobody, RECOVER_AFTER - 1.0).contains(&Event::Recovered));
    k.step(DT, ONE);
    assert_eq!(k.alone, 0.0, "a player coming back resets the wait");
    assert!(run(&mut k, nobody, RECOVER_AFTER + 0.5).contains(&Event::Recovered));
    assert_eq!((k.phase, k.health), (Phase::Dormant, k.max_health));
    assert_eq!(k.step(DT, ONE), Some(Event::Woke), "and wakes again for the next try");
}
