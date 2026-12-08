use ac2_net::protocol::*;
use serde_json::{json,Value};

/// Script message numbers and heap class IDs travel together. Icefire and
/// Legions advertise the same wire build but use different WLib dispatch tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Profile { Legions, Icefire }
impl Profile {
    pub(crate) fn load(directory:&str)->Result<Self,String> {
        let data=ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(directory))
            .map_err(|e|format!("Cannot read inventory DAT: {e}"))?;
        let store=ac2_db::ResourceStore::new(data);
        let lib=ac2_script::load_wlib(&store,ac2_core::DataId::new(ac2_script::LEGIONS_WLIB_DID))
            .map_err(|e|format!("Cannot read inventory scripts: {e}"))?.ok_or("Missing inventory script library")?;
        let resolve=|name:&str,size:u32,known:&[u32]|->Result<u32,String>{
            let tables=&lib.stream.vtables;
            let pid=tables.package_names.iter().find(|(n,_)|n.as_slice()==name.as_bytes())
                .ok_or_else(||format!("Missing {name}"))?.1;
            if !known.contains(&pid) || tables.package_info.get(pid as usize).map(|p|p.size)!=Some(size) {
                return Err(format!("Unsupported {name} layout in selected DAT"));
            }
            Ok(pid)
        };
        let take = resolve("InvTakeAllDesc", 14, &[0x20ef, 0x1b58])?;
        let transmute = resolve("InvTransmuteAllDesc", 15, &[0x234b, 0x1b59])?;
        match (take, transmute) {
            (0x20ef, 0x234b) => Ok(Self::Legions),
            (0x1b58, 0x1b59) => Ok(Self::Icefire),
            _ => Err("Unrecognized inventory script profile".into()),
        }
    }
    pub(crate) fn stop_target(self, target: u64) -> ClientEvent {
        let function = if self == Self::Icefire { 0x82040020 } else { 0x82040025 };
        ClientEvent::Interp { function, arguments: pack_values(&[PackValue::LongInt(target)]), encrypted: false }
    }

    // (outgoing message, completion message, descriptor package). The wrapper
    // selector in WM_Inventory is distinct from its embedded message number.
    fn bulk(self, transmute: bool) -> (u32, u32, u32) {
        match (self, transmute) {
            (Self::Legions, false) => (0x820e0068, 0x820e006a, 0x20ef),
            (Self::Legions, true) => (0x820e006c, 0x820e006d, 0x234b),
            (Self::Icefire, false) => (0x820e0068, 0x820e006c, 0x1b58),
            (Self::Icefire, true) => (0x820e0065, 0x820e006a, 0x1b59),
        }
    }

    pub(crate) fn request(self,container:u64,player:u64,transmute:bool)->ClientEvent {
        let (function, _, pid) = self.bulk(transmute);
        let (mut r, ids) = if transmute {
            (InvTransmuteAllDesc::new(container, player).to_reference(), [8,13])
        } else {
            (InvTakeAllDesc::new(container, player).to_reference(), [6,12])
        };
        if let PackedEntry::Heap{object,..}=&mut r.entries[0] {
            object.pkg_id=pid;
            for at in ids {object.tags[at]=0x84;}
        }
        ClientEvent::Interp{function,arguments:pack_values(&[PackValue::Reference(r)]),encrypted:false}
    }

    pub(crate) fn decode(self, function:u32, arguments:&[u8]) -> Option<Value> {
        let transmute = [false, true].into_iter().find(|&op| self.bulk(op).1 == function)?;
        let package = self.bulk(transmute).2;
        Some(result(transmute, package, arguments).unwrap_or_else(|reason| {
            // Only log the inventory reply. Keep the player-facing notice brief.
            use std::fmt::Write;
            let mut prefix = String::new();
            for byte in arguments.iter().take(192) {
                write!(prefix, "{byte:02x}").unwrap();
            }
            let action = if transmute { "Transmute All" } else { "Take All" };
            json!({"event":"error","message":format!("Could not confirm the {action} result."),
                "bulk_diagnostic":format!("{self:?} {action} function={function:08x} expected_package={package:04x} bytes={} reason={reason} prefix={prefix}", arguments.len())})
        }))
    }
}
fn result(transmute: bool, package: u32, arguments: &[u8]) -> Result<Value, String> {
    let values = unpack_values(arguments).map_err(|e| format!("packed arguments: {e:?}"))?;
    let [PackValue::Reference(r)] = values.as_slice() else { return Err("expected one reference".into()) };
    let Some(PackedEntry::Heap { object, .. }) = r.entries.first() else { return Err("missing descriptor".into()) };
    let (size, source, owner, status, taken, remaining) = if transmute {
        (15, 8, 13, 7, 2, 10)
    } else {
        (14, 6, 12, 5, 11, 8)
    };
    if object.pkg_id != package || object.native.is_some() || object.slots.len() != size || object.tags.len() != size {
        return Err(format!("descriptor package={:04x} slots={}", object.pkg_id, object.slots.len()));
    }
    // HandleRLoad_Long reads both words at the member offset. HandleRStore_Long
    // writes only the low word's tag. The high tag is not a wire sentinel.
    let iid = |slot: usize| {
        (u64::from(object.slots[slot]) | (u64::from(object.slots[slot + 1]) << 32)).to_string()
    };
    let list = |slot: usize| -> Result<Vec<String>, String> {
        let handle = object.slots[slot];
        if handle == u32::MAX { return Ok(vec![]); }
        // ReferenceTable relocates references by the type in the low nibble.
        if object.tags[slot] & 0x0f != 1 {
            return Err(format!("list slot {slot} has tag {:02x}", object.tags[slot]));
        }
        let entry = r.ids.iter().position(|id| *id == handle).and_then(|index| r.entries.get(index));
        if let Some(PackedEntry::Heap { object, .. }) = entry {
            if let Some(NativeObject::List(list)) = &object.native {
                if list.native_type == ntype::L_LIST {
                    return Ok(list.items.iter().map(u64::to_string).collect());
                }
            }
        }
        Err(format!("list slot {slot} has no IID list at handle {handle}"))
    };
    let mut event = json!({"event":"inventory_bulk","id":iid(source),"owner":iid(owner),
        "detail":object.slots[0],"status":object.slots[status],"transmute":transmute,
        "items":list(taken)?,"remaining":list(remaining)?});
    if transmute { event["gold"] = json!(object.slots[4]); }
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn partial_bulk_success_preserves_successful_and_rejected_unsigned_ids() {
        let mut r=InvTakeAllDesc::new(7,9).to_reference();
        let PackedEntry::Heap{object,..}=&mut r.entries[0] else{panic!()};
        object.pkg_id=0x1b58;object.slots[11]=2;object.slots[8]=3;object.slots[5]=54;
        for (id,item) in [(2,0x8000000000000123),(3,0x8000000000000456)] {
            r.ids.push(id);
            r.entries.push(PackedEntry::Heap{flags:entry_flags::LOADED|entry_flags::RECURSE|entry_flags::KIND_HEAP,
                object:HeapObject{pkg_state_id:0,pkg_id:u32::MAX,native:Some(NativeObject::List(ScriptList{
                    native_type:ntype::L_LIST,items:vec![item]})),slots:vec![],tags:vec![]}});
        }
        let e=Profile::Icefire.decode(0x820e006c,&pack_values(&[PackValue::Reference(r)])).unwrap();
        assert_eq!(e["status"],54);assert_eq!(e["items"],json!(["9223372036854776099"]));
        assert_eq!(e["remaining"],json!(["9223372036854776918"]));
    }
    #[test]
    fn transmute_preserves_quest_loot_with_native_long_members() {
        let corpse = 0x8000_0000_0000_0010;
        let player = 0x2000_0000_0000_0020;
        let glyph = 0x8000_0000_0000_0030;
        let sale = 0x8000_0000_0000_0040;
        for profile in [Profile::Icefire, Profile::Legions] {
            let (_, function, package) = profile.bulk(true);
            for mixed in [false, true] {
                let mut graph = InvTransmuteAllDesc::new(corpse, player).to_reference();
                let PackedEntry::Heap { object, .. } = &mut graph.entries[0] else { panic!() };
                object.pkg_id = package;
                object.slots[0] = 1105;
                object.slots[7] = if mixed { 0 } else { 1105 };
                object.slots[4] = if mixed { 10 } else { 0 };
                // A native long read uses the member offset even if the upper
                // word has a copied type tag or a zero-initialized tag.
                object.tags[9] = 0x84;
                object.tags[14] = 0;
                object.slots[10] = 41;
                if mixed { object.slots[2] = 93; }
                let mut add_list = |handle, item| {
                    graph.ids.push(handle);
                    graph.entries.extend(PackedReference::native(NativeObject::List(ScriptList {
                        native_type: ntype::L_LIST, items: vec![item],
                    })).entries);
                };
                add_list(41, glyph);
                if mixed { add_list(93, sale); }
                let decode = |graph| profile.decode(function, &pack_values(&[PackValue::Reference(graph)])).unwrap();
                let event = decode(graph.clone());
                assert_eq!(event["event"], "inventory_bulk");
                assert_eq!(event["id"], corpse.to_string());
                assert_eq!(event["owner"], player.to_string());
                assert_eq!(event["remaining"], json!([glyph.to_string()]));
                assert_eq!(event["items"], if mixed { json!([sale.to_string()]) } else { json!([]) });
                assert_eq!(event["gold"], if mixed { 10 } else { 0 });
                assert_eq!(event["status"], if mixed { 0 } else { 1105 });
                assert_eq!(event["detail"], 1105);

                // A dangling glyph list must never become a successful sale.
                graph.ids[1] = 57;
                let invalid = decode(graph);
                assert_eq!(invalid["event"], "error");
                assert!(invalid["bulk_diagnostic"].as_str().unwrap().contains("list slot 10"));
                assert!(invalid.get("items").is_none());
            }
        }
    }
    #[test]
    fn bulk_requests_and_replies_follow_the_selected_profile() {
        assert!(Profile::Icefire.decode(0x820e006d, &[]).is_none());
        assert!(Profile::Legions.decode(0x820e006c, &[]).is_none());
        for (p,requests,replies) in [
            (Profile::Legions,[0x820e0068,0x820e006c], [0x820e006a,0x820e006d]),
            (Profile::Icefire,[0x820e0068,0x820e0065], [0x820e006c,0x820e006a]),
        ] {
            for (i,transmute) in [false,true].into_iter().enumerate() {
                let ClientEvent::Interp{function:request,arguments,..}=p.request(0x8000000000000123,0x2000000000000456,transmute) else{panic!()};
                assert_eq!(request, requests[i]);
                let function=replies[i];
                let e=p.decode(function,&arguments).unwrap();
                assert_eq!(e["transmute"],transmute);
                assert_eq!(e["event"],"inventory_bulk");assert_eq!(e["id"],"9223372036854776099");
                assert_eq!(e["owner"],"2305843009213695062");assert_eq!(e["status"],0);
                let mut values=unpack_values(&arguments).unwrap();
                let PackValue::Reference(r)=&mut values[0] else{panic!()};
                let PackedEntry::Heap{object,..}=&mut r.entries[0] else{panic!()};
                object.pkg_id=if p==Profile::Icefire {0x20ef} else {0x1b58};
                assert_eq!(p.decode(function,&pack_values(&values)).unwrap()["event"],"error");
                assert_eq!(p.decode(function,&arguments[..30]).unwrap()["event"],"error");
            }
        }
    }
}
