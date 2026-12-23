//! Same-kill equipment counts, including witnessed empty first opens.
//! Input comes from tools/recover_kill_loot.py. One ticket is one corpse.
use super::{Bundles, Catalog, Item};
use crate::creature_ai::{Profile, random};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pick {
    slot: u16,
    definition: Option<u32>,
}

impl Pick {
    fn parse(text: &str) -> Self {
        let (mask, id) = text.split_once(':').map_or((text, None), |(m, d)| {
            let id = u32::from_str_radix(d, 16).unwrap();
            assert_eq!(id >> 24, 0x47);
            (m, Some(id))
        });
        let slot = u16::from_str_radix(mask, 16).unwrap();
        assert!(
            matches!(slot, 1 | 2 | 8 | 16 | 32 | 64 | 192)
                || matches!(slot, 0 | 128 | 768 | 1024) && id.is_some()
        );
        Self {
            slot,
            definition: id,
        }
    }

    fn drudge(&self) -> Option<u32> {
        self.definition
            .filter(|d| (0x47003dfe..=0x47003e09).contains(d))
    }
}

#[derive(Clone)]
struct Pattern {
    empty: bool,
    slots: Vec<Pick>,
}

// A group can have several equivalent DAT definitions. Keep a single
// ticket pool. The actual killer's target ID still gates area/quest loot.
#[derive(Default)]
struct Samples {
    groups: BTreeMap<u32, Vec<Pattern>>,
    by_entity: BTreeMap<u32, u32>,
}

impl Samples {
    fn get(&self, entity: &u32) -> Option<&Vec<Pattern>> {
        self.groups.get(self.by_entity.get(entity)?)
    }
}

fn samples() -> &'static Samples {
    static DATA: OnceLock<Samples> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut tables = Samples::default();
        for line in include_str!("../../content/kill-equipment.tsv").lines() {
            let mut fields = line.split_whitespace();
            let mut ids = fields
                .next()
                .unwrap()
                .split(',')
                .map(|s| u32::from_str_radix(s, 16).unwrap());
            let mob = ids.next().unwrap();
            for id in std::iter::once(mob).chain(ids) {
                assert_eq!(id >> 24, 0x47);
                assert_eq!(*tables.by_entity.entry(id).or_insert(mob), mob);
            }
            let count = fields.next().unwrap().parse::<usize>().unwrap();
            let pattern = fields.next().unwrap();
            assert!(fields.next().is_none() && (1..=1000).contains(&count));
            let slots = match pattern {
                "empty" | "other" => vec![],
                _ => pattern.split(',').map(Pick::parse).collect(),
            };
            assert!(slots.len() < 32);
            tables
                .groups
                .entry(mob)
                .or_default()
                .extend(std::iter::repeat_n(
                    Pattern {
                        empty: pattern == "empty",
                        slots,
                    },
                    count,
                ));
        }
        tables
    })
}

pub(super) fn has_samples(entity: u32) -> bool {
    samples().by_entity.contains_key(&entity)
}

pub(super) fn drudge_species() -> impl Iterator<Item = u32> {
    samples().by_entity.iter().filter_map(|(&mob, group)| {
        samples().groups[group]
            .iter()
            .flat_map(|r| &r.slots)
            .any(|s| s.drudge().is_some())
            .then_some(mob)
    })
}

// Shared 7230 tables here cover Drudge armor. Keep its older observation pool if
// the paired kills would eliminate a previously established rare drop.
pub(super) fn drudge_counts(entity: u32, old: &Bundles) -> Option<(u32, BTreeMap<u32, u32>)> {
    let rows = samples().get(&entity)?;
    let mut counts = BTreeMap::new();
    for row in rows {
        let mut armor = row.slots.iter().filter_map(Pick::drudge);
        if let Some(d) = armor.next() {
            assert!(armor.next().is_none());
            *counts.entry(d).or_default() += 1;
        }
    }
    if old.iter().any(|(_, items)| {
        items
            .iter()
            .any(|item| !counts.contains_key(&item.definition))
    }) {
        return None;
    }
    Some((rows.len() as u32, counts))
}

impl Catalog {
    // Shared and 7230-only creatures can use exact equipment observations.
    // Do not substitute missing templates or renormalize away missed rolls.
    pub(super) fn load_stock_equipment(
        &mut self,
        dat: &mut crate::dat::Dat,
        metadata: &mut BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    ) -> std::io::Result<()> {
        use crate::inventory::{ITEM_NAMESPACE, Location};
        use crate::inventory_request::Metadata;
        #[derive(serde::Deserialize)]
        struct Table {
            entity: u32,
            level: u16,
            aliases: Vec<u32>,
            pooled: bool,
            minimum_only: bool,
            observations: u32,
            recordings: u32,
            donors: Vec<u32>,
            outcomes: Vec<(u32, Vec<u32>)>,
        }
        #[derive(serde::Deserialize)]
        struct File {
            items: Vec<[u32; 4]>,
            tables: Vec<Table>,
        }
        let data: File = serde_json::from_str(include_str!("../../content/kill-equipment-7230.json"))?;
        let armor = crate::apparel::stock_treasure(dat, &data.items.iter().map(|r| r[0]).collect())?;
        let mut candidates = BTreeMap::new();
        let mut accessories = BTreeMap::new();
        for &[id, _, _, _] in &data.items {
            if !armor.contains_key(&id) && !crate::lessons::stock_lesson_weapon(id) {
                if let Ok((info, ints)) = Metadata::load_with_ints(dat, id) {
                    if Self::unrestricted_accessory(info, &ints) {
                        accessories.insert(id, info);
                    } else {
                        candidates.insert(id, Some(info));
                    }
                }
            }
        }
        let weapons = crate::treasure_weapons::compatible(dat, &candidates);
        let mut templates = BTreeMap::new();
        for [definition, _, visual, _] in data.items {
            let (info, equipment_mask) = if let Some(&info) = armor.get(&definition) {
                let Some(slot) = crate::apparel::recovered_slot(definition, visual) else { continue };
                (info, slot)
            } else if let Some(&info) = accessories.get(&definition) {
                (info, info.equipment.unwrap().valid as u16)
            } else if weapons.contains(&definition) {
                let info = candidates[&definition].unwrap();
                (info, info.equipment.unwrap().valid as u16)
            } else {
                continue;
            };
            let item = Item {
                id: ITEM_NAMESPACE + 1, definition, visual, equipment_mask,
                roll: None, quantity: 1, stack_limit: 1, location: Location::Bag(0),
            };
            if weapons.contains(&definition) && crate::treasure_weapons::profile(&item).is_none() {
                continue;
            }
            if dat.read(visual).is_err() || crate::item_services::acquired(7, &item, info).is_err() {
                continue;
            }
            metadata.insert(definition, Some(info));
            templates.insert(definition, item);
        }
        self.weapons.extend(weapons);
        for table in data.tables {
            // Never treat the small, one-slot estimates as complete corpse
            // distributions. Enforce the evidence boundary on the generated data.
            let total: u32 = table.outcomes.iter().map(|r| r.0).sum();
            let supported = if table.minimum_only {
                table.observations >= 2 && total >= table.observations
                    && (table.recordings >= 2 || table.pooled)
                    && table.outcomes.iter().all(|(_, ids)| ids.len() <= 1)
            } else {
                table.observations >= 10 && table.recordings >= 2 && total == table.observations
            };
            if !supported || !table.donors.contains(&table.entity)
                || table.pooled != (table.donors.len() > 1)
            {
                return Err(std::io::Error::other("Invalid stock equipment evidence"));
            }
            let bundles: Bundles = table.outcomes.into_iter().map(|(count, ids)| {
                let items = ids.iter().filter_map(|id| templates.get(id))
                    .filter(|item| !(table.pooled || table.minimum_only) || crate::apparel::required_race(item.definition) != Some(8))
                    .cloned().collect();
                (count, items)
            }).collect();
            if table.minimum_only && bundles.iter().flat_map(|(_, items)| items)
                .map(|i| i.definition).collect::<std::collections::BTreeSet<_>>().len() < 2
            {
                continue;
            }
            if bundles.iter().all(|(_, items)| items.is_empty()) {
                continue;
            }
            for mob in std::iter::once(table.entity).chain(table.aliases) {
                dat.read(mob)?;
                let mut rolls = bundles.clone();
                // A single ticket rolls Drudge armor with its companion gear.
                // Keep the older roll only if it supplies a missing rare piece.
                if let Some(old) = self.drudge_armor.get(&mob) {
                    let covered = old.iter().flat_map(|(_, items)| items).all(|old_item| {
                        rolls.iter().any(|(_, items)| items.iter().any(|i| i.definition == old_item.definition))
                    });
                    if covered {
                        self.drudge_armor.remove(&mob);
                    } else {
                        for (_, items) in &mut rolls {
                            items.retain(|i| crate::apparel::required_race(i.definition) != Some(8));
                        }
                    }
                }
                assert!(self.tables.insert(mob, rolls).is_none());
                self.stock_levels.insert(mob, table.level);
            }
        }
        Ok(())
    }

    // Legions uses these patterns only for inferred equipment. Exact item
    // restrictions, level gates and native trophy rolls still take priority.
    pub(super) fn sampled_equipment(
        &self,
        entity: u32,
        level: u16,
        area: Option<&Bundles>,
        ai: Profile,
        rng: &mut u64,
    ) -> Option<Vec<Item>> {
        let rows = samples().get(&entity)?;
        let pattern = &rows[(random(rng) * rows.len() as f32) as usize];
        if pattern.empty {
            return Some(vec![]);
        }
        let mut observed = self.observed_roll(entity, area, ai, rng);
        observed.retain(|item| {
            self.eligible(item, level) && !self.trophies.contains(entity, item.definition)
        });
        let mut result = Vec::new();
        // Retain the old incidental roll only for items that occurred outside
        // the first-open sample. Never give a measured item a second roll.
        if !observed.is_empty() && random(rng) < 0.35 {
            let item = &observed[(random(rng) * observed.len() as f32) as usize];
            if item.equipment_mask == 0
                && !rows
                    .iter()
                    .flat_map(|r| &r.slots)
                    .any(|pick| pick.definition == Some(item.definition))
            {
                result.push(item.clone());
            }
        }
        for pick in &pattern.slots {
            let fits = |item: &Item| item.equipment_mask == pick.slot;
            // A unique DAT match replaces the guess for this slot only. The
            // normal catalog still controls eligibility and trophy exclusions.
            if let Some(id) = pick.definition {
                // A non-equipment item needs a matching observation on the
                // creature or in this area, or a verified uncut-gem template.
                // Sharing a profile with a quest mob is insufficient.
                let local = pick.slot == 0
                    && area
                        .or_else(|| self.tables.get(&entity))
                        .is_some_and(|bundles| {
                            bundles
                                .iter()
                                .any(|(_, items)| items.iter().any(|item| item.definition == id))
                        });
                if let Some(item) = self.supported.get(&id).filter(|item| {
                    fits(item)
                        && self.eligible(item, level)
                        && !self.trophies.contains(entity, id)
                        && (local
                            || self.exact_treasure.contains(&id)
                            || (pick.slot != 0 && self.treasure.iter().any(|t| t.definition == id)))
                }) {
                    result.push(item.clone());
                    continue;
                }
                // Never substitute other races' armor or a random accessory.
                if pick.drudge().is_some() || matches!(pick.slot, 0 | 128 | 768 | 1024) {
                    continue;
                }
            }
            let unused = |item: &Item| !result.iter().any(|r| r.definition == item.definition);
            // Prefer area and creature observations that are safe generic items.
            let preferred = observed.iter().find(|i| {
                fits(i) && unused(i) && self.treasure.iter().any(|t| t.definition == i.definition)
            });
            if let Some(item) = preferred {
                result.push(item.clone());
                continue;
            }
            let mut pool: Vec<_> = self
                .treasure
                .iter()
                .filter(|i| {
                    fits(i)
                        && self.eligible(i, level)
                        && !self.trophies.contains(entity, i.definition)
                })
                .collect();
            if pool.iter().any(|i| unused(i)) {
                pool.retain(|i| unused(i));
            }
            if !pool.is_empty() {
                result.push(pool[(random(rng) * pool.len() as f32) as usize].clone());
            }
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_tables_keep_misses_joint_drops_and_reserve_lesson_items() {
        let Some(path) = std::env::var_os("AC2_TEST_7230_PORTAL") else { return };
        let mut dat = crate::dat::Dat::open(std::path::Path::new(&path)).unwrap();
        let mut catalog = Catalog::default();
        let mut metadata = BTreeMap::new();
        let legacy: BTreeMap<_, _> = crate::apparel::drudge_treasure(&mut dat)
            .unwrap().into_iter().map(|(item, _)| (item.definition, item)).collect();
        catalog.drudge_armor.insert(0x47000f98, vec![
            (1, vec![legacy[&0x47003e06].clone()]), (11, vec![]),
        ]);
        catalog.drudge_armor.insert(0x4700104a, vec![
            (2, vec![legacy[&0x47003e08].clone()]),
            (2, vec![legacy[&0x47003e09].clone()]), (128, vec![]),
        ]);
        catalog.load_stock_equipment(&mut dat, &mut metadata).unwrap();
        // Runt is fully covered. Carnage Shreth has an additional rare
        // piece, so only its original roll can award Drudge armor.
        assert!(!catalog.drudge_armor.contains_key(&0x47000f98));
        assert_eq!(catalog.drudge_armor[&0x4700104a].len(), 3);
        assert!(catalog.tables[&0x4700104a].iter().all(|(_, items)|
            items.iter().all(|item| crate::apparel::required_race(item.definition) != Some(8))));
        catalog.drudge_armor.clear();
        assert!(!catalog.loaded());
        let mut dropped = std::collections::BTreeSet::new();
        let definitions = |mob| catalog.tables[&mob].iter()
            .flat_map(|(_, items)| items.iter().map(|i| i.definition))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(definitions(0x47004467), definitions(0x47004470));
        assert!(definitions(0x47004467).contains(&0x47000ff1)); // Tower Shield
        assert_eq!(definitions(0x47004472), [0x47000f27, 0x47003796, 0x470037dd].into());
        for mob in [0x4700460e, 0x47004614] {
            assert_eq!(definitions(mob), [0x47000f2e, 0x47000f38].into());
            assert!(catalog.tables[&mob].iter().all(|(n, items)| *n == 1 && items.len() == 1));
        }
        assert_eq!(catalog.tables.len(), 104);
        assert_eq!(catalog.tables[&0x47004483].iter().map(|r| r.0).sum::<u32>(), 11);
        assert_eq!(catalog.tables[&0x47004486].iter().map(|r| r.0).sum::<u32>(), 14);
        assert!(!catalog.tables.contains_key(&0x470045ff));
        assert!(!catalog.tables.contains_key(&0x47001d44));
        assert!(catalog.tables[&0x47000f98].iter().any(|(n, items)|
            *n == 1 && items.iter().any(|i| i.definition == 0x47003e06)));
        assert!(!metadata.contains_key(&0x47000eff));
        let mut rng = 572;
        for (&mob, rows) in &catalog.tables {
            let tickets: u32 = rows.iter().map(|r| r.0).sum();
            match mob {
                0x47004472 => assert_eq!(tickets, 5),
                0x4700460e | 0x47004614 => assert_eq!(tickets, 2),
                _ => assert!(tickets >= 10),
            }
            let mut seen = std::collections::BTreeSet::new();
            let mut misses = 0;
            for _ in 0..1000 {
                let items = catalog.roll(0, mob, Profile::default(), &mut rng);
                misses += usize::from(items.is_empty());
                for item in items {
                    assert!(metadata[&item.definition].is_some());
                    if matches!(item.equipment_mask, 128 | 768 | 1024) {
                        assert!(item.roll.is_none());
                    } else {
                        assert!(item.roll.is_some());
                    }
                    dropped.insert(item.definition);
                    assert!(rows.iter().any(|(_, bundle)| bundle.iter().any(|i|i.definition == item.definition)));
                    seen.insert(item.definition);
                }
            }
            assert!(!seen.is_empty(), "{mob:x} has no valid equipment");
            if rows.iter().any(|(_, items)| items.is_empty()) {
                assert!(misses > 0);
            }
            if mob == 0x4700448b {
                assert!(seen.contains(&0x47001009));
            }
        }
        println!("Stock profiles: {} loaded, {} eligible", metadata.len(), dropped.len());
        assert!(dropped.len() >= 90);
        assert!(dropped.contains(&0x470010cf)); // Onyx Ring
        assert!(dropped.contains(&0x47000ffa)); // Hide Shield
    }
    #[test]
    fn paired_patterns_keep_misses_and_joint_slots() {
        let tables = &samples().groups;
        assert_eq!(tables.len(), 79);
        assert_eq!(samples().by_entity.len(), 85);
        assert_eq!(tables.values().map(Vec::len).sum::<usize>(), 1660);
        assert!(tables.values().all(|rows| rows.len() >= 10));
        let henchman = &tables[&0x4700105d];
        assert_eq!(henchman.iter().filter(|r| r.empty).count(), 23);
        let runt = &tables[&0x47000f98];
        assert_eq!(runt.len(), 12);
        assert_eq!(
            runt.iter()
                .filter(|r| r.slots == [Pick::parse("2:47003e06"), Pick::parse("c0")])
                .count(),
            1
        );
        assert_eq!(
            runt.iter()
                .filter(|r| r.slots.is_empty() && !r.empty)
                .count(),
            1
        );
        let mut drudge = crate::item_services::potion(1, 0);
        drudge.definition = 0x47003e06;
        let mut old = vec![(1, vec![drudge])];
        let (total, hits) = drudge_counts(0x47000f98, &old).unwrap();
        assert_eq!((hits[&0x47003e06], total), (1, 12));
        old[0].1[0].definition = 0x47003e08;
        assert!(drudge_counts(0x47000f98, &old).is_none());
    }

    #[test]
    fn equivalent_variants_share_tickets_without_sharing_other_profiles() {
        for (group, count) in [
            (&[0x4700088c, 0x47000fbe][..], 11),
            (&[0x47000f9c, 0x47000f9d], 20),
            (&[0x47000f81, 0x47000f82], 10),
            (&[0x47001b60, 0x47001b61, 0x47001b62, 0x47001b7d], 13),
        ] {
            let rows = samples().get(&group[0]).unwrap();
            assert_eq!(rows.len(), count);
            for id in group {
                assert!(std::ptr::eq(rows, samples().get(id).unwrap()));
            }
        }
        // Edge Beetle profile 412 cannot borrow profile 413's tickets.
        assert_ne!(samples().by_entity.get(&0x47001279), Some(&0x4700088c));
        for (id, count) in [(0x4700105c, 32), (0x47001018, 23), (0x4700102e, 12)] {
            assert_eq!(samples().get(&id).unwrap().len(), count);
        }
    }

    #[test]
    fn equipment_rolls_preserve_empty_corpses_and_skip_unknown_templates() {
        let mut catalog = Catalog::default();
        let mut rng = 123;
        let ai = Profile::default();
        for slot in [8, 16, 32] {
            let mut item = crate::item_services::potion(1, 0);
            item.definition += u32::from(slot);
            item.equipment_mask = slot;
            catalog.treasure.push(item);
        }
        let mob = 0x4700105d;
        catalog.levels.insert(mob, 44);
        let mut slots = BTreeMap::new();
        for _ in 0..10000 {
            let drops = catalog.roll(0, mob, ai, &mut rng);
            assert!(drops.len() <= 1);
            *slots
                .entry(drops.first().map_or(0, |i| i.equipment_mask))
                .or_insert(0usize) += 1;
        }
        assert!((8650..8950).contains(&slots[&0]));
        assert!((300..500).contains(&slots[&8]));
        assert!((690..910).contains(&slots[&16]));
        assert!(!slots.contains_key(&32));
        assert!(
            catalog
                .roll(
                    0,
                    mob,
                    Profile {
                        loot_proof: true,
                        ..ai
                    },
                    &mut rng
                )
                .is_empty()
        );
    }

    #[test]
    fn paired_drudge_tables_keep_only_the_recorded_pieces() {
        let old = vec![];
        for (mob, count, definition) in [
            (0x47000820, 58, 0x47003e08),
            (0x47000850, 22, 0x47003e02),
            (0x47001053, 11, 0x47003e01),
        ] {
            assert!(drudge_species().any(|d| d == mob));
            let (kills, hits) = drudge_counts(mob, &old).unwrap();
            assert_eq!(kills, count);
            assert_eq!(hits, BTreeMap::from([(definition, 1)]));
        }
        if let Some(path) = std::env::var_os("AC2_TEST_7230_PORTAL") {
            let mut dat = crate::dat::Dat::open(std::path::Path::new(&path)).unwrap();
            let templates = crate::apparel::drudge_treasure(&mut dat).unwrap();
            for mob in drudge_species() {
                let (_, hits) = drudge_counts(mob, &old).unwrap();
                assert!(
                    hits.keys()
                        .all(|id| templates.iter().any(|(i, _)| i.definition == *id))
                );
            }
        }
    }

    #[test]
    fn incidental_items_respect_the_area_and_are_never_rolled_twice() {
        let mut catalog = Catalog::default();
        let mob = 0x47000f98;
        let ai = Profile {
            loot_profile: 678,
            ..Default::default()
        };
        let mut plate = crate::item_services::potion(1, 0);
        plate.definition = 0x47000f5b;
        let mut spike = plate.clone();
        spike.definition = 0x470010a4;
        catalog.supported.insert(plate.definition, plate.clone());
        catalog.supported.insert(spike.definition, spike.clone());
        let pair = vec![(1, vec![plate.clone(), spike.clone()])];
        let plate_only = vec![(1, vec![plate.clone()])];
        catalog.profiles.insert(ai.loot_profile, pair.clone());
        let mut rng = 564;
        // Neither an unrelated profile nor a nonmatching area grants a spike.
        for _ in 0..120 {
            assert!(
                catalog
                    .sampled_equipment(mob, 55, None, ai, &mut rng)
                    .unwrap()
                    .is_empty()
            );
        }
        catalog.tables.insert(mob, pair);
        let (mut plates, mut spikes) = (0, 0);
        for _ in 0..12000 {
            let items = catalog
                .sampled_equipment(mob, 55, None, ai, &mut rng)
                .unwrap();
            if !items.is_empty() {
                assert_eq!(items[0].definition, plate.definition);
                plates += 1;
            }
            if items.len() > 1 {
                assert_eq!(items.len(), 2);
                assert_eq!(items[1].definition, spike.definition);
                spikes += 1;
            }
            let local = catalog
                .sampled_equipment(mob, 55, Some(&plate_only), ai, &mut rng)
                .unwrap();
            assert!(local.iter().all(|i| i.definition == plate.definition));
        }
        assert!((1820..2180).contains(&plates));
        assert!((870..1130).contains(&spikes));
    }

    #[test]
    fn exact_accessories_keep_their_matching_weapon_and_quantity() {
        let Some(path) = std::env::var_os("AC2_TEST_LEGIONS_PORTAL") else {
            return;
        };
        let mut dat = crate::dat::Dat::open(std::path::Path::new(&path)).unwrap();
        let catalog = Catalog::load(&mut dat, &mut BTreeMap::new()).unwrap();
        let mut rng = 20412;
        let mut shields = 0;
        for _ in 0..12000 {
            let items = catalog
                .sampled_equipment(0x47000f98, 55, None, Profile::default(), &mut rng)
                .unwrap();
            let offhand: Vec<_> = items.iter().filter(|i| i.equipment_mask == 128).collect();
            assert!(offhand.len() <= 1);
            if let Some(i) = offhand.first() {
                shields += 1;
                match i.definition {
                    0x47000ff9 => assert!(!items.iter().any(|p| p.equipment_mask == 192)),
                    0x47000ffa => assert!(items.iter().any(|p| p.definition == 0x47000f25)),
                    _ => panic!("unobserved shield"),
                }
            }
        }
        assert!((1820..2180).contains(&shields), "{shields}");
    }

    #[test]
    fn installed_legions_roll_uses_paired_slots_without_crossing_species() {
        let Some(path) = std::env::var_os("AC2_TEST_LEGIONS_PORTAL") else {
            return;
        };
        let mut dat = crate::dat::Dat::open(std::path::Path::new(&path)).unwrap();
        let catalog = Catalog::load(&mut dat, &mut BTreeMap::new()).unwrap();
        let mut rng = 19321;
        let mob = 0x4700105d;
        assert!(!catalog.limits.0.contains_key(&mob));
        let mut armor = 0;
        let mut enchanted = 0;
        for _ in 0..10000 {
            let drops = catalog.roll(0, mob, Profile::default(), &mut rng);
            for item in drops {
                if let Some(r) = item.roll.filter(|r| r.armor > 0) {
                    assert!(matches!(item.equipment_mask, 8 | 16));
                    armor += 1;
                    enchanted += usize::from(r.magic.spells[0] != 0);
                }
            }
        }
        assert!((1070..1330).contains(&armor), "{armor}");
        assert!((90..205).contains(&enchanted), "{enchanted}");
    }
}
