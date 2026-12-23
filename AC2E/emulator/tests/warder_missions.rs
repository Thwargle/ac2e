use pyrealium::{dat::Dat, geometry::Geometry, movement::Placement};
use std::path::Path;

#[test]
fn warder_assets_and_portal_landings() {
    for env in [
        "AC2_TEST_LEGIONS_PORTAL",
        "AC2_TEST_7230_PORTAL",
        "AC2_TEST_ICEFIRE_PORTAL",
    ] {
        let Some(path) = std::env::var_os(env) else {
            continue;
        };
        let path = Path::new(&path);
        let mut dat = Dat::open(path).unwrap();
        let ice = env == "AC2_TEST_ICEFIRE_PORTAL";
        let master = dat.read(0x70001a86).unwrap();
        let scene = pyrealium::ui::esper_story(&master).unwrap();
        assert_eq!(scene.len(), 788);
        let mut receipt = scene.clone();
        receipt[8..12].copy_from_slice(&55u32.to_le_bytes());
        assert!(pyrealium::script::decode_with_story(0x82130013, &receipt, Some(&scene)).is_ok());
        receipt[80] ^= 1;
        assert!(pyrealium::script::decode_with_story(0x82130013, &receipt, Some(&scene)).is_err());
        let effect = dat.read(if ice { 0x6f001a9f } else { 0x6f00020b }).unwrap();
        for word in [196905, 10800f32.to_bits(), 1.2f32.to_bits()] {
            assert!(
                effect.chunks_exact(4).any(|w| w == word.to_le_bytes()),
                "{env} Flurry {word:x}"
            );
        }
        let recipe = dat.read(if ice { 0x6f0002be } else { 0x6f001f15 }).unwrap();
        assert!(!recipe.is_empty());
        for entity in if ice {
            [
                0xb22, 0xb23, 0xb24, 0xb25, 0x1337, 0x14a7, 0x1b8a, 0x1b8c, 0x1b8f, 0x1b91, 0x111a,
                0x10af, 0x10b0, 0x620, 0x621, 0xf58, 0x239b, 0x80e, 0x1c32, 0xdf4, 0x10a4, 0xded,
                0xdf6,
            ]
        } else {
            [
                0x15d9, 0x15dd, 0x15db, 0x15d4, 0x15b9, 0x15e1, 0x15ee, 0x15e2, 0x15e3, 0x15e4,
                0x156c, 0x10a7, 0x10bb, 0x109d, 0x11b8, 0x1552, 0x15d0, 0x15d2, 0xff9, 0x1006,
                0x10d3, 0x1008, 0x100a,
            ]
        } {
            dat.read(0x47000000 | entity).unwrap();
            dat.read(0x81000000 | entity).unwrap();
        }
        let cache: serde_json::Value =
            serde_json::from_str(include_str!("../content/order-caches-v1.json")).unwrap();
        for row in cache["items"].as_array().unwrap() {
            for field in [usize::from(ice), 2 + usize::from(ice)] {
                let id = row[field].as_u64().unwrap() as u32;
                dat.read(id)
                    .unwrap_or_else(|_| panic!("{env} missing cache asset {id:08x}"));
            }
        }
        let mut geometry = Geometry::open(path.parent().unwrap()).unwrap();
        for line in include_str!("../content/warder-missions-v1.tsv")
            .lines()
            .filter(|l| l.starts_with("8140d5010000001"))
            .chain(
                include_str!("../content/order-caches-v1.tsv")
                    .lines()
                    .filter(|l| l.starts_with("8140")),
            )
        {
            let f: Vec<_> = line.split('\t').collect();
            let p = Placement {
                cell: u32::from_str_radix(f[3], 16).unwrap(),
                coordinates: [4, 5, 6].map(|j| f[j].parse().unwrap()),
                heading: 0,
            };
            let site = pyrealium::order_cache::site(u64::from_str_radix(f[0], 16).unwrap());
            if let Some(site) = site {
                let d = if ice { site.3 } else { site.2 };
                dat.read(d).unwrap();
                dat.read(0x81000000 | (d & 0xffffff)).unwrap();
                assert_eq!(site.2, u32::from_str_radix(f[1], 16).unwrap());
            }
            // A chest is a static prop. Check the support underneath and
            // an unobstructed interaction position within the server use radius.
            if site.is_some() {
                let floor = geometry.ground(p, 1., 2.);
                let approach = (1..=7).find_map(|step| {
                    (0..16).find_map(|angle| {
                        let a = std::f32::consts::TAU * (angle as f32) / 16.;
                        let r = step as f32 / 2.;
                        let q = geometry.ground(
                            p.translated([r * a.cos(), r * a.sin(), 0.])?,
                            1.5,
                            2.,
                        )?;
                        (q.distance(p)? <= 4.
                            && geometry.contact(q)
                            && geometry.body_fits(q, 0.35, 1.8)
                            && geometry.clear(p, q, 1.))
                        .then_some(q)
                    })
                });
                println!("{env} {} floor {:?} approach {:?}", f[0], floor, approach);
                assert!(approach.is_some(), "{env} unreachable {}", f[0]);
                assert!(
                    floor.is_some_and(|v| v.distance(p).is_some_and(|d| d <= 1.25)),
                    "{env} height {}",
                    f[0]
                );
            } else {
                let floor = geometry
                    .ground(p, 1., 2.)
                    .unwrap_or_else(|| panic!("{env} no floor for {}", f[0]));
                assert!(
                    geometry.contact(floor) && geometry.body_fits(floor, 0.35, 1.8),
                    "{env} blocked {}",
                    f[0]
                );
                assert!(floor.distance(p).unwrap() < 0.02, "{env} height {}", f[0]);
            }
        }
        let mut checked = 0;
        let routes = include_str!("../content/portal-routes.tsv");
        for l in routes.lines().filter(|l| {
            l.starts_with("8140d501")
                || matches!(
                    l.split('\t').next().unwrap_or(""),
                    "8140d60000001001"
                        | "8140fc1000aea451"
                        | "81409716421427a3"
                        | "8140d42ccf270c40"
                        | "8140a0b0f886ea41"
                        | "8140d97000000102"
                        | "8140d98000000101"
                        | "8140d98000000102"
                        | "8140d98000000100"
                        | "8140d97000000100"
                        | "8140d97000000101"
                )
        }) {
            let f: Vec<_> = l.split('\t').collect();
            let target = Placement {
                cell: u32::from_str_radix(f[6], 16).unwrap(),
                coordinates: [7, 8, 9].map(|j| f[j].parse().unwrap()),
                heading: 0,
            };
            let floor = geometry
                .ground(target, 1., 2.)
                .unwrap_or_else(|| panic!("{env} no floor at {}", f[6]));
            assert_eq!(floor.cell, target.cell);
            assert!(
                geometry.contact(floor) && geometry.body_fits(floor, 0.35, 1.8),
                "{env} blocked landing {}",
                f[6]
            );
            assert!(geometry.contact(target), "{env} no contact {target:?}");
            assert!(floor.distance(target).unwrap() < 0.1, "{env} {target:?}");
            checked += 1;
        }
        assert_eq!(checked, 19);
    }
}
