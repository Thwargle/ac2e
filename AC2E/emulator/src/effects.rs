//! Player login registry and owner-only WM_Effect changes for the vitals strip.
use crate::{script, world::WorldError};
use ac2_net::protocol::{
    entry_flags, ntype, pack_values, HashKey, HeapObject, NativeObject, PackValue, PackedEntry, PackedReference,
    ScriptHash,
};
use std::collections::BTreeMap;

const ADD: u32 = 0x82080017;
const REMOVE: u32 = 0x82080016;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lifetime {
    /// Slot 8 for live skill grants. Quest and item ranks come from EffectSource.
    pub rank: u16,
    pub start: u64,
    pub until: u64,
}

impl Lifetime {
    pub fn from_quest(start: u64, duration: u64, now: u64) -> Option<Self> {
        if start == 0 || start > now || now - start >= duration {
            return None;
        }
        Some(Self { rank: 0, start: start.saturating_mul(1000), until: start.saturating_add(duration).saturating_mul(1000) })
    }
}

// Caster, skill, effect WState and cast tick. Persistent and singleton grants use tick zero.
type Key = (u64, u32, u32, u64);
pub type Snapshot = BTreeMap<Key, Lifetime>;

// Login registry slot 11 indexes the newer of two identical, equal-rank
// grants. This is specific to the same boon, not a priority comparison
// between different enchantments which happen to change the same stat.
fn quest_boon(active: &mut Snapshot, player: u64, did: u32, lifetime: Lifetime) {
    active
        .entry((player, 0, did, 0))
        .and_modify(|old| {
            if lifetime.start > old.start {
                *old = lifetime;
            }
        })
        .or_insert(lifetime);
}

fn flurry_effect() -> u32 {
    if crate::data_profile::unconverted_7230() {
        0x6f001a9f
    } else {
        0x6f00020b
    }
}

// Effect WState field 34 and the affected stat keys. Only persisted grants
// go into the login registry. Transient skills still arrive through WM_Effect.
fn quest_fields(did: u32) -> Option<(u32, &'static [u32])> {
    use crate::exploration_quests::Boon;
    if did == Boon::Courage.effect() {
        Some((11, &[0x40107]))
    } else if did == Boon::Speed.effect() {
        Some((103, &[0x30127, 0x30128]))
    } else if did == Boon::Vengeance.effect() {
        Some((31, &[0x40127]))
    } else if did == Boon::Ward.effect() {
        Some((21, &[0x40125]))
    } else if did == crate::windmill::renewed_focus_effect() {
        Some((17, &[0x40108]))
    } else if did == crate::esper_camp::sound_heart_effect() {
        Some((15, &[0x40107]))
    } else if did == flurry_effect() {
        Some((27, &[0x30129]))
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct EffectSource {
    caster: u64,
    item: u64,
    spellcraft: u16,
}
// 7000014f slot 3 is the most recent handle. Live grants increment it.
const INITIAL_HANDLE: u32 = 2;

pub struct Strip {
    owner: u64,
    // One active application per potion singleton, independent of inventory
    // lifetime. The consumed item no longer exists when the strip runs.
    potions: BTreeMap<u32, EffectSource>,
    worn: Option<EffectSource>,
    sent: BTreeMap<Key, (u32, Lifetime)>,
    last_id: u32,
    next_update: u64,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            owner: 0,
            potions: BTreeMap::new(),
            worn: None,
            sent: BTreeMap::new(),
            last_id: INITIAL_HANDLE,
            next_update: 0,
        }
    }
}

impl Strip {
    fn tanacha(&mut self, caster: u64, item: u64) {
        self.potions.insert(crate::osteth::BOON, EffectSource { caster, item, spellcraft: 1 });
    }
    pub fn drank(&mut self, caster: u64, item: u64, potion: crate::order_cache::Potion) {
        self.potions.insert(potion.effect, EffectSource { caster, item, spellcraft: potion.rank });
    }
    fn equipment(&mut self, inv: &crate::inventory::Inventory, active: &mut Snapshot) {
        self.worn = crate::order_cache::worn_talisman(inv).and_then(|item| {
            let sample = crate::order_cache::instance(item)?;
            if sample.magic_defense() == 0 {
                return None;
            }
            active.insert((item.id, 0, crate::order_cache::PRESERVATION, 0), Lifetime { rank: 0, start: 0, until: u64::MAX });
            Some(EffectSource { caster: item.id, item: item.id, spellcraft: sample.spellcraft() })
        });
    }
    // The same projection drives LOAD and subsequent ticks so crossing an
    // expiry boundary during world entry sends one removal, never a recast.
    pub(crate) fn persistent(&mut self, saved: &crate::store::Character, active: &mut Snapshot, now_ms: u64) {
        let now = now_ms / 1000;
        let book = &saved.quests;
        self.equipment(&saved.inventory, active);
        if let Some(lifetime) = book.osteth.boon(now) {
            self.tanacha(saved.id, book.osteth.source);
            active.insert((0, 0, crate::osteth::BOON, 0), lifetime);
        }
        let flurry =
            book.missions.flurry_until.checked_sub(10800).and_then(|start| Lifetime::from_quest(start, 10800, now));
        for (effect, lifetime) in [
            (flurry_effect(), flurry),
            (crate::esper_camp::sound_heart_effect(), book.esper.sound_heart(now)),
            (crate::windmill::renewed_focus_effect(), book.windmill.renewed_focus(now)),
        ] {
            if let Some(lifetime) = lifetime {
                quest_boon(active, saved.id, effect, lifetime);
            }
        }
        for boon in crate::exploration_quests::Boon::ALL {
            if let Some(lifetime) = book.exploration.boon(boon, now) {
                quest_boon(active, saved.id, boon.effect(), lifetime);
            }
        }
    }

    fn application(&self, key: Key, lifetime: Lifetime, now: u64, world_time: f64) -> HeapObject {
        let worn = key.2 == crate::order_cache::PRESERVATION && lifetime.until == u64::MAX;
        let source = if worn {
            self.worn
        } else if key.0 != 0 && key.1 == 0 && quest_fields(key.2).is_some() {
            // Self-cast, rank one, no inventory source. Includes Sound Heart
            // (1484598119 #54677) and Flurry (1484948355 #113909).
            Some(EffectSource { caster: key.0, item: 0, spellcraft: 1 })
        } else if key.0 != 0 && key.1 != 0 && lifetime.rank != 0 {
            Some(EffectSource { caster: key.0, item: 0, spellcraft: lifetime.rank })
        } else {
            self.potions.get(&key.2).copied()
        };
        let start = if worn { world_time } else { world_time - now.saturating_sub(lifetime.start) as f64 / 1000.0 };
        let duration = if worn { f32::MAX } else { (lifetime.until - lifetime.start) as f32 / 1000.0 };
        let mut row = record(key.2, start, duration, source, self.last_id);
        if source.is_none() && lifetime.rank != 0 {
            row.slots[8] = f32::from(lifetime.rank).to_bits();
        }
        row
    }

    pub(crate) fn restore(saved: &crate::store::Character, now: u64, world_time: f64) -> (Self, PackedReference) {
        let mut strip = Self { owner: saved.id, ..Self::default() };
        let mut active = Snapshot::new();
        strip.persistent(saved, &mut active, now);
        let graph = strip.registry(active, now, world_time);
        (strip, graph)
    }

    // 1484267572 #49: stat counts, source group counts, records by
    // handle, category index and source-kind multihash. Handles are local
    // to this character session. Never reuse one for a subsequent grant.
    fn registry(&mut self, active: Snapshot, now: u64, world_time: f64) -> PackedReference {
        let mut stats = BTreeMap::new();
        let mut groups = Vec::new();
        let mut records = Vec::new();
        let mut ids = Vec::new();
        let mut categories = Vec::new();
        let mut kinds = Vec::new();
        for (key, lifetime) in active {
            let (category, fields): (u32, &[u32]) = match key.2 {
                crate::order_cache::PRESERVATION => {
                    groups.push((0x410004e3, 1));
                    (5009, &[0x800002])
                }
                crate::osteth::BOON => (13, &[0x40108]),
                did => match quest_fields(did) {
                    Some(info) => info,
                    None => continue, // Not indexed here. Leave it for the live path.
                },
            };
            for &field in fields {
                *stats.entry(field).or_default() += 1;
            }
            self.last_id += 1;
            let id = self.last_id;
            let mut row = self.application(key, lifetime, now, world_time);
            let reference = 5 + records.len() as u32;
            row.slots[14] = reference + 1;
            ids.push((id, reference));
            categories.push((category, id));
            kinds.push((row.slots[24], id));
            records.extend([heap(row), singleton(key.2)]);
            self.sent.insert(key, (id, lifetime));
        }
        if records.is_empty() {
            return empty_registry();
        }
        let category_map = 5 + records.len() as u32;
        let mut entries = vec![
            root(self.last_id, [2, 3, 4, category_map, category_map + 1, category_map + 2]),
            hash(ntype::AA_HASH, stats),
            hash(ntype::AA_HASH, groups),
            hash(ntype::AR_HASH, ids),
        ];
        entries.extend(records);
        entries.push(hash(ntype::AA_HASH, categories));
        entries.push(hash(ntype::AA_MULTI_HASH, kinds.into_iter().rev()));
        entries.push(hash(ntype::AA_HASH, []));
        graph(entries)
    }

    pub fn due(&self, now: u64) -> bool {
        now >= self.next_update
    }

    pub fn update(&mut self, active: Snapshot, now: u64, world_time: f64) -> Result<Vec<Vec<u8>>, WorldError> {
        self.next_update = now.saturating_add(100);
        let mut events = Vec::new();
        // Removing an older cast must never retire a newer handle for the same skill.
        for (key, &(id, lifetime)) in &self.sent {
            if active.get(key) != Some(&lifetime) {
                events.push(script::private_call(REMOVE, &script::integer(id))?);
            }
        }
        self.sent.retain(|key, (_, lifetime)| active.get(key) == Some(lifetime));
        // 1485732337: allocate the aura's handle first but deliver its
        // child grants before the parent. A renewal only adds children.
        let mut additions: Vec<_> = active.into_iter()
            .filter(|(key, _)| !self.sent.contains_key(key))
            .collect();
        additions.sort_by_key(|(key, _)| !is_aura_parent(*key));
        let mut parents = Vec::new();
        for (key, lifetime) in additions {
            self.last_id = self.last_id.checked_add(1).ok_or(WorldError::LimitExceeded)?;
            let mut row = self.application(key, lifetime, now, world_time);
            // Live notices tag the assigned timestamp and identities differently
            // from a serialized login record (1484774003 #86817, 1484948355 #110134).
            if row.slots[23] != 0 {
                row.tags[2] = 0x84;
                row.tags[4] = 0x84;
                if row.slots[18] != 0 || row.slots[19] != 0 {
                    row.tags[18] = 0x84;
                }
            }
            // The ledger keeps server IDs. Icefire remaps even some 70-series
            // skill effects. Quest and item sources already use client DIDs.
            let icefire = key.1 != 0 && lifetime.rank != 0 && crate::data_profile::unconverted_7230();
            let mut did = crate::buff_priority::client_did(key.2, icefire);
            if let Some(def) = crate::buff_priority::aura(key.1) {
                if key.2 == def.parent {
                    did = if icefire { def.icefire_parent } else { def.parent };
                    row.slots[6] = f32::MAX.to_bits();
                    row.slots[17] = if icefire { def.icefire_source } else { def.source };
                    row.tags[17] = 4;
                    row.slots[20] = 0x251;
                    row.slots[24] = 33;
                } else if self.owner != 0 && def.children.contains(&key.2) {
                    row.tags[8] = 4;
                    row.slots[10] = 1;
                    row.slots[15] = key.0 as u32;
                    row.slots[16] = (key.0 >> 32) as u32;
                    row.tags[15] = 0x84;
                    row.slots[20] = if self.owner == key.0 { 0xc52 } else { 0x452 };
                }
            }
            let grant = graph(vec![heap(row), singleton(did)]);
            let args = pack_values(&[PackValue::Reference(grant), PackValue::Int(self.last_id)]);
            let message = script::private_call(ADD, &args)?;
            if is_aura_parent(key) { parents.push(message); } else { events.push(message); }
            self.sent.insert(key, (self.last_id, lifetime));
        }
        events.extend(parents);
        Ok(events)
    }
}

fn is_aura_parent(key: Key) -> bool {
    crate::buff_priority::aura(key.1).is_some_and(|def| def.parent == key.2)
}

fn record(definition: u32, start: f64, duration: f32, source: Option<EffectSource>, id: u32) -> HeapObject {
    // Defaults and slot types from EffectRecord WState 7000014e in both client DATs.
    let mut slots = vec![0; 26];
    let invalid_time_high = ((-1.0f64).to_bits() >> 32) as u32;
    slots[1] = invalid_time_high;
    slots[11] = u32::MAX;
    slots[13] = invalid_time_high;
    let time = start.to_bits();
    slots[2] = time as u32;
    slots[3] = (time >> 32) as u32;
    slots[6] = duration.to_bits();
    slots[14] = 2;
    slots[20] = 2; // Has a timed duration.
    let tags =
        vec![195, 205, 195, 205, 130, 205, 3, 3, 3, 2, 2, 1, 195, 205, 1, 130, 205, 2, 130, 205, 2, 2, 2, 2, 2, 2];
    // 1484948355 #110134, #147115 and #177168. Equipment has an
    // indefinite duration and the item is both caster and source.
    if let Some(info) = source {
        slots[4] = info.caster as u32;
        slots[5] = (info.caster >> 32) as u32;
        slots[8] = f32::from(info.spellcraft).to_bits();
        slots[18] = info.item as u32;
        slots[19] = (info.item >> 32) as u32;
        slots[20] = if duration == f32::MAX { 0xc1 } else { 0x42 };
        slots[23] = id;
        slots[24] = if matches!(definition, 0x70000a00 | 0x70000a18) { 5 } else { 1 };
    }
    HeapObject { pkg_id: 0x14e, pkg_state_id: 0, slots, tags, native: None }
}

fn heap(object: HeapObject) -> PackedEntry {
    PackedEntry::Heap { flags: entry_flags::KIND_HEAP | entry_flags::LOADED | entry_flags::RECURSE, object }
}

fn singleton(did: u32) -> PackedEntry {
    PackedEntry::Singleton { flags: entry_flags::KIND_HEAP | entry_flags::SINGLETON, did }
}

fn graph(entries: Vec<PackedEntry>) -> PackedReference {
    PackedReference { ids: (1..=entries.len() as u32).collect(), entries }
}

fn hash(native_type: u32, pairs: impl IntoIterator<Item = (u32, u32)>) -> PackedEntry {
    let (keys, values) =
        pairs.into_iter().map(|(key, value)| (HashKey::Value(key.into()), u64::from(value))).unzip();
    heap(HeapObject {
        pkg_id: u32::MAX,
        pkg_state_id: 0,
        slots: vec![],
        tags: vec![],
        native: Some(NativeObject::Hash(ScriptHash {
            native_type,
            bucket_index: if native_type == ntype::AA_MULTI_HASH { 0 } else { 2 },
            keys,
            values,
        })),
    })
}

const NULL: u32 = u32::MAX;

fn root(last_id: u32, [stats, groups, records, categories, kinds, extra]: [u32; 6]) -> PackedEntry {
    heap(HeapObject {
        pkg_id: 0x14f,
        pkg_state_id: 0,
        native: None,
        // Do not copy a captured character's optional set in slot 10.
        slots: vec![
            stats, groups, NULL, last_id, records, 0, 0xbff00000, NULL, NULL, 0x000c0001, NULL, categories, kinds,
            extra,
        ],
        tags: vec![1, 1, 1, 2, 1, 0xc3, 0xcd, 1, 1, 2, 1, 1, 1, 1],
    })
}

pub(crate) fn empty_registry() -> PackedReference {
    // 1484464962 #14 and the empty 7000014f WState use null record maps.
    graph(vec![
        root(INITIAL_HANDLE, [NULL, 2, NULL, NULL, NULL, 3]),
        hash(ntype::AA_HASH, []),
        hash(ntype::AA_HASH, []),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac2_net::protocol::unpack_values;

    fn call(bytes: &[u8], method: u32) -> Vec<PackValue> {
        assert_eq!(&bytes[4..8], &method.to_le_bytes());
        unpack_values(&bytes[12..]).unwrap()
    }

    #[test]
    fn item_effect_record_matches_the_retail_application_fields() {
        for (did, rank, seconds, flags, kind) in [
            (0x700009ac, 9, f32::MAX, 0xc1, 1),
            (0x70000a00, 4, 120., 0x42, 5),
            (0x70000a18, 40, 30., 0x42, 5),
            (0x70000a1c, 89, 300., 0x42, 1),
        ] {
            let item = 0x8130000089071852;
            let caster = if flags == 0xc1 { item } else { 0x213000000000e205 };
            let info = EffectSource { item, caster, spellcraft: rank };
            let mut strip = Strip { last_id: 0x355, ..Default::default() };
            let until = if flags == 0xc1 {
                strip.worn = Some(info);
                u64::MAX
            } else {
                strip.potions.insert(did, info);
                (seconds * 1000.) as u64
            };
            let active = Snapshot::from([((caster, 0, did, 0), Lifetime { rank: 0, start: 0, until })]);
            let bytes = strip.update(active, 0, 123.).unwrap().pop().unwrap();
            let word = |n: usize| u32::from_le_bytes(bytes[n * 4..n * 4 + 4].try_into().unwrap());
            assert_eq!(bytes.len(), 192);
            assert_eq!((word(9), word(10)), (0x14e0000, 26));
            assert_eq!((word(15), word(16)), (caster as u32, (caster >> 32) as u32));
            assert_eq!((word(29), word(30)), (item as u32, (item >> 32) as u32));
            assert_eq!((word(17), word(19), word(31)), (seconds.to_bits(), f32::from(rank).to_bits(), flags));
            assert_eq!((word(34), word(35), word(45), word(47)), (0x356, kind, did, 0x356));
            assert_eq!((word(37), word(38), word(40), word(41)), (0xcd84cdc3, 0x0303cd84, 0x8201cdc3, 0xcd8402cd));
        }
    }

    #[test]
    fn repeated_quest_boons_use_the_latest_cast_and_its_native_handle() {
        let player = 0x2130000000000001;
        let old = Lifetime { rank: 0, start: 1000, until: 10_801_000 };
        let new = Lifetime { rank: 0, start: 5000, until: 10_805_000 };
        let effects = crate::exploration_quests::Boon::ALL.map(|boon| boon.effect());
        for did in effects.into_iter().chain([
            crate::windmill::renewed_focus_effect(),
            crate::esper_camp::sound_heart_effect(),
            flurry_effect(),
        ]) {
            for order in [[old, new], [new, old]] {
                let mut strip = Strip::default();
                let mut active = Snapshot::new();
                quest_boon(&mut active, player, did, old);
                assert_eq!(strip.update(active.clone(), 1000, 100.).unwrap().len(), 1);
                for grant in order {
                    quest_boon(&mut active, player, did, grant);
                }
                let events = strip.update(active.clone(), 5500, 104.5).unwrap();
                assert_eq!(events.len(), 2);
                assert!(matches!(call(&events[0], REMOVE).as_slice(), [PackValue::Int(3)]));
                let row = &events[1];
                assert_eq!(row.len(), 192);
                let word = |n: usize| u32::from_le_bytes(row[n * 4..n * 4 + 4].try_into().unwrap());
                assert_eq!(u64::from(word(15)) | (u64::from(word(16)) << 32), player);
                assert_eq!((word(29), word(30), word(31)), (0, 0, 0x42));
                assert_eq!((word(19), word(34), word(35), word(45), word(47)), (1f32.to_bits(), 4, 1, did, 4));
                assert_eq!(
                    (word(37), word(38), word(40), word(41)),
                    (0xcd84cdc3, 0x0303cd84, 0x8201cdc3, 0xcd8202cd)
                );
                assert_eq!(f64::from_le_bytes(row[52..60].try_into().unwrap()), 104.);
                assert!(strip.update(active, 6000, 105.).unwrap().is_empty());
            }
        }
    }

    fn object_ref(graph: &PackedReference, id: u32) -> &HeapObject {
        let entry = &graph.entries[graph.ids.iter().position(|&r| r == id).unwrap()];
        let PackedEntry::Heap { object, .. } = entry else { panic!("not an object") };
        object
    }

    fn pairs(graph: &PackedReference, slot: usize, kind: u32) -> Vec<(u32, u32)> {
        let root = object_ref(graph, graph.ids[0]);
        let obj = object_ref(graph, root.slots[slot]);
        let Some(NativeObject::Hash(map)) = &obj.native else { panic!("missing hash") };
        assert_eq!(map.native_type, kind);
        map.keys
            .iter()
            .zip(&map.values)
            .map(|(k, &v)| {
                let HashKey::Value(k) = *k else { panic!("wrong key type") };
                (k as u32, v as u32)
            })
            .collect()
    }

    #[test]
    fn login_registry_indexes_all_persisted_effects_and_resumes_the_same_handles() {
        let player = 0x2130000000000017;
        let item = 0x8130000000000025;
        let mut strip = Strip::default();
        let lifetime = Lifetime { rank: 0, start: 1000, until: 10_801_000 };
        let mut active = Snapshot::new();
        use crate::exploration_quests::Boon;
        let expected = BTreeMap::from([
            (11, Boon::Courage.effect()),
            (103, Boon::Speed.effect()),
            (31, Boon::Vengeance.effect()),
            (21, Boon::Ward.effect()),
            (17, crate::windmill::renewed_focus_effect()),
            (15, crate::esper_camp::sound_heart_effect()),
            (27, flurry_effect()),
            (13, crate::osteth::BOON),
            (5009, crate::order_cache::PRESERVATION),
        ]);
        for (&category, &did) in &expected {
            match category {
                5009 => {
                    strip.worn = Some(EffectSource { caster: item, item, spellcraft: 9 });
                    active.insert((item, 0, did, 0), Lifetime { rank: 0, start: 0, until: u64::MAX });
                }
                13 => {
                    strip.tanacha(player, item + 1);
                    active.insert((0, 0, did, 0), Lifetime { rank: 0, start: 1000, until: 3_601_000 });
                }
                11 | 31 | 103 => quest_boon(&mut active, player, did, Lifetime { rank: 0, start: 1000, until: 7_201_000 }),
                _ => quest_boon(&mut active, player, did, lifetime),
            }
        }
        let registry = strip.registry(active.clone(), 5500, 104.5);
        let bytes = crate::ui::player_with_effects(None, None, None, None, None, None, None, registry).unwrap();
        let args = call(&bytes, crate::ui::LOAD);
        assert_eq!(args.len(), 14);
        let PackValue::Reference(graph) = &args[5] else { panic!("missing registry") };
        let root = object_ref(graph, graph.ids[0]);
        assert_eq!((root.pkg_id, root.slots.len(), root.slots[9]), (0x14f, 14, 0xc0001));
        assert_eq!(
            pairs(graph, 0, ntype::AA_HASH),
            [
                (0x30127, 1),
                (0x30128, 1),
                (0x30129, 1),
                (0x40107, 2),
                (0x40108, 2),
                (0x40125, 1),
                (0x40127, 1),
                (0x800002, 1),
            ]
        );
        assert_eq!(pairs(graph, 1, ntype::AA_HASH), [(0x410004e3, 1)]);
        let records: BTreeMap<_, _> = pairs(graph, 4, ntype::AR_HASH).into_iter().collect();
        let index: BTreeMap<_, _> = pairs(graph, 11, ntype::AA_HASH).into_iter().collect();
        let kinds = pairs(graph, 12, ntype::AA_MULTI_HASH);
        assert_eq!((records.len(), index.len(), kinds.len()), (9, 9, 9));
        assert_eq!(root.slots[3], *records.keys().max().unwrap());
        for (category, did) in expected {
            let id = index[&category];
            assert!(kinds.contains(&(1, id)));
            let row = object_ref(graph, records[&id]);
            let slots = &row.slots;
            assert_eq!((row.pkg_id, slots.len(), slots[23]), (0x14e, 26, id));
            assert_eq!((row.tags[2], row.tags[4], row.tags[18]), (0xc3, 0x82, 0x82));
            let reference = graph.ids.iter().position(|&r| r == slots[14]).unwrap();
            assert!(matches!(graph.entries[reference], PackedEntry::Singleton { did: d, .. } if d == did));
            let wide = |n: usize| u64::from(slots[n]) | u64::from(slots[n + 1]) << 32;
            if category == 5009 {
                assert_eq!((wide(4), wide(18), slots[20]), (item, item, 0xc1));
                assert_eq!((f32::from_bits(slots[6]), f32::from_bits(slots[8])), (f32::MAX, 9.));
            } else {
                assert_eq!(
                    (wide(4), wide(18), slots[20]),
                    (player, if category == 13 { item + 1 } else { 0 }, 0x42)
                );
                assert_eq!((f64::from_bits(wide(2)), f32::from_bits(slots[8])), (100., 1.));
            }
        }
        assert!(strip.update(active.clone(), 5750, 104.75).unwrap().is_empty());
        active.remove(&(0, 0, crate::osteth::BOON, 0));
        let expired = strip.update(active.clone(), 3_601_000, 3700.).unwrap();
        assert_eq!(expired.len(), 1);
        assert_eq!(call(&expired[0], REMOVE), [PackValue::Int(index[&13])]);
        quest_boon(&mut active, player, Boon::Ward.effect(), Lifetime { rank: 0, start: 3_602_000, until: 14_402_000 });
        let recast = strip.update(active, 3_602_000, 3701.).unwrap();
        assert_eq!(recast.len(), 2);
        assert_eq!(call(&recast[0], REMOVE), [PackValue::Int(index[&21])]);
        assert_eq!(call(&recast[1], ADD)[1], PackValue::Int(root.slots[3] + 1));
    }

    #[test]
    fn live_grants_encode_native_world_time_and_replace_and_remove_by_instance() {
        let mut strip = Strip::default();
        let key = (0x2130000000000dfd, 0x6b, 0x6f000348, 0);
        let active = Snapshot::from([(key, Lifetime { rank: 17, start: 1000, until: 4100 })]);
        let grants = strip.update(active.clone(), 1750, 452.75).unwrap();
        assert_eq!(grants.len(), 1);
        let values = call(&grants[0], ADD);
        let [PackValue::Reference(graph), PackValue::Int(3)] = values.as_slice() else { panic!("invalid grant") };
        let PackedEntry::Heap { object, .. } = &graph.entries[0] else { panic!("missing record") };
        assert_eq!((object.pkg_id, object.slots.len(), object.tags.len()), (0x14e, 26, 26));
        let slots = &object.slots;
        assert_eq!(f64::from_bits(u64::from(slots[2]) | (u64::from(slots[3]) << 32)), 452.0);
        assert_eq!(f32::from_bits(slots[6]), 3.1);
        assert_eq!(f32::from_bits(slots[8]), 17.);
        assert_eq!(u64::from(slots[4]) | (u64::from(slots[5]) << 32), key.0);
        assert_eq!(slots[20], 0x42);
        assert_eq!(slots[23], 3);
        let effect = graph.ids.iter().position(|id| *id == slots[14]).unwrap();
        let expected = if crate::data_profile::unconverted_7230() { 0x6f0010ff } else { 0x6f000348 };
        assert!(matches!(graph.entries[effect], PackedEntry::Singleton { did, .. } if did == expected));
        assert!(strip.update(active, 1900, 452.9).unwrap().is_empty());

        let refreshed = Snapshot::from([(key, Lifetime { rank: 17, start: 2200, until: 5300 })]);
        let replacement = strip.update(refreshed, 2200, 453.2).unwrap();
        assert_eq!(replacement.len(), 2);
        assert!(matches!(call(&replacement[0], REMOVE).as_slice(), [PackValue::Int(3)]));
        assert!(matches!(call(&replacement[1], ADD).as_slice(), [PackValue::Reference(_), PackValue::Int(4)]));
        let removal = strip.update(Snapshot::new(), 5300, 456.3).unwrap();
        assert!(matches!(call(&removal[0], REMOVE).as_slice(), [PackValue::Int(4)]));
    }
}
