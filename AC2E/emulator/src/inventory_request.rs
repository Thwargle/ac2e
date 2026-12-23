//! Bounded inventory sorting request profile from retained packet captures.
//! Parses data only; does not instantiate interpreted objects or execute scripts.
use crate::{
    inventory::{BAG_SLOTS, Command},
    world::WorldError,
};

pub const MOVE: u32 = 0x820e0049;
pub const DROP: u32 = 0x820e0036;
pub const MESSAGE_BYTES: usize = 296;
const REORDER_REPLY_TAGS: [u8; 51] = [
    2, 2, 0x84, 0xcd, 2, 2, 4, 2, 0x84, 0xcd, 2, 4, 2, 2, 2, 2, 0x84, 0xcd, 0x82, 0xcd, 2, 2, 4, 2,
    4, 2, 4, 2, 0x84, 0xcd, 1, 2, 0x84, 0xcd, 2, 2, 0x84, 0xcd, 4, 4, 2, 2, 2, 2, 0x84, 0xcd, 2, 2,
    2, 2, 4,
];

// Ground drops, container deposits and gifts share the native InvMoveDesc.
fn world_move(bytes:&[u8], direction:u32) -> Result<(MoveRequest,u64,Option<u32>),WorldError> {
    use ac2_net::protocol::{unpack_values, PackValue, PackedEntry, InvMoveDesc};
    let bad = WorldError::InvalidValue;
    if bytes.len() != MESSAGE_BYTES-12 {return Err(bad);}
    // Reject arbitrary native heap graphs before asking the generic reader to unpack.
    let word=|i:usize| u32::from_le_bytes(bytes[i*4..i*4+4].try_into().unwrap());
    if word(0)!=5 || word(1)!=1 || word(2)==u32::MAX || word(3)!=0x44000100 || word(4)!=0
        || word(5)!=0x01f80000 || word(6)!=51 || bytes[283]!=0 {return Err(bad);}
    let values=unpack_values(bytes).map_err(|_|WorldError::InvalidValue)?;
    let [PackValue::Reference(reference)]=values.as_slice() else {return Err(bad)};
    let [PackedEntry::Heap{object,..}]=reference.entries.as_slice() else {return Err(bad)};
    let d=InvMoveDesc::from_reference(reference).map_err(|_|WorldError::InvalidValue)?;
    let (owner, recipient, item)=(d.from(),d.target(),d.item());
    let slot=u16::try_from(d.from_slot()).map_err(|_|WorldError::InvalidValue)?;
    let quantity=d.quantity();
    if quantity<=0 || [0,u64::MAX].contains(&owner)
        || [0,u64::MAX,owner].contains(&item) || (direction == 33 && recipient != 0)
        || (direction != 33 && [0,u64::MAX,item,owner].contains(&recipient)) {
        return Err(bad);
    }
    // Check the repeated identities and ordinals, the class and all optional
    // fields against the native constructor. The heap ID is VM-local.
    let destination = if matches!(direction, 20 | 34) { u16::try_from(d.target_slot()).map_err(|_|WorldError::InvalidValue)? } else { 0 };
    let mut expected=InvMoveDesc::new(item,owner,i32::from(slot),recipient,i32::from(destination),quantity).to_reference();
    let PackedEntry::Heap{object: shape,..}=&mut expected.entries[0] else {unreachable!()};
    shape.slots[12]=direction;
    for i in [2,8,16,28,32,36,44] {shape.tags[i]=0x84;}
    for i in [1,11,24,25,26,39,50] {shape.tags[i]=4;}
    let recipient_type=(direction != 33 && object.tags.get(15)==Some(&4)).then(||object.slots[15]);
    if let Some(kind)=recipient_type {shape.slots[15]=kind;shape.tags[15]=4;}
    if direction == 34 && !matches!(recipient_type,Some(0x103 | 0x20103)) {return Err(bad);}
    if shape!=object {return Err(bad);}
    Ok((MoveRequest { owner, item, source:slot, destination, quantity }, recipient, recipient_type))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChestRequest {
    pub moved: MoveRequest,
    pub target: u64,
    pub direction: u32,
    recipient_type: u32,
}
impl ChestRequest {
    pub fn arguments(bytes: &[u8], direction: u32) -> Result<Self,WorldError> {
        let (moved,target,kind) = world_move(bytes,direction)?;
        if direction == 20 && moved.destination > BAG_SLOTS { return Err(WorldError::InvalidValue); }
        Ok(Self { moved, target, direction, recipient_type:kind.ok_or(WorldError::InvalidValue)? })
    }

    pub fn rejected(&self, source:u16, definition:u32, metadata:Metadata, status:u32) -> Result<Vec<u8>,WorldError> {
        self.receipt(source,self.moved.destination,definition,metadata,Some(self.moved.item),false,status)
    }

    pub fn completion(&self, source:u16, destination:u16, definition:u32, metadata:Metadata, moved_id:Option<u64>, source_retained:bool) -> Result<Vec<u8>,WorldError> {
        self.receipt(source,destination,definition,metadata,moved_id,source_retained,0)
    }

    fn receipt(&self, source:u16, destination:u16, definition:u32, metadata:Metadata, moved_id:Option<u64>, source_retained:bool, status:u32) -> Result<Vec<u8>,WorldError> {
        use ac2_net::protocol::{pack_values, InvMoveDesc, PackValue, PackedEntry};
        let m = &self.moved;
        let mut reference = InvMoveDesc::new(m.item,m.owner,i32::from(m.source),self.target,i32::from(m.destination),m.quantity).to_reference();
        let PackedEntry::Heap{object,..} = &mut reference.entries[0] else {unreachable!()};
        for (i,v) in [(0,0),(1,u32::from(source)),(6,metadata.icon),(12,self.direction),(13,0),(15,self.recipient_type),
            (22,definition),(24,u32::from(destination)),(25,0),(38,metadata.physical),(41,1),(50,u32::from(destination))] {
            object.slots[i]=v;
        }
        object.tags=REORDER_REPLY_TAGS.to_vec();
        object.tags[15]=4;
        // InvMoveDesc keeps itemID (44) for the source. splitItemID (28) names
        // the independently moved portion, or is null when it was absorbed.
        object.slots[23] = u32::from(!source_retained);
        let id = moved_id.unwrap_or(0);
        object.slots[28] = id as u32;
        object.slots[29] = (id >> 32) as u32;
        if moved_id.is_none() {
            object.slots[0] = 1;
            object.slots[50] = u32::MAX;
            object.tags[28] = 0x82;
            object.tags[50] = 2;
        }
        if self.direction == 20 && moved_id.is_none() {object.slots[41]=0;}
        if status != 0 {
            object.slots[0]=1;
            object.slots[25]=m.quantity as u32;
            object.tags[25]=4;
            object.slots[40]=status;
            object.slots[41]=0;
        }
        if m.quantity > 1 || source_retained || moved_id.is_none() {
            object.slots[48]=m.quantity as u32;
            object.tags[48]=4;
        }
        crate::script::private_call(0x820e005e,&pack_values(&[PackValue::Reference(reference)]))
    }
}

/// InvMoveDesc recorded when the player drags an owned item onto a creature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GiveRequest {
    pub owner: u64, pub recipient: u64, pub item: u64, pub slot: u16, pub quantity: i32,
    recipient_type: Option<u32>,
}
impl GiveRequest {
    pub fn arguments(bytes: &[u8]) -> Result<Self, WorldError> {
        let (moved,recipient,recipient_type) = world_move(bytes,36)?;
        Ok(Self{owner:moved.owner,recipient,item:moved.item,slot:moved.source,quantity:moved.quantity,recipient_type})
    }

    pub fn completion(&self,definition:u32,metadata:Metadata)->Result<Vec<u8>,WorldError> {
        self.give_receipt(definition,metadata,None)
    }

    /// In 1484598119 #15859 the Miller hands back the very same map.
    /// The sender has no backpack slot. Restore the player's original slot.
    pub(crate) fn returned_map(&self, metadata: Metadata) -> Result<Vec<u8>, WorldError> {
        self.returned_item(crate::windmill::MAP, metadata)
    }

    pub(crate) fn returned_item(&self, definition: u32, metadata: Metadata) -> Result<Vec<u8>, WorldError> {
        use ac2_net::protocol::{pack_values, PackValue, PackedEntry, InvMoveDesc};
        let mut r = InvMoveDesc::new(self.item, self.recipient, -1, self.owner, i32::from(self.slot), 1).to_reference();
        let PackedEntry::Heap { object, .. } = &mut r.entries[0] else { unreachable!() };
        for (i, v) in [(0,0), (5,1), (6,metadata.icon), (12,36), (13,0), (15,0),
                       (22,definition), (25,0), (38,metadata.physical),
                       (39,u32::MAX), (41,1), (46,1)] {
            object.slots[i] = v;
        }
        for i in [2,8,16,28,32,36,44] { object.tags[i] = 0x84; }
        for i in [1,6,22,26,38] { object.tags[i] = 4; }
        for i in [11,15,24,25,39,50] { object.tags[i] = 2; }
        crate::script::private_call(0x820e005e, &pack_values(&[PackValue::Reference(r)]))
    }

    pub fn give_receipt(&self,definition:u32,metadata:Metadata,split:Option<u64>)->Result<Vec<u8>,WorldError> {
        use ac2_net::protocol::{pack_values, PackValue, PackedEntry, InvMoveDesc};
        let mut r=InvMoveDesc::new(self.item,self.owner,i32::from(self.slot),self.recipient,0,self.quantity).to_reference();
        let PackedEntry::Heap{object,..}=&mut r.entries[0] else {unreachable!()};
        for (i,v) in [(0,0),(5,1),(6,metadata.icon),(12,36),(13,0),(15,self.recipient_type.unwrap_or(0)),
            (22,definition),(25,0),(38,metadata.physical),(41,1)] {object.slots[i]=v;}
        for i in [2,8,16,28,32,36,44] {object.tags[i]=0x84;}
        for i in [6,11,15,22,26,38,39,50] {object.tags[i]=4;}
        object.tags[1]=2;object.tags[24]=2;object.tags[25]=2;
        // 2017-01-16 #18557: splitItemID differs from the surviving stack.
        if let Some(id) = split {
            object.slots[23] = 0;
            object.slots[28] = id as u32;
            object.slots[29] = (id >> 32) as u32;
            object.slots[48] = self.quantity as u32;
            object.tags[48] = 4;
        }
        crate::script::private_call(0x820e005e,&pack_values(&[PackValue::Reference(r)]))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DropRequest {pub moved: MoveRequest}
impl DropRequest {
    pub fn arguments(bytes: &[u8]) -> Result<Self, WorldError> {
        let (moved,_,_) = world_move(bytes,33)?;
        Ok(Self {moved})
    }

    /// MoveItemDone for a whole stack moved from an owned slot into the world.
    pub fn completion(&self,definition:u32,metadata:Metadata)->Result<Vec<u8>,WorldError> {
        use ac2_net::protocol::{pack_values, InvMoveDesc, PackValue, PackedEntry};
        let m = &self.moved;
        let mut reference = InvMoveDesc::new(m.item,m.owner,i32::from(m.source),0,0,m.quantity).to_reference();
        let PackedEntry::Heap{object,..} = &mut reference.entries[0] else {unreachable!()};
        object.slots[6] = metadata.icon;
        object.slots[12] = 33;
        object.slots[22] = definition;
        object.slots[38] = metadata.physical;
        object.slots[41] = 1;
        for i in [2,8,16,28,32,36,44] {object.tags[i]=0x84;}
        for i in [6,11,22,24,26,38,39,50] {object.tags[i]=4;}
        if m.quantity > 1 {object.slots[48]=m.quantity as u32;object.tags[48]=4;}
        crate::script::private_call(0x820e005e,&pack_values(&[PackValue::Reference(reference)]))
    }
}

#[cfg(test)]
mod drop_tests {
    use super::*;
    #[test]
    #[ignore = "Set AC2_HUMAN_INTRO_REPLAY to the hash-verified January 2017 fixture"]
    fn recorded_scout_gift_decodes_and_returns_the_captured_receipt() {
        let path=std::env::var_os("AC2_HUMAN_INTRO_REPLAY").unwrap();
        let recording:serde_json::Value=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let call:Vec<u8>=serde_json::from_value(recording["give"].clone()).unwrap();
        let reply:Vec<u8>=serde_json::from_value(recording["gift_result"].clone()).unwrap();
        let crate::script::Request::InventoryGive(gift)=crate::script::decode(DROP,&call[12..]).unwrap() else {panic!()};
        let metadata=Metadata{implement:None,icon:0x20000021,physical:0x47000939,equipment:None};
        let receipt=gift.completion(0x47001af1,metadata).unwrap();
        // The two VMs allocate different heap reference IDs.
        assert_eq!(&receipt[..20],&reply[..20]);
        assert_eq!(&receipt[24..],&reply[24..]);

        let pickup:Vec<u8>=serde_json::from_value(recording["pickup_result"].clone()).unwrap();
        let source=u64::from_le_bytes(pickup[104..112].try_into().unwrap()); // InvMoveDesc.fromID
        let mut item=crate::shelter::item(crate::shelter::TOOL,gift.item,gift.slot).unwrap();
        item.definition=0x47001af1;
        let receipt=crate::item_services::acquired_from(gift.owner,&item,metadata,
            Some(crate::item_services::CorpseSource{container:source,item:item.id,slot:0})).unwrap();
        assert_eq!(&receipt[..20],&pickup[..20]);
        assert_eq!(&receipt[24..],&pickup[24..]);
    }
    #[test]
    fn recorded_chest_stack_deposit_and_container_pickup() {
        // f40f58c69475490b, messages 18/28; 884e5cde27ac5c4c, messages 67/103.
        let wire=include_bytes!("../tests/fixtures/retail_chest_transfer.bin");
        let (deposit,rest)=wire.split_at(296);
        let (done,rest)=rest.split_at(296);
        let (pickup,taken)=rest.split_at(172);
        let compare=|actual:Vec<u8>,captured:&[u8]|{
            assert_eq!(&actual[..20],&captured[..20]);
            assert_eq!(&actual[24..],&captured[24..]); // VM-local reference handle
        };
        let crate::script::Request::ChestMove(request)=crate::script::decode(DROP,&deposit[12..]).unwrap() else {panic!()};
        assert_eq!((request.moved.source,request.moved.destination,request.moved.quantity),(0,7,100_000));
        let metadata=Metadata{implement:None,icon:0,physical:0x47000260,equipment:None};
        compare(request.completion(1,7,0x470027a3,metadata,Some(request.moved.item),false).unwrap(),done);
        for field in [8,15,24,25,44] {
            let mut bad=deposit.to_vec();bad[40+4*field]^=1;
            assert!(crate::script::decode(DROP,&bad[12..]).is_err());
        }
        let crate::script::Request::UseObject(use_item)=crate::script::decode(0x82160016,&pickup[12..]).unwrap() else{panic!()};
        assert_eq!(use_item.target,0);
        let mut item=crate::item_services::potion(use_item.item,0);
        item.definition=0x470033f5;item.quantity=2;item.stack_limit=2;
        let source=crate::item_services::CorpseSource{container:u64::from_le_bytes(taken[104..112].try_into().unwrap()),item:item.id,slot:39};
        let metadata=Metadata{implement:None,icon:0x20000021,physical:0x470033f6,equipment:None};
        compare(crate::item_services::acquired_from(use_item.owner,&item,metadata,Some(source)).unwrap(),taken);
    }

    #[test]
    fn drop_descriptor_checks_all_repeated_fields_and_truncations() {
        let bytes = include_bytes!("../tests/fixtures/retail_ground_drop.bin");
        let request=DropRequest::arguments(&bytes[12..296]).unwrap();
        let receipt=&bytes[296..];
        let metadata=Metadata{implement:None,icon:0x20000268,physical:0x47002587,equipment:None};
        let result=request.completion(0x470024de,metadata).unwrap();
        assert_eq!(&result[..20],&receipt[..20]);
        assert_eq!(&result[24..],&receipt[24..]); // heap handles are local to each VM
        let bytes=&bytes[12..296];
        // The larger capture sweep includes 100,000-unit drops. Validate the
        // wire width independently of the size of an AC2E character's saved stack.
        let mut stack=bytes.to_vec();
        for slot in [25,26] {stack[28+slot*4..32+slot*4].copy_from_slice(&100_000u32.to_le_bytes());}
        assert_eq!(DropRequest::arguments(&stack).unwrap().moved.quantity,100_000);
        for end in 0..bytes.len() {assert!(DropRequest::arguments(&bytes[..end]).is_err());}
        for field in [2,3,8,16,24,25,32,36,39,44,50] {
            let mut bad=bytes.to_vec();bad[28+field*4]^=1;
            assert!(DropRequest::arguments(&bad).is_err(),"accepted inconsistent field {field}");
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRequest {
    pub owner: u64,
    pub item: u64,
    pub source: u16,
    pub destination: u16,
    /// Number of units requested by the native drag.
    pub quantity: i32,
}
impl MoveRequest {
    pub fn arguments(bytes: &[u8]) -> Result<Self, WorldError> {
        if bytes.len() != MESSAGE_BYTES - 12 {
            return Err(WorldError::InvalidValue);
        }
        let mut message = Vec::with_capacity(MESSAGE_BYTES);
        for word in [0x10053u32, MOVE, bytes.len() as u32] {
            message.extend(word.to_le_bytes());
        }
        message.extend(bytes);
        Self::decode(&message)
    }
    /// Input is one reassembled application message, without transport headers.
    pub fn decode(message: &[u8]) -> Result<Self, WorldError> {
        if message.len() != MESSAGE_BYTES {
            return Err(WorldError::InvalidValue);
        }
        let word =
            |offset: usize| u32::from_le_bytes(message[offset..offset + 4].try_into().unwrap());
        if word(0) != 0x10053
            || word(4) != MOVE
            || word(8) != 284
            || word(12) != 5
            || word(16) != 1
            || word(20) == u32::MAX
            || word(24) != 0x44000100
            || word(28) != 0
            || word(32) != 0x01f80000
            || word(36) != 51
            || message[295] != 0
        {
            return Err(WorldError::InvalidValue);
        }
        let fields: [u32; 51] = std::array::from_fn(|i| word(40 + i * 4));
        let mut expected_tags = REORDER_REPLY_TAGS;
        for index in [1,25] {expected_tags[index]=4;}
        for index in [6,22,38] {expected_tags[index]=2;}
        if message[244..295] != expected_tags {
            return Err(WorldError::InvalidValue);
        }
        let owner = u64::from(fields[2]) | (u64::from(fields[3]) << 32);
        let item = u64::from(fields[28]) | (u64::from(fields[29]) << 32);
        if [0, u64::MAX].contains(&owner)
            || [0, u64::MAX].contains(&item)
            || owner == item
            || fields[1] > u32::from(u16::MAX)
            || fields[11] > u32::from(u16::MAX)
            || fields[25] == 0
            || fields[25] > i32::MAX as u32
            || fields[25] != fields[26]
        {
            return Err(WorldError::InvalidValue);
        }
        // Verify repeated identities, positions, discriminants and absent optional
        // metadata. No client-provided definition/icon/appearance becomes authority.
        let mut expected = [0u32; 51];
        for index in [0, 10, 13, 23, 25, 26, 35, 47, 49] {
            expected[index] = 1;
        }
        for index in [2, 8, 16, 32, 36] {
            expected[index] = owner as u32;
            expected[index + 1] = (owner >> 32) as u32;
        }
        for index in [28, 44] {
            expected[index] = item as u32;
            expected[index + 1] = (item >> 32) as u32;
        }
        expected[1] = fields[1];
        expected[39] = fields[1];
        for index in [11, 24, 50] {
            expected[index] = fields[11];
        }
        expected[30] = u32::MAX;
        expected[25] = fields[25];
        expected[26] = fields[26];
        if fields != expected {
            return Err(WorldError::InvalidValue);
        }
        Ok(Self {
            owner,
            item,
            source: fields[1] as u16,
            destination: fields[11] as u16,
            quantity: fields[25] as i32,
        })
    }
    pub fn command(&self, owner: u64) -> Result<Command, WorldError> {
        // The retail descriptor can name a larger pack than this character owns.
        if self.owner != owner || self.source >= BAG_SLOTS || self.destination > BAG_SLOTS {
            return Err(WorldError::InvalidValue);
        }
        Ok(Command::Reorder {
            item: self.item,
            source: self.source,
            destination: self.destination,
        })
    }
    pub fn checked_command(
        &self,
        owner: u64,
        inventory: &crate::inventory::Inventory,
    ) -> Result<Command, WorldError> {
        if !inventory.items().any(|item| {
            item.id == self.item
                && (item.quantity as i32) == self.quantity
                && item.quantity > 0
                && item.location == crate::inventory::Location::Bag(self.source)
        }) {
            return Err(WorldError::InvalidValue);
        }
        self.command(owner)
    }

    /// Same-IID whole-item move acknowledgment, including a complete stack.
    /// Optional per-item graphs and partial-stack movement remain unsupported.
    pub fn acknowledgment(
        &self,
        item: &crate::inventory::Item,
        metadata: Metadata,
    ) -> Result<Vec<u8>, WorldError> {
        if item.id != self.item || (item.quantity as i32) != self.quantity || item.quantity == 0 {
            return Err(WorldError::InvalidValue);
        }
        let crate::inventory::Location::Bag(final_slot) = item.location else {
            return Err(WorldError::InvalidValue);
        };
        let mut fields = [0u32; 51];
        for index in [7, 10, 13, 23, 26, 35, 47] {
            fields[index] = 1;
        }
        for index in [2, 8, 16, 32, 36] {
            fields[index] = self.owner as u32;
            fields[index + 1] = (self.owner >> 32) as u32;
        }
        for index in [28, 44] {
            fields[index] = item.id as u32;
            fields[index + 1] = (item.id >> 32) as u32;
        }
        fields[1] = u32::from(self.source);
        fields[39] = u32::from(self.source);
        fields[11] = u32::from(self.destination);
        fields[24] = u32::from(self.destination);
        fields[50] = u32::from(final_slot);
        fields[6] = metadata.icon;
        fields[22] = item.definition;
        fields[30] = u32::MAX;
        fields[38] = metadata.physical;
        fields[26] = u32::from(item.quantity);
        if item.quantity > 1 {
            fields[48] = u32::from(item.quantity);
        }
        let mut arguments = Vec::with_capacity(MESSAGE_BYTES - 12);
        for word in [5, 1, 1, 0x44000100, 0, 0x01f80000, 51] {
            arguments.extend(u32::to_le_bytes(word));
        }
        for word in fields {
            arguments.extend(word.to_le_bytes());
        }
        let mut tags = REORDER_REPLY_TAGS;
        if item.quantity > 1 { tags[48] = 4; }
        tags[50] = if self.source < self.destination { 2 } else { 4 };
        arguments.extend(tags);
        arguments.push(0);
        crate::script::private_call(0x820e0055, &arguments)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Metadata {
    /// Native IntStats ImplementType (0xfa0); required by skill hand masks.
    pub implement: Option<u32>,
    /// Legacy field name: DID quality 103 / inventory AppearanceFile, not the
    /// UI descriptor's texture icon. Zero denotes an absent appearance profile.
    pub icon: u32,
    pub physical: u32,
    pub equipment: Option<Equipment>,
}
#[derive(Clone, Copy, Debug)]
pub struct Equipment {
    pub valid: u32,
    pub preferred: u32,
    pub primary: u32,
    pub secondary: u32,
}
impl Equipment {
    pub fn hand_slot(self, item: &crate::inventory::Item) -> Option<u16> {
        let slot = match item.location {
            crate::inventory::Location::Equipped(slot) => slot,
            _ => u16::try_from(self.preferred).ok()?,
        };
        self.socket(item, slot).map(|_| slot)
    }

    /// Resolve both explicit drags and restored hand attachments from the
    /// same DAT mask and primary/secondary parenting qualities.
    pub(crate) fn socket(self, item: &crate::inventory::Item, slot: u16) -> Option<u32> {
        if !matches!(slot, 0x40 | 0x80)
            || self.valid & u32::from(slot) == 0
            || item.equipment_mask & slot == 0
            || item.quantity != 1
        {
            return None;
        }
        if slot == 0x80 && self.primary != 2 {
            return crate::starter_gear::extra_socket(item, slot, self.secondary)
                .then_some(self.secondary);
        }
        match self.primary {
            1 | 2 => Some(self.primary),
            3 | 4
                if crate::starter_gear::is_weapon(item.definition)
                    || crate::treasure_weapons::profile(item).is_some()
                    || crate::order_cache::instance(item).is_some_and(|s|s.weapon()) =>
            {
                Some(self.primary)
            }
            _ if crate::starter_gear::extra_socket(item, slot, self.primary) => Some(self.primary),
            _ => None,
        }
    }
}
impl Metadata {
    /// Read only the authoritative qualities prefix needed by bag acknowledgments.
    /// gmWeenieDesc::StreamPack 006037c0, CBaseQualities::UnPack 005192f0.
    /// Only the verified three-string cache descriptor supports substitutions.
    pub fn load(portal: &mut crate::dat::Dat, definition: u32) -> std::io::Result<Self> {
        Self::load_with_ints(portal, definition).map(|(metadata, _)| metadata)
    }
    pub(crate) fn load_with_ints(portal: &mut crate::dat::Dat, definition: u32) -> std::io::Result<(Self, std::collections::BTreeMap<u32, u32>)> {
        let invalid = || {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unsupported item metadata layout",
            )
        };
        if definition >> 24 != 0x47 {
            return Err(invalid());
        }
        let did = 0x81000000 | (definition & 0xffffff);
        let bytes = portal.read(did)?;
        let starter = crate::starter_gear::is_apparel(definition) || crate::starter_gear::is_weapon(definition);
        if starter && !crate::starter_gear::quality_matches(definition, &bytes) {
            return Err(invalid());
        }
        if bytes.len() > 65536 {
            return Err(invalid());
        }
        let mut pos = 0usize;
        let mut word = || -> std::io::Result<u32> {
            let value = bytes.get(pos..pos + 4).ok_or_else(invalid)?;
            pos += 4;
            Ok(u32::from_le_bytes(value.try_into().unwrap()))
        };
        let mask = word()?;
        if mask & 0x21 != 0x21 || mask & !0xfff != 0 || mask & 0x80 != 0 || word()? != did {
            return Err(invalid());
        }
        let desc = word()?;
        if desc & !0x7fffffff != 0 || desc & 0x10 == 0 {
            return Err(invalid());
        }
        for bit in [1, 0x2000000, 2] {
            if desc & bit != 0 {
                word()?;
            }
        }
        for bit in [4, 8] {
            if desc & bit != 0 {
                let table = word()?;
                word()?;
                let count = word()?;
                if table == 0 {
                    return Err(invalid());
                }
                if count != 0 {
                    // Order Cache 47000F1F (470011B4 in the patched archive).
                    // Type 9 carries a nested localized string. These three
                    // substitutions are leaves. Never skip unknown payloads.
                    if !matches!(definition, 0x47000f1f | 0x470011b4) || bit != 4
                        || table != 0x7556141b || count != 3
                    {
                        return Err(invalid());
                    }
                    for key in [0xa14a2800, 0xa13e9d40, 0x9d066c50] {
                        if word()? != key || word()? != 9 {
                            return Err(invalid());
                        }
                        // First two are empty literals, last is a string-table entry.
                        let nested = [word()?, word()?, word()?];
                        if key == 0x9d066c50 {
                            if nested != [0xa8607cec, 0x25000136, 0] {
                                return Err(invalid());
                            }
                        } else if nested != [0, 0, 0x10000] || word()? != 0 {
                            return Err(invalid());
                        }
                    }
                }
            }
        }
        word()?; // Description icon selector; the move reply uses DID quality 103.
        for (bit, words) in [
            (0x20, 2),
            (0x40, 2),
            (0x100, 2),
            (0x200, 2),
            (0x20000000, 2),
            (0x40000000, 2),
            (0x4000000, 2),
            (0x80, 1),
            (0x800, 1),
            (0x1000, 1),
            (0x2000, 1),
            (0x200000, 1),
            (0x400000, 1),
            (0x8000, 1),
            (0x10000, 1),
            (0x20000, 1),
            (0x40000, 1),
            (0x80000, 1),
            (0x100000, 1),
            (0x8000000, 1),
            (0x10000000, 1),
        ] {
            if desc & bit != 0 {
                for _ in 0..words {
                    word()?;
                }
            }
        }
        // Reject currently unassigned description bits rather than offset guessing.
        const DESC_BITS: u32 = 1
            | 0x2000000
            | 2
            | 4
            | 8
            | 0x10
            | 0x20
            | 0x40
            | 0x100
            | 0x200
            | 0x20000000
            | 0x40000000
            | 0x4000000
            | 0x80
            | 0x800
            | 0x1000
            | 0x2000
            | 0x200000
            | 0x400000
            | 0x8000
            | 0x10000
            | 0x20000
            | 0x40000
            | 0x80000
            | 0x100000
            | 0x8000000
            | 0x10000000;
        // Native gmWeenieDesc::StreamPack 006037c0 has no payload for 0x800000, including the
        // ordinary weapon/armor defaults recovered from corpse captures.
        let allowed = DESC_BITS | 0x800000;
        if desc & !allowed != 0 {
            return Err(invalid());
        }
        let mut integers = std::collections::BTreeMap::new();
        for (bit, width) in [(2, 2), (4, 2), (8, 2), (0x10, 3)] {
            if mask & bit != 0 {
                let header = word()?;
                let count = header & 0xffffff;
                if header >> 24 > 22 || count > 512 {
                    return Err(invalid());
                }
                let mut keys = std::collections::BTreeSet::new();
                for _ in 0..count {
                    let key = word()?;
                    let value = word()?;
                    if !keys.insert(key) {
                        return Err(invalid());
                    }
                    if bit == 2 {
                        integers.insert(key, value);
                    }
                    for _ in 2..width {
                        word()?;
                    }
                }
            }
        }
        let header = word()?;
        let count = header & 0xffffff;
        if header >> 24 > 22 || count > 512 {
            return Err(invalid());
        }
        let mut physical = None;
        let mut icon = None;
        let mut keys = std::collections::BTreeSet::new();
        for _ in 0..count {
            let key = word()?;
            let value = word()?;
            if !keys.insert(key) {
                return Err(invalid());
            }
            if key == 1 {
                physical = Some(value);
            }
            if key == 0x103 {
                icon = Some(value);
            }
        }
        let physical = physical.ok_or_else(invalid)?;
        // Materials have a texture icon in their descriptor but no inventory
        // appearance animation. Preserve that absent optional DID as zero.
        let icon = icon.unwrap_or(0);
        if (icon != 0 && icon >> 24 != 0x20) || physical >> 24 != 0x47 {
            return Err(invalid());
        }
        if icon != 0 { portal.read(icon)?; }
        portal.read(physical)?;
        if starter && !crate::starter_gear::physical_matches(definition, &portal.read(physical)?) {
            return Err(invalid());
        }
        let equipment = (|| {
            Some(Equipment {
                valid: *integers.get(&0x113)?,
                preferred: *integers.get(&0x11a)?,
                // Body armor has slots but no hand parenting qualities.
                primary: integers.get(&0x114).copied().unwrap_or(0),
                secondary: integers.get(&0x115).copied().unwrap_or(0),
            })
        })();
        Ok((Self {
            icon,
            physical,
            equipment,
            implement: integers.get(&0xfa0).copied(),
        }, integers))
    }
}
