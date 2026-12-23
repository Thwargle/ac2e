use super::*;
use crate::{scene::Body, world};

fn fixture(label: &str) -> (Encounters, Scene, Store, std::path::PathBuf, u64) {
    fixture_as(label, None)
}

fn fixture_as(label: &str, race: Option<u32>) -> (Encounters, Scene, Store, std::path::PathBuf, u64) {
    let path = std::env::temp_dir().join(format!(
        "ac2-skill-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut store = Store::open(&path).unwrap();
    if let Some(race) = race {
        create_member(&mut store, 1, "Spell Tester", race);
    } else {
        store.create("local", "Spell Tester").unwrap();
    }
    store
        .progression_command("local", 1, Command::AwardXp(1000))
        .unwrap();
    store
        .quest_command("local", 1, crate::quests::Command::Accept)
        .unwrap();
    let id = crate::content::NAMESPACE + 7;
    let position = Placement::HUMAN_START;
    let mut target = position;
    target.coordinates[0] += 2.0;
    let content = Content::fixture(id, target, None);
    let mut runtime = Encounters::parse(
        include_str!("../../content/development-encounters.tsv"),
        &content,
    )
    .unwrap();
    runtime.dice = crate::combat::Dice::for_test(1);
    runtime.enable_loot();
    runtime.next_regen = u64::MAX;
    let mut scene = Scene::with_content(content);
    runtime.initialize_spawners(&mut scene, 0).unwrap();
    assert_eq!(
        runtime.spawners.poll(0),
        vec![crate::spawners::Action::Spawn(id)]
    );
    scene.respawn_content(id).unwrap();
    runtime.spawned(id).unwrap();
    enter_created(1, position, &mut scene, &store);
    let actor = runtime.actors.get_mut(&id).unwrap();
    actor.target = Some(1);
    actor.next_attack = u64::MAX;
    (runtime, scene, store, path, id)
}

#[test]
fn area_hooks_use_the_authored_center_and_exclude_the_primary() {
    let (mut runtime, mut scene, store, path, primary) = fixture("area-center");
    let caster = scene.player_placement(1).unwrap();
    // Primary is at x+2. The first two actors straddle the caster, the
    // third lies exactly 10m beyond the primary, and the last is outside.
    for (offset, x) in [(1, -5.0), (2, 6.0), (3, 12.0), (4, 12.25)] {
        let mut point = caster;
        point.coordinates[0] += x;
        let id = primary + offset;
        let extra = Content::fixture(id, point, None);
        scene.insert_content_live(extra.object(id).unwrap().clone(), true).unwrap();
        runtime.actors.insert(id, runtime.actors[&primary].clone());
    }
    let targets = |skill| {
        let area = Area::for_skill(skill).unwrap();
        runtime.splash_targets(&scene, None, 1, primary, area.reach(40.0), area, 32)
    };
    for skill in [0x57, 0x105, 0x114, 0x29b] {
        assert_eq!(targets(skill), [primary + 2, primary + 1, primary + 3]);
    }
    assert_eq!(targets(0x31d), [primary + 2]);
    for skill in [0xe8, 0x116] {
        assert_eq!(targets(skill), [primary + 1]);
    }
    for skill in [0x19b, 0x2cf, 0x1ac] {
        assert_eq!(targets(skill), [primary + 1, primary + 2]);
    }
    assert_eq!(Area::for_skill(0x59), None); // projectile radius, single target
    assert_eq!(Area::for_skill(0x65), None); // two missiles, not an area
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn area_strike_charges_once_without_recursive_splash() {
    let (mut runtime, mut scene, mut store, path, primary) = fixture("area-impact");
    let mut point = scene.player_placement(1).unwrap();
    point.coordinates[0] -= 4.0;
    let second = primary + 1;
    let extra = Content::fixture(second, point, None);
    scene.insert_content_live(extra.object(second).unwrap().clone(), true).unwrap();
    runtime.actors.insert(second, runtime.actors[&primary].clone());
    for id in [primary, second] {
        runtime.actors.get_mut(&id).unwrap().vigor = Some(100);
    }
    let before = store.characters[&1].progression.vigor;
    let vortex = Strike {skill:0x116, range:5., weapon_damage:false, vigor_damage:30, burn:vec![], ..bolt()};
    runtime.strike(1, primary, 0, &scene, &store, vortex).unwrap();
    runtime.tick(0, &mut scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(store.characters[&1].progression.vigor, before - 32);
    for id in [primary, second] {
        assert_eq!(runtime.actors[&id].vigor, Some(70));
    }
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn rend_armor_must_land_before_maul_can_finish_and_pay_loot() {
    for landed in [false, true] {
        let (mut runtime, mut scene, mut store, path, target) = fixture("hit-gate");
        runtime.actors.get_mut(&target).unwrap().health = 60;
        let seed = |hit: bool| {
            (1..10000)
                .find(|seed| {
                    let draw = crate::combat::Dice::for_test(*seed).unit();
                    if hit { draw < 0.04 } else { draw > 0.96 }
                })
                .unwrap()
        };
        runtime.dice = crate::combat::Dice::for_test(seed(landed));
        runtime
            .strike(1, target, 0, &scene, &store, multi(0x2fe, 0x41000077))
            .unwrap();
        runtime
            .tick(0, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        runtime.dice = crate::combat::Dice::for_test(seed(true));
        runtime
            .strike(1, target, 1000, &scene, &store, multi(0x2fc, 0x41000077))
            .unwrap();
        let events = runtime
            .tick(1000, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        assert_eq!(runtime.actors[&target].health, if landed { 0 } else { 59 });
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e,Event::Loot{actor,..} if *actor==target))
                .count(),
            usize::from(landed)
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e,Event::Fx{target:id,fx:0x4100003e} if *id==target))
                .count(),
            usize::from(landed)
        );
        let later = runtime
            .tick(1200, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        assert!(!later.iter().any(|e| matches!(e, Event::Loot { .. })));
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn shred_hope_resolves_the_cast_bonus_once_even_if_both_hits_are_due() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("shred");
    runtime.actors.get_mut(&target).unwrap().health = 100;
    let mark = runtime.hit_marks.evaluate(1, target, 0, 0x2db, 1, 0, true);
    runtime.hit_marks.commit(1, target, &mark);
    let seed = (1..100000)
        .find(|seed| {
            let mut dice = crate::combat::Dice::for_test(*seed);
            dice.unit() < 0.04 && dice.unit() < 0.04
        })
        .unwrap();
    runtime.dice = crate::combat::Dice::for_test(seed);
    let mut strike = multi(0x2e3, 0x4100008f);
    strike.status_fx.push(crate::status_fx::Effect {
        fx: 0x410003fb,
        duration_ms: 5000,
    });
    runtime.strike(1, target, 0, &scene, &store, strike).unwrap();
    runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    let events = runtime
        .tick(1500, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(runtime.actors[&target].health, 88);
    assert_eq!(
        events.iter().filter(|e| matches!(e, Event::Fx { fx: 0x410003fb, .. })).count(),
        1,
        "Shred Hope has two impacts but only one timed mark"
    );
    let follow = runtime
        .hit_marks
        .evaluate(1, target, 1600, 0x2e5, 1, 0, true);
    assert_eq!(follow.extra, 80);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn expel_impulse_stops_at_walls_and_uses_the_rank_curve() {
    let start = Placement::HUMAN_START;
    let caster = start.translated([-2., 0., 0.]).unwrap();
    let marks = crate::hit_combos::Marks::default();
    let magnitude = |rank| marks.evaluate(1, 2, 0, 0x4f4, rank, 0, true).impulse;
    assert_eq!(
        (magnitude(1), magnitude(50), magnitude(150)),
        (10., 40., 40.)
    );
    let free = expel_step(start, caster, magnitude(1), &mut vec![], |_, b| Some(b)).unwrap();
    assert!((start.offset_to(free).unwrap()[0] - 1.).abs() < 0.001);
    assert_eq!(free.heading, start.heading);
    let limited = expel_step(start, caster, magnitude(50), &mut vec![], |_, b| {
        (b.coordinates[0] < start.coordinates[0] + 0.7).then_some(b)
    })
    .unwrap();
    assert!((start.distance(limited).unwrap() - 0.6).abs() < 0.001);
    assert_eq!(
        expel_step(start, caster, 10., &mut vec![], |_, _| None),
        None
    );
    assert_eq!(
        expel_step(start, start, 10., &mut vec![], |_, b| Some(b)),
        None
    );
}

#[test]
fn expel_in_the_shelter_uses_the_native_floor_when_available() {
    let Some(directory) = std::env::var_os("AC2_TEST_GAME_DATA") else {
        return;
    };
    let mut geometry = crate::geometry::Geometry::open(std::path::Path::new(&directory)).unwrap();
    let (mut world, mut scene, mut store, path, target) = fixture("expel");
    // The generic fixture's target at x+2 lies beyond the Shelter wall.
    let caster = scene.player_placement(1).unwrap();
    let before = geometry
        .ground(
            Placement {
                coordinates: [58.1, 242.65, -45.01],
                ..caster
            },
            2.,
            5.,
        )
        .expect("Shelter floor");
    scene.move_creature(target, before, 0).unwrap();
    assert!(geometry.clear(caster, before, 1.));
    let actor = world.actors.get_mut(&target).unwrap();
    actor.health = 100;
    actor.pursuit = true;
    use crate::abilities::{Aim, Hand, Runtime};
    let mut runtime = Runtime::load().unwrap();
    store
        .progression_command("local", 1, Command::AwardXp(5_000_000_000))
        .unwrap();
    let state = &store.characters[&1].progression;
    let book = crate::skills::Book::default()
        .apply(crate::skills::Command::Train(0x4f4), state, 2)
        .unwrap();
    let cast = runtime
        .prepare(
            1,
            0x4f4,
            Aim::Creature(target),
            (Hand::Empty, Hand::Empty),
            &book,
            state,
            0,
        )
        .unwrap();
    let (victim, strike) = cast.encounter_strike().unwrap();
    assert_eq!(victim, target);
    world.strike(1, target, 0, &scene, &store, strike).unwrap();
    cast.commit();
    let events = world
        .tick(
            0,
            &mut scene,
            &mut store,
            [1].into_iter(),
            Some(&mut geometry),
        )
        .unwrap();
    assert!(world.actors[&target].health < 100);
    let after = events
        .iter()
        .find_map(|e| match e {
            Event::Move {
                actor, placement, ..
            } if *actor == target => Some(*placement),
            _ => None,
        })
        .expect("the landed impulse must displace the creature");
    let [x, y, z] = before.offset_to(after).unwrap();
    println!("Expel displacement m: {x:.3}, {y:.3}, {z:.3}");
    assert!(x < 0. && y > 0. && (0.95..=1.01).contains(&x.hypot(y)) && z.abs() < 0.65);
    assert!(geometry.contact(after));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

fn enter_member(id: u64, name: &str, origin: Placement, scene: &mut Scene, store: &mut Store) {
    store.create("local", name).unwrap();
    enter_created(id, origin, scene, store);
}

fn enter_created(id: u64, origin: Placement, scene: &mut Scene, store: &Store) {
    let body = store.characters[&id]
        .creation
        .as_ref()
        .and_then(|r| crate::appearance::body(r.race, r.sex));
    let bytes = world::create_stationary_object(&world::StationaryObject {
        character_id: id,
        parent_visual_did: body.map_or(1, |b| b.visual),
        entity_did: body.map_or(2, |b| b.entity),
        cell_id: origin.cell,
        position: origin.coordinates,
        orientation: origin.orientation(),
        instance_stamp: 1,
        visual_ordering_stamp: 0,
        timestamps: [0; 4],
    })
    .unwrap();
    scene.enter(Body::new(id, origin, bytes).unwrap()).unwrap();
}

// The multiplier belongs to the creature. A fellow can land the killing
// blow. The damage child can also kill before the mark has been committed.
fn check_phantom_rewards(later: bool) {
    use crate::groups;
    for delay in [0, 2499, 2500] {
        let (mut world, mut scene, mut store, path, target) = fixture("phantom-xp");
        let origin = Placement::HUMAN_START;
        enter_member(2, "Party Member", origin, &mut scene, &mut store);
        let mut online = BTreeMap::new();
        for (id, name) in [(1, "Spell Tester"), (2, "Party Member")] {
            let p = &store.characters[&id].progression;
            online.insert(
                id,
                groups::Member {
                    id,
                    name: name.into(),
                    level: u32::from(p.level().number),
                    health: p.health,
                    max_health: p.max_health(),
                    vigor: p.vigor,
                    max_vigor: p.max_vigor(),
                    cell: origin.cell,
                },
            );
        }
        let mut fellows = groups::Runtime::default();
        for (who, request) in [
            (
                1,
                groups::Request::Create {
                    name: "Combo Party".into(),
                    looting: 0,
                    social: false,
                },
            ),
            (1, groups::Request::Invite(2)),
            (2, groups::Request::Accept(1)),
        ] {
            let plan = fellows.prepare(who, &request, 1, &online).unwrap();
            fellows.commit(plan).unwrap();
        }
        let victim = world.actors.get_mut(&target).unwrap();
        victim.health = 1;
        victim.rule.xp = 101;
        let (who, skill) = if delay == 0 { (1, 0x146) } else { (2, 0x59) };
        for (player, id) in [(2, 0x319), (2, 0x1ac), (1, 0x146)] {
            if id == 0x146 && delay == 0 {
                break;
            }
            let impact = world.hit_marks.evaluate(player, target, 0, id, 1, 0, true);
            world.hit_marks.commit(player, target, &impact);
        }
        world
            .strike(who, target, delay, &scene, &store, multi(skill, 0x4100008f))
            .unwrap();
        world
            .tick_with_fellowships(
                delay,
                &scene,
                &mut store,
                [1, 2].into_iter(),
                None,
                Some(&fellows),
            )
            .unwrap();
        let reward = if later && delay < 2500 { 127 } else { 101 };
        // The killer gets the odd point. The split and kill persist together.
        drop(store);
        let replay = Store::open(&path).unwrap();
        assert_eq!(
            replay.characters[&1].progression.xp,
            1000 + reward / 2 + u64::from(who == 1)
        );
        assert_eq!(
            replay.characters[&2].progression.xp,
            reward / 2 + u64::from(who == 2)
        );
        drop(replay);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn localized_destruction_checks_each_victim_even_when_the_primary_misses() {
    let (mut runtime, mut scene, mut store, path, primary) = fixture("earth-miss");
    let nearby = primary + 1;
    let point = Placement::HUMAN_START.translated([-4., 0., 0.]).unwrap();
    let extra = Content::fixture(nearby, point, None);
    scene
        .insert_content_live(extra.object(nearby).unwrap().clone(), true)
        .unwrap();
    runtime
        .actors
        .insert(nearby, runtime.actors[&primary].clone());
    for id in [primary, nearby] {
        let pin = runtime.hit_marks.evaluate(1, id, 0, 0x319, 1, 0, true);
        runtime.hit_marks.commit(1, id, &pin);
    }
    let seed = (1..100_000)
        .find(|seed| {
            let mut dice = crate::combat::Dice::for_test(*seed);
            dice.unit() > 0.96 && dice.unit() < 0.04
        })
        .unwrap();
    runtime.dice = crate::combat::Dice::for_test(seed);
    runtime
        .strike(1, primary, 100, &scene, &store, multi(0x1ac, 0x410000f1))
        .unwrap();
    let events = runtime
        .tick(100, &scene, &mut store, [1].into_iter(), None)
        .unwrap();
    let marked = events
        .iter()
        .filter_map(|event| match event {
            Event::Fx {
                target,
                fx: 0x4100067a,
            } => Some(*target),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(marked, [nearby]);
    assert!(
        runtime
            .hit_marks
            .evaluate(3, primary, 200, 0x146, 1, 0, true)
            .fx
            .is_empty()
    );
    assert!(
        !runtime
            .hit_marks
            .evaluate(3, nearby, 200, 0x146, 1, 0, true)
            .fx
            .is_empty()
    );
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

fn create_member(store: &mut Store, id: u64, name: &str, race: u32) {
    let sex = if id == 2 { 0x2000 } else { 0x1000 };
    let body = crate::appearance::body(race, sex).unwrap();
    let request = world::CharacterCreationRequest {
        name: name.into(),
        entity_did: body.entity,
        race,
        sex,
        start_area: match race {
            16 => 0x40000007,
            8 => 0x40000009,
            _ => 0,
        },
        class: 0,
        implement: 0,
        physical_values: vec![(4, 0.5f32.to_bits())],
    };
    assert_eq!(store.create_native("local", &request).unwrap().id, id);
    assert!(store.grant_starter_gear("local", id).unwrap());
    assert!(store.ensure_starter_skills("local", id).unwrap());
    assert!(store.characters[&id].skills.has_starter_skills(race, sex));
}

fn train_member(store: &mut Store, id: u64, chain: &[u32]) {
    use crate::skills::Command::Train;
    let last = *chain.last().unwrap();
    assert!(store.skill_command("local", id, Train(last)).is_err());
    store
        .progression_command("local", id, Command::AwardXp(5_000_000_000))
        .unwrap();
    assert!(store.skill_command("local", id, Train(last)).is_err());
    for &skill in chain {
        store
            .skill_command("local", id, Train(skill))
            .unwrap_or_else(|e| panic!("training {skill:x} on member {id}: {e}"));
    }
}

fn check_other_phantom_paths(later: bool) {
    use crate::{
        abilities::{Aim, Hand, Runtime},
        inventory::{Command as Move, Item, Location},
        skills::Command::Train,
    };
    for (first, follow, race) in [(0x4b8, 0x61b, 16), (0x781, 0x839, 8)] {
        let orb = race == 16;
        let (mut combat, mut scene, mut store, path, target) =
            fixture_as("team-combo", Some(if orb { 2 } else { 16 }));
        create_member(&mut store, 2, "Second Ally", race);
        create_member(&mut store, 3, "Last Ally", 2);
        let mut runtime = Runtime::load().unwrap();
        for skill in [0x61b, 0x781, 0x839] {
            assert!(store.skill_command("local", 3, Train(skill)).is_err());
            let saved = &store.characters[&3];
            assert!(matches!(
                runtime.prepare(
                    3,
                    skill,
                    Aim::Creature(target),
                    (Hand::Empty, Hand::Empty),
                    &saved.skills,
                    &saved.progression,
                    0
                ),
                Err(crate::abilities::AbilityError::NotLearned)
            ));
        }
        if orb {
            train_member(&mut store, 1, &[0x1c2, 0x1be, 0x1bc, 0x4b8]);
            train_member(&mut store, 2, &[0x623, 0x620, 0x61b]);
        } else {
            train_member(&mut store, 1, &[0x789, 0x781]);
            train_member(
                &mut store,
                2,
                &[0x838, 0x83a, 0x82e, 0x831, 0x824, 0x837, 0x839],
            );
            assert!(store.skill_command("local", 1, Train(0x608)).is_err());
        }
        train_member(&mut store, 3, &[0x13f, 0x146]);
        assert_eq!(
            crate::hit_combos::team_attacks()[&follow].damage.at(150),
            if later {
                500.
            } else if orb {
                400.
            } else {
                300.
            }
        );

        // Equip the racial starters. Supply the two non-starting pieces as
        // ordinary inventory grants: a Trainee Shield and a second Lugian sword.
        let equip = |store: &mut Store, owner, definition, slot, extra| {
            let inventory = &store.characters[&owner].inventory;
            let item = if let Some((visual, equipment_mask)) = extra {
                let id = store.next_item_id().unwrap();
                let location = Location::Bag(inventory.free_slot().unwrap());
                store
                    .inventory_command(
                        "local",
                        owner,
                        Move::Grant(Item {
                            id,
                            definition,
                            visual,
                            equipment_mask,
                            location,
                            roll: None,
                            quantity: 1,
                            stack_limit: 1,
                        }),
                    )
                    .unwrap();
                id
            } else {
                inventory
                    .items()
                    .find(|i| i.definition == definition)
                    .unwrap()
                    .id
            };
            store
                .inventory_command("local", owner, Move::Wear { item, slot })
                .unwrap();
        };
        if orb {
            equip(&mut store, 1, 0x47000807, 0x40, None);
            equip(&mut store, 2, 0x47003855, 0x40, None);
        } else {
            equip(&mut store, 1, 0x47003858, 0x40, None);
            equip(&mut store, 1, 0x4700389e, 0x80, Some((0x1f0004f7, 0x80)));
            equip(&mut store, 2, 0x47003e34, 0x40, None);
        }
        equip(&mut store, 3, 0x47000809, 0x40, None);
        equip(&mut store, 3, 0x47000809, 0x80, Some((0x1f000057, 0xc0)));
        let before = store.characters.clone();
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.characters, before);
        for id in 1..=3 {
            assert!(!store.grant_starter_gear("local", id).unwrap());
            assert!(!store.ensure_starter_skills("local", id).unwrap());
            if id > 1 {
                enter_created(id, Placement::HUMAN_START, &mut scene, &store);
            }
        }
        let mut portal = if later {
            std::env::var_os("AC2_TEST_7230_PORTAL").map(std::path::PathBuf::from)
        } else {
            std::env::var_os("AC2_TEST_LEGIONS_PORTAL").map(std::path::PathBuf::from)
        }
        .map(|path| crate::dat::Dat::open(path).unwrap());
        let mut hands = |id| {
            let mut at = |slot| {
                let Some(item) = store.characters[&id]
                    .inventory
                    .items()
                    .find(|i| i.location == Location::Equipped(slot))
                else {
                    return Hand::Empty;
                };
                let bits = match item.definition {
                    0x47000807 => 0x100,
                    0x47003855 => 0x200000,
                    0x4700389e => 0x10,
                    0x47000809 | 0x47003858 | 0x47003e34 => 2,
                    _ => unreachable!(),
                };
                if let Some(dat) = portal.as_mut() {
                    let meta =
                        crate::inventory_request::Metadata::load(dat, item.definition).unwrap();
                    assert_eq!(meta.implement, Some(bits));
                    let equipment = meta.equipment.unwrap();
                    assert_eq!(equipment.hand_slot(item), Some(slot));
                    let socket = equipment.socket(item, slot).unwrap();
                    let spawn = world::create_hand_item(item, id, 1, 1, socket).unwrap();
                    assert_eq!(world::hand_parent(&spawn).unwrap(), (id, 1));
                }
                Hand::Implement(bits)
            };
            (at(0x40), at(0x80))
        };
        let equipped = [hands(1), hands(2), hands(3)];
        let mut cast = |id, skill, time, scene: &Scene, store: &Store, combat: &mut Encounters| {
            let action = runtime
                .prepare(
                    id,
                    skill,
                    Aim::Creature(target),
                    equipped[id as usize - 1],
                    &store.characters[&id].skills,
                    &store.characters[&id].progression,
                    time,
                )
                .unwrap();
            let (victim, strike) = action.encounter_strike().unwrap();
            combat
                .strike(id, victim, time, scene, store, strike)
                .unwrap();
            action.commit();
        };
        let tick = |time, combat: &mut Encounters, store: &mut Store| {
            combat.dice = crate::combat::Dice::for_test(1);
            combat
                .tick(time, &scene, store, [1, 2, 3].into_iter(), None)
                .unwrap()
        };
        combat.actors.get_mut(&target).unwrap().health = 10000;
        // Start Volley before Precision Targeting connects. A mark is tested
        // on contact, even when the volley was started beforehand.
        cast(1, first, 0, &scene, &store, &mut combat);
        if orb { tick(0, &mut combat, &mut store); }
        cast(2, follow, if orb { 200 } else { 0 }, &scene, &store, &mut combat);
        tick(if orb { 200 } else { 0 }, &mut combat, &mut store);
        if first == 0x781 {
            assert_eq!(combat.hit_marks.restraints(1).get(&target), Some(&true));
            assert!(combat.visible_status_fx(target, 1).contains(&0x410004d5));
            let immune = combat.hit_marks.evaluate(2, target, 100, first, 1, 0, true);
            assert!(immune.status.is_none());
        }
        let impact = if orb { 971 } else { 450 };
        let mut e = Vec::new();
        if orb {
            let check_release = |events: Vec<Event>, owner| {
                let shots: Vec<_> = events.iter().filter_map(|ev| match ev {
                    Event::Projectile { player, flight_ms, .. } => Some((*player, *flight_ms)),
                    _ => None,
                }).collect();
                assert_eq!(shots, vec![(owner, 100)]);
            };
            check_release(tick(crate::projectiles::RELEASE_MS, &mut combat, &mut store), 1);
            let hit = tick(450, &mut combat, &mut store);
            assert!(hit.iter().any(|ev| matches!(ev, Event::Health { actor, .. } if *actor == target)));
            check_release(tick(200 + 350, &mut combat, &mut store), 2);
            e.extend(tick(650, &mut combat, &mut store));
            assert_eq!(e.iter().filter(|ev| matches!(ev,
                Event::Health { actor, .. } if *actor == target)).count(), 1);
            check_release(tick(200 + 671, &mut combat, &mut store), 2);
        }
        e.extend(tick(impact, &mut combat, &mut store));
        assert_eq!(
            e.iter()
                .filter(|e| matches!(e,Event::Health{actor,..} if *actor==target))
                .count(),
            2
        );
        assert_eq!(
            e.iter()
                .filter(|e| matches!(e, Event::Fx { fx: 0x4100067a, .. }))
                .count(),
            1
        );
        cast(3, 0x146, impact + 100, &scene, &store, &mut combat);
        let e = tick(impact + 100, &mut combat, &mut store);
        let expected = if later { 0x41000674 } else { 0x4100067a };
        assert!(
            e.iter()
                .any(|e| matches!(e,Event::Fx{fx,..} if *fx==expected))
        );
        assert_eq!(combat.burns.len(), usize::from(later));
        assert_eq!(
            combat
                .hit_marks
                .evaluate(3, target, impact + 200, 0x14c, 1, 0, true)
                .extra,
            15
        );
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn expel_airborne_then_contact_in_native_shelter() {
    use crate::{
        abilities::{Aim, Hand, Runtime},
        movement::ClientPosition,
    };
    use ac2_net::protocol::{Build, ServerEvent};
    let Some(directory) = std::env::var_os("AC2_TEST_GAME_DATA") else {
        return;
    };
    let root = std::path::Path::new(&directory);
    let mut geometry = crate::geometry::Geometry::open(root).unwrap();
    let mut data = crate::dat::Dat::open(&root.join("portal.dat")).unwrap();
    let mut cat = crate::creature_motion::Catalog::default();
    // The two DAT sets assign different IDs to the moving and zero-limit bodies.
    let bodies =
        [0x1f001037, 0x1f001042].map(|visual| cat.resolve(&mut data, visual, 1.).unwrap().unwrap());
    let body = *bodies.iter().find(|m| m.descriptor == 0x32000000).unwrap();
    let fixed = *bodies.iter().find(|m| m.descriptor == 0x32000013).unwrap();
    assert_eq!((body.air_terminal, fixed.air_terminal), (50., 0.));
    for lethal in [false, true] {
        let (mut combat, mut scene, mut store, path, target) = fixture("expel-air");
        // Both participants stand on DAT-confirmed floors, 0.86 m apart vertically.
        let mut floor = |y| {
            geometry
                .ground(
                    Placement {
                        coordinates: [56.060577, y, -44.5],
                        ..Placement::HUMAN_START
                    },
                    2.,
                    5.,
                )
                .unwrap()
        };
        let caster = floor(243.199);
        let victim = floor(244.99901);
        assert!(
            geometry.body_fits(caster, 0.35, 2.)
                && geometry.body_fits(victim, body.radius, body.height)
        );
        scene
            .update(
                1,
                1,
                &ClientPosition {
                    time: 0.,
                    placement: caster,
                    motion: (caster.heading as u32) << 24 | 0x007f7f7f,
                    cancel_moveto: false,
                    stamps: [1, 0, 0, 0],
                    jump_velocity: None,
                },
            )
            .unwrap();
        scene.move_creature(target, victim, 0).unwrap();
        enter_member(2, "Second Attacker", caster, &mut scene, &mut store);
        let actor = combat.actors.get_mut(&target).unwrap();
        actor.pursuit = true;
        actor.home = victim;
        actor.movement = fixed;
        let occupied = crate::geometry::Occupancy::default();
        assert!(
            actor
                .knockback(
                    target,
                    victim,
                    Some((caster, 10.)),
                    0.1,
                    &mut geometry,
                    &occupied
                )
                .is_none()
        );
        actor.movement = body;
        actor.health = 100;
        store
            .progression_command("local", 1, Command::AwardXp(5_000_000_000))
            .unwrap();
        let state = &store.characters[&1].progression;
        let book = crate::skills::Book::default()
            .apply(crate::skills::Command::Train(0x4f4), state, 2)
            .unwrap();
        let mut runtime = Runtime::load().unwrap();
        let cast = runtime
            .prepare(
                1,
                0x4f4,
                Aim::Creature(target),
                (Hand::Empty, Hand::Empty),
                &book,
                state,
                0,
            )
            .unwrap();
        let (_, strike) = cast.encounter_strike().unwrap();
        combat.strike(1, target, 0, &scene, &store, strike).unwrap();
        cast.commit();
        let mut highest = 0f32;
        let mut descending = false;
        let mut previous = victim;
        let mut landed = false;
        let mut loot = 0;
        for tick in 0..20 {
            let time = 100 * tick;
            if lethal && tick == 4 {
                combat.actors.get_mut(&target).unwrap().health = 1;
                combat.dice = crate::combat::Dice::for_test(1);
                combat
                    .strike(2, target, time, &scene, &store, multi(0x59, 0x410000b6))
                    .unwrap();
            }
            let events = combat
                .tick(
                    time,
                    &scene,
                    &mut store,
                    [1, 2].into_iter(),
                    Some(&mut geometry),
                )
                .unwrap();
            loot += events
                .iter()
                .filter(|e| matches!(e,Event::Loot{actor,..} if *actor==target))
                .count();
            let moves: Vec<_> = events
                .iter()
                .filter_map(|e| match e {
                    Event::Move {
                        actor,
                        placement,
                        motion,
                    } if *actor == target => Some((*placement, *motion)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                moves.len(),
                1,
                "one position sample per impulse tick {tick}"
            );
            let (point, motion) = moves[0];
            assert_eq!(point.heading, victim.heading);
            assert!(previous.distance(point).unwrap() <= 1.01);
            descending |= point.coordinates[2] < previous.coordinates[2];
            let packets = scene.creature_sample(target, point, time, motion).unwrap();
            let packet = packets.iter().find(|d| d.recipient == 1).unwrap();
            for build in [Build::Legions7160, Build::Admin7148] {
                let ServerEvent::UpdatePosition(pos) =
                    ServerEvent::decode(&packet.data, build).unwrap()
                else {
                    panic!("expected native position")
                };
                assert_eq!(pos.sender.id, target);
                assert!(!pos.jump);
                assert_eq!(pos.impulse, tick == 0);
                assert_eq!(pos.contact, motion == CreatureStep::Ground);
                assert_eq!(pos.velocity.is_some(), tick == 0);
                assert_eq!(pos.position.origin, point.coordinates);
            }
            if let Some(air) = combat.actors[&target].flight {
                highest = highest.max(point.coordinates[2] - air.support.coordinates[2]);
            } else {
                assert_eq!(motion, CreatureStep::Ground);
                assert!(geometry.contact(point));
                println!(
                    "Shelter lethal={lethal}, air time {} ms, peak clearance {highest:.3} m",
                    time + 100
                );
                landed = true;
                break;
            }
            previous = point;
        }
        assert_eq!(loot, usize::from(lethal));
        assert!(landed && descending && (0.85..1.05).contains(&highest));
        assert!(
            combat.actors[&target]
                .route
                .iter()
                .all(|p| geometry.contact(*p))
        );
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn phantom_blow_follows_the_victim_and_does_not_force_retaliation() {
    // Runtime tables are process-wide. Exercise both the original Legions
    // server and the later profile without changing other tests' catalogs.
    let later = std::env::var_os("AC2_PHANTOM_TEST_7230").is_some();
    if later {
        crate::data_profile::set_unconverted_7230(true);
    } else {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "encounters::skill_tests::phantom_blow_follows_the_victim_and_does_not_force_retaliation", "--nocapture"])
            .env("AC2_PHANTOM_TEST_7230", "1")
            .status().unwrap();
        assert!(status.success());
    }
    use crate::abilities::{Aim, Hand, Runtime};
    check_phantom_rewards(later);
    check_other_phantom_paths(later);
    let (mut world, mut scene, mut store, path, target) = fixture("phantom");
    let mut skills = Runtime::load().unwrap();
    let origin = Placement::HUMAN_START;
    for (id, name) in [(2, "Earth Caster"), (3, "Phantom Caster")] {
        enter_member(id, name, origin, &mut scene, &mut store);
    }
    let mut train = |id, race, chain: &[u32]| {
        store
            .progression_command("local", id, Command::AwardXp(5_000_000_000))
            .unwrap();
        let mut book = crate::skills::Book::default()
            .with_starter_skills(&store.characters[&id].progression, race, 0x1000)
            .unwrap();
        for &skill in chain {
            book = book
                .apply(
                    crate::skills::Command::Train(skill),
                    &store.characters[&id].progression,
                    race,
                )
                .unwrap();
        }
        book
    };
    let pin = train(1, 4, &[0x318, 0x315, 0x319]);
    let earth = train(2, 2, &[0x1a7, 0x1b0, 0x1b1, 0x3f7, 0x1b5, 0x1ac]);
    let warrior = train(3, 2, &[0x13f, 0x146, 0x147, 0x141, 0x143, 0x13e, 0x14c]);
    let mut cast = |id,
                    skill,
                    hands,
                    book: &crate::skills::Book,
                    clock,
                    world: &mut Encounters,
                    store: &mut Store,
                    scene: &mut Scene| {
        let action = skills
            .prepare(
                id,
                skill,
                Aim::Creature(target),
                hands,
                book,
                &store.characters[&id].progression,
                clock,
            )
            .unwrap();
        let (victim, strike) = action.encounter_strike().unwrap();
        assert_eq!(victim, target);
        world
            .strike(id, target, clock, scene, store, strike)
            .unwrap();
        action.commit();
        world.dice = crate::combat::Dice::for_test(1);
        world
            .tick(clock, scene, store, [1, 2, 3].into_iter(), None)
            .unwrap()
    };
    world.actors.get_mut(&target).unwrap().health = 5000;
    cast(
        1,
        0x319,
        (Hand::Implement(0x8000), Hand::Empty),
        &pin,
        0,
        &mut world,
        &mut store,
        &mut scene,
    );
    assert_eq!(world.hit_marks.restraints(0).get(&target), Some(&false));
    assert!(world.visible_status_fx(target, 0).contains(&0x41000409));
    let localized = cast(
        2,
        0x1ac,
        (Hand::Implement(0x1000), Hand::Empty),
        &earth,
        300,
        &mut world,
        &mut store,
        &mut scene,
    );
    assert!(
        localized
            .iter()
            .any(|e| matches!(e, Event::Fx { fx: 0x4100067a, .. }))
    );
    world.actors.get_mut(&target).unwrap().target = None;
    let before = world.actors[&target].health;
    let hits = cast(
        3,
        0x146,
        (Hand::Implement(2), Hand::Implement(2)),
        &warrior,
        600,
        &mut world,
        &mut store,
        &mut scene,
    );
    assert_eq!(world.actors[&target].target, None);
    let expected = if later { 0x41000674 } else { 0x4100067a };
    assert_eq!(
        hits.iter()
            .filter(|e| matches!(e, Event::Fx{fx,..} if *fx==expected))
            .count(),
        1
    );
    let after = world.actors[&target].health;
    assert!(before - after >= if later { 11 } else { 1 });
    assert_eq!(world.hit_marks.restraints(600)[&target], later);
    assert!(!world.hit_marks.restraints(3100).contains_key(&target));
    assert_eq!(
        world.visible_status_fx(target, 601).contains(&0x41000032),
        later
    );
    assert_eq!(world.burns.len(), usize::from(later));
    world
        .tick(1600, &mut scene, &mut store, [1, 2, 3].into_iter(), None)
        .unwrap();
    assert_eq!(
        after - world.actors[&target].health,
        if later { 2 } else { 0 }
    );
    assert_eq!(world.actors[&target].target, None);
    let shout = world.hit_marks.evaluate(3, target, 2600, 0x14c, 1, 0, true);
    assert_eq!(shout.extra, 15);
    let prior = world.actors[&target].health;
    cast(
        3,
        0x14c,
        (Hand::Implement(2), Hand::Implement(2)),
        &warrior,
        2600,
        &mut world,
        &mut store,
        &mut scene,
    );
    assert!(prior - world.actors[&target].health >= 16);
    let prior = world.actors[&target].health;
    for t in (3600..=30600).step_by(1000) {
        world
            .tick(t, &mut scene, &mut store, [1, 2, 3].into_iter(), None)
            .unwrap();
    }
    assert_eq!(
        prior - world.actors[&target].health,
        if later { 56 } else { 0 }
    );
    assert!(!world.visible_status_fx(target, 30600).contains(&0x41000032));
    assert_eq!(
        world
            .hit_marks
            .evaluate(3, target, 30600, 0x14c, 1, 0, true)
            .extra,
        0
    );
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn trained_lugian_combo_runs_all_eighteen_impacts() {
    trained_chain(
        2,
        2,
        &[0x13f, 0x146, 0x147, 0x141, 0x143, 0x13e],
        &[
            (0x147, 0, 3),
            (0x141, 2000, 4),
            (0x143, 4000, 5),
            (0x13e, 7000, 6),
        ],
    );
}

#[test]
fn trained_tumerok_hits_chain_into_soft_flesh() {
    trained_chain(
        4,
        0x200,
        &[0x2db, 0x2e3, 0x2e5],
        &[(0x2db, 0, 2), (0x2e3, 2000, 2), (0x2e5, 4000, 1)],
    );
}

fn trained_chain(race: u32, implement: u32, training: &[u32], casts: &[(u32, u64, usize)]) {
    use crate::abilities::{Aim, Hand, Runtime};
    let (mut encounters, mut scene, mut store, path, target) = fixture("full-chain");
    store
        .progression_command("local", 1, Command::AwardXp(5_000_000_000))
        .unwrap();
    let mut book = crate::skills::Book::default();
    for &id in training {
        book = book
            .apply(
                crate::skills::Command::Train(id),
                &store.characters[&1].progression,
                race,
            )
            .unwrap();
    }
    let hands = (Hand::Implement(implement), Hand::Implement(implement));
    let mut skills = Runtime::load().unwrap();
    encounters.actors.get_mut(&target).unwrap().health = 10_000;
    let mut remaining = store.characters[&1].progression.vigor;
    for &(skill, start, count) in casts {
        let before = encounters.actors[&target].health;
        let cast = skills
            .prepare(
                1,
                skill,
                Aim::Creature(target),
                hands,
                &book,
                &store.characters[&1].progression,
                start,
            )
            .unwrap();
        let (victim, strike) = cast.encounter_strike().unwrap();
        assert_eq!(victim, target);
        let cost = strike.cost;
        encounters.strike(1, target, start, &scene, &store, strike).unwrap();
        cast.commit();
        let mut swings = 0;
        let mut hits = 0;
        for step in 0..=30 {
            let t = start + 100 * step;
            // Exercise the successful path independently from the miss regression.
            encounters.dice = crate::combat::Dice::for_test(1);
            let events = encounters
                .tick(t, &mut scene, &mut store, [1].into_iter(), None)
                .unwrap();
            swings += events
                .iter()
                .filter(|event| matches!(event,Event::SkillSwing{skill:id,..} if *id==skill))
                .count();
            hits += events
                .iter()
                .filter(|event| matches!(event,Event::Health{actor,..} if *actor==target))
                .count();
            if encounters.attacks.is_empty() {
                break;
            }
        }
        if skill == 0x2e5 {
            assert!(
                before - encounters.actors[&target].health >= 80,
                "Soft Flesh should select its marked-target child"
            );
        }
        remaining -= cost;
        assert_eq!(
            store.characters[&1].progression.vigor, remaining,
            "charge for {skill:x}"
        );
        assert_eq!((swings, hits), (1, count), "skill {skill:x}");
    }
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn simultaneous_area_hooks_reach_each_victim_in_marker_order() {
    let (mut runtime, mut scene, mut store, path, primary) = fixture("area-markers");
    let nearby = primary + 1;
    let mut point = scene.player_placement(1).unwrap();
    point.coordinates[0] -= 4.;
    let other = Content::fixture(nearby, point, None);
    scene
        .insert_content_live(other.object(nearby).unwrap().clone(), true)
        .unwrap();
    runtime
        .actors
        .insert(nearby, runtime.actors[&primary].clone());
    let before = store.characters[&1].progression.vigor;
    runtime
        .strike(1, primary, 0, &scene, &store, multi(0x142, 0x4100009a))
        .unwrap();
    runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    let events = runtime
        .tick(350, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    let observed = events
        .iter()
        .filter_map(|e| match e {
            Event::Health { actor, .. } if *actor == primary || *actor == nearby => Some(*actor),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(observed, vec![primary, nearby, primary, nearby]);
    assert_eq!(store.characters[&1].progression.vigor, before - 32);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn paired_claws_schedule_independent_contacts_with_one_cost_and_cancel_on_swap() {
    use crate::{inventory::Command as I, lessons::islands};
    for swap in [false, true] {
        let (mut runtime, mut scene, mut store, path, target) =
            fixture_as("paired-claws", Some(crate::appearance::TUMEROK));
        // Reproducible swing and hit rolls. A miss still publishes target health.
        runtime.dice = crate::combat::Dice::for_test(if swap { 25 } else { 37 });
        let first_id = store.next_item_id().unwrap();
        for (def, slot) in [(islands::LEFT, 64), (islands::RIGHT, 128)] {
            let id = store.next_item_id().unwrap();
            let free = store.characters[&1].inventory.free_slot().unwrap();
            let item = islands::item(def, id, free);
            store.inventory_command("local", 1, I::Grant(item)).unwrap();
            store.inventory_command("local", 1, I::Wear { item: id, slot }).unwrap();
        }
        let actor = runtime.actors.get_mut(&target).unwrap();
        actor.rule.health = 9999;
        actor.health = 9999;
        actor.rule.family = 2;
        let vigor = store.characters[&1].progression.vigor;
        runtime.start(1, target, 0, &scene, &store).unwrap();
        let initial = runtime.tick(0, &mut scene, &mut store, [1].into_iter(), None).unwrap();
        let (skill, behavior, rate) = initial.iter().find_map(|e| match *e {
            Event::ClawSwing { skill, behavior, rate, .. } => {
                assert!((0.9..=1.1).contains(&rate));
                Some((skill, behavior, rate))
            }
            _ => None,
        }).expect("paired basic swing");
        let scaled = |ms: u64| (ms as f64 / f64::from(rate)).ceil() as u64;
        let (first, second, end) = match (skill, behavior) {
            (0x330 | 0x332, 0x41000077) => (scaled(749), scaled(1194), scaled(1875)),
            (0x331, 0x4100008f) => (scaled(807), scaled(1300), scaled(2042)),
            _ => panic!("unexpected Zealot variant"),
        };
        assert_eq!(runtime.actors[&target].health, 9999);
        assert_eq!(runtime.attacks[&1].next, first);
        for t in [first - 100, first, second - 100, second] {
            let events = runtime.tick(t, &mut scene, &mut store, [1].into_iter(), None).unwrap();
            let contacts = events.iter().filter(|e| matches!(e, Event::Health { actor, .. } if *actor == target)).count();
            assert_eq!(contacts, usize::from(t == first || (t == second && !swap)), "at {t}");
            assert_eq!(store.characters[&1].progression.vigor, if t < first { vigor } else { vigor - 4 });
            if t == first {
                assert_eq!(runtime.attacks[&1].next, second);
            }
            if swap && t == first {
                store.inventory_command("local", 1, I::Unequip { item: first_id + 1 }).unwrap();
            }
        }
        assert_eq!(runtime.attacks.contains_key(&1), !swap);
        if !swap {
            assert_eq!(runtime.attacks[&1].next, end);
            let events = runtime.tick(end, &mut scene, &mut store, [1].into_iter(), None).unwrap();
            assert!(events.iter().any(|e| matches!(e, Event::ClawSwing { rate: next, .. }
                if *next != rate && (0.9..=1.1).contains(next))));
        }
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn martial_arts_contacts_follow_the_hook_masks_including_simultaneous_impacts() {
    for (skill, behavior, slots) in [
        (0x330, 0x41000077, &[64, 128][..]),
        (0x331, 0x4100008f, &[128, 64]),
        (0x332, 0x41000077, &[64, 128]),
        (0x2db, 0x4100008f, &[128, 64]),
        (0x2e3, 0x4100008f, &[128, 64]),
        (0x2de, 0x4100009f, &[64, 64, 128]),
        (0x2d9, 0x410000a0, &[64, 64, 64, 64]),
    ] {
        let mut plan = sequence::Sequence::for_weapons(skill, behavior, 0, Some([1, 2])).unwrap();
        for (index, expected) in slots.iter().enumerate() {
            assert!(matches!(plan.advance(0.), sequence::Step::Impact(i, slot)
                if usize::from(i) == index && slot == *expected));
        }
        assert!(plan.next().is_none());
    }
    assert!(sequence::Sequence::for_weapons(0x330, 0x41000077, 0, None).is_none());
    let mut fast = sequence::Sequence::for_weapons(0x330, 0x41000077, 1000, Some([1, 2])).unwrap();
    assert_eq!(fast.time_auto(1000, 1000, 0.5, true), 1.2);
    assert_eq!(fast.auto_interval, Some(1563));
    assert_eq!(fast.next(), Some(1625));
    assert!(matches!(fast.advance(0.), sequence::Step::Impact(0, 64)));
    assert_eq!(fast.next(), Some(1995));
}

#[test]
fn auto_attack_variation_scales_both_hands_and_recovery() {
    for (roll, flurry, rate) in [(0., false, 0.9), (1., false, 1.1), (0., true, 1.08), (1., true, 1.32)] {
        for interval in [1000, 3000] {
            let mut plan = sequence::Sequence::for_weapons(0x331, 0x4100008f, 500, Some([1, 2])).unwrap();
            assert_eq!(plan.time_auto(500, interval, roll, flurry), rate);
            let scaled = |ms: u64| (ms as f64 / f64::from(rate)).ceil() as u64;
            assert_eq!(plan.next(), Some(500 + scaled(807)));
            assert!(matches!(plan.advance(0.), sequence::Step::Impact(0, 128)));
            assert_eq!(plan.next(), Some(500 + scaled(1300)));
            assert_eq!(plan.auto_interval, Some(scaled(interval.max(2042))));
        }
    }
}

fn multi(skill: u32, behavior: u32) -> Strike {
    Strike {
        skill,
        behavior,
        bonus: 1,
        vigor_damage: 0,
        weapon_damage: false,
        burn: vec![],
        ..bolt()
    }
}

#[test]
fn triple_strike_follows_markers_and_catches_up_without_restarting_or_recharging() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("three");
    let vigor = store.characters[&1].progression.vigor;
    runtime
        .strike(1, target, 0, &scene, &store, multi(0x147, 0x410000a0))
        .unwrap();
    assert!(
        runtime
            .strike(1, target, 0, &scene, &store, bolt())
            .is_err()
    );
    let mut swings = 0;
    for (t, count) in [(0, 0), (230, 0), (331, 1), (685, 0), (950, 2), (1300, 0)] {
        let events = runtime
            .tick(t, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        swings += events
            .iter()
            .filter(|e| matches!(e, Event::SkillSwing { .. }))
            .count();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e,Event::Health{actor,..} if *actor==target))
                .count(),
            count,
            "at {t}"
        );
        let expected = if t < 331 { vigor } else { vigor - 32 };
        assert_eq!(store.characters[&1].progression.vigor, expected, "at {t}");
    }
    assert_eq!(swings, 1);
    assert!(runtime.attacks.is_empty());
    assert_eq!(sequence::bonus(0xe4, 1, 10, 16), 75);
    assert_eq!(sequence::bonus(0xe4, 0, 10, 16), 16);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn launch_and_damage_are_distinct_and_interruption_cancels_unreleased_shots() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("arrows");
    let before = store.characters[&1].progression.vigor;
    runtime
        .strike(1, target, 0, &scene, &store, multi(0xd1, 0x410000f2))
        .unwrap();
    for (t, launch, hit) in [(0, 0, 0), (800, 0, 0), (904, 1, 0), (1004, 0, 1)] {
        let events = runtime
            .tick(t, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::Projectile { .. }))
                .count(),
            launch
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e,Event::Health{actor,..} if *actor==target))
                .count(),
            hit
        );
    }
    assert!(
        runtime
            .strike(1, target, 1050, &scene, &store, bolt())
            .is_err()
    );
    runtime.stop(1);
    let events = runtime
        .tick(3500, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Projectile { .. } | Event::Hit { .. }))
    );
    assert_eq!(store.characters[&1].progression.vigor, before - 32);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn paired_missiles_and_area_strikes_keep_same_time_hooks() {
    for (skill, behavior, release) in [(0x65, 0x410000b7, 869), (0x142, 0x4100009a, 319)] {
        let (mut runtime, mut scene, mut store, path, target) = fixture("paired");
        runtime
            .strike(1, target, 0, &scene, &store, multi(skill, behavior))
            .unwrap();
        runtime
            .tick(0, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        let mut events = runtime
            .tick(release, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        if skill == 0x65 {
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, Event::Projectile { .. }))
                    .count(),
                2
            );
            events = runtime
                .tick(release + 100, &mut scene, &mut store, [1].into_iter(), None)
                .unwrap();
        }
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e,Event::Health{actor,..} if *actor==target))
                .count(),
            2
        );
        assert!(runtime.attacks.is_empty());
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn killed_primary_cancels_later_hits_and_cannot_pay_twice() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("six");
    runtime.actors.get_mut(&target).unwrap().health = 1;
    runtime
        .strike(1, target, 0, &scene, &store, multi(0x13e, 0x410000a3))
        .unwrap();
    runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    let events = runtime
        .tick(3000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e,Event::Loot{actor,..} if *actor==target))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e,Event::Health{actor,..} if *actor==target))
            .count(),
        1
    );
    assert!(!runtime.attacks.contains_key(&1));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

fn bolt() -> Strike {
    Strike {
        status_fx: Vec::new(),
        ratings: Vec::new(),
        skill: 0x59,
        bonus: 3,
        vigor_damage: 0,
        weapon_damage: true,
        cost: 32,
        range: 60.0,
        behavior: 0x410000b6,
        fx: 0x41000241,
        burn: vec![Over {
            effect: 0,
            health: 1,
            vigor: 0,
            period_ms: 1000,
            duration_ms: 30000,
        }],
    }
}

#[test]
fn shelter_kills_leave_quest_items_on_the_corpse() {
    use crate::{quests::Command as Q, shelter};
    for (entity, phase, expected) in [
        (shelter::DIGGER, 0, None),
        (shelter::DIGGER, 3, Some(shelter::TOOL)),
        (shelter::DIGGER, 4, None),
        (shelter::SENTINEL, 0, None),
        (shelter::SENTINEL, 4, Some(shelter::GLYPH)),
    ] {
        let (mut runtime, mut scene, mut store, path, target) = fixture("shelter-loot");
        let mut book = store.characters[&1].quests.clone();
        for command in [Q::ShelterGuard, Q::ShelterLieutenant, Q::ShelterSentry, Q::ShelterTool]
            .into_iter().take(phase) {
            book = book.apply(&command).unwrap();
        }
        store.characters.get_mut(&1).unwrap().quests = book;
        let actor = runtime.actors.get_mut(&target).unwrap();
        actor.entity = entity;
        actor.health = 1;
        runtime.strike(1, target, 0, &scene, &store, bolt()).unwrap();
        let events = runtime.tick(0, &mut scene, &mut store, [1].into_iter(), None).unwrap();
        let saved=&store.characters[&1];
        assert_eq!(shelter::drop(&saved.quests,&saved.inventory,entity),expected);
        assert!(saved.inventory.items().next().is_none());
        assert_eq!(events.iter().filter(|e|matches!(e,Event::Loot{actor,..} if *actor==target)).count(),1);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn cadre_slayer_applies_to_the_weapon_strike_without_tripling_burn() {
    let (mut runtime,mut scene,mut store,path,target)=fixture("cadre-slayer");
    let actor=runtime.actors.get_mut(&target).unwrap();actor.entity=crate::esper_camp::CADRE;actor.health=100;
    let sword=crate::esper_camp::item(0x470015b7,crate::inventory::ITEM_NAMESPACE+1,0,1).unwrap();
    store.inventory_command("local",1,crate::inventory::Command::Grant(sword.clone())).unwrap();
    store.inventory_command("local",1,crate::inventory::Command::Wear{item:sword.id,slot:0x40}).unwrap();
    runtime.strike(1,target,0,&scene,&store,bolt()).unwrap();
    runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert_eq!(runtime.actors[&target].health,25,"(22 native weapon + 3 skill) times three");
    runtime.tick(1000,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert_eq!(runtime.actors[&target].health,24,"A later burn remains one damage");
    drop(store);std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn cache_rank_curves_restore_actual_vitals_and_refresh() {
    use crate::order_cache::Potion;
    let (mut runtime,mut scene,mut store,path,_)=fixture("cache-ranks");
    store.progression_command("local",1,Command::Damage(45)).unwrap();
    store.progression_command("local",1,Command::SpendVigor(75)).unwrap();
    let initial=store.characters[&1].progression.clone();
    for (effect,rank) in [(0x70000a00,4),(0x70000a18,40),(0x70000a1c,89)] {
        let potion=Potion{effect,rank};
        for _ in 0..2 {
            potion.check(&runtime).unwrap();
            potion.apply(&mut runtime,1,0).unwrap();
        }
    }
    assert_eq!(runtime.mends.len(),2);
    let potion = runtime.regen.iter().find(|(who, source, _, _)| {
        *who == 1 && *source == BuffSource { skill: 0x70000a1c, caster: 0, cast: None }
    }).unwrap();
    assert!((potion.2.vigor - 1.945).abs() < 1e-6);
    runtime.tick(1000,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    let state=&store.characters[&1].progression;
    assert_eq!(state.health-initial.health,9);
    assert_eq!(state.vigor-initial.vigor,50);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn cache_preservation_is_worn_only_and_adds_to_magic_defense() {
    use crate::{combat::{creature_basic_attack,defense_against,School,Ratings},inventory::{Command as I,Item,Location,ITEM_NAMESPACE}};
    let (_,_,mut store,path,_)=fixture("cache-protection");
    let definition=0x470010d3;
    let visual=crate::order_cache::definitions().find(|row|row.0==definition).unwrap().1;
    let id=ITEM_NAMESPACE+1;
    let item=Item{id,definition,visual,equipment_mask:0x400,quantity:1,stack_limit:1,
                  location:Location::Bag(0),roll:crate::order_cache::finish(110020)};
    assert!(crate::treasure_weapons::check_level(&item,10).is_err());
    assert!(crate::treasure_weapons::check_level(&item,11).is_ok());
    store.inventory_command("local",1,I::Grant(item)).unwrap();
    let check=|s:&Store,extra| {
        let c=&s.characters[&1];
        for (school,bonus) in [(School::Magic,extra),(School::Melee,0),(School::Missile,0)] {
            let base=crate::combat::player_defense(11,&c.skills,school);
            let modifiers=Ratings{defense:[3,3,3],..Default::default()};
            assert_eq!(defense_against(11,&c.skills,&c.inventory,modifiers,school),base+3+bonus);
        }
    };
    check(&store,0);
    store.inventory_command("local",1,I::Wear{item:id,slot:0x400}).unwrap();
    check(&store,4);
    assert_eq!(creature_basic_attack(0x47000817).0,School::Magic);
    assert_eq!(creature_basic_attack(0x470007a1).0,School::Melee);
    drop(store);
    let reopened=Store::open(&path).unwrap();
    check(&reopened,4);
    drop(reopened);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn cache_stream_chance_and_duration_affect_attack_speed_only() {
    use crate::inventory::{Command as I,Item,Location,ITEM_NAMESPACE};
    for (seed,triggered) in [(1,false),(55,true)] {
        let (mut runtime,mut scene,mut store,path,target)=fixture("cache-speed");
        runtime.dice=crate::combat::Dice::for_test(seed);
        let definition=0x47000f10;
        let id=ITEM_NAMESPACE+1;
        let visual=crate::order_cache::definitions().find(|row|row.0==definition).unwrap().1;
        let weapon=Item{id,definition,visual,equipment_mask:0xc0,quantity:1,stack_limit:1,
                         location:Location::Bag(0),roll:crate::order_cache::finish(119272)};
        store.inventory_command("local",1,I::Grant(weapon)).unwrap();
        store.inventory_command("local",1,I::Wear{item:id,slot:0x40}).unwrap();
        runtime.start(1,target,0,&scene,&store).unwrap();
        runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        let actor=&runtime.actors[&target];
        assert!(actor.health<60);
        assert_eq!(actor.attack_interval(14999),if triggered {(actor.rule.interval*10).div_ceil(9)}else{actor.rule.interval});
        assert_eq!(actor.attack_interval(15000),actor.rule.interval);
        assert!(runtime.burns.is_empty());
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn cache_on_hit_drain_refreshes_without_retriggering_and_uses_one_vigor_payment() {
    for (key,did,low,high,cost,hp,mp) in [
        (174648,0x47000f0f,29,40,3,5,0), (113941,0x47000ee7,46,63,5,0,4),
    ] {
        let (mut runtime,mut scene,mut store,path,target)=fixture("cache-effect");
        // A successful hit followed by a trigger roll below 0.1.
        runtime.dice=crate::combat::Dice::for_test(55);
        let actor=runtime.actors.get_mut(&target).unwrap();
        actor.health=500;
        actor.rule.vigor=Some(100);
        actor.vigor=Some(100);
        let item=crate::inventory::Item{
            id:crate::inventory::ITEM_NAMESPACE+1,definition:did,
            visual:crate::order_cache::definitions().find(|row|row.0==did).unwrap().1,
            equipment_mask:0xc0,quantity:1,stack_limit:1,location:crate::inventory::Location::Bag(0),
            roll:crate::order_cache::finish(key),
        };
        let id=item.id;
        use crate::inventory::Command as I;
        store.inventory_command("local",1,I::Grant(item)).unwrap();
        store.inventory_command("local",1,I::Wear{item:id,slot:0x40}).unwrap();
        let vigor=store.characters[&1].progression.vigor;
        runtime.start(1,target,0,&scene,&store).unwrap();
        runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        runtime.stop(1);
        let left=runtime.actors[&target].health;
        assert!((low..=high).contains(&(500-left)),"damage {}",500-left);
        assert_eq!(runtime.burns.len(),1);
        runtime.refresh_weapon_effect(1,target,hp,mp,500);
        assert_eq!(runtime.burns.len(),1);
        for (time,ticks) in [(900,0)].into_iter().chain((1..=15).map(|i|(1000*i,i as u32))).chain([(16500,15)]) {
            runtime.tick(time,&mut scene,&mut store,[1].into_iter(),None).unwrap();
            assert_eq!(runtime.actors[&target].health,left-hp*ticks,"{time}, evading {}, burns {:?}",runtime.actors[&target].evading, runtime.burns.iter().map(|b|(b.next,b.until,b.per_tick)).collect::<Vec<_>>());
            assert_eq!(runtime.actors[&target].vigor,Some(100-mp*ticks));
            assert_eq!(store.characters[&1].progression.vigor,vigor-cost);
        }
        assert!(runtime.burns.is_empty());
        drop(store);
        let reopened=Store::open(&path).unwrap();
        assert_eq!(reopened.characters[&1].inventory.items().find(|i|i.id==id).unwrap().roll,
                   crate::order_cache::finish(key));
        drop(reopened);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn treasure_weapon_damage_drives_skill_hits_but_not_periodic_ticks() {
    for (fixture_name, enchantment_damage) in [("treasure-weapon", 0), ("compound-weapon", 18)] {
        let (mut runtime, mut scene, mut store, path, target) = fixture(fixture_name);
        let item = crate::inventory::Item {
            id: crate::inventory::ITEM_NAMESPACE + 1,
            definition: 0x47000f0b,
            visual: 0x1f0002a5,
            equipment_mask: 0x40,
            quantity: 1,
            stack_limit: 1,
            location: crate::inventory::Location::Bag(0),
            roll: Some(crate::inventory::Roll {
                damage: 28,
                level: 10,
                ..Default::default()
            }),
        };
        store
            .inventory_command("local", 1, crate::inventory::Command::Grant(item.clone()))
            .unwrap();
        store
            .inventory_command(
                "local",
                1,
                crate::inventory::Command::Wear {
                    item: item.id,
                    slot: 0x40,
                },
            )
            .unwrap();
        if enchantment_damage != 0 {
            let id = item.id + 1;
            let gauntlets = crate::inventory::Item {
                id,
                definition: 0x47000fd7,
                visual: 0x1f00059d,
                equipment_mask: 32,
                quantity: 1,
                stack_limit: 1,
                location: crate::inventory::Location::Bag(0),
                roll: Some(crate::inventory::Roll {
                    armor: 10,
                    level: 50,
                    magic: crate::armor_magic::Magic {
                        spells: [(53 << 16) | 0x2718, 0],
                        open: true,
                    },
                    ..Default::default()
                }),
            };
            store
                .inventory_command("local", 1, crate::inventory::Command::Grant(gauntlets))
                .unwrap();
            store
                .inventory_command(
                    "local",
                    1,
                    crate::inventory::Command::Equip { item: id, slot: 32 },
                )
                .unwrap();
        }
        runtime
            .strike(1, target, 0, &scene, &store, bolt())
            .unwrap();
        runtime
            .tick(0, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        assert_eq!(
            runtime.actors[&target].health, 60,
            "The recovered staff casts before impact"
        );
        let release = crate::projectiles::RELEASE_MS;
        let events = runtime
            .tick(release, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        let flight = events
            .iter()
            .find_map(|e| match e {
                Event::Projectile { flight_ms, .. } => Some(*flight_ms),
                _ => None,
            })
            .expect("The recovered staff fires Flame Bolt");
        runtime
            .tick(
                release + flight,
                &mut scene,
                &mut store,
                [1].into_iter(),
                None,
            )
            .unwrap();
        assert_eq!(
            runtime.actors[&target].health,
            25 - enchantment_damage,
            "28 weapon + 4 magic category + 3 Flame Bolt bonus"
        );
        runtime
            .tick(
                release + flight + 1000,
                &mut scene,
                &mut store,
                [1].into_iter(),
                None,
            )
            .unwrap();
        assert_eq!(
            runtime.actors[&target].health,
            24 - enchantment_damage,
            "burn cannot add the weapon a second time"
        );
        drop(store);
        let reopened = Store::open(&path).unwrap();
        assert_eq!(
            crate::professions::weapon_damage(&reopened.characters[&1].inventory),
            Some(28)
        );
        drop(reopened);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn tumerok_javelin_waits_for_release_then_flight_before_damage() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("javelin-release");
    store.characters.get_mut(&1).unwrap().creation=Some(world::CharacterCreationRequest {
        name:"Spell Tester".into(),entity_did:0,start_area:0,race:4,sex:4096,
        class:0,implement:0,physical_values:vec![],
    });
    let item=crate::inventory::Item {id:crate::inventory::ITEM_NAMESPACE+1,definition:0x47000f2e,
        visual:0x1f0002b3,equipment_mask:0x40,quantity:1,stack_limit:1,
        location:crate::inventory::Location::Bag(0),roll:None};
    assert!(crate::treasure_weapons::profile(&item).is_some());
    store.inventory_command("local",1,crate::inventory::Command::Grant(item.clone())).unwrap();
    store.inventory_command("local",1,crate::inventory::Command::Wear{item:item.id,slot:0x40}).unwrap();
    runtime.strike(1,target,0,&scene,&store,Strike{skill:0x315,behavior:0x4100007a,burn:Vec::new(),..bolt()}).unwrap();
    // Encounters run at 100 ms cadence; leave a full tick before release.
    for now in [0,350,670,1184] {
        let events=runtime.tick(now,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        assert!(!events.iter().any(|e|matches!(e,Event::Projectile{..}|Event::Hit{..})),"premature release at {now}");
        assert_eq!(runtime.actors[&target].health,60);
    }
    assert_eq!(runtime.attacks[&1].next,1284);
    let events=runtime.tick(1284,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    let flight=events.iter().find_map(|e|match e {Event::Projectile{flight_ms,..}=>Some(*flight_ms),_=>None})
        .expect("Javelin released at native hook");
    assert_eq!(runtime.actors[&target].health,60);
    runtime.tick(1284+flight,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert!(runtime.actors[&target].health<60);
    drop(store);std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn burn_kill_uses_normal_quest_reward_loot_and_spawner_transaction_once() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("burn");
    runtime.actors.get_mut(&target).unwrap().health = 26;
    let before = store.characters[&1].progression.clone();
    runtime
        .strike(1, target, 0, &scene, &store, bolt())
        .unwrap();
    let first = runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert!(first.iter().any(|e| matches!(
        e,
        Event::SkillSwing {
            behavior: 0x410000b6,
            ..
        }
    )));
    assert_eq!(store.characters[&1].progression.vigor, before.vigor - 32);
    assert_eq!(runtime.actors[&target].health, 3);
    let mut events = Vec::new();
    for now in [1000, 2000, 3000, 4000] {
        events.extend(
            runtime
                .tick(now, &mut scene, &mut store, [1].into_iter(), None)
                .unwrap(),
        );
    }
    assert_eq!(runtime.actors[&target].health, 0);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Loot { .. }))
            .count(),
        1
    );
    assert_eq!(store.characters[&1].quests.get().unwrap().killed, 1);
    assert_eq!(store.characters[&1].progression.xp, before.xp + 40);
    assert_eq!(store.characters[&1].progression.gold, before.gold + 2);
    assert_eq!(store.characters[&1].progression.vigor, before.vigor - 32);
    assert!(runtime.burns.is_empty());
    // A new incarnation at the same content ID must not inherit the old burn.
    scene.despawn_content(target).unwrap();
    runtime.removed(target, 4000);
    assert_eq!(
        runtime.spawners.poll(34000),
        vec![crate::spawners::Action::Spawn(target)]
    );
    scene.respawn_content(target).unwrap();
    runtime.spawned(target).unwrap();
    runtime
        .tick(34000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(runtime.actors[&target].health, 60);
    drop(store);
    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.characters[&1].quests.get().unwrap().killed, 1);
    assert_eq!(reopened.characters[&1].progression.xp, before.xp + 40);
    assert_eq!(reopened.characters[&1].progression.vigor, before.vigor - 32);
    drop(reopened);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn cancelled_or_invalid_spell_cannot_charge_or_leave_a_burn() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("cancel");
    let before = store.characters[&1].progression.clone();
    assert!(runtime.strike(1, 1, 0, &scene, &store, bolt()).is_err());
    assert!(
        runtime
            .strike(1, target + 1, 0, &scene, &store, bolt())
            .is_err()
    );
    runtime
        .strike(1, target, 0, &scene, &store, bolt())
        .unwrap();
    runtime.stop(1);
    runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression, before);
    assert_eq!(runtime.actors[&target].health, 60);
    assert!(runtime.burns.is_empty());
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn vigor_drains_clamp_expire_and_restore_on_a_new_spawn_lifetime() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("vigor");
    let actor = runtime.actors.get_mut(&target).unwrap();
    actor.rule.vigor = Some(100);
    actor.vigor = Some(100);
    let before = store.characters[&1].progression.clone();
    let effect = Strike { bonus: 0, vigor_damage: 40, weapon_damage: false,
        burn: vec![Over {effect: 0,health: 0, vigor: 35, period_ms: 1000, duration_ms: 2000}], ..bolt() };
    runtime.strike(1, target, 0, &scene, &store, effect).unwrap();
    for (now, expected) in [(0,60),(900,60),(1000,25),(2000,0),(3000,0)] {
        let events = runtime.tick(now, &mut scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(runtime.actors[&target].vigor, Some(expected));
        assert_eq!(runtime.actors[&target].health, 60);
        assert_eq!(store.characters[&1].progression.xp, before.xp);
        assert_eq!(store.characters[&1].progression.vigor, before.vigor-32);
        assert!(!events.iter().any(|e| matches!(e, Event::Loot{..}|Event::Hit{..})));
        if [0,1000,2000].contains(&now) {
            assert!(events.iter().any(|e| matches!(e,Event::Vigor{actor,vigor} if *actor==target && *vigor==expected)));
        }
    }
    assert!(runtime.burns.is_empty());
    assert!(runtime.inspection_stats().any(|(id,key,value)|id==target && key==0x103 && value==0));
    // Removing and publishing a new incarnation restores both authoritative vitals.
    assert!(runtime.spawners.died(target, 3000, 0));
    runtime.spawners.poll(3000);
    scene.despawn_content(target).unwrap(); runtime.removed(target,3000);
    assert_eq!(runtime.spawners.poll(33000),vec![crate::spawners::Action::Spawn(target)]);
    scene.respawn_content(target).unwrap(); runtime.spawned(target).unwrap();
    assert_eq!(runtime.actors[&target].vigor,Some(100));
    drop(store);
    let reopened=Store::open(&path).unwrap();
    assert_eq!(reopened.characters[&1].progression.vigor,before.vigor-32);
    drop(reopened); std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn targeted_stop_finishes_one_paid_attack_at_the_body_hook() {
    for (definition, hook, period, skill) in [
        (0x470007ee, 520, 1417, 0x7a),
        (0x470007ed, 880, 1583, 0xc7),
        (0x470007e0, 798, 1417, 0x3e),
    ] {
        let (mut runtime, mut scene, mut store, path, target) = fixture_as("one-shot", Some(1));
        let item = store.characters[&1].inventory.items().find(|i| i.definition == definition).unwrap().id;
        store.inventory_command("local", 1, crate::inventory::Command::Wear { item, slot: 64 }).unwrap();
        runtime.start(1,target,0,&scene,&store).unwrap();
        let launch = runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        assert!(launch.iter().any(|e| matches!(e, Event::Swing(1))));
        assert!(!launch.iter().any(|e| matches!(e, Event::Hit { .. })));
        runtime.stop_repeating(1);
        assert_eq!(runtime.auto_attacking_target(1), None);
        assert_eq!(runtime.attacks[&1].next, hook);
        let early = runtime.tick(hook-100,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        assert!(!early.iter().any(|e| matches!(e, Event::Hit { .. } | Event::Projectile { .. })));
        let release = runtime.tick(hook,&mut scene,&mut store,[1].into_iter(),None).unwrap();
        let impact = if definition != 0x470007ee {
            let flight = release.iter().find_map(|e| match e {
                Event::Projectile { flight_ms, .. } => Some(*flight_ms), _ => None
            }).unwrap();
            assert!(!release.iter().any(|e| matches!(e, Event::Hit { .. })));
            runtime.tick(hook+flight,&mut scene,&mut store,[1].into_iter(),None).unwrap()
        } else { release };
        assert!(impact.iter().any(|e| matches!(e, Event::Hit{ attacker:1, skill:Some(id), .. } if *id == skill)));
        assert_eq!(runtime.attacking_target(1),None);
        assert_eq!(runtime.cooldowns.get(&1),Some(&period));
        runtime.start(1,target,period-1,&scene,&store).unwrap();
        assert_eq!(runtime.attacks[&1].next,period);
        runtime.stop_repeating(1);
        assert_eq!(runtime.attacking_target(1),None);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}

#[test]
fn missed_vigor_spell_charges_once_but_never_applies_or_ticks() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("vigor-miss");
    // Choose a deterministic first roll above even the highest permitted hit chance.
    let seed=(1..1000).find(|seed|crate::combat::Dice::for_test(*seed).unit()>0.95).unwrap();
    runtime.dice=crate::combat::Dice::for_test(seed);
    let actor=runtime.actors.get_mut(&target).unwrap();actor.rule.vigor=Some(100);actor.vigor=Some(100);
    let before=store.characters[&1].progression.clone();
    runtime.strike(1,target,0,&scene,&store,Strike {vigor_damage:40,
        burn:vec![Over{effect: 0,health:1,vigor:10,period_ms:1000,duration_ms:2000}],..bolt()}).unwrap();
    let events=runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert!(!events.iter().any(|e|matches!(e, Event::Vigor{..})));
    let results: Vec<_> = events.iter().filter_map(|e| match e {
        Event::Hit { victim, attacker, health_change, skill } => Some((*victim,*attacker,*health_change,*skill)),
        _ => None,
    }).collect();
    assert_eq!(results, [(target, 1, 0, Some(0x59))], "Only a target notice on a miss");
    assert_eq!(runtime.actors[&target].vigor,Some(100));assert_eq!(runtime.actors[&target].health,60);
    assert_eq!(store.characters[&1].progression.vigor,before.vigor-32);
    assert!(runtime.burns.is_empty());
    drop(store);std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_debuff_changes_ratings_without_inventing_weapon_damage_and_expires() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("debuff");
    let effect = Strike {
        status_fx: vec![crate::status_fx::Effect{fx:0x41000031,duration_ms:1000}],
        bonus: 0,
        weapon_damage: false,
        burn: Vec::new(),
        ratings: vec![RatingEffect { rank: 1,
            ratings: crate::combat::Ratings {
                armor: -5,
                ..Default::default()
            },
            duration_ms: 1000, effect: 0,
        }],
        ..bolt()
    };
    runtime
        .strike(1, target, 0, &scene, &store, effect)
        .unwrap();
    let events = runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(runtime.actors[&target].health, 60);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Hit { victim, .. } if *victim == target))
    );
    assert_eq!(runtime.ratings_for(target).armor, -5);
    assert!(events.iter().any(|e|matches!(e,Event::Fx{target:who,fx:0x41000031} if *who==target)));
    let events=runtime
        .tick(1000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(runtime.ratings_for(target).armor, 0);
    assert!(events.iter().any(|e|matches!(e,Event::StopFx{target:who,fx:0x41000031} if *who==target)));
    runtime.apply_status_fx(1,0x123,&[(target,crate::status_fx::Effect{fx:0x41000031,duration_ms:5000})],1000).unwrap();
    runtime.actors.get_mut(&target).unwrap().health=0;
    let events=runtime.tick(1100,&scene,&mut store,[1].into_iter(),None).unwrap();
    assert!(events.iter().any(|e|matches!(e,Event::StopFx{target:who,fx:0x41000031} if *who==target)),"Death removes ongoing visuals before their duration expires");
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn healing_over_time_respects_period_expiry_and_never_resurrects() {
    let (mut runtime, mut scene, mut store, path, _) = fixture("heal");
    store
        .progression_command("local", 1, Command::Damage(60))
        .unwrap();
    let before = store.characters[&1].progression.health;
    runtime
        .mend(
            1,
            0x123,
            1,
            Over {
                effect: 0,
                health: 5,
                vigor: 0,
                period_ms: 1000,
                duration_ms: 2000,
            },
            0,
            0,
        )
        .unwrap();
    for (now, healed) in [(0, 0), (1000, 5), (2000, 10), (3000, 10)] {
        runtime
            .tick(now, &mut scene, &mut store, [1].into_iter(), None)
            .unwrap();
        assert_eq!(store.characters[&1].progression.health, before + healed);
    }
    runtime
        .mend(
            1,
            0x123,
            1,
            Over {
                effect: 0,
                health: 5,
                vigor: 0,
                period_ms: 1000,
                duration_ms: 2000,
            },
            0,
            3000,
        )
        .unwrap();
    store
        .progression_command("local", 1, Command::Damage(u32::MAX))
        .unwrap();
    runtime
        .tick(4000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression.health, 0);
    assert!(runtime.mends.is_empty());
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn delayed_updates_keep_periodic_vitals_on_the_original_schedule() {
    let (mut runtime, scene, mut store, path, target) = fixture("late-periodic");
    store.progression_batch("local", 1, &[Command::Damage(20), Command::SpendVigor(20)]).unwrap();
    let before = store.characters[&1].progression.clone();
    runtime.actors.get_mut(&target).unwrap().health = 100;
    runtime.actors.get_mut(&target).unwrap().vigor = Some(100);
    runtime.burns.push(Burn {
        skill: 0x59, source: 1, target, per_tick: 3, vigor_per_tick: 2,
        period: 700, next: 700, until: 2100,
    });
    runtime.mend(1, 0x91, 1, Over {
        effect: 0, health: 4, vigor: 3, period_ms: 700, duration_ms: 2100,
    }, 0, 0).unwrap();

    for (now, count) in [(699, 0), (900, 1), (1410, 2), (2240, 3), (2900, 3)] {
        let events = runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        let state = &store.characters[&1].progression;
        assert_eq!((state.health, state.vigor), (before.health + 4 * count, before.vigor + 3 * count));
        assert_eq!(runtime.actors[&target].health, 100 - 3 * count);
        assert_eq!(runtime.actors[&target].vigor, Some(100 - 2 * count));
        if now == 2240 {
            assert!(events.iter().any(|e| matches!(e, Event::Hit { victim: 1, health_change: 4, skill: Some(0x91), .. })));
        }
    }
    assert!(runtime.burns.is_empty() && runtime.mends.is_empty());
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn compound_healing_keeps_distinct_timers_and_rejects_overflow_atomically() {
    let (mut runtime, scene, mut store, path, _) = fixture("compound-heal");
    store.progression_batch("local", 1, &[Command::Damage(60), Command::SpendVigor(60)]).unwrap();
    let before = store.characters[&1].progression.clone();
    let effects = [
        Over { effect: 0, health: 5, vigor: 0, period_ms: 1000, duration_ms: 2000 },
        Over { effect: 0, health: 0, vigor: 7, period_ms: 2000, duration_ms: 6000 },
    ];
    runtime.mend_batch(1, 0x123, 1, &effects, 0, 0).unwrap();
    for (now, health, vigor) in [(0,0,0), (1000,5,0), (2000,10,7), (3000,10,7), (4000,10,14), (6000,10,21), (7000,10,21)] {
        runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(store.characters[&1].progression.health, before.health + health, "health at {now}");
        assert_eq!(store.characters[&1].progression.vigor, before.vigor + vigor, "vigor at {now}");
    }
    runtime.mend_batch(1, 0x123, 1, &effects, 0, 8000).unwrap();
    runtime.mend_batch(1, 0x123, 1, &effects, 0, 8500).unwrap();
    assert_eq!(runtime.mends.len(), 2, "recast replaces the bundle instead of duplicating components");
    assert_eq!(runtime.mends[0].next, 9500);
    assert_eq!(runtime.mends[1].until, 14500);
    let mut unrelated = runtime.mends[0].clone(); unrelated.skill = 0x456;
    runtime.mends = vec![unrelated; MAX_TIMED-1];
    runtime.mend(1, 0x123, 1, effects[0], 0, 9000).unwrap();
    let old_next = runtime.mends.last().unwrap().next;
    assert!(runtime.mend_batch(1, 0x123, 1, &effects, 0, 9500).is_err());
    assert_eq!(runtime.mends.len(), MAX_TIMED);
    assert_eq!(runtime.mends.last().unwrap().next, old_next, "rejected refresh retains previous effect");
    drop(store); std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn compound_damage_keeps_distinct_timers_and_reserves_pending_components() {
    let (mut runtime, scene, mut store, path, target) = fixture("compound-burn");
    runtime.actors.get_mut(&target).unwrap().vigor = Some(100);
    let effects = vec![
        Over { effect: 0, health: 5, vigor: 0, period_ms: 1000, duration_ms: 2000 },
        Over { effect: 0, health: 0, vigor: 7, period_ms: 2000, duration_ms: 6000 },
    ];
    runtime.strike(1, target, 0, &scene, &store, Strike { bonus: 0, weapon_damage: false, cost: 0, burn: effects.clone(), ..bolt() }).unwrap();
    for (now, health, vigor) in [(0,60,100), (1000,55,100), (2000,50,93), (3000,50,93), (4000,50,86), (6000,50,79), (7000,50,79)] {
        runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(runtime.actors[&target].health, health, "health at {now}");
        assert_eq!(runtime.actors[&target].vigor, Some(vigor), "vigor at {now}");
    }
    runtime.strike(1, target, 8000, &scene, &store, Strike { bonus: 0, weapon_damage: false, cost: 0, burn: effects, ..bolt() }).unwrap();
    runtime.burns = vec![Burn { skill: 0x456, source: 1, target, per_tick: 1, vigor_per_tick: 0, period: 1000, next: 10000, until: 20000 }; MAX_TIMED-3];
    assert!(runtime.admit_effects(0, 1, 0, 0).is_ok());
    assert!(runtime.admit_effects(0, 2, 0, 0).is_err(), "queued strike reserves both native timers");
    drop(store); std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn live_rating_categories_compare_priority_rank_and_cast_then_restore() {
    let (mut runtime, scene, mut store, path, _) = fixture("rating-priority");
    let attack = |effect, rank, amount, duration_ms| RatingEffect {
        ratings: crate::combat::Ratings { attack: [amount; 3], ..Default::default() },
        duration_ms, effect, rank,
    };
    // Same category and priority. A later lower rank cannot displace a higher rank.
    runtime.add_ratings(1, 0x6b, &[attack(0x6f000348, 50, 70, 5000)], 100).unwrap();
    runtime.add_ratings(1, 0x564, &[attack(0x70003745, 49, 74, 3000)], 200).unwrap();
    assert_eq!(runtime.ratings_for(1).attack, [70; 3]);
    runtime.add_ratings(1, 0x564, &[attack(0x70003745, 50, 75, 3000)], 300).unwrap();
    assert_eq!(runtime.ratings_for(1).attack, [75; 3]);
    // Priority two beats priority one even with a smaller numerical bonus.
    runtime.add_ratings(1, 0x71, &[attack(0x7000079b, 1, 20, 500)], 400).unwrap();
    runtime.add_ratings(1, 0x123, &[attack(0x70000956, 1, -7, 6000)], 410).unwrap();
    runtime.add_ratings(2, 0x6b, &[attack(0x6f000348, 1, 7, 5000)], 420).unwrap();
    assert_eq!(runtime.ratings_for(1).attack, [13; 3]);
    assert_eq!(runtime.ratings_for(2).attack, [7; 3]);
    let strip = runtime.player_effects(1, 500);
    assert_eq!(strip.len(), 5);
    assert_eq!(strip[&(1, 0x564, 0x70003745, 300)].rank, 50);
    for (now, amount) in [(900, 68), (3300, 63), (5100, -7), (6410, 0)] {
        runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(runtime.ratings_for(1).attack, [amount; 3]);
    }
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn same_spell_retains_each_cast_and_restores_the_next_active_grant() {
    let (mut runtime, scene, mut store, path, _) = fixture("buff-casters");
    let attack = |rank, amount, duration_ms| RatingEffect {
        effect: 0x6f000348, rank, duration_ms,
        ratings: crate::combat::Ratings { attack: [amount; 3], ..Default::default() },
    };
    let vigor = |rank, vigor, duration_ms| Regen { effect: 0x6f000333, rank, health: 1., vigor, duration_ms };
    for (caster, start, rating, regen) in [
        (2, 0, attack(50, 70, 1000), vigor(50, 2., 1000)),
        (1, 100, attack(1, 7, 1500), vigor(1, 1.1, 1500)),
        (1, 400, attack(1, 7, 1500), vigor(1, 1.1, 1500)),
    ] {
        runtime.add_ratings_from(caster, 1, 0x6b, &[rating], start).unwrap();
        runtime.boost_regen_from(caster, 1, 0x67, &[regen], start).unwrap();
    }
    let grants = runtime.player_effects(1, 500);
    assert_eq!(grants.len(), 6);
    assert_eq!(grants[&(2, 0x67, 0x6f000333, 0)].start, 0);
    assert_eq!(grants[&(1, 0x67, 0x6f000333, 400)].start, 400);
    assert_eq!(runtime.regeneration_for(1), (1., 2.));
    assert_eq!(runtime.ratings_for(1).attack, [70; 3]);
    runtime.tick(1600, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(runtime.regeneration_for(1), (1., 1.1));
    assert_eq!(runtime.ratings_for(1).attack, [7; 3]);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn same_caster_recasts_keep_independent_handles_and_reactivate_the_survivor() {
    use ac2_net::protocol::{unpack_values, PackValue};
    let (mut runtime, scene, mut store, path, _) = fixture("buff-recast");
    let mut strip = crate::effects::Strip::default();
    let mut update = |runtime: &Encounters, now| {
        let visible = runtime.player_effects(1, now);
        let messages = strip.update(visible, now, 200. + now as f64 / 1000.).unwrap();
        messages.into_iter().map(|message| {
            let function = u32::from_le_bytes(message[4..8].try_into().unwrap());
            let args = unpack_values(&message[12..]).unwrap();
            let Some(PackValue::Int(id)) = args.last() else { panic!("missing effect handle") };
            (function, *id)
        }).collect::<Vec<_>>()
    };
    let grant = |rank, vigor| Regen { effect: 0x6f000333, rank, health: 1., vigor, duration_ms: 180_000 };
    runtime.boost_regen_batch(1, 0x67, &[grant(50, 2.)], 100).unwrap();
    assert_eq!(update(&runtime, 100), [(0x82080017, 3)]);
    runtime.boost_regen_batch(1, 0x67, &[grant(1, 1.1)], 103_415).unwrap();
    assert_eq!(update(&runtime, 103_415), [(0x82080017, 4)]);
    runtime.boost_regen_batch(1, 0x67, &[grant(1, 1.1)], 103_415).unwrap();
    assert!(update(&runtime, 103_500).is_empty(), "same application is idempotent");
    assert_eq!(runtime.regeneration_for(1), (1., 2.));
    runtime.tick(180_100, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(update(&runtime, 180_100), [(0x82080016, 3)]);
    assert_eq!(runtime.regeneration_for(1), (1., 1.1));
    runtime.tick(283_415, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(update(&runtime, 283_415), [(0x82080016, 4)]);
    assert_eq!(runtime.regeneration_for(1), (1., 1.));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn equal_priority_rank_and_cast_keep_first_grant_in_both_orders() {
    let (mut runtime, scene, mut store, path, _) = fixture("buff-tie");
    // Both have category 23 and priority one. Neither DID nor skill number
    // breaks a tie. At rank one these DAT curves give different multipliers.
    let a = (0x5f8, Regen { effect: 0x6f003ade, rank: 1, health: 1., vigor: 1.5, duration_ms: 120_000 });
    let b = (0x67, Regen { effect: 0x6f000333, rank: 1, health: 1., vigor: 1.1, duration_ms: 180_000 });
    for (player, pair) in [(1, [a,b]), (2, [b,a])] {
        for (skill, effect) in pair {
            runtime.boost_regen_batch(player, skill, &[effect], 100).unwrap();
        }
        assert_eq!(runtime.regeneration_for(player), (1., pair[0].1.vigor));
        runtime.boost_regen_batch(player, pair[0].0, &[pair[0].1], 100).unwrap();
        assert_eq!(runtime.regeneration_for(player), (1., pair[0].1.vigor), "replay preserves priority");
    }
    runtime.tick(120_100, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(runtime.regeneration_for(1), (1., 1.1));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn live_regeneration_keeps_independent_health_and_falls_back_to_vigor_potion() {
    let (mut runtime, scene, mut store, path, _) = fixture("regen-priority");
    let potion = Regen { effect: 0x70000a1c, health: 1., vigor: 1.25, rank: 45, duration_ms: 5000 };
    let vigor = Regen { effect: 0x700008fe, health: 1., vigor: 1.5, rank: 1, duration_ms: 1000 };
    let health = Regen { effect: 0x700008fd, health: 1.5, vigor: 1., rank: 1, duration_ms: 2000 };
    runtime.boost_regen_batch(1, 0x292, &[health, vigor], 0).unwrap();
    runtime.boost_regen(1, potion.effect, potion, 250).unwrap();
    assert_eq!(runtime.regeneration_for(1), (1.5, 1.5));
    assert_eq!(runtime.player_effects(1, 250).len(), 3);
    assert_eq!(runtime.regeneration_for(2), (1., 1.));
    for (now, expected) in [(1000, (1.5, 1.25)), (2000, (1., 1.25)), (5250, (1., 1.))] {
        runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(runtime.regeneration_for(1), expected);
    }
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn compound_ratings_expire_individually_and_refresh_as_a_bundle() {
    let (mut runtime, scene, mut store, path, _) = fixture("rating-bundle");
    let armor = crate::combat::Ratings { armor: 5, ..Default::default() };
    let attack = crate::combat::Ratings { attack: [7, 0, 0], ..Default::default() };
    let effects = [RatingEffect { rank: 1, ratings: armor, duration_ms: 500, effect: 0x70000021 }, RatingEffect { rank: 1, ratings: attack, duration_ms: 2000, effect: 0x70000022 }];
    runtime.add_ratings(1, 0x59, &effects, 0).unwrap();
    assert_eq!(runtime.player_effects(1, 0).len(), 2);
    assert!(runtime.player_effects(2, 0).is_empty());
    runtime.tick(500, &scene, &mut store, [1].into_iter(), None).unwrap();
    let visible = runtime.player_effects(1, 500);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[&(1, 0x59, 0x70000022, 0)].until, 2000);
    assert_eq!(runtime.ratings_for(1).armor, 0);
    assert_eq!(runtime.ratings_for(1).attack[0], 7);
    runtime.add_ratings(1, 0x59, &effects, 600).unwrap();
    assert_eq!(runtime.player_effects(1, 600)[&(1, 0x59, 0x70000022, 0)].start, 600);
    assert_eq!(runtime.ratings_for(1).armor, 5);
    assert_eq!(runtime.ratings_for(1).attack[0], 7, "refresh never doubles the surviving component");
    runtime.tick(1100, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(runtime.ratings_for(1).armor, 0);
    runtime.tick(2500, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert_eq!(runtime.ratings_for(1).attack[0], 7);
    runtime.tick(2600, &scene, &mut store, [1].into_iter(), None).unwrap();
    assert!(runtime.player_effects(1, 2600).is_empty());
    assert!(runtime.ratings_for(1).is_empty());
    drop(store); std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn effect_capacity_counts_queued_components_and_failed_replacement_is_atomic() {
    let (mut runtime, scene, store, path, target) = fixture("rating-capacity");
    let rating = crate::combat::Ratings { armor: 1, ..Default::default() };
    let effect = RatingEffect { rank: 1, ratings: rating, duration_ms: 1000, effect: 0x70000021 };
    runtime.ratings = (0..MAX_TIMED-2).map(|id| (1, BuffSource { skill: id as u32, caster: 1, cast: None }, effect, 10000)).collect();
    runtime.strike(1, target, 0, &scene, &store, Strike { ratings: vec![effect; 2], ..bolt() }).unwrap();
    assert!(runtime.admit_effects(1, 0, 0, 0).is_err(), "pending two-part debuff reserves two slots");
    assert!(runtime.admit_effects(0, 0, 0, 0).is_ok());
    let before = runtime.ratings.clone();
    assert!(runtime.add_ratings(1, 0, &vec![effect; 4], 0).is_err());
    assert_eq!(runtime.ratings, before, "capacity rejection keeps the old bundle intact");
    drop(store); std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn an_expired_heal_never_catches_up_after_a_stall_but_instant_support_lands() {
    let (mut runtime, mut scene, mut store, path, _) = fixture("expiry");
    store
        .progression_command("local", 1, Command::Damage(60))
        .unwrap();
    let before = store.characters[&1].progression.health;
    runtime
        .mend(
            1,
            0x123,
            1,
            Over {
                effect: 0,
                health: 5,
                vigor: 0,
                period_ms: 1000,
                duration_ms: 2000,
            },
            0,
            0,
        )
        .unwrap();
    runtime
        .tick(3000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression.health, before);
    runtime
        .mend(
            1,
            0x124,
            1,
            Over {
                effect: 0,
                health: 25,
                vigor: 0,
                period_ms: 1000,
                duration_ms: 0,
            },
            0,
            3000,
        )
        .unwrap();
    runtime
        .tick(3100, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression.health, before + 25);
    assert!(runtime.mends.is_empty());
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn zero_cost_ranged_skill_releases_without_spending_vigor() {
    let (mut runtime, mut scene, mut store, path, target) = fixture("free");
    let before = store.characters[&1].progression.vigor;
    runtime
        .strike(1, target, 0, &scene, &store, Strike { cost: 0, ..bolt() })
        .unwrap();
    // The server obtains this category from the equipped implement.
    runtime.attacks.get_mut(&1).unwrap().category = 2;
    let events = runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::SkillSwing { .. })));
    assert_eq!(
        runtime.actors[&target].health, 60,
        "No impact before release"
    );
    let events = runtime
        .tick(
            crate::projectiles::RELEASE_MS,
            &mut scene,
            &mut store,
            [1].into_iter(),
            None,
        )
        .unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::Fx {target:1,fx:0x410004a9})));
    let flight = events.iter().find_map(|e| match e {
        Event::Projectile {profile,flight_ms,..} => {assert_eq!(profile.entity,0x47000d04);Some(*flight_ms)},
        _=>None,
    }).expect("Flame Bolt releases its native missile");
    assert!(!events.iter().any(|e|matches!(e,Event::Hit{..})),"Release is not impact");
    let events=runtime.tick(crate::projectiles::RELEASE_MS+flight,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert!(events.iter().any(|e| matches!(e, Event::Hit {victim, health_change, ..} if *victim == target && *health_change < 0)));
    assert_eq!(events.iter().filter(|e|matches!(e,Event::Fx{..})).count(),1,"One authored target impact");
    assert!(events.iter().any(|e|matches!(e,Event::Fx{fx:0x41000241,..})));
    let burn=runtime.tick(crate::projectiles::RELEASE_MS+flight+1000,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert!(burn.iter().any(|e|matches!(e,Event::Hit{health_change:-1,..})));
    assert!(!burn.iter().any(|e|matches!(e,Event::Fx{..}|Event::Projectile{..}|Event::SkillSwing{..})),"A burn tick cannot recast a spell");
    assert_eq!(store.characters[&1].progression.vigor, before);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn zero_regeneration_does_not_submit_invalid_zero_healing() {
    let (mut runtime, mut scene, mut store, path, _) = fixture("zero-regen");
    runtime.actors.clear();
    runtime.next_regen = 0;
    store
        .progression_command("local", 1, Command::Damage(60))
        .unwrap();
    store
        .progression_command("local", 1, Command::SpendVigor(50))
        .unwrap();
    let before = store.characters[&1].progression.clone();
    runtime
        .boost_regen(
            1,
            0x123,
            Regen { rank: 1,
                effect: 0,
                health: 0.0,
                vigor: 0.0,
                duration_ms: 1000,
            },
            0,
        )
        .unwrap();
    runtime
        .tick(0, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression, before);
    runtime
        .tick(
            runtime.regen_interval.max(1000),
            &mut scene,
            &mut store,
            [1].into_iter(),
            None,
        )
        .unwrap();
    assert!(store.characters[&1].progression.health > before.health);
    assert!(store.characters[&1].progression.vigor > before.vigor);
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn regeneration_components_expire_refresh_and_fail_atomically() {
    let (mut runtime,mut scene,mut store,path,_)=fixture("regen-bundle");
    runtime.actors.clear();runtime.next_regen=0;
    store.progression_command("local",1,Command::Damage(100)).unwrap();
    store.progression_command("local",1,Command::SpendVigor(100)).unwrap();
    let before=store.characters[&1].progression.clone();
    let effects=[Regen { rank: 1,effect: 0,health:0.0,vigor:1.0,duration_ms:1000},Regen { rank: 1,effect: 0,health:1.0,vigor:0.0,duration_ms:10000}];
    runtime.boost_regen_batch(1,0x59,&effects,0).unwrap();
    runtime.tick(0,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    assert_eq!(store.characters[&1].progression,before);
    runtime.next_regen=1001;
    runtime.tick(1001,&mut scene,&mut store,[1].into_iter(),None).unwrap();
    let after=&store.characters[&1].progression;
    assert!(after.health>before.health,"health multiplier expires independently");
    assert_eq!(after.vigor,before.vigor,"vigor multiplier remains active");
    assert_eq!(runtime.regen.len(),1);
    runtime.boost_regen_batch(1,0x59,&effects,2000).unwrap();
    assert_eq!(runtime.regen.len(),2,"refresh replaces, rather than stacks, the bundle");
    let snapshot=runtime.regen.clone();
    let invalid=[effects[0],Regen {health:f32::NAN,..effects[1]}];
    assert!(runtime.boost_regen_batch(1,0x59,&invalid,3000).is_err());
    assert_eq!(runtime.regen,snapshot,"invalid second component cannot erase a live buff");
    for n in 0..MAX_TIMED-runtime.regen.len() {
        runtime.regen.push((100+n as u64, BuffSource { skill: 0, caster: 0, cast: None }, effects[0], 50000));
    }
    assert!(runtime.admit_effects(0,0,0,0).is_ok(),"full regeneration capacity does not block unrelated attacks");
    assert!(runtime.admit_effects(0,0,0,1).is_err());
    assert!(runtime.boost_regen_batch(1,0x59,&effects,3000).is_ok(),"a full service can replace an existing equal-sized bundle");
    let snapshot=runtime.regen.clone();
    assert!(runtime.boost_regen_batch(2,0x59,&effects,3000).is_err());
    assert_eq!(runtime.regen,snapshot);
    drop(store);std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn recasting_a_single_tick_heal_refreshes_instead_of_stacking() {
    let (mut runtime, mut scene, mut store, path, _) = fixture("refresh");
    store
        .progression_command("local", 1, Command::Damage(60))
        .unwrap();
    let before = store.characters[&1].progression.health;
    let effect = Over {
        effect: 0,
        health: 5,
        vigor: 0,
        period_ms: 1000,
        duration_ms: 1000,
    };
    runtime.mend(1, 0x123, 1, effect, 0, 0).unwrap();
    runtime.mend(1, 0x123, 1, effect, 0, 500).unwrap();
    runtime
        .tick(1000, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression.health, before);
    runtime
        .tick(1500, &mut scene, &mut store, [1].into_iter(), None)
        .unwrap();
    assert_eq!(store.characters[&1].progression.health, before + 5);
    assert!(runtime.mends.is_empty());
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn fellowship_xp_is_local_opt_in_and_replays_with_the_kill() {
    use crate::{groups, quests::Command as Quest};
    for (shared, quest_drop) in [(false, false), (true, false), (true, true)] {
        let (mut runtime, mut scene, mut store, path, target) = fixture("fellowship-xp");
        let mut online = BTreeMap::new();
        for (id, name, offset) in [
            (1, "Spell Tester", 0.0),
            (2, "Nearby Member", 2.0),
            (3, "Distant Member", 60.0),
            (4, "Nearby Outsider", 2.0),
            (5, "Fallen Member", 2.0),
        ] {
            let mut position = Placement::HUMAN_START;
            position.coordinates[1] += offset;
            if id != 1 {
                store.create("local", name).unwrap();
                let bytes = world::create_stationary_object(&world::StationaryObject {
                    character_id: id,
                    parent_visual_did: 1,
                    entity_did: 2,
                    cell_id: position.cell,
                    position: position.coordinates,
                    orientation: position.orientation(),
                    instance_stamp: 1,
                    visual_ordering_stamp: 0,
                    timestamps: [0; 4],
                }).unwrap();
                scene.enter(Body::new(id, position, bytes).unwrap()).unwrap();
            }
            let p = &store.characters[&id].progression;
            online.insert(id, groups::Member {
                id, name: name.into(), level: u32::from(p.level().number),
                health: p.health, max_health: p.max_health(),
                vigor: p.vigor, max_vigor: p.max_vigor(),
                cell: position.cell,
            });
        }
        assert!(scene.combat_distance(2, target).unwrap() < groups::XP_SHARE_RANGE);
        assert!(scene.combat_distance(3, target).unwrap() > groups::XP_SHARE_RANGE);
        let mut fellows = groups::Runtime::default();
        let plan = fellows.prepare(1, &groups::Request::Create {
            name: "Quest Party".into(), looting: 0, social: !shared,
        }, 0, &online).unwrap();
        fellows.commit(plan).unwrap();
        for id in [2, 3, 5] {
            let plan = fellows.prepare(1, &groups::Request::Invite(id), 1, &online).unwrap();
            fellows.commit(plan).unwrap();
            let plan = fellows.prepare(id, &groups::Request::Accept(1), 2, &online).unwrap();
            fellows.commit(plan).unwrap();
        }
        let health = store.characters[&5].progression.health;
        store.progression_command("local", 5, Command::Damage(health)).unwrap();

        if quest_drop {
            for command in [Quest::ShelterGuard, Quest::ShelterLieutenant, Quest::ShelterSentry] {
                store.quest_command("local", 1, command).unwrap();
            }
        }
        let actor = runtime.actors.get_mut(&target).unwrap();
        actor.entity = crate::shelter::DIGGER;
        actor.rule.xp = 11;
        actor.rule.gold = 3;
        actor.health = 1;
        runtime.strike(1, target, 0, &scene, &store, bolt()).unwrap();
        let events = runtime.tick_with_fellowships(
            0, &scene, &mut store, [1, 2, 3, 4, 5].into_iter(), None, Some(&fellows)
        ).unwrap();

        let member_xp = if shared { 5 } else { 0 };
        assert_eq!(store.characters[&1].progression.xp, 1011 - member_xp);
        assert_eq!(store.characters[&1].progression.gold, 3);
        assert_eq!(store.characters[&2].progression.xp, member_xp);
        for id in 2..=5 {
            assert_eq!(store.characters[&id].progression.gold, 0);
            assert_eq!(store.characters[&id].quests, crate::quests::Book::default());
        }
        for id in [3, 4, 5] {
            assert_eq!(store.characters[&id].progression.xp, 0);
        }
        assert_eq!(events.iter().filter(|event| matches!(event, Event::Owner { player: 2, .. })).count(), usize::from(shared));
        let killer=&store.characters[&1];
        assert!(killer.inventory.items().all(|item|item.definition!=crate::shelter::TOOL));
        assert_eq!(crate::shelter::drop(&killer.quests,&killer.inventory,crate::shelter::DIGGER).is_some(),quest_drop);
        let expected = store.characters.clone();
        drop(store);
        let replayed = Store::open(&path).unwrap();
        for id in 1..=5 {
            assert_eq!(replayed.characters[&id].progression, expected[&id].progression);
            assert_eq!(replayed.characters[&id].quests, expected[&id].quests);
            assert_eq!(replayed.characters[&id].inventory, expected[&id].inventory);
        }
        drop(replayed);
        std::fs::remove_dir_all(path).unwrap();
    }
}

fn train_aura(store: &mut Store) {
    store.progression_command("local", 1, Command::AwardXp(10_000)).unwrap();
    for id in [0x59, 0x55, 0x64, 0x67] {
        if store.characters[&1].skills.get(id).is_none() {
            store.skill_command("local", 1, crate::skills::Command::Train(id)).unwrap();
        }
    }
}

#[test]
fn aura_renews_while_active_without_recasting_or_catchup() {
    let (mut runtime, scene, mut store, path, _) = fixture_as("aura-pulse", Some(1));
    train_aura(&mut store);
    let buff = Regen { effect: 0x6f000333, rank: 1, health: 1., vigor: 1.1, duration_ms: 180_000 };
    runtime.boost_regen_batch(1, 0x67, &[buff], 100).unwrap();
    runtime.remember_aura(1, 0x67, &[], &[buff], 100);
    let mut strip = crate::effects::Strip::restore(&store.characters[&1], 0, 0.).0;
    let mut apply = |rt: &Encounters, now| {
        strip.update(rt.player_effects(1, now), now, 200. + now as f64 / 1000.).unwrap()
    };
    let start = apply(&runtime, 100);
    assert_eq!(start.len(), 2);
    let word = |d: &[u8], off| u32::from_le_bytes(d[off..off+4].try_into().unwrap());
    let flags = |d: &[u8]| word(d, 124);
    assert_eq!((flags(&start[0]), flags(&start[1])), (0xc52, 0x251));
    assert_eq!(word(&start[0], 188), word(&start[1], 188) + 1);
    assert_eq!(word(&start[1], 112), 0x70001737);
    assert_eq!(word(&start[1], 140), 33);
    for (now, changes, timers) in [(120_000, 0, 1), (120_100, 1, 2), (180_100, 1, 1), (990_100, 2, 1)] {
        runtime.tick(now, &scene, &mut store, [1].into_iter(), None).unwrap();
        assert_eq!(apply(&runtime, now).len(), changes);
        assert_eq!(runtime.regen.len(), timers);
        assert_eq!(runtime.regeneration_for(1), (1., 1.1));
    }
    runtime.tick(990_200, &scene, &mut store, std::iter::empty(), None).unwrap();
    assert_eq!(apply(&runtime, 990_200).len(), 2);
    assert!(runtime.auras.is_empty());
    assert_eq!(runtime.regeneration_for(1), (1., 1.));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn fellowship_aura_respects_recipient_priority_and_separate_interiors() {
    use crate::groups;
    let (mut rt, mut scene, mut store, path, _) = fixture_as("aura-party", Some(1));
    train_aura(&mut store);
    let origin = Placement::HUMAN_START;
    enter_member(2, "Party Member", origin, &mut scene, &mut store);
    let mut online = BTreeMap::new();
    for (id, name) in [(1, "Spell Tester"), (2, "Party Member")] {
        let p = &store.characters[&id].progression;
        online.insert(id, groups::Member {
            id, name: name.into(), cell: origin.cell, level: p.level().number.into(),
            health: p.health, max_health: p.max_health(), vigor: p.vigor, max_vigor: p.max_vigor(),
        });
    }
    let mut party = groups::Runtime::default();
    for (who, request) in [
        (1, groups::Request::Create { name: "Pulse Party".into(), looting: 0, social: false }),
        (1, groups::Request::Invite(2)),
        (2, groups::Request::Accept(1)),
    ] {
        let plan = party.prepare(who, &request, 1, &online).unwrap();
        party.commit(plan).unwrap();
    }
    let buff = Regen { effect: 0x6f000333, rank: 50, health: 1., vigor: 2., duration_ms: 180_000 };
    let priority_two = Regen { effect: 0x6f0004d2, rank: 1, vigor: 1.5, ..buff };
    rt.boost_regen_batch(1, 0x67, &[buff], 100).unwrap();
    rt.remember_aura(1, 0x67, &[], &[buff], 100);
    rt.boost_regen_batch(2, 0x280, &[priority_two], 100).unwrap();
    for now in [100, 120_100] {
        rt.tick_with_fellowships(now, &scene, &mut store, [1,2].into_iter(), None, Some(&party)).unwrap();
        assert_eq!(rt.regeneration_for(2), (1., 1.5), "new pulses cannot override higher priority");
    }
    scene.remove(2);
    let remote = Placement { cell: origin.cell + 0x10000, ..origin };
    enter_created(2, remote, &mut scene, &store);
    for (now, expected) in [(180_100, 2.), (240_100, 2.), (300_100, 1.)] {
        rt.tick_with_fellowships(now, &scene, &mut store, [1,2].into_iter(), None, Some(&party)).unwrap();
        assert_eq!(rt.regeneration_for(2), (1., expected), "recipient at {now}");
        assert_eq!(rt.regeneration_for(1), (1., 2.));
    }
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}
