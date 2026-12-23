//! Native single-item acquisition/removal messages for authored gameplay grants.
//!
//! Acquisition profile: retained picking.up.item.elog, private 820e005e,
//! interpreted package 1f8 with 51 fields. Removal profile: selling.items.in.
//! inventory.elog and crafting.item.2.elog, private 820e0058 with a tagged IID.
//! Native 7148 WLib resolves these to handlers 1aa400e5 and 1aa60002; heap wire
//! layout follows HeapObject::Pack 006dbb00. Capture build identity is unknown.
//! This does not implement ground-item authority, corpse UI or original loot.

use crate::{
    dat::Dat,
    inventory::{BAG_SLOTS, Item, Location},
    inventory_request::Metadata,
    world::WorldError,
};
use std::io;

pub const ACQUIRE: u32 = 0x820e005e;
pub const REMOVE: u32 = 0x820e0058;
pub const POTION_DEFINITION: u32 = 0x47001745;
pub const POTION_VISUAL: u32 = 0x1f000e3f;
pub const POTION_PHYSICAL: u32 = 0x47001773;
pub const POTION_ICON: u32 = 0x20000268;
/// Authored development balance, not inferred from the item's existence.
pub const POTION_HEALTH: u32 = 25;
pub const POTION_COOLDOWN_MS: u64 = 5000;

/// A character below the minimum for Hero Initiation cannot activate a mature
/// Tyrant egg. The adjacent Unusual and Cleansed eggs are quest hand-ins.
pub fn starter_egg_rejection(item: &Item, level: u16) -> Option<ac2_net::protocol::ScriptMessage> {
    if level < 45 && matches!(item.location, Location::Bag(_))
        && matches!(item.definition, 0x470020d6..=0x470020d8)
    {
        Some(ac2_net::protocol::ScriptMessage::UsageError { error: 10049, target: 0, item: item.id })
    } else {
        None
    }
}

const ACQUIRE_TAGS: [u8; 51] = [
    2, 2, 0x84, 0xcd, 2, 2, 4, 2, 0x84, 0xcd, 2, 2, 2, 2, 2, 2, 0x84, 0xcd, 0x82, 0xcd, 2, 2, 4, 2,
    2, 2, 4, 2, 0x84, 0xcd, 1, 2, 0x84, 0xcd, 2, 2, 0x84, 0xcd, 4, 2, 2, 2, 2, 2, 0x82, 0xcd, 2, 2,
    2, 2, 2,
];

pub fn potion(id: u64, slot: u16) -> Item {
    Item {roll: None,
        id,
        definition: POTION_DEFINITION,
        visual: POTION_VISUAL,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: 0,
        location: Location::Bag(slot),
    }
}

/// Validate server-owned definition/icon/physical metadata before enabling the
/// authored potion profile. No item-use request supplies any of these assets.
pub fn validate_potion(portal: &mut Dat) -> io::Result<Metadata> {
    let invalid =
        || io::Error::other("development potion is incompatible with supplied DAT assets");
    portal.read(POTION_DEFINITION)?;
    portal.read(POTION_VISUAL)?;
    // The generic qualities reader deliberately rejects this record's string
    // quality tail. Accept only the complete known descriptor, rather than
    // relaxing that reader or scanning for plausible asset IDs.
    let descriptor = portal.read(0x81001745)?;
    let fingerprint = descriptor.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    if descriptor.len() != 288 || fingerprint != 0xeffeb5ec9e8b026a {
        return Err(invalid());
    }
    portal.read(POTION_ICON)?;
    let metadata = Metadata {
        implement: None,
        icon: POTION_ICON,
        physical: POTION_PHYSICAL,
        equipment: None,
    };
    let physical = portal.read(POTION_PHYSICAL)?;
    let expected: Vec<u8> = [0x0bu32, POTION_PHYSICAL, 0x40000001, POTION_VISUAL]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    if physical.as_slice() != expected.as_slice() {
        return Err(invalid());
    }
    Ok(metadata)
}

/// Announce one newly owned item in an authoritative final bag slot. The server
/// creates the contained object first, then queues this message. Native source
/// owner fields remain null: this profile does not claim a prior owned item.
pub fn acquired(owner: u64, item: &Item, metadata: Metadata) -> Result<Vec<u8>, WorldError> {
    acquired_from(owner,item,metadata,None)
}

#[derive(Clone,Copy)]
pub struct CorpseSource {
    pub container:u64, pub item:u64, pub slot:u32,
}
pub fn acquired_from(owner:u64,item:&Item,metadata:Metadata,source:Option<CorpseSource>) -> Result<Vec<u8>,WorldError> {
    pickup_receipt(owner, item, metadata, source, Pickup::Single)
}

#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum BulkMove { Take, Absorbed, Full, Transmute }

pub(crate) fn bulk_move(owner: u64, item: &Item, metadata: Metadata, source: CorpseSource, action: BulkMove) -> Result<Vec<u8>,WorldError> {
    pickup_receipt(owner, item, metadata, Some(source), Pickup::Bulk(action))
}

pub(crate) enum Pickup { Single, Absorbed, Full, Bulk(BulkMove) }

pub(crate) fn pickup_receipt(owner:u64,item:&Item,metadata:Metadata,source:Option<CorpseSource>,action:Pickup) -> Result<Vec<u8>,WorldError> {
    let Location::Bag(slot) = item.location else {
        return Err(WorldError::InvalidValue);
    };
    if [0, u64::MAX].contains(&owner)
        || [0, u64::MAX].contains(&item.id)
        || owner == item.id
        || item.quantity == 0 || item.quantity > item.stack_limit
        || (item.equipment_mask != 0 && (item.quantity != 1 || item.stack_limit != 1))
        || slot >= BAG_SLOTS
        || item.definition >> 24 != 0x47
        || item.visual >> 24 != 0x1f
        // Package 1f8 field 6 is the optional AppearanceFile DID, not the
        // descriptor's texture icon. Tallow's pinned profile has no appearance
        // animation; preserve its null DID rather than inventing an animation.
        // The nested inventory/picking.up.item.elog retains this exact full
        // acquisition shape with field 6 zero and DID tag 4 (item 470017f3).
        || (metadata.icon != 0 && metadata.icon >> 24 != 0x20
            && !(matches!(item.definition,crate::shelter::GLYPH|crate::sundering::GLYPH) && item.visual == 0x1f0001cf && metadata.physical == 0x4700026a && metadata.icon == 0)
            && !(item.definition == crate::crafting::CATALYST
                && item.visual == 0x1f000234
                && metadata.physical == 0x47000260
                && metadata.icon == 0))
        || metadata.physical >> 24 != 0x47
    {
        return Err(WorldError::InvalidValue);
    }
    let mut fields = [0u32; 51];
    for index in [2, 8, 32] {
        fields[index] = owner as u32;
        fields[index + 1] = (owner >> 32) as u32;
    }
    for index in [28, 44] {
        fields[index] = item.id as u32;
        fields[index + 1] = (item.id >> 32) as u32;
    }
    for index in [10, 23, 26, 35, 41, 47, 49] {
        fields[index] = 1;
    }
    fields[6] = metadata.icon;
    fields[12] = 0x0c;
    fields[22] = item.definition;
    fields[24] = u32::from(slot);
    fields[30] = u32::MAX;
    fields[38] = metadata.physical;
    fields[50] = u32::from(slot);
    if item.quantity > 1 {
        // Captured stacked Tallow pickups retain both moved and final counts.
        fields[26] = u32::from(item.quantity);
        fields[48] = u32::from(item.quantity);
    }
    let mut tags = ACQUIRE_TAGS;
    if let Some(source)=source {
        fields[12]=20;
        for index in [16,36] {
            fields[index]=source.container as u32;
            fields[index+1]=(source.container>>32) as u32;
        }
        // AC2E allocates a durable bag IID at claim time. Preserve the former
        // corpse IID as itemID and report the owned IID in splitItemID.
        fields[44]=source.item as u32;
        fields[45]=(source.item>>32) as u32;
        fields[1]=source.slot;tags[1]=4;
        if source.item!=item.id {fields[39]=source.slot;}
    }
    // The bulk path below uses signed slots even at destinations 66 and 78.
    if slot != 0 {
        tags[24] = 4;
        tags[50] = 4;
    }
    if fields[48] != 0 {
        tags[48] = 4;
    }
    if matches!(action, Pickup::Absorbed | Pickup::Bulk(BulkMove::Absorbed)) {
        // Icefire #184850: Use absorbed the source. The destination IID
        // is named by the following quantity update, not by the receipt.
        fields[0] = 1;
        fields[28] = 0;
        fields[29] = 0;
        fields[41] = 0;
        fields[48] = item.quantity;
        fields[50] = u32::MAX;
        tags[28] = 0x82;
        tags[48] = 4;
        tags[50] = 2;
    } else if matches!(action, Pickup::Full) {
        fields[0] = 1;
        // Single Use failures in 589419aa #3814 and #26284 carry the
        // one-past-the-end backpack slot and keep the single-move flag (41).
        for index in [11, 24, 50] {
            fields[index] = u32::from(BAG_SLOTS);
            tags[index] = 2;
        }
        fields[25] = item.quantity;
        fields[40] = 1085;
        if item.stack_limit > 1 {
            tags[25] = 4;
            fields[48] = item.quantity;
            tags[48] = 4;
        }
    }
    if let (Pickup::Bulk(action), Some(source)) = (action, source) {
        // Bulk type 20 uses different flags and typed slot fields than single Use.
        let full = action == BulkMove::Full;
        let money = action == BulkMove::Transmute;
        let to = if full {u32::from(BAG_SLOTS)} else if money {0} else {u32::from(slot)};
        fields[0] = u32::from(full);
        fields[13] = 1;
        fields[14] = u32::from(money);
        fields[25] = if full {item.quantity} else {0};
        fields[31] = 1;
        fields[39] = source.slot;
        fields[40] = if full {1085} else {0};
        fields[41] = 0;
        fields[42] = 1;
        fields[43] = u32::from(money);
        fields[46] = 1;
        for i in [11,24,50] {fields[i]=to; tags[i]=2;}
        tags[39]=4;
        tags[44]=0x84;
        if action == BulkMove::Absorbed {
            fields[0]=1;
            fields[50]=u32::MAX;
        }
        if item.stack_limit>1 {
            fields[48]=item.quantity;
            if action != BulkMove::Absorbed { tags[25]=4; }
            tags[48]=4;
        }
    }
    move_receipt(fields, tags)
}

/// Inventory::MoveItemDone from the Overseer (#41992, #42114, #42116).
/// Type 36 moves one object. Its stack count lives on CreateObject, even
/// for the 20 Iron. Report AC2E's allocated slot for the dense backpack.
pub(crate) fn npc_grant(owner: u64, npc: u64, item: &Item) -> Result<Vec<u8>, WorldError> {
    let Location::Bag(slot) = item.location else { return Err(WorldError::InvalidValue) };
    if slot >= BAG_SLOTS || [owner,npc,item.id].iter().any(|&id| id == 0 || id == u64::MAX)
        || owner == npc || owner == item.id || npc == item.id {
        return Err(WorldError::InvalidValue);
    }
    let mut fields = [0u32; 51];
    let mut tags = [2u8; 51];
    for i in [0,10,23,26,27,35,43,46,47,49] { fields[i] = 1; }
    for i in [1,30,39,50] { fields[i] = u32::MAX; }
    fields[12] = 36;
    fields[24] = u32::from(slot);
    for (i, id) in [(2,owner), (8,owner), (16,npc), (28,item.id), (44,item.id)] {
        fields[i] = id as u32;
        fields[i+1] = (id >> 32) as u32;
        tags[i] = 0x84;
        tags[i+1] = 0xcd;
    }
    for i in [18,32,36] { tags[i] = 0x82; tags[i+1] = 0xcd; }
    tags[30] = 1;
    move_receipt(fields, tags)
}

fn move_receipt(fields: [u32; 51], tags: [u8; 51]) -> Result<Vec<u8>, WorldError> {
    let mut args = Vec::with_capacity(284);
    for value in [5u32, 1, 1, 0x44000100, 0, 0x01f80000, 51] {
        args.extend(value.to_le_bytes());
    }
    for value in fields {
        args.extend(value.to_le_bytes());
    }
    args.extend(tags);
    args.push(0); // aligned interpreted field tags
    crate::script::private_call(ACQUIRE, &args)
}

/// Remove an item from the native inventory UI, without inventing a world drop.
/// Captured sales/crafting send this before the contained object's DestroyObject.
/// The server must remove durable ownership before queuing either message.
pub fn removed(item: u64) -> Result<Vec<u8>, WorldError> {
    if [0, u64::MAX].contains(&item) {
        return Err(WorldError::InvalidValue);
    }
    crate::script::private_call(REMOVE, &crate::script::identity(item))
}

#[cfg(test)]
mod use_tests {
    use super::*;
    use ac2_net::protocol::ScriptMessage;

    #[test]
    fn starter_gets_hero_use_error_only_for_mature_backpack_eggs() {
        let mut egg = potion(crate::inventory::ITEM_NAMESPACE + 1, 4);
        for definition in 0x470020d6..=0x470020da {
            egg.definition = definition;
            for level in [1, 44] {
                match starter_egg_rejection(&egg, level) {
                    Some(ScriptMessage::UsageError { error: 10049, target: 0, item }) => {
                        assert!(definition <= 0x470020d8);
                        assert_eq!(item, egg.id);
                    }
                    None => assert!(definition > 0x470020d8),
                    unexpected => panic!("Unexpected egg use reply: {unexpected:?}"),
                }
            }
            assert!(starter_egg_rejection(&egg, 45).is_none());
        }
        egg.definition = 0x470020d6;
        egg.location = Location::Equipped(1);
        assert!(starter_egg_rejection(&egg, 1).is_none());
    }
}

#[cfg(test)]
mod bulk_tests {
    use super::*;

    #[test]
    fn single_full_backpack_matches_legions_capacity_receipt() {
        use ac2_net::protocol::{PackValue, PackedEntry, unpack_values};

        fn root(wire: &[u8]) -> (Vec<u32>, Vec<u8>) {
            let [PackValue::Reference(r)] = &unpack_values(&wire[12..]).unwrap()[..] else { panic!("move descriptor") };
            let PackedEntry::Heap { object, .. } = &r.entries[0] else { panic!("descriptor root") };
            (object.slots.clone(), object.tags.clone())
        }
        let (mut expected, tags) = root(include_bytes!("../tests/fixtures/legions-single-pickup-full.bin"));
        let iid = |i: usize| u64::from(expected[i]) | u64::from(expected[i + 1]) << 32;
        let mut item = potion(iid(44), 0);
        item.definition = expected[22];
        item.stack_limit = 1;
        let source = CorpseSource { container: iid(16), item: item.id, slot: expected[1] };
        let metadata = Metadata { icon: expected[6], physical: expected[38], implement: None, equipment: None };
        let wire = pickup_receipt(iid(2), &item, metadata, Some(source), Pickup::Full).unwrap();
        // The captured item's optional appearance object has a VM-local handle.
        expected[30] = u32::MAX;
        assert_eq!(root(&wire), (expected, tags));
    }

    #[test]
    fn container_pickup_merges_match_icefire_receipts() {
        let capture = include_bytes!("../tests/fixtures/container-pickup-merges.bin");
        for (index, wire) in capture.chunks_exact(296).enumerate() {
            let word = |n:usize| u32::from_le_bytes(wire[40+4*n..44+4*n].try_into().unwrap());
            let iid = |n| u64::from(word(n)) | (u64::from(word(n+1)) << 32);
            let item = Item { id:iid(44), definition:word(22), visual:0x1f000001, quantity:word(26),
                stack_limit:100, equipment_mask:0, location:Location::Bag(0), roll:None };
            let source = CorpseSource {container:iid(16),item:item.id,slot:word(1)};
            let info = Metadata {implement:None,icon:word(6),physical:word(38),equipment:None};
            let action = if index==0 {Pickup::Absorbed} else {Pickup::Bulk(BulkMove::Absorbed)};
            let mut actual = pickup_receipt(iid(2),&item,info,Some(source),action).unwrap();
            actual[20..24].copy_from_slice(&wire[20..24]);
            assert_eq!(actual,wire);
        }
        assert_eq!(capture.len(),2*296);
    }

    // First three receipts are ordinals 2780, 2799 and 2823 of 589419aa…98b4.
    // The fourth is ordinal 52 of d0a37a25…da27. Icefire uses the same
    // move layouts in 113a731d…91e3 #1281 and 323db4f9…a2b2 #15972.
    #[test]
    fn type_20_bulk_moves_match_recorded_receipts() {
        let packets=include_str!("../tests/fixtures/bulk-item-moves.hex");
        let actions=[BulkMove::Take, BulkMove::Full, BulkMove::Full, BulkMove::Transmute, BulkMove::Transmute, BulkMove::Take];
        assert_eq!(packets.lines().count(), actions.len());
        for (line, action) in packets.lines().zip(actions) {
            let wire:Vec<_>=(0..line.len()).step_by(2).map(|i|u8::from_str_radix(&line[i..i+2],16).unwrap()).collect();
            let field=|i:usize|u32::from_le_bytes(wire[40+4*i..44+4*i].try_into().unwrap());
            let iid=|i|u64::from(field(i)) | (u64::from(field(i+1))<<32);
            let item=Item {id:iid(28), definition:field(22), visual:0x1f000001, equipment_mask:0, quantity:field(26),
                stack_limit:if field(48)>0 {100} else {1},
                location:Location::Bag(if action==BulkMove::Take {field(24) as u16} else {0}), roll:None};
            let source=CorpseSource{container:iid(16),item:iid(44),slot:field(39)};
            let metadata=Metadata{implement:None,icon:field(6),physical:field(38),equipment:None};
            let mut actual=bulk_move(iid(2),&item,metadata,source,action).unwrap();
            actual[20..24].copy_from_slice(&wire[20..24]); // VM-local root handle
            assert_eq!(actual,wire);
        }
    }
}
