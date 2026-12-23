//! The native EffectRegistry and its live WM_Effect record changes.
use ac2_net::protocol::*;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

fn entry(graph: &PackedReference, id: u32) -> Option<&PackedEntry> {
    graph
        .entries
        .get(graph.ids.iter().position(|candidate| *candidate == id)?)
}

fn object(graph: &PackedReference, id: u32) -> Option<&HeapObject> {
    match entry(graph, id)? {
        PackedEntry::Heap { object, .. } => Some(object),
        _ => None,
    }
}

fn record(graph: &PackedReference, id: u32, eid: u32) -> Option<Value> {
    let obj = object(graph, id)?;
    if obj.pkg_id != 0x14e || obj.slots.len() < 21 {
        return None;
    }
    let slots = &obj.slots;
    let PackedEntry::Singleton { did, .. } = entry(graph, slots[14])? else {
        return None;
    };
    let cast = f64::from_bits((u64::from(slots[3]) << 32) | u64::from(slots[2]));
    let duration = f32::from_bits(slots[6]);
    if !cast.is_finite() || !duration.is_finite() {
        return None;
    }
    Some(json!({"eid":eid, "did":did, "cast":cast, "duration":duration, "flags":slots[20]}))
}

pub fn registry(value: &PackValue) -> Option<Value> {
    let PackValue::Reference(graph) = value else {
        return None;
    };
    let obj = object(graph, *graph.ids.first()?)?;
    if obj.pkg_id != 0x14f {
        return None;
    }
    let records_id = *obj.slots.get(4)?;
    if records_id == u32::MAX && *obj.slots.get(11)? == u32::MAX {
        // All 56 empty login profiles use null record and category maps.
        // Clear any previous character's strip, even without an ARHash.
        return Some(json!({"event":"status_effects","replace":true,"effects":[]}));
    }
    let NativeObject::Hash(records) = object(graph, records_id)?.native.as_ref()? else {
        return None;
    };
    let mut order_by_effect = HashMap::new();
    if let Some(NativeObject::Hash(orders)) = obj
        .slots
        .get(11)
        .and_then(|id| object(graph, *id))
        .and_then(|o| o.native.as_ref())
    {
        for (key, eid) in orders.keys.iter().zip(&orders.values) {
            if let HashKey::Value(order) = key {
                order_by_effect.insert(*eid, *order);
            }
        }
    }
    let mut effects = Vec::new();
    let mut selected = HashSet::new();
    for (key, id) in records.keys.iter().zip(&records.values) {
        let HashKey::Value(eid) = key else { continue };
        let (Ok(reference), Ok(effect_id)) = (u32::try_from(*id), u32::try_from(*eid)) else {
            continue;
        };
        let Some(mut row) = record(graph, reference, effect_id) else {
            continue;
        };
        if let Some(order) = order_by_effect.get(eid) {
            row["order"] = json!(order);
            selected.insert(row["did"].as_u64()?);
        }
        effects.push(row);
    }
    // 1485104138 #40 retains older records of the same boon. Slot 11
    // selects the visible handle. Keep distinct definitions and partial
    // registries even if the server omitted their category mappings.
    effects.retain(|row| row.get("order").is_some()
        || !row["did"].as_u64().is_some_and(|did| selected.contains(&did)));
    Some(json!({"event":"status_effects","replace":true,"effects":effects}))
}

pub fn update(function: u32, args: &[u8]) -> Option<Value> {
    if !matches!(function, 0x82080016 | 0x82080017) {
        return None;
    }
    let values = unpack_values(args).ok()?;
    match (function, values.as_slice()) {
        (0x82080016, [PackValue::Int(eid)]) => Some(json!({"event":"status_effects","remove":eid})),
        (0x82080017, [PackValue::Reference(graph), PackValue::Int(eid)])
        | (0x82080017, [PackValue::Int(eid), PackValue::Reference(graph)]) => {
            let row = record(graph, *graph.ids.first()?, *eid)?;
            Some(json!({"event":"status_effects","effects":[row]}))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legions_server_double::{effect_registry, EffectGrant, EFFECT_TIMED};
    #[test]
    fn tumerok_shard_exit_adds_the_visible_protection_record() {
        // WM_Effect::17 from tumerok.porting.from.shardroom.to.lost.wish.elog.
        let args = [
            0x05, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x4a, 0x62, 0x03, 0x00, 0x78, 0x3d, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4e, 0x01, 0x1a, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0xbf, 0x68, 0x8d, 0x26, 0xcb, 0x67, 0x41, 0x96, 0x41,
            0x71, 0xd8, 0x00, 0x00, 0x00, 0x00, 0x20, 0x21, 0xff, 0xff, 0x7f, 0x7f, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x80, 0x3f, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf0, 0xbf, 0x78, 0x3d, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x51, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00,
            0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc3, 0xcd, 0x84, 0xcd, 0x84, 0xcd, 0x03, 0x03,
            0x03, 0x02, 0x02, 0x01, 0xc3, 0xcd, 0x01, 0x82, 0xcd, 0x02, 0x82, 0xcd, 0x02, 0x02, 0x02, 0x02,
            0x02, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x64, 0x76, 0x09, 0x00, 0x70, 0x01, 0x00, 0x00, 0x00,
            0x05, 0x00, 0x00, 0x00,
        ];
        let added = update(0x82080017, &args).unwrap();
        let row = &added["effects"][0];
        assert_eq!(row["eid"], 5);
        assert_eq!(row["did"], 0x70000976u32);
        assert_eq!(row["flags"], 0x51);
        assert_eq!(row["duration"], f32::MAX);
        assert!(update(0x82080017, &args[..args.len()-1]).is_none());
    }
    #[test]
    fn null_maps_clear_the_strip_but_a_dangling_reference_does_not() {
        let mut graph = effect_registry(&[]);
        let PackedEntry::Heap { object, .. } = &mut graph.entries[0] else { unreachable!() };
        object.slots[4] = u32::MAX;
        object.slots[11] = u32::MAX;
        let event = registry(&PackValue::Reference(graph.clone())).unwrap();
        assert_eq!(event, json!({"event":"status_effects","replace":true,"effects":[]}));
        let PackedEntry::Heap { object, .. } = &mut graph.entries[0] else { unreachable!() };
        object.slots[4] = 123456;
        assert!(registry(&PackValue::Reference(graph)).is_none());
    }

    #[test]
    fn indexed_copy_wins_even_if_the_old_record_appears_last() {
        let grant = |eid, effect| EffectGrant {
            eid, effect, time_cast: eid as f64, duration: 10800., flags: 0x42,
        };
        let mut graph = effect_registry(&[
            grant(0x3e, 0x6f001b1f), grant(0x3d, 0x6f001b1f), grant(0x4e, 0x6f001dfa),
        ]);
        let PackedEntry::Heap { object, .. } = &mut graph.entries[2] else { unreachable!() };
        let Some(NativeObject::Hash(index)) = &mut object.native else { unreachable!() };
        index.keys = vec![HashKey::Value(17)];
        index.values = vec![0x3e];
        let event = registry(&PackValue::Reference(graph)).unwrap();
        let effects = event["effects"].as_array().unwrap();
        assert_eq!(effects.len(), 2);
        assert_eq!(effects[0]["eid"], 0x3e);
        assert_eq!(effects[0]["order"], 17);
        assert_eq!(effects[1]["eid"], 0x4e);
    }

    #[test]
    #[ignore = "Set AC2_EFFECT_REPLAY from audit_island_evidence.py --effect-replay"]
    fn captured_login_strips_match_the_indexed_records() {
        let file = std::fs::read(std::env::var_os("AC2_EFFECT_REPLAY").unwrap()).unwrap();
        let cases: Vec<Value> = serde_json::from_slice(&file).unwrap();
        assert!(!cases.is_empty());
        for (i, case) in cases.into_iter().enumerate() {
            let bytes: Vec<u8> = serde_json::from_value(case["graph"].clone()).unwrap();
            let args = unpack_values(&bytes).unwrap();
            assert_eq!(args.len(), 1);
            let state = registry(&args[0]).unwrap();
            assert_eq!(state["replace"], true);
            let mut actual: Vec<[u32; 4]> = state["effects"].as_array().unwrap().iter()
                .map(|row| ["eid", "did", "order", "flags"].map(|k| row[k].as_u64().unwrap() as u32))
                .collect();
            actual.sort_unstable();
            assert_eq!(json!(actual), case["visible"], "login registry {i}");
        }
    }

    #[test]
    fn registry_uses_instance_id_and_preserves_server_deadline() {
        let registry = effect_registry(&[EffectGrant {
            eid: 91,
            effect: 0x47002345,
            time_cast: 100.5,
            duration: 9.0,
            flags: EFFECT_TIMED,
        }]);
        let event = super::registry(&PackValue::Reference(registry)).unwrap();
        assert_eq!(event["replace"], true);
        let row = &event["effects"][0];
        assert_eq!(row["eid"], 91);
        assert_eq!(row["did"], 0x47002345u32);
        assert_eq!(row["cast"], 100.5);
        assert_eq!(row["duration"], 9.0);
        assert_eq!(row["order"], 1);
        assert_eq!(
            update(0x82080016, &pack_values(&[PackValue::Int(91)])).unwrap()["remove"],
            91
        );
    }
}
