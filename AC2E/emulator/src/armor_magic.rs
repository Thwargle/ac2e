//! Armor effects from opened container items paired with Examine. The journal
//! stores individual spellcraft ranks, never a sample index or a capture IID.
use crate::inventory::{Item, Roll};
use std::{collections::BTreeMap, sync::OnceLock};

// Low words of stock effects (Equilibrium uses 6f004394). The workshop bonus has no retail DID.
const WORKSHOP: u16 = 0xffff;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Magic {
    pub spells: [u32; 2],
    pub open: bool,
}
pub const CHARM: u32 = (1 << 16) | WORKSHOP as u32;

// A compound enchantment is one roll and one extractable charge even when
// it changes two or three stats. Curves use rank, value, rank, value.
#[derive(serde::Deserialize)]
struct Compound {
    name: String,
    category: u32,
    modifiers: Vec<[i32; 5]>,
}
fn compounds() -> &'static BTreeMap<u16, Compound> {
    static DATA: OnceLock<BTreeMap<u16, Compound>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../content/armor-skills.json"))
            .expect("verified armor modifier definitions")
    })
}
const DAMAGE: i32 = 0x40127;
const VIGOR_COST: i32 = 0x40128;
const SKILL: i32 = 0x800000;

// DAT endpoints are integral. Interpolate the signed result before rounding
// so descending curves and negative costs use the same half-point rule.
// The retail client does not establish the server's exact tie policy.
fn points(rank: i32, lo: i32, a: i32, hi: i32, b: i32) -> i32 {
    let rank = rank.clamp(lo, hi);
    let span = hi - lo;
    let numerator = a * (hi - rank) + b * (rank - lo);
    (numerator + numerator.signum() * (span / 2)) / span
}

impl Compound {
    fn modifiers(&self, spell: u32) -> impl Iterator<Item = (i32, i32)> + '_ {
        let rank = (spell >> 16) as i32;
        self.modifiers
            .iter()
            .map(move |&[stat, lo, a, hi, b]| (stat, points(rank, lo, a, hi, b)))
    }
}

fn skill_label(id: i32) -> &'static str {
    match id {
        0x49 => "Enchanter Adept",
        0x59 => "Flame Bolt",
        0x76 => "Sorcerer Adept",
        0x93 => "Defender Adept",
        0xa4 => "Begrudge",
        0xac => "Hail of Blows",
        0xad => "Insult",
        0xb1 => "Twin Blades",
        0xd9 => "Mending",
        0x11e => "Pain Touch",
        0x1a6 => "Windup",
        0x1c1 => "Slough Field",
        0x2a1 => "Harm",
        0x2b6 => "Feral Intendant Adept",
        0x2c5 => "Avert Eyes",
        0x2c8 => "Blood Tithe",
        0x2cd => "Growl",
        0x617 => "Equilibrium",
        _ => "Skill",
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bonuses {
    pub rank: u16,
    pub damage: u32,
    pub vigor_reduction: u32,
}
impl Bonuses {
    pub fn cost(self, cost: u32) -> u32 {
        if cost == 0 {
            return 0;
        }
        // Vigor Cache uses the same type-6 stat and specifies points.
        // Preserve the existing minimum for a paid skill.
        cost.saturating_sub(self.vigor_reduction).max(1)
    }
}

// Every imported compound has priority 1. For equal rounded contributions
// use the registry's next comparator (spellcraft). Equipment has no recorded
// cast time, so equal ranks stay tied. Keep unrelated stats on either charge.
#[derive(Default)]
struct Contribution {
    value: i32,
    rank: u16,
    tied: bool,
    sources: usize,
}

impl Contribution {
    fn include(&mut self, value: i32, rank: u16) {
        self.sources += 1;
        let score = (value.unsigned_abs(), rank);
        match score.cmp(&(self.value.unsigned_abs(), self.rank)) {
            std::cmp::Ordering::Greater => {
                self.value = value;
                self.rank = rank;
                self.tied = false;
            }
            std::cmp::Ordering::Equal => self.tied = self.sources > 1,
            std::cmp::Ordering::Less => (),
        }
    }
}

impl Magic {
    fn modifiers(self) -> impl Iterator<Item = ((u32, i32), i32, u16)> {
        self.spells
            .into_iter()
            .filter_map(|spell| {
                compounds()
                    .get(&(spell as u16))
                    .map(|effect| (spell, effect))
            })
            .flat_map(|(spell, effect)| {
                effect
                    .modifiers(spell)
                    .map(move |(stat, value)| ((effect.category, stat), value, (spell >> 16) as u16))
            })
    }
}

fn resolved(inv: &crate::inventory::Inventory, race: u32) -> BTreeMap<(u32, i32), Contribution> {
    use crate::inventory::Location;
    let mut stats = BTreeMap::<_, Contribution>::new();
    for item in inv.items() {
        let Location::Equipped(slot) = item.location else {
            continue;
        };
        if slot==1024 && crate::lessons::islands::lasher_collar(item) {
            // Remembrance of Scraps, category 5080. Use the same per-stat
            // maximum as armor. Neither bonus changes the trained rank.
            for skill in [0xe6,0xea] {
                stats.entry((5080,SKILL+skill)).or_default().include(3, 0);
            }
            continue;
        }
        let Some(roll) = item.roll else { continue };
        if roll.magic.spells[0] == 0
            || item.equipment_mask != slot
            || crate::apparel::required_race(item.definition) != Some(race)
        {
            continue;
        }
        for (key, value, rank) in roll.magic.modifiers() {
            stats.entry(key).or_default().include(value, rank);
        }
    }
    stats
}

pub(crate) fn worn(inv: &crate::inventory::Inventory, race: u32, skill: u32) -> Bonuses {
    let mut bonus = Bonuses::default();
    for ((_, stat), best) in resolved(inv, race) {
        match stat {
            DAMAGE => bonus.damage += best.value as u32,
            VIGOR_COST => bonus.vigor_reduction += (-best.value) as u32,
            _ if (stat - SKILL) as u32 == skill => bonus.rank += best.value as u16,
            _ => (),
        }
    }
    bonus
}

pub(crate) fn describe_stacking(
    inv: &crate::inventory::Inventory,
    race: u32,
    item: &Item,
    lines: &mut Vec<String>,
) {
    let Some(roll) = item.roll else { return };
    if !matches!(item.location, crate::inventory::Location::Equipped(slot) if slot == item.equipment_mask)
        || crate::apparel::required_race(item.definition) != Some(race)
        || roll.magic.modifiers().next().is_none()
    {
        return;
    }
    let stats = resolved(inv, race);
    // The group maximum may be tied on two *other* charges. Do not
    // describe a weaker item as one of the winners in that case.
    let mut local = BTreeMap::<_, Contribution>::new();
    for (key, value, rank) in roll.magic.modifiers() {
        local.entry(key).or_default().include(value, rank);
    }
    for (key, own) in local {
        let Some(best) = stats.get(&key) else {
            continue;
        };
        if best.sources < 2 {
            continue;
        }
        let label = match key.1 {
            DAMAGE => "Combat damage",
            VIGOR_COST => "Skill vigor cost",
            stat => skill_label(stat - SKILL),
        };
        if own.value != best.value {
            lines.push(format!(
                "{label} {:+} on this item is suppressed by {:+} in this group.",
                own.value, best.value
            ));
            continue;
        }
        // A single piece can hold both equal-value charges. Its local
        // winner alone would hide the lower rank from the Examine panel.
        let lower = if own.sources > 1 {
            roll.magic.modifiers()
                .filter(|&(group, value, _)| group == key && value == best.value)
                .map(|(_, _, rank)| rank)
                .min().unwrap_or(own.rank)
        } else {
            own.rank
        };
        if lower < best.rank {
            lines.push(format!(
                "{label} {:+} counts once. Spellcraft {} takes priority over {}.",
                best.value, best.rank, lower
            ));
            continue;
        }
        let rule = if best.tied {
            "Tied bonuses count once"
        } else {
            "Only the strongest bonus counts"
        };
        lines.push(format!("{label} {:+} in this group. {rule}.", best.value));
    }
}

fn effect(spell: u32) -> Option<(&'static str, u16)> {
    let rank = spell >> 16;
    if !(1..=150).contains(&rank) {
        return None;
    }
    Some(match spell as u16 {
        0x979 => ("Sturdiness", 1),
        0x2365 => ("Thickness", 2),
        0x97d => ("Renitence", 3),
        0x97b => ("Impenetrability", points(rank as i32, 0, 4, 50, 5) as u16),
        0x97c => ("Imperviousness", points(rank as i32, 0, 5, 50, 7) as u16),
        WORKSHOP if rank == 1 => ("Workshop infusion", crate::totem::BONUS),
        code => (compounds().get(&code)?.name.as_str(), 0),
    })
}
impl Magic {
    /// Minor selects an enchantment, never one of its individual modifiers.
    /// No two-effect selection was captured. The high bit gives each occupied
    /// slot equal weight independently of the low 31-bit crafting ticket.
    pub(crate) fn minor(self, random: u32) -> u32 {
        self.spells[usize::from(self.spells[1] != 0 && random >> 31 != 0)]
    }

    // Flat category 5002 belongs to the item, not the wearer's other
    // armor slots. Use the same contribution rule as worn modifiers.
    fn flat_armor(self) -> Contribution {
        let mut best = Contribution::default();
        for spell in self.spells {
            if spell != CHARM {
                if let Some((_, amount)) = effect(spell).filter(|(_, n)| *n > 0) {
                    best.include(i32::from(amount), (spell >> 16) as u16);
                }
            }
        }
        best
    }

    pub fn bonus(self) -> u32 {
        let workshop = if self.spells.contains(&CHARM) { u32::from(crate::totem::BONUS) } else { 0 };
        self.flat_armor().value as u32 + workshop
    }
    pub fn describe(self, lines: &mut Vec<String>) {
        for spell in self.spells {
            if let Some((name, n)) = effect(spell) {
                if n != 0 {
                    lines.push(format!("{name}: +{n} armor (spellcraft {}).", spell >> 16));
                } else {
                    lines.push(format!("{name} (spellcraft {}).", spell >> 16));
                    for (stat, value) in compounds()[&(spell as u16)].modifiers(spell) {
                        lines.push(match stat {
                            DAMAGE => format!("Combat damage: +{value}"),
                            VIGOR_COST => format!("Skill vigor cost: {value} points"),
                            _ => format!("{}: +{value}", skill_label(stat - SKILL)),
                        });
                    }
                }
            }
        }
        let best = self.flat_armor();
        if best.sources == 2 {
            let [left, right] = self.spells.map(|spell| effect(spell).unwrap().1);
            if best.tied {
                lines.push(format!("Tied armor bonuses count once (+{left})."));
            } else if left == right {
                lines.push(format!(
                    "Armor +{left} counts once. Spellcraft {} takes priority over {}.",
                    best.rank, self.spells.iter().map(|s| s >> 16).min().unwrap()
                ));
            } else {
                lines.push(format!("Only the strongest armor bonus applies (+{}).", best.value));
            }
        }
        if self.open {
            lines.push("Available enchantment slots: 1".into());
        }
    }
    pub fn valid(self, item: &Item, r: Roll) -> bool {
        if self == Self::default() {
            return true;
        }
        let [a, b] = self.spells;
        if r.cache != 0
            || r.damage != 0
            || r.wear != 0
            || a != 0 && effect(a).is_none()
            || b != 0 && (effect(b).is_none() || a == 0 || (a as u16) == (b as u16) || self.open)
        {
            return false;
        }
        if item.definition == crate::totem::TOTEM {
            return a != 0 && a != CHARM && b == 0 && !self.open && r.armor == 0;
        }
        if r.armor == 0
            || crate::apparel::recovered_slot(item.definition, item.visual)
                != Some(item.equipment_mask)
        {
            return false;
        }
        !r.crafted
            || (a != 0
                && a != CHARM
                && b == 0
                && !self.open
                && crate::totem::base(item) == Some((crate::totem::Infusion::Armor, r.armor)))
    }
    // Patched 25000014/c76bf530 distinguishes a more powerful existing
    // enchantment from an equal one. Only compare single-stat item armor.
    // Compound charges can benefit another skill even if one stat loses.
    pub(crate) fn stronger_armor_on_item(self, spell: u32) -> bool {
        let existing = self.spells[0];
        if !self.open || existing == CHARM || spell == CHARM {
            return false;
        }
        match (effect(existing), effect(spell)) {
            (Some((_, old)), Some((_, new))) => new > 0 && old > new,
            _ => false,
        }
    }

    pub fn attach(&mut self, spell: u32) -> bool {
        if !self.open
            || self.spells[1] != 0
            || self.spells[0] as u16 == spell as u16
            || effect(spell).is_none()
            || self.stronger_armor_on_item(spell)
        {
            return false;
        }
        self.spells[usize::from(self.spells[0] != 0)] = spell;
        self.open = false;
        true
    }
}

pub fn is_loot(item: &Item) -> bool {
    item.roll.is_some_and(|r| {
        !r.crafted
            && r.cache == 0
            && r.armor > 0
            && r.damage == 0
            && crate::apparel::recovered_slot(item.definition, item.visual)
                == Some(item.equipment_mask)
    })
}

pub fn extractable(item: &Item) -> Option<Magic> {
    if item.quantity != 1
        || item.stack_limit != 1
        || crate::apparel::required_race(item.definition) != Some(8)
    {
        return None;
    }
    let r = item.roll?;
    if r.magic.spells[0] != 0
        && r.magic.valid(item, r)
        && (is_loot(item) || crate::totem::base(item).is_some())
    {
        return Some(r.magic);
    }
    (crate::totem::infused(item) == Some(crate::totem::Infusion::Armor)).then_some(Magic {
        spells: [CHARM, 0],
        open: false,
    })
}

pub fn token(id: u64, spell: u32) -> Item {
    let mut item = crate::totem::charged_totem(id, crate::totem::Infusion::Armor);
    if spell != CHARM {
        let r = item.roll.as_mut().unwrap();
        r.armor = 0;
        r.magic.spells[0] = spell;
    }
    item
}

// Each row is a joint count (ten-level band, effect, spellcraft, free slot,
// observations). Keep plain rank/slot samples. Never combine two suffixes
// independently: the sample has single bonuses with or without a spare slot.
fn bands() -> &'static [Vec<Magic>; 5] {
    static BANDS: OnceLock<[Vec<Magic>; 5]> = OnceLock::new();
    BANDS.get_or_init(|| {
        let mut v: [Vec<Magic>; 5] = Default::default();
        for row in include_str!("../content/armor-magic.tsv").lines() {
            let [band, code, rank, free, n]: [u32; 5] = row
                .split_whitespace()
                .map(|f| f.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let spell = rank << 16 | code;
            assert!((spell == 0 || effect(spell).is_some()) && free <= 1 && (1..=800).contains(&n));
            v[band as usize].extend(std::iter::repeat_n(
                Magic {
                    spells: [spell, 0],
                    open: free == 1,
                },
                n as usize,
            ));
        }
        v
    })
}
// Use Create names for the incidence of enchantments and their distribution
// by slot. Examine panels alone oversample enchanted loot. They supply rank
// and slot combinations but only for some of the objects that were opened.
// Build the eligible lists once. Keep one entry per observation so rank
// and spare-slot outcomes remain paired and the draw preserves frequencies.
struct Pool {
    total: u32,
    plain: u32,
    weights: Vec<u16>,
    eligible: [Vec<u16>; 5],
}
struct Tier {
    ranks: BTreeMap<u16, Vec<Magic>>,
    compounds: Vec<Magic>,
}
fn tiers() -> &'static [Tier; 5] {
    static DATA: OnceLock<[Tier; 5]> = OnceLock::new();
    DATA.get_or_init(|| {
        bands().each_ref().map(|rows| {
            let mut tier = Tier {
                ranks: BTreeMap::new(),
                compounds: vec![],
            };
            for &sample in rows {
                let code = sample.spells[0] as u16;
                tier.ranks.entry(code).or_default().push(sample);
                if compounds().contains_key(&code) {
                    tier.compounds.push(sample);
                }
            }
            assert!(tier.ranks.contains_key(&0));
            tier
        })
    })
}
fn pools() -> &'static BTreeMap<u16, Pool> {
    static DATA: OnceLock<BTreeMap<u16, Pool>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut pools = BTreeMap::new();
        for row in include_str!("../content/armor-weights.tsv").lines() {
            let [slot, code, n]: [u16; 3] = row.split_whitespace()
                .map(|s| s.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap();
            let p = pools.entry(slot).or_insert_with(|| Pool { total: 0, plain: 0, weights: Vec::new(), eligible: Default::default() });
            p.total += u32::from(n);
            if code == 0 {
                p.plain += u32::from(n);
            } else {
                assert!(effect(1 << 16 | u32::from(code)).is_some());
                p.weights.extend(std::iter::repeat_n(code, n as usize));
            }
        }
        for pool in pools.values_mut() {
            for (band, tier) in tiers().iter().enumerate() {
                pool.eligible[band] = pool.weights.iter().copied().filter(|code| {
                    tier.ranks.contains_key(code) ||
                    // Drawing, Scheme and Harming had a name but no panel.
                    (band == 4 && matches!(code, 0x237c | 0x2392 | 0x26f6) && !tier.compounds.is_empty())
                }).collect();
                assert!(!pool.eligible[band].is_empty());
            }
        }
        pools
    })
}

fn draw<T: Copy>(items: &[T], random: &mut u64) -> T {
    items[(crate::creature_ai::random(random) * items.len() as f32) as usize]
}

// Conditional incidence for ordinary armor from fresh kills. The larger
// Create sample still supplies suffix weights and rank/slot observations.
fn kill_rates() -> &'static BTreeMap<u16, (u32, u32)> {
    static DATA: OnceLock<BTreeMap<u16, (u32, u32)>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("../content/kill-enchantments.tsv")
            .lines()
            .map(|line| {
                let [slot, hits, total]: [u32; 3] = line
                    .split_whitespace()
                    .map(|s| s.parse().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap();
                assert!(hits <= total && total > 0);
                (slot as u16, (total - hits, total))
            })
            .collect()
    })
}

pub fn roll(slot: u16, level: u16, random: &mut u64, paired: bool) -> Magic {
    let Some(pool) = pools().get(&slot) else {
        return Magic::default();
    };
    let band = usize::from(level.saturating_sub(1) / 10).min(4);
    let tier = &tiers()[band];
    let (plain, total) = if paired {
        kill_rates().get(&slot).copied()
    } else {
        None
    }
    .unwrap_or((pool.plain, pool.total));
    let code = if crate::creature_ai::random(random) * (total as f32) < plain as f32 {
        0
    } else {
        draw(&pool.eligible[band], random)
    };
    let mut result = draw(tier.ranks.get(&code).unwrap_or(&tier.compounds), random);
    result.spells[0] = result.spells[0] & 0xffff0000 | u32::from(code);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{Command, ITEM_NAMESPACE, Inventory, Location};

    #[test]
    fn armor_sample_counts_keep_empty_and_spare_slot_rows() {
        assert_eq!(bands().each_ref().map(Vec::len), [79, 119, 104, 108, 390]);
        assert_eq!(
            bands()
                .iter()
                .flatten()
                .filter(|r| r.spells[0] != 0)
                .count(),
            142
        );
        assert_eq!(
            bands()
                .iter()
                .flatten()
                .filter(|r| r.spells[0] != 0 && r.open)
                .count(),
            51
        );
    }

    #[test]
    fn creation_rates_include_unexamined_armor_and_use_slot_specific_pools() {
        assert_eq!(compounds().len(), 16);
        let mut state = 82;
        for (slot, total, enchanted) in [
            (1, 163, 21),
            (2, 506, 64),
            (8, 349, 46),
            (16, 365, 46),
            (32, 352, 34),
        ] {
            let pool = &pools()[&slot];
            assert_eq!((pool.total, pool.total - pool.plain), (total, enchanted));
            let mut seen = std::collections::BTreeSet::new();
            let mut hits = 0;
            for level in [1, 11, 21, 31, 41, 150] {
                for _ in 0..10000 {
                    let magic = roll(slot, level, &mut state, false);
                    let spell = magic.spells[0];
                    if spell != 0 {
                        hits += 1;
                        seen.insert(spell as u16);
                        assert!(pool.weights.contains(&(spell as u16)));
                        assert!(effect(spell).is_some());
                        assert!((spell >> 16) <= u32::from(level) + 18);
                    }
                }
            }
            assert_eq!(seen, pool.weights.iter().copied().collect());
            let expected = f64::from(enchanted) / f64::from(total);
            assert!((f64::from(hits) / 60000. - expected).abs() < 0.005);
        }
        assert_eq!(roll(4, 55, &mut state, false), Magic::default());
    }

    #[test]
    fn first_open_pairs_control_incidence_without_losing_plain_outcomes() {
        let mut state = 42991;
        for (slot, hits, total) in [
            (1, 12, 107),
            (2, 30, 312),
            (8, 22, 220),
            (16, 27, 231),
            (32, 18, 226),
        ] {
            assert_eq!(kill_rates()[&slot], (total - hits, total));
            let draws = (0..60000)
                .filter(|_| roll(slot, 55, &mut state, true).spells[0] != 0)
                .count();
            assert!((draws as f64 / 60000. - f64::from(hits) / f64::from(total)).abs() < 0.005);
        }
    }

    #[test]
    fn signed_points_are_rounded_at_the_effect_boundary() {
        assert_eq!(points(24, 0, 4, 50, 5), 4);
        assert_eq!(points(25, 0, 4, 50, 5), 5);
        assert_eq!(points(25, 0, 3, 50, 2), 3);
        assert_eq!(points(25, 0, -3, 50, -2), -3);
        assert_eq!(points(26, 0, 3, 50, 2), 2);
        assert_eq!(points(150, 0, -10, 55, -60), -60);
        let armor = Magic {
            spells: [(25 << 16) | 0x97b, (10 << 16) | 0x979],
            open: false,
        };
        assert_eq!(armor.bonus(), 5);
        assert_eq!(
            Magic {
                spells: [armor.spells[0], CHARM],
                open: false
            }
            .bonus(),
            5 + u32::from(crate::totem::BONUS)
        );
    }

    fn wear(bag: Inventory, head: bool, spells: [u32; 2]) -> Inventory {
        let (definition, visual, slot) = if head {
            (0x47003e02, 0x1f001be7, 1)
        } else {
            (0x47003e06, 0x1f0001cf, 2)
        };
        let id = bag.high_water() + 1;
        let item = Item {
            id,
            definition,
            visual,
            equipment_mask: slot,
            quantity: 1,
            stack_limit: 1,
            location: Location::Bag(0),
            roll: Some(Roll {
                armor: 17,
                level: 55,
                magic: Magic {
                    spells,
                    open: false,
                },
                ..Default::default()
            }),
        };
        bag.apply(&Command::Grant(item))
            .unwrap()
            .apply(&Command::Equip { item: id, slot })
            .unwrap()
    }

    #[test]
    fn every_imported_category_has_order_independent_ties() {
        // Two opposite signed values of equal magnitude would need a retail
        // priority rule. Check every supported rank, including rounded ties.
        let mut seen = BTreeMap::new();
        for (&code, compound) in compounds() {
            for rank in 1..=150 {
                for (stat, value) in compound.modifiers((rank << 16) | u32::from(code)) {
                    let key = (compound.category, stat, value.unsigned_abs());
                    if let Some(previous) = seen.insert(key, value) {
                        assert_eq!(previous, value, "conflicting tie {key:?}");
                        let mut pair = Contribution::default();
                        pair.include(value, rank as u16);
                        pair.include(previous, rank as u16);
                        assert!(pair.tied);
                        assert_eq!(pair.value, value);
                    }
                }
            }
        }
        assert!(!seen.is_empty());
    }

    #[test]
    fn equal_contributions_survive_reordering_and_removing_either_source() {
        // The first two ranks of these curves round to the same +5 damage.
        let burn = (1 << 16) | 0x26ea;
        let insult = (2 << 16) | 0x2718;
        for (a, b) in [(burn, insult), (insult, burn)] {
            let bag = wear(Inventory::default(), true, [a, 0]);
            let bag = wear(bag, false, [b, 0]);
            assert_eq!(worn(&bag, 8, 0x59).damage, 5);
            assert_eq!(worn(&bag, 8, 0x59).rank, 8);
            assert_eq!(worn(&bag, 8, 0xad).rank, 5);
            for item in bag.items() {
                let mut lines = Vec::new();
                describe_stacking(&bag, 8, item, &mut lines);
                assert_eq!(resolved(&bag, 8)[&(5007, DAMAGE)].rank, 2);
                let expected = if item.roll.unwrap().magic.spells[0] == burn {
                    "Combat damage +5 counts once. Spellcraft 2 takes priority over 1."
                } else {
                    "Combat damage +5 in this group. Only the strongest bonus counts."
                };
                assert_eq!(lines, [expected]);
                let single = bag.apply(&Command::Unequip { item: item.id }).unwrap();
                assert_eq!(worn(&single, 8, 0x59).damage, 5);
                assert!(!resolved(&single, 8)[&(5007, DAMAGE)].tied);
            }
            let one = wear(Inventory::default(), true, [a, b]);
            let mut lines = Vec::new();
            describe_stacking(&one, 8, one.items().next().unwrap(), &mut lines);
            assert_eq!(lines.len(), 1);
            let stronger = wear(one, false, [(55 << 16) | 0x26f0, 0]);
            assert_eq!(worn(&stronger, 8, 0x59).damage, 18);
            assert!(!resolved(&stronger, 8)[&(5007, DAMAGE)].tied);
        }
        // Tied reductions don't double the discount. Scheme stacks separately.
        let adepts = wear(
            Inventory::default(),
            true,
            [(11 << 16) | 0x237c, (11 << 16) | 0x2385],
        );
        assert_eq!(worn(&adepts, 8, 0x49).cost(110), 90);
        let all = wear(adepts, false, [(11 << 16) | 0x2392, 0]);
        assert_eq!(worn(&all, 8, 0x49).cost(110), 70);
    }

    #[test]
    fn tied_leaders_do_not_make_a_third_weaker_charge_a_winner() {
        let strong = [(55 << 16) | 0x26ea, (55 << 16) | 0x2718];
        let weak = (1 << 16) | 0x26f0;
        for reverse in [false, true] {
            let bag = wear(Inventory::default(), reverse, strong);
            let bag = wear(bag, !reverse, [weak, 0]);
            let best = &resolved(&bag, 8)[&(5007, DAMAGE)];
            assert!(best.tied && best.sources == 3);
            assert_eq!(best.value, 18);
            let third = bag.items().find(|i| i.roll.unwrap().magic.spells[0] == weak).unwrap();
            let mut lines = Vec::new();
            describe_stacking(&bag, 8, third, &mut lines);
            assert_eq!(lines, ["Combat damage +5 on this item is suppressed by +18 in this group."]);
        }
    }

    #[test]
    fn same_piece_damage_tie_shows_rank_and_retains_each_skill() {
        let burn = (1 << 16) | 0x26ea;
        let insult = (2 << 16) | 0x2718;
        for spells in [[burn, insult], [insult, burn]] {
            let bag = wear(Inventory::default(), true, spells);
            let mut lines = Vec::new();
            describe_stacking(&bag, 8, bag.items().next().unwrap(), &mut lines);
            assert_eq!(lines, ["Combat damage +5 counts once. Spellcraft 2 takes priority over 1."]);
            assert_eq!(worn(&bag, 8, 0x59).damage, 5);
            assert_eq!(worn(&bag, 8, 0x59).rank, 8);
            assert_eq!(resolved(&bag, 8)[&(5007, DAMAGE)].rank, 2);
        }
    }

    #[test]
    fn tied_compounds_keep_both_minor_choices_in_either_order() {
        let mut ties = 0;
        for rank in 1..=150u32 {
            for (&a, left) in compounds() {
                for (&b, right) in compounds() {
                    if a == b || left.category != right.category {
                        continue;
                    }
                    let spells = [(rank << 16) | u32::from(a), (rank << 16) | u32::from(b)];
                    for (stat, value) in left.modifiers(spells[0]) {
                        if value == 0 || !right.modifiers(spells[1]).any(|v| v == (stat, value)) {
                            continue;
                        }
                        let magic = Magic { spells, open: false };
                        let bag = wear(Inventory::default(), true, spells);
                        let stats = resolved(&bag, 8);
                        let best = &stats[&(left.category, stat)];
                        assert!(best.tied && best.sources == 2);
                        assert_eq!(best.value, value);
                        assert_eq!(magic.minor(0x7fff_ffff), spells[0]);
                        assert_eq!(magic.minor(0x8000_0000), spells[1]);
                        ties += 1;
                    }
                }
            }
        }
        assert!(ties > 0);
    }

    #[test]
    fn same_item_compares_rounded_armor_and_minor_keeps_each_tied_charge() {
        let low = (24 << 16) | 0x97b;
        let equal = (25 << 16) | 0x97b;
        let five = (1 << 16) | 0x97c;
        let mut magic = Magic { spells: [five, 0], open: true };
        assert!(!magic.attach(low));
        assert!(magic.attach(equal));
        assert_eq!(magic.bonus(), 5);
        assert_eq!(magic.minor(0), five);
        assert_eq!(magic.minor(u32::MAX), equal);
        for spells in [[five, equal], [equal, five]] {
            let pair = Magic { spells, open: false };
            let best = pair.flat_armor();
            assert_eq!((best.value, best.rank, best.sources, best.tied), (5, 25, 2, false));
            // Suppression and order do not change eligibility for extraction.
            assert_eq!([pair.minor(0), pair.minor(1 << 31)], spells);
        }
        // Imperviousness rises to +6 before Impenetrability reaches +5.
        // A higher spellcraft cannot win against a larger armor value.
        let stronger = Magic { spells: [(13 << 16) | 0x97c, (150 << 16) | 0x97b], open: false };
        assert_eq!((stronger.bonus(), stronger.flat_armor().rank), (6, 13));
        let mut other = Magic { spells: [five, 0], open: true };
        assert!(other.attach((1 << 16) | 0x26ea));
        assert_eq!(other.bonus(), 5);
    }

    #[test]
    fn worn_families_use_strongest_per_stat_and_restore_the_weaker_piece() {
        let low = (1 << 16) | 0x26ea; // Burning: Flame Bolt 8, damage 5
        let high = (55 << 16) | 0x26ea; // Flame Bolt 2, damage 18
        let adept = (55 << 16) | 0x237a;
        let insult = (25 << 16) | 0x2718;
        for order in [true, false] {
            let bag = wear(Inventory::default(), order, [low, adept]);
            let bag = wear(bag, !order, [high, insult]);
            assert_eq!(
                worn(&bag, 8, 0x59),
                Bonuses {
                    rank: 8,
                    damage: 30,
                    vigor_reduction: 0
                }
            );
            assert_eq!(worn(&bag, 8, 0xad).rank, 4);
            let bag = bag
                .apply(&Command::Unequip {
                    item: bag.high_water(),
                })
                .unwrap();
            assert_eq!(worn(&bag, 8, 0x59).damage, 17);
        }
        let bag = wear(
            Inventory::default(),
            true,
            [(11 << 16) | 0x237c, (55 << 16) | 0x2385],
        );
        let bag = wear(bag, false, [(11 << 16) | 0x2392, 0]);
        // The two Adept effects share family 5000. Scheme is family 5080.
        assert_eq!(worn(&bag, 8, 0x49).cost(110), 30);
        assert_eq!(worn(&bag, 8, 0x76).rank, 12);
    }

    #[test]
    fn compound_charges_remain_whole_and_only_apply_while_worn() {
        let burning = (54 << 16) | 0x26ea;
        let adept = (55 << 16) | 0x2385;
        let magic = Magic {
            spells: [burning, adept],
            open: false,
        };
        assert_eq!(magic.minor(0), burning);
        assert_eq!(magic.minor(1 << 31), adept);
        assert_eq!(magic.bonus(), 0);
        let id = ITEM_NAMESPACE + 1;
        let armor = Item {
            id,
            definition: 0x47003e06,
            visual: 0x1f0001cf,
            equipment_mask: 2,
            quantity: 1,
            stack_limit: 1,
            location: Location::Bag(0),
            roll: Some(Roll {
                armor: 17,
                level: 50,
                magic,
                ..Default::default()
            }),
        };
        let grant = Command::Grant(armor);
        let bag = Inventory::default()
            .apply(&Command::decode(&grant.encode()).unwrap())
            .unwrap();
        assert_eq!(extractable(bag.items().next().unwrap()), Some(magic));
        assert_eq!(worn(&bag, 8, 0x59), Bonuses::default());
        let equipped = bag.apply(&Command::Equip { item: id, slot: 2 }).unwrap();
        assert_eq!(worn(&equipped, 1, 0x59), Bonuses::default());
        assert_eq!(
            worn(&equipped, 8, 0x59),
            Bonuses {
                rank: 2,
                damage: 18,
                vigor_reduction: 60
            }
        );
        assert_eq!(worn(&equipped, 8, 0x76).rank, 12);
        assert_eq!(worn(&equipped, 8, 0x77).rank, 0);
        let armed = equipped
            .apply(&Command::Grant(Item {
                id: id + 1,
                definition: 0x470007e0,
                visual: 0x1f0002a6,
                equipment_mask: 0x40,
                quantity: 1,
                stack_limit: 1,
                location: Location::Bag(0),
                roll: None,
            }))
            .unwrap()
            .apply(&Command::Equip {
                item: id + 1,
                slot: 0x40,
            })
            .unwrap();
        let points = worn(&armed, 8, 0x59);
        assert_eq!(points.cost(0), 0);
        assert_eq!(points.cost(32), 1);
        assert_eq!(points.cost(400), 340);
        assert_eq!(worn(&equipped, 8, 0x1c1).cost(400), 340);
        let mut lines = Vec::new();
        magic.describe(&mut lines);
        assert!(lines.iter().any(|s| s == "Skill vigor cost: -60 points"));
        let removed = armed.apply(&Command::Unequip { item: id }).unwrap();
        assert_eq!(worn(&removed, 8, 0x59), Bonuses::default());
        for spell in [burning, adept] {
            let totem = Command::Grant(token(id + 2, spell));
            let saved = totem.encode();
            let restored = Command::decode(&saved).unwrap();
            assert_eq!(restored.encode(), saved);
            assert!(Inventory::default().apply(&restored).is_ok());
        }
    }

    #[test]
    fn actual_armor_and_token_roundtrip_and_reject_invalid_modifiers() {
        let mut magic = Magic {
            spells: [(49 << 16) | 0x97c, 0],
            open: true,
        };
        assert!(!magic.attach(0x97c | (25 << 16)));
        assert!(!magic.attach(0x979 | (6 << 16)));
        assert!(magic.open && magic.spells[1] == 0);
        // Previously saved items with a weaker second charge remain valid.
        magic.spells[1] = 0x979 | (6 << 16);
        magic.open = false;
        assert!(!magic.attach(CHARM));
        let mut armor = Item {
            id: ITEM_NAMESPACE + 1,
            definition: 0x47003e01,
            visual: 0x1f001be7,
            equipment_mask: 1,
            quantity: 1,
            stack_limit: 1,
            location: Location::Bag(0),
            roll: Some(Roll {
                armor: 19,
                level: 50,
                magic,
                ..Default::default()
            }),
        };
        let grant = Command::Grant(armor.clone());
        let bag = Inventory::default()
            .apply(&Command::decode(&grant.encode()).unwrap())
            .unwrap();
        assert_eq!(extractable(bag.items().next().unwrap()), Some(magic));
        let worn = bag
            .apply(&Command::Equip {
                item: armor.id,
                slot: 1,
            })
            .unwrap();
        // Imperviousness and Sturdiness both address this item's 40262
        // in category 5002. Both remain extractable, only +7 applies.
        assert_eq!(crate::apparel::armor(&worn, 8), 19 + 7);
        let mut lines = Vec::new();
        magic.describe(&mut lines);
        assert!(
            lines
                .iter()
                .any(|l| l.contains("Only the strongest armor bonus applies (+7)"))
        );
        assert_eq!(crate::apparel::armor(&worn, 1), 0);
        for spell in magic.spells {
            let t = token(ITEM_NAMESPACE + 2, spell);
            let saved = Command::Grant(t.clone()).encode();
            let state = Inventory::default()
                .apply(&Command::decode(&saved).unwrap())
                .unwrap();
            assert_eq!(state.items().next().unwrap(), &t);
            assert_eq!(
                crate::totem::charge(&t),
                Some(crate::totem::Infusion::Armor)
            );
        }
        for bad in [0x979, 0x100ff, 0x970979, magic.spells[0]] {
            armor.roll.as_mut().unwrap().magic.spells[1] = bad;
            assert!(
                Inventory::default()
                    .apply(&Command::Grant(armor.clone()))
                    .is_err()
            );
        }
    }
}
