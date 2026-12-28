use super::*;

#[test]
fn the_cindermite_flares_glowing_spines_toward_eye_height_as_it_bites() {
    let d = Kind::Cindermite.def();
    assert!(d.behaviour == Behaviour::Chase, "it still hunts the same way");
    let top = |charge: f32| d.model.iter().map(|p| p.center[1] + p.half[1] * (1. + p.swell * charge)).fold(0., f32::max);
    assert!(top(0.) > 0.85 && top(1.) > 0.98, "{} at rest, {} winding up", top(0.), top(1.));
    let glows = |m: Material| FIGURE_LOOKS.iter().any(|(id, l)| *id == m && l.glow);
    assert!(d.model.iter().any(|p| p.swell > 0. && glows(p.look)), "the part that flares glows");
}

#[test]
fn bellcrabs_walk_in_small_groups_and_shed_chimestone() {
    let crab = Kind::Bellcrab.def();
    assert!(!Kind::Bellcrab.hostile());
    assert_eq!(crab.biomes, &[GLASS_FLATS, CHIME_SPIRES]);
    assert_eq!(crab.group, (2, 3));
    assert!(crab.drops.contains(&(CHIMESTONE, 1, 1.)));
}

#[test]
fn hollowheart_creatures_give_its_materials_and_the_hushhound_warns_before_it_bites() {
    let gives = |k: Kind, item| k.def().drops.iter().any(|d| d.0 == item && d.2 >= 1.);
    assert!(gives(Kind::Veilback, VEIL_SILK), "every veilback gives silk for the sailwing");
    assert!(gives(Kind::Hushhound, CHIMESTONE));
    assert!(Kind::Hushhound.def().drops.iter().any(|d| d.0 == SKYQUILL && d.2 < 0.5), "a rare skyquill too");
    assert!(!Kind::Veilback.hostile() && Kind::Hushhound.hostile());
    let h = Kind::Hushhound.def();
    assert!(h.warn.is_some() && h.attack.windup >= 0.5, "time to raise a shield");
    assert!(h.model.iter().any(|p| p.swell > 0.), "its plates spread as it winds up");
    for k in [Kind::Veilback, Kind::Hushhound] {
        assert!(k.def().biomes.iter().all(|b| b.def().realm == super::super::realms::RealmId::HOLLOW));
    }
}
