//! EffectRegistry.05 selects a live record per recipient and category.
//! Keep the original grants for expiry, removal and owner notifications.
use std::collections::BTreeMap;
use std::sync::OnceLock;

struct Definition {
    category: u32,
    priority: u8,
    icefire: u32,
}

fn definition(did: u32) -> Option<&'static Definition> {
    static DATA: OnceLock<BTreeMap<u32, Definition>> = OnceLock::new();
    DATA.get_or_init(|| {
        include_str!("../content/buff-priority.tsv")
            .lines()
            .filter(|row| !row.starts_with('#'))
            .map(|row| {
                let mut fields = row.split('\t');
                let did = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
                let category = fields.next().unwrap().parse().unwrap();
                let priority = fields.next().unwrap().parse().unwrap();
                let icefire = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
                (did, Definition { category, priority, icefire })
            })
            .collect()
    }).get(&did)
}

/// Only known category grants can coexist without summing their values.
/// Items and legacy fixtures keep their singleton refresh semantics.
pub(crate) fn has_category(did: u32) -> bool {
    definition(did).is_some()
}

pub(crate) fn client_did(did: u32, icefire: bool) -> u32 {
    if icefire {
        definition(did).map_or(did, |effect| effect.icefire)
    } else {
        did
    }
}

pub(crate) struct Grant<T> {
    pub recipient: u64,
    pub did: u32,
    pub rank: u16,
    pub start: u64,
    pub value: T,
}

/// Field 34 groups grants, Effect.7e evaluates field 28, EffectRecord.11
/// reads rank and EffectRecord.02 reads cast time. An exact tie keeps the
/// current entry. Never group unresolved effects together under category 0.
pub(crate) fn selected<T>(grants: impl Iterator<Item = Grant<T>>) -> impl Iterator<Item = (u64, T)> {
    let mut winners = BTreeMap::new();
    let mut independent = Vec::new();
    for g in grants {
        let Some(def) = definition(g.did) else {
            independent.push((g.recipient, g.value));
            continue;
        };
        let score = (def.priority, g.rank, g.start);
        let key = (g.recipient, def.category);
        if winners.get(&key).is_none_or(|(best, _)| score > *best) {
            winners.insert(key, (score, g.value));
        }
    }
    independent.into_iter().chain(winners.into_iter().map(|((who, _), (_, value))| (who, value)))
}

/// The player AuraEffect owns the toggle. Its referenced child effects
/// carry the stat changes, often under different Icefire definitions.
pub(crate) struct AuraDefinition {
    pub source: u32,
    pub parent: u32,
    pub icefire_source: u32,
    pub icefire_parent: u32,
    pub children: Vec<u32>,
}

pub(crate) fn aura(skill: u32) -> Option<&'static AuraDefinition> {
    static AURAS: OnceLock<BTreeMap<u32, AuraDefinition>> = OnceLock::new();
    AURAS.get_or_init(|| {
        include_str!("../content/buff-auras.tsv").lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| {
                let mut fields = line.split_whitespace().map(|v| u32::from_str_radix(v, 16).unwrap());
                (fields.next().unwrap(), AuraDefinition {
                    source: fields.next().unwrap(),
                    parent: fields.next().unwrap(),
                    icefire_source: fields.next().unwrap(),
                    icefire_parent: fields.next().unwrap(),
                    children: fields.collect(),
                })
            }).collect()
    }).get(&skill)
}
