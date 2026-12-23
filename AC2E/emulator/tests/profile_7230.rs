//! A separate process keeps the release-specific catalog from affecting Legions tests.
use pyrealium::{abilities::{Aim, Hand, Outcome, Runtime}, progression::{Command, Progression}, skills::Book};

#[test]
fn native_7230_tables_validate_and_flame_bolt_is_executable() {
    pyrealium::data_profile::set_unconverted_7230(true);
    if let Ok(path) = std::env::var("AC2_TEST_7230_PORTAL") {
        let mut portal = pyrealium::dat::Dat::open(path).unwrap();
        pyrealium::skills::validate_assets(&mut portal).unwrap();
        pyrealium::abilities::validate_assets(&mut portal).unwrap();
        pyrealium::skill_presentation::validate_assets(&mut portal).unwrap();
    }
    // These cues are absent from the Legions catalog.
    assert_eq!(pyrealium::skill_presentation::profile(0x88a).cast_fx, 0x810001cd);
    assert_eq!(pyrealium::skill_presentation::profile(0x8a4).release_fx, 0x410004a9);
    assert!(pyrealium::skill_presentation::profile(0x65).projectile().is_some());
    let state = Progression::default().apply(&Command::AwardXp(1000)).unwrap();
    let book = Book::default().with_starter_skills(&state, 1, 0x1000).unwrap()
        .apply(pyrealium::skills::Command::Train(0x59), &state, 1).unwrap();
    let mut runtime = Runtime::load().unwrap();
    let cast = runtime.prepare(1, 0x59, Aim::Creature(2),
        (Hand::Implement(0x40000), Hand::Empty), &book, &state, 0).unwrap();
    assert!(matches!(cast.outcome(), Outcome::Strike { cost: 32, bonus: 3, burn, .. } if !burn.is_empty()));
    assert_eq!(cast.next().vigor, state.vigor, "strike cost is charged at impact");
    assert_ne!(cast.presentation().0, 0);
}

#[test]
fn native_7230_hit_followups_are_attacks_without_an_active_mark() {
    pyrealium::data_profile::set_unconverted_7230(true);
    let state = Progression::default().apply(&Command::AwardXp(5_000_000_000)).unwrap();
    let mut book = Book::default();
    let mut runtime = Runtime::load().unwrap();
    for id in [0xa5, 0xa9, 0x310, 0x314, 0x2db, 0x2e3, 0x2e5, 0x15e, 0x161,
               0x2fe, 0x2fc, 0x14, 0x18, 0x2d, 0x29, 0x38, 0x33, 0x146, 0x14c, 0x319, 0x1ac, 0x4f4, 0x4b8, 0x61b, 0x781, 0x839] {
        assert!(runtime.supports(id), "missing hit branch on {id:x}");
    }
    for id in [0x2db, 0x2e3, 0x2e5] {
        book = book.apply(pyrealium::skills::Command::Train(id), &state, 4).unwrap();
    }
    // No previous attack has been committed. A mark changes the damage,
    // while all three attacks remain selectable in reverse order.
    for (id, behavior) in [(0x2e5, 0x41000089), (0x2e3, 0x4100008f), (0x2db, 0x4100008f)] {
        let hands = (Hand::Implement(0x200), Hand::Implement(0x200));
        let cast = runtime.prepare(1, id, Aim::Creature(2), hands, &book, &state, 0).unwrap();
        assert!(matches!(cast.outcome(), Outcome::Strike { .. }));
        assert_eq!(cast.presentation().0, behavior);
    }
}
