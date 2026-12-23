use pyrealium::{dat::Dat, windmill};
#[test]
fn windmill_assets_and_native_map_are_compatible() {
    let Ok(path) = std::env::var("AC2_TEST_GAME_DATA") else {
        return;
    };
    let mut dat = Dat::open(std::path::Path::new(&path).join("portal.dat")).unwrap();
    assert_eq!(windmill::validate(&mut dat).unwrap().len(), 3);
    let map = windmill::survey_map();
    assert_eq!(map.radius, 70);
    let mine = pyrealium::harvesting::mine(map.mine).unwrap();
    assert_eq!(
        (mine.material, mine.quantity, mine.uses),
        (windmill::STONE, 25, 3)
    );
    let mut geo = pyrealium::geometry::Geometry::open(std::path::Path::new(&path)).unwrap();
    let t = windmill::content().map_location;
    let point = pyrealium::movement::Placement {
        cell: t[0] as u32,
        coordinates: [t[1] as f32, t[2] as f32, t[3] as f32],
        heading: 0,
    };
    let point = geo
        .ground(point, 20., 20.)
        .expect("native quarry destination needs walkable ground");
    assert!(geo.contact(point) && geo.dry_ground(point));
}

#[test]
fn gear_fixture_matches_both_scenery_pivots_and_recorded_approaches() {
    use pyrealium::{geometry::Geometry, movement::Placement};
    let row = include_str!("../content/windmill-world-v1.tsv").lines()
        .find(|s| s.starts_with("8140d500470015ce")).unwrap();
    let columns = row.split('\t').collect::<Vec<_>>();
    let cell = u32::from_str_radix(columns[3], 16).unwrap();
    assert_eq!(cell, 0x8ebb000b);
    let transform: Vec<u8> = columns[4..11].iter()
        .flat_map(|v| v.parse::<f32>().unwrap().to_le_bytes()).collect();
    for env in ["AC2_TEST_ICEFIRE_PORTAL", "AC2_TEST_LEGIONS_PORTAL", "AC2_TEST_7230_PORTAL"] {
        let Some(path) = std::env::var_os(env) else { continue };
        let dir = std::path::Path::new(&path).parent().unwrap();
        let block = Dat::open(dir.join("cell_1.dat")).unwrap().read(0x8ebbfffe).unwrap();
        // The two CLandBlockInfo entries are the rotor and the building.
        for template in [0x470002bbu32, 0x470002bc] {
            let mut anchor = template.to_le_bytes().to_vec();
            anchor.extend(&transform);
            assert_eq!(block.windows(anchor.len()).filter(|w| *w == anchor).count(), 1, "{env}");
        }
        let mut geometry = Geometry::open(dir).unwrap();
        for coordinates in [[33.801,43.323,149.579],[37.652,46.665,149.579]] {
            let approach = Placement { cell, coordinates, heading: 0 };
            assert!(geometry.dry_ground(approach) && geometry.body_fits(approach, 0.3, 1.8), "{env}");
        }
    }
}

#[test]
fn recorded_pyreal_site_is_reachable_and_sound_heart_uses_the_health_graph() {
    use pyrealium::{geometry::Geometry, movement::Placement};
    let row = include_str!("../content/pump-pyreal-v1.tsv").lines().find(|s|s.starts_with("8140")).unwrap();
    let f = row.split('\t').collect::<Vec<_>>();
    assert_eq!(u64::from_str_radix(f[0],16).unwrap(),pyrealium::pumping_iron::SITE);
    let site = Placement {
        cell: u32::from_str_radix(f[3],16).unwrap(),
        coordinates: [f[4].parse().unwrap(),f[5].parse().unwrap(),f[6].parse().unwrap()], heading: 0,
    };
    for env in ["AC2_TEST_ICEFIRE_PORTAL", "AC2_TEST_LEGIONS_PORTAL", "AC2_TEST_7230_PORTAL"] {
        let Some(path) = std::env::var_os(env) else { continue };
        let path = std::path::Path::new(&path);
        let mut data = Dat::open(path).unwrap();
        let patched = env == "AC2_TEST_ICEFIRE_PORTAL";
        let effect = data.read(if patched {0x6f001b0f} else {0x6f000223}).unwrap();
        for word in [0x40107u32,10800f32.to_bits(),40f32.to_bits()] {
            assert!(effect.chunks_exact(4).any(|w|w==word.to_le_bytes()),"{env} {word:08x}");
        }
        let quest = data.read(if patched {0x6f0008cf} else {0x6f002c7c}).unwrap();
        assert_eq!(&quest[104..108],&pyrealium::pumping_iron::QUEST.to_le_bytes());
        let mut geo = Geometry::open(path.parent().unwrap()).unwrap();
        let feet = geo.ground(site, 2., 2.).expect("ground beneath Pyreal");
        assert!(geo.dry_ground(feet) && geo.body_fits(feet,0.3,1.8),"{env}");
    }
}
