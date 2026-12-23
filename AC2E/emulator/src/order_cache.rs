//! Order Cache placements and complete observed openings, separate from corpse tables.
use crate::inventory::{Item, Roll};
use serde::Deserialize;
use std::{collections::BTreeMap, io, sync::OnceLock};

#[derive(Deserialize)]
pub struct Site(pub u64, pub u32, pub u32, pub u32, pub u32, pub u32);
#[derive(Deserialize)]
struct Bundle {
    opening: u32,
    profile: u32,
    items: Vec<u32>,
    // Zero means no separate sale. Examine values are available for every slot.
    gold: Vec<u32>,
}
#[derive(Deserialize)]
struct Tables {
    sites: Vec<Site>,
    items: Vec<[u32; 4]>,
    bundles: Vec<Bundle>,
    armor: Vec<u32>,
    trinkets: Vec<u32>,
    // Capture message index, total items, armor items.
    armor_samples: Vec<[usize; 3]>,
}
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(include_str!("../content/order-caches-v1.json"))
            .expect("Order Cache tables")
    })
}
pub fn site(id: u64) -> Option<&'static Site> {
    tables().sites.iter().find(|site| site.0 == id)
}
pub fn definitions() -> impl Iterator<Item = (u32, u32)> {
    tables().items.iter().map(|a| (a[0], a[2]))
}
fn pick(n: usize, rng: &mut u64) -> usize {
    (crate::creature_ai::random(rng) * n as f32) as usize
}
fn complete(bundle: &Bundle, templates: &BTreeMap<u32, Item>) -> bool {
    !bundle.items.is_empty()
        && bundle.items.len() == bundle.gold.len()
        && bundle.items.iter().all(|id| templates.contains_key(id))
}

// CREATE indexes are unique across this versioned catalog. Persist the
// index, never an array offset or the live object ID from a recording.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Sample {
    opening: u32,
    slot: usize,
    create: u32,
    definition: u32,
    mask: u16,
    pub name: String,
    pub value: u32,
    pub minimum: u16,
    pub implement: u32,
    pub vigor: u32,
    armor: u16,
    shield: u16,
    low: u16,
    high: u16,
    delay: u16,
    slots: u16,
    spellcraft: u16,
    suffix: u32,
}

impl Sample {
    pub fn weapon(&self) -> bool {
        matches!(self.mask, 0x40 | 0xc0) && self.low > 0
    }
    fn role(&self) -> usize {
        if self.weapon() {
            0
        } else if tables().armor.contains(&self.definition) {
            1
        } else {
            2
        }
    }
    fn roll(&self) -> Roll {
        Roll {
            cache: self.create,
            level: self.minimum.max(1),
            armor: self.armor,
            damage: if self.weapon() {
                (self.high + self.low) / 2
            } else {
                0
            },
            ..Default::default()
        }
    }
    pub fn damage(&self, unit: f64) -> u32 {
        u32::from(self.low) + (unit * f64::from(self.high - self.low + 1)) as u32
    }
    // These are StringTable IDs. Do not publish them as skill IDs.
    fn weapon_effect(&self) -> Option<&'static Effect> {
        if !self.weapon() {
            return None;
        }
        let did = match self.suffix {
            0x250008a5 => 0x700009a0,
            0x2500089b => 0x7000098c,
            0x250008cb => 0x700009e7,
            _ => return None,
        };
        Some(effect(did))
    }
    pub fn trigger_chance(&self) -> Option<f32> {
        self.weapon_effect().map(|e| e.factor)
    }
    pub fn on_hit(&self) -> Option<(u32, u32)> {
        let e = self.weapon_effect()?;
        let amount = (-e.levels.at(self.spellcraft)).round() as u32;
        match e.effect {
            0x700009a0 => Some((amount, 0)),
            0x7000098c => Some((0, amount)),
            _ => None,
        }
    }
    pub fn slows(&self) -> bool {
        self.suffix == 0x250008cb
    }
    pub fn magic_defense(&self) -> i32 {
        if self.suffix == 0x2500128f && self.mask == 0x400 {
            effect(PRESERVATION).levels.at(self.spellcraft).round() as i32
        } else {
            0
        }
    }
    pub fn spellcraft(&self) -> u16 {
        self.spellcraft
    }
    pub fn armor_bonus(&self) -> u32 {
        if self.suffix == 0x2500088d {
            effect(0x70000979).levels.at(self.spellcraft) as u32
        } else {
            0
        }
    }
    pub fn potion(&self) -> Option<Potion> {
        if self.definition != 0x47000f1f || self.mask != 0 || self.spellcraft == 0 {
            return None;
        }
        let effect = match self.suffix {
            0x250008df => 0x70000a00,
            0x250008f7 => 0x70000a18,
            0x250008fb => 0x70000a1c,
            _ => return None,
        };
        Some(Potion {
            effect,
            rank: self.spellcraft,
        })
    }
    pub fn describe(&self, lines: &mut Vec<String>) {
        if self.high != 0 {
            lines.push(format!("Damage: {} - {}", self.low, self.high));
        }
        for (label, n) in [
            ("Armor rating", self.armor),
            ("Shield rating", self.shield),
            ("Combat delay", self.delay),
            ("Vigor cost", self.vigor as u16),
            ("Available enchantment slots", self.slots),
            ("Spellcraft", self.spellcraft),
            ("Minimum level", self.minimum),
        ] {
            if n > 0 {
                lines.push(format!("{label}: {n}"));
            }
        }
        if self.magic_defense() > 0 {
            lines.push(format!(
                "Preservation: +{} magic defense while worn.",
                self.magic_defense()
            ));
        }
        if self.slows() {
            lines.push("On hit: chance to reduce combat speed by 10% for 15 seconds.".into());
        }
        if self.armor_bonus() > 0 {
            lines.push("Sturdiness: +1 armor while worn.".into());
        }
        if let Some(p) = self.potion() {
            lines.push(p.description());
        }
        if let Some((health, vigor)) = self.on_hit() {
            let (stat, n) = if health != 0 {
                ("health", health)
            } else {
                ("vigor", vigor)
            };
            lines.push(format!(
                "On hit: chance to drain {n} {stat} per second for 15 seconds."
            ));
        }
    }
}
// Curves are shared only when both DATs agree on the complete rows.
#[derive(Deserialize)]
struct Effect {
    effect: u32,
    seconds: u64,
    factor: f32,
    levels: crate::abilities::Table,
}
fn effect(did: u32) -> &'static Effect {
    static EFFECTS: OnceLock<BTreeMap<u32, Effect>> = OnceLock::new();
    &EFFECTS.get_or_init(|| {
        let effects: Vec<Effect> =
            serde_json::from_str(include_str!("../content/order-cache-effects-v1.json"))
                .expect("Order Cache effects");
        effects.into_iter().map(|e| (e.effect, e)).collect()
    })[&did]
}

pub const PRESERVATION: u32 = 0x700009ac;
pub fn worn_talisman(inv: &crate::inventory::Inventory) -> Option<&Item> {
    inv.items().find(|i| {
        i.location == crate::inventory::Location::Equipped(0x400) && talisman_slot(i).is_some()
    })
}
pub fn talisman_slot(i: &Item) -> Option<u16> {
    (i.equipment_mask == 0x400
        && i.definition == 0x470010d3
        && i.quantity == 1
        && i.stack_limit == 1
        && instance(i).is_some())
    .then_some(0x400)
}
pub fn magic_defense(inv: &crate::inventory::Inventory) -> i32 {
    worn_talisman(inv)
        .and_then(instance)
        .map_or(0, Sample::magic_defense)
}
// EffectRecord slot 8 matches the item's displayed Spellcraft truncated
// to whole ranks. Only the Examine values survive for the three cache rolls.
#[derive(Clone, Copy)]
pub struct Potion {
    pub effect: u32,
    pub rank: u16,
}
impl Potion {
    fn strength(self) -> f32 {
        effect(self.effect).levels.at(self.rank)
    }
    fn duration(self) -> u64 {
        effect(self.effect).seconds
    }
    fn description(self) -> String {
        let n = self.strength();
        let action = match self.effect {
            0x70000a00 => format!("recover {} health per second", n.round() as u32),
            0x70000a18 => format!("recover {} vigor per second", n.round() as u32),
            _ => format!("increase vigor regeneration by {:.1}%", (n - 1.) * 100.),
        };
        format!(
            "Use to {action} for {} seconds. Consumed on use.",
            self.duration()
        )
    }
    pub fn check(self, runtime: &crate::encounters::Encounters) -> io::Result<()> {
        match self.effect {
            0x70000a1c => runtime.admit_effects(0, 0, 0, 1),
            _ => runtime.admit_effects(0, 0, 1, 0),
        }
    }
    pub fn apply(
        self,
        runtime: &mut crate::encounters::Encounters,
        player: u64,
        now: u64,
    ) -> io::Result<()> {
        use crate::encounters::{Over, Regen};
        let effect = self.effect;
        let duration_ms = self.duration() * 1000;
        let value = self.strength();
        if effect == 0x70000a1c {
            return runtime.boost_regen(
                player,
                effect,
                Regen {
                    rank: self.rank,
                    effect,
                    health: 1.,
                    vigor: value,
                    duration_ms,
                },
                now,
            );
        }
        let n = value.round() as u32;
        let (health, vigor) = if effect == 0x70000a00 { (n, 0) } else { (0, n) };
        runtime.mend(
            player,
            effect,
            player,
            Over {
                effect,
                health,
                vigor,
                period_ms: 1000,
                duration_ms,
            },
            0,
            now,
        )
    }
}
struct Samples {
    by_id: BTreeMap<u32, Sample>,
    by_slot: BTreeMap<(u32, usize), u32>,
}
fn samples() -> &'static Samples {
    static S: OnceLock<Samples> = OnceLock::new();
    S.get_or_init(|| {
        let rows: Vec<Sample> =
            serde_json::from_str(include_str!("../content/order-cache-rolls-v1.json"))
                .expect("Order Cache instance stats");
        let mut by_id = BTreeMap::new();
        let mut by_slot = BTreeMap::new();
        for s in rows {
            assert!(
                s.create != 0
                    && !s.name.is_empty()
                    && s.value != 0
                    && s.high >= s.low
                    && s.high <= 1000
            );
            assert!(by_slot.insert((s.opening, s.slot), s.create).is_none());
            assert!(by_id.insert(s.create, s).is_none());
        }
        for b in &tables().bundles {
            for (i, did) in b.items.iter().enumerate() {
                let s = &by_id[&by_slot[&(b.opening, i)]];
                assert_eq!(s.definition, *did);
                assert!(b.gold[i] == 0 || b.gold[i] == s.value);
            }
        }
        Samples { by_id, by_slot }
    })
}
fn sample(b: &Bundle, slot: usize) -> &'static Sample {
    let rows = samples();
    &rows.by_id[&rows.by_slot[&(b.opening, slot)]]
}
pub fn finish(key: u32) -> Option<Roll> {
    samples().by_id.get(&key).map(Sample::roll)
}
pub fn instance(item: &Item) -> Option<&'static Sample> {
    let roll = item.roll.filter(|r| r.cache != 0)?;
    let s = samples().by_id.get(&roll.cache)?;
    (item.definition == s.definition
        && item.equipment_mask == s.mask
        && s.roll() == roll
        && tables()
            .items
            .iter()
            .any(|row| row[0] == item.definition && row[2] == item.visual))
    .then_some(s)
}
fn drop_item(s: &Sample, templates: &BTreeMap<u32, Item>) -> io::Result<(Item, u32)> {
    let mut item = templates
        .get(&s.definition)
        .ok_or_else(|| io::Error::other("Missing cache template."))?
        .clone();
    item.roll = Some(s.roll());
    if instance(&item).is_none() {
        return Err(io::Error::other(format!(
            "Incompatible cache item {:08x} mask {:x}",
            item.definition, item.equipment_mask
        )));
    }
    Ok((item, s.value))
}

// Only one populated 1013 opening survives. Preserve its seven roles, but
// draw by occurrence across all openings. The fourth weapon should not be
// limited to the three cases where a weapon happened to appear fourth.
fn weapons_low(
    layout: &Bundle,
    templates: &BTreeMap<u32, Item>,
    rng: &mut u64,
) -> io::Result<Vec<(Item, u32)>> {
    let mut pools = [Vec::new(), Vec::new(), Vec::new()];
    for b in tables().bundles.iter().filter(|b| complete(b, templates)) {
        for slot in 0..b.items.len() {
            let s = sample(b, slot);
            pools[s.role()].push(s);
        }
    }
    let mut selected = [Vec::new(), Vec::new(), Vec::new()];
    let roles: Vec<_> = (0..layout.items.len())
        .map(|i| sample(layout, i).role())
        .collect();
    for &role in &roles {
        let pool = &mut pools[role];
        if pool.is_empty() {
            return Err(io::Error::other("Missing Weapons Low rolls."));
        }
        selected[role].push(pool.swap_remove(pick(pool.len(), rng)));
    }
    // Display tickets in source order within each role. This preserves
    // the observed order for a replay without changing selection weights.
    for group in &mut selected {
        group.sort_by_key(|s| std::cmp::Reverse((s.opening, s.slot)));
    }
    roles
        .into_iter()
        .map(|role| drop_item(selected[role].pop().unwrap(), templates))
        .collect()
}
pub fn roll(
    profile: u32,
    templates: &BTreeMap<u32, Item>,
    rng: &mut u64,
) -> io::Result<Vec<(Item, u32)>> {
    let t = tables();
    let observed: Vec<_> = t
        .bundles
        .iter()
        .filter(|b| b.profile == profile && complete(b, templates))
        .collect();
    if profile == 1013 {
        let layout = observed
            .first()
            .ok_or_else(|| io::Error::other("Missing Weapons Low layout."))?;
        return weapons_low(layout, templates, rng);
    }
    if !observed.is_empty() {
        // The first ticket gives both the size and the first drop. Sample
        // later slots independently among openings of that same size. Each
        // occurrence has one vote; never detach an item's price from its ID.
        let first = observed[pick(observed.len(), rng)];
        let same_size: Vec<_> = observed
            .into_iter()
            .filter(|b| b.items.len() == first.items.len())
            .collect();
        return (0..first.items.len())
            .map(|slot| {
                let source = if slot == 0 || same_size.len() == 1 {
                    first
                } else {
                    same_size[pick(same_size.len(), rng)]
                };
                drop_item(sample(source, slot), templates)
            })
            .collect();
    }

    // These profiles have recorded sites but no recorded opening. Estimate the
    // number of favored slots from the nine armor samples. The two trinket
    // tiers borrow the large/small sizes seen in Standard Low.
    let (favored, size) = match profile {
        1001 => (&t.armor, None),
        1009 => (&t.trinkets, Some(7)),
        1010 => (&t.trinkets, Some(5)),
        _ => {
            return Err(io::Error::other(
                "No complete supported Order Cache opening.",
            ))
        }
    };
    let shapes: Vec<_> = t
        .armor_samples
        .iter()
        .filter(|s| size.is_none_or(|n| s[1] == n))
        .collect();
    if shapes.is_empty() {
        return Err(io::Error::other("Missing Order Cache composition."));
    }
    let [_, count, primary] = *shapes[pick(shapes.len(), rng)];
    // Use only Order Cache loot, never the other hoard's regional scrolls,
    // prices, or items. Draw without replacement per occurrence. A template
    // observed twice may still drop twice with different instance IDs.
    let (mut main, mut other): (Vec<_>, Vec<_>) = t
        .bundles
        .iter()
        .filter(|b| complete(b, templates))
        .flat_map(|b| (0..b.items.len()).map(move |i| sample(b, i)))
        .partition(|s| favored.contains(&s.definition));
    if primary > count || main.len() < primary || other.len() < count - primary {
        return Err(io::Error::other("Missing Order Cache resources."));
    }
    let mut result = Vec::with_capacity(count);
    for slot in 0..count {
        let pool = if slot < primary {
            &mut main
        } else {
            &mut other
        };
        let id = pool.swap_remove(pick(pool.len(), rng));
        result.push(drop_item(id, templates)?);
        // Randomize the final container order as well as the selected items.
        let j = pick(slot + 1, rng);
        result.swap(slot, j);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curves_are_clamped_and_trigger_odds_are_per_effect() {
        let table = &effect(0x70000a00).levels;
        assert_eq!(table.at(1), 5.);
        assert_eq!(table.at(4), 8.75);
        assert_eq!(table.at(25), 10.);
        assert_eq!(effect(0x70000a18).levels.at(4), 20.);
        for sample in samples().by_id.values() {
            let chance = sample.trigger_chance();
            if matches!(sample.suffix, 0x2500089b | 0x250008a5 | 0x250008cb) {
                assert_eq!(chance, Some(0.1));
            } else {
                assert!(chance.is_none());
            }
        }
    }

    #[test]
    fn cache_grants_replay_only_the_recorded_identity() {
        use crate::inventory::{Command, Inventory, Location, ITEM_NAMESPACE};
        for s in samples().by_id.values() {
            let visual = definitions().find(|(d, _)| *d == s.definition).unwrap().1;
            let mut item = Item {
                definition: s.definition,
                visual,
                id: ITEM_NAMESPACE + 1,
                quantity: 1,
                stack_limit: 1,
                equipment_mask: s.mask,
                location: Location::Bag(0),
                roll: Some(s.roll()),
            };
            let grant = Command::Grant(item.clone());
            let replay = Command::decode(&grant.encode()).unwrap();
            assert_eq!(grant.encode(), replay.encode());
            let inv = Inventory::default().apply(&replay).unwrap();
            let restored = inv.items().next().unwrap();
            assert_eq!(instance(restored).unwrap().name, s.name);
            assert_eq!(
                crate::merchants::sale_value(restored),
                Some((s.name.as_str(), s.value))
            );
            let bag = crate::world::create_inventory_item(restored, 7, 1).unwrap();
            assert!(crate::world::inventory_spawn_length(&bag, 56));
            assert_eq!(&bag[bag.len() - 4..], &s.value.to_le_bytes());
            assert!(!crate::world::inventory_spawn_length(
                &bag[..bag.len() - 1],
                56
            ));
            if s.weapon() {
                assert!(crate::treasure_weapons::check_level(restored, s.minimum - 1).is_err());
                assert!(crate::treasure_weapons::check_level(restored, s.minimum).is_ok());
                assert_eq!(s.damage(0.), u32::from(s.low));
                assert_eq!(s.damage(0.999999), u32::from(s.high));
                item.location = Location::Equipped(0x40);
                let mut hand = crate::world::create_hand_item(&item, 7, 2, 3, 1).unwrap();
                assert_eq!(crate::world::hand_parent(&hand).unwrap(), (7, 3));
                hand.push(0);
                assert!(crate::world::hand_parent(&hand).is_err());
                item.location = Location::Bag(0);
            }
            item.definition ^= 1;
            assert!(Inventory::default().apply(&Command::Grant(item)).is_err());
        }
        assert!(Command::decode("K,1,1,1,1,1,0,0,0").is_err());
        assert_eq!(samples().by_id[&174648].on_hit(), Some((5, 0)));
        assert_eq!(samples().by_id[&113941].on_hit(), Some((0, 4)));
    }

    #[test]
    fn empirical_weights_preserve_sizes_prices_and_categories() {
        let t = tables();
        let templates: BTreeMap<_, _> = definitions()
            .map(|(definition, visual)| {
                (
                    definition,
                    Item {
                        definition,
                        visual,
                        id: 1,
                        quantity: 1,
                        stack_limit: 1,
                        equipment_mask: samples()
                            .by_id
                            .values()
                            .find(|s| s.definition == definition)
                            .unwrap()
                            .mask,
                        location: crate::inventory::Location::Bag(0),
                        roll: None,
                    },
                )
            })
            .collect();
        let mut counts = BTreeMap::new();
        let mut size7 = 0;
        let mut rng = 11;
        const N: usize = 22000;
        let reference: Vec<_> = t.bundles.iter().filter(|b| b.profile == 1008).collect();
        let mut variants = std::collections::BTreeSet::new();
        for _ in 0..N {
            let result = roll(1008, &templates, &mut rng).unwrap();
            assert!(matches!(result.len(), 5 | 7));
            size7 += usize::from(result.len() == 7);
            for (i, (item, gold)) in result.iter().enumerate() {
                assert!(reference.iter().any(|b| b.items.len() == result.len()
                    && b.items[i] == item.definition
                    && sample(b, i).value == *gold
                    && instance(item).unwrap().create == sample(b, i).create));
                *counts.entry(item.definition).or_insert(0usize) += 1;
            }
            variants.insert(
                result
                    .iter()
                    .map(|(item, _)| item.definition)
                    .collect::<Vec<_>>(),
            );
        }
        assert!(variants.len() > 1000);
        assert!(size7.abs_diff(4000) < 220);
        let mut expected = BTreeMap::new();
        for id in reference.iter().flat_map(|b| &b.items) {
            *expected.entry(*id).or_insert(0usize) += N / reference.len();
        }
        for (id, n) in expected {
            assert!(counts[&id].abs_diff(n) < 400, "{id:08x}");
        }
        assert_eq!(
            roll(1013, &templates, &mut 106991268)
                .unwrap()
                .iter()
                .map(|(_, p)| p)
                .sum::<u32>(),
            131
        );
        let mut variants = std::collections::BTreeSet::new();
        let mut counts = BTreeMap::new();
        for _ in 0..11000 {
            let items = roll(1013, &templates, &mut rng).unwrap();
            let draws: Vec<_> = items
                .iter()
                .map(|(i, price)| {
                    let s = instance(i).unwrap();
                    assert_eq!(s.value, *price);
                    s
                })
                .collect();
            assert_eq!(
                draws.iter().map(|s| s.role()).collect::<Vec<_>>(),
                [1, 2, 0, 0, 0, 1, 0]
            );
            assert_eq!(
                draws
                    .iter()
                    .map(|s| s.create)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                7
            );
            for s in &draws {
                *counts.entry(s.create).or_insert(0usize) += 1;
            }
            variants.insert(draws.iter().map(|s| s.create).collect::<Vec<_>>());
        }
        assert_eq!(counts.len(), 66);
        for (&key, &n) in &counts {
            let expected =
                [11000 * 4 / 28, 11000 * 2 / 26, 11000 / 12][samples().by_id[&key].role()];
            assert!(
                n.abs_diff(expected) < 165,
                "ticket {key}: {n} vs {expected}"
            );
        }
        assert!(variants.len() > 10000);
        assert!(roll(1011, &templates, &mut rng).is_err());
        for profile in [1001, 1008, 1009, 1010, 1013] {
            assert!(roll(profile, &BTreeMap::new(), &mut rng).is_err());
        }
        assert!(site(0).is_none());
        assert!(t.armor.contains(&0x47000ff9));
        assert!(t.trinkets.contains(&0x47000f1f));
        for profile in [1001, 1009, 1010] {
            let mut variants = std::collections::BTreeSet::new();
            let mut sizes = std::collections::BTreeSet::new();
            for _ in 0..300 {
                let loot = roll(profile, &templates, &mut rng).unwrap();
                let favored = if profile == 1001 {
                    &t.armor
                } else {
                    &t.trinkets
                };
                let count = loot
                    .iter()
                    .filter(|(item, _)| favored.contains(&item.definition))
                    .count();
                assert!(count > loot.len() / 2 && count < loot.len());
                assert!(t
                    .armor_samples
                    .iter()
                    .any(|s| s[1] == loot.len() && s[2] == count));
                assert!(loot
                    .iter()
                    .all(|(i, price)| instance(i).unwrap().value == *price));
                sizes.insert(loot.len());
                variants.insert(loot.iter().map(|(i, _)| i.definition).collect::<Vec<_>>());
            }
            assert!(variants.len() > 100);
            assert_eq!(
                sizes.into_iter().collect::<Vec<_>>(),
                match profile {
                    1001 => vec![5, 6, 7],
                    1009 => vec![7],
                    _ => vec![5],
                }
            );
        }
    }
}
