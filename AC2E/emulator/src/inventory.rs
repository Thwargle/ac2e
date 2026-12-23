//! Bounded single-owner inventory transitions. No packet fields grant item authority.
use std::collections::BTreeMap;

/// Native InvMoveDesc quantities are positive signed 32-bit words.
pub const MAX_STACK: u32 = i32::MAX as u32;
pub const ITEM_NAMESPACE: u64 = 0x8130000000000000;
pub const BAG_SLOTS: u16 = 78; // Both retail HUD DATs use 42 + 12 + 12 + 12.
const PACK_ENDS: [u16; 4] = [42, 54, 66, BAG_SLOTS];
fn pack_bounds(slot: u16) -> Result<std::ops::Range<u16>, InventoryError> {
    let mut start = 0;
    for end in PACK_ENDS {
        if slot < end { return Ok(start..end); }
        start = end;
    }
    Err(InventoryError::StaleLocation)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Location {
    Bag(u16),
    Equipped(u16),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub roll: Option<Roll>,
    pub id: u64,
    pub definition: u32,
    pub visual: u32,
    pub quantity: u32,
    pub stack_limit: u32,
    pub equipment_mask: u16,
    pub location: Location,
}
impl Item {
    pub(crate) fn stacks_with(&self, other: &Item) -> bool {
        self.stack_limit > 1 && self.stack_limit == other.stack_limit
            && self.definition == other.definition && self.visual == other.visual
            && self.equipment_mask == other.equipment_mask && self.roll == other.roll
    }
}
/// Persisted equipment roll. Zero/None retains historical item semantics.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Roll {pub magic:crate::armor_magic::Magic,pub armor:u16,pub tint:u16,pub level:u16,pub damage:u16,pub crafted:bool,pub wear:u16,pub cache:u32}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    items: BTreeMap<u64, Item>,
    high_water: u64,
    // Derived indexes are rebuilt on candidates before Store can publish them.
    // They never enter the journal or provide a second source of ownership.
    bags: [Option<u64>; BAG_SLOTS as usize],
    equipment: [Option<u64>; 11],
}
impl Default for Inventory {
    fn default() -> Self {
        Self {
            items: BTreeMap::new(),
            high_water: 0,
            bags: [None; BAG_SLOTS as usize],
            equipment: [None; 11],
        }
    }
}
#[derive(Clone, Debug)]
pub enum Command {
    /// Replay pre-pack journals with their original global compaction rules.
    LegacyDense(Box<Command>),
    Grant(Item),
    /// Server-only, monotonic per-instance durability; never accepted from a packet.
    ToolWear { item:u64, previous:u16, used:u16 },
    /// Restore missing native equipment metadata on a historical loot grant.
    /// This is a journaled server migration, never a client-selected mask.
    RepairEquipment { item:u64, definition:u32, mask:u16 },
    Move {
        item: u64,
        source: u16,
        destination: u16,
    },
    /// Dense native bag-list insertion. Destination is the pre-removal boundary.
    Reorder {
        item: u64,
        source: u16,
        destination: u16,
    },
    Equip {
        item: u64,
        slot: u16,
    },
    /// Native dense-list removal into an empty equipment slot. Kept distinct
    /// from historical `Equip` journal semantics, which can leave bag holes.
    Wear {
        item: u64,
        slot: u16,
    },
    Unequip {
        item: u64,
    },
    /// Native equipment-window removal into the dense bag list.
    UnequipAt {
        item: u64,
        slot: u16,
        destination: u16,
    },
    Split {
        item: u64,
        new_id: u64,
        quantity: u32,
        destination: u16,
    },
    Consume {
        item: u64,
        quantity: u32,
    },
    /// Remove one unstacked bag item and close its native list gap. Historical
    /// Consume remains unchanged for old journals and operator slot semantics.
    ConsumeDense {
        item: u64,
    },
    /// Remove a complete, explicitly expected stack and close its bag gap.
    /// A distinct journal command preserves historical single-item semantics.
    ConsumeStackDense {
        item: u64,
        quantity: u32,
    },
}
#[derive(Debug)]
pub enum InventoryError {
    InvalidItem,
    NotOwned,
    StaleLocation,
    NoSpace,
    IncompatibleEquipment,
    InvalidStack,
}
impl std::fmt::Display for InventoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for InventoryError {}
impl Inventory {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }
    pub fn high_water(&self) -> u64 {
        self.high_water.max(ITEM_NAMESPACE)
    }
    /// This child of a split is born in a chest, outside the character's bag.
    pub(super) fn reserve_split_id(&mut self, id: u64) -> Result<(), InventoryError> {
        if id <= self.high_water() || id >> 48 != ITEM_NAMESPACE >> 48 {
            return Err(InventoryError::InvalidStack);
        }
        self.high_water = id;
        Ok(())
    }
    pub fn available_slots(&self) -> usize {
        self.bags.iter().filter(|slot| slot.is_none()).count()
    }
    pub fn free_slot(&self) -> Option<u16> {
        self.bags
            .iter()
            .position(Option::is_none)
            .map(|slot| slot as u16)
    }
    pub fn dense_bags(&self) -> bool {
        let mut start = 0;
        for end in PACK_ENDS {
            let pack = &self.bags[start..usize::from(end)];
            let used = pack.iter().flatten().count();
            if pack[..used].iter().any(Option::is_none) { return false; }
            start = usize::from(end);
        }
        true
    }
    /// Receive an existing item whose ownership was validated by the store.
    pub(crate) fn receive_stored(&self, item: &Item) -> Result<Self, InventoryError> {
        if self.items.contains_key(&item.id) { return Err(InventoryError::InvalidItem); }
        let mut item = item.clone();
        item.location = Location::Bag(self.free_slot().ok_or(InventoryError::NoSpace)?);
        let mut next = self.clone();
        next.high_water = next.high_water.max(item.id);
        next.items.insert(item.id, item);
        next.reindex()?;
        Ok(next)
    }
    /// Single Use and Take All move a whole source stack. Skip compatible stacks
    /// with insufficient headroom before falling back to an empty backpack slot.
    pub(crate) fn pickup_slot(&self, item: &Item) -> Option<u16> {
        self.items().filter_map(|i| match i.location {
            Location::Bag(slot) if i.stacks_with(item) && item.quantity <= i.stack_limit - i.quantity => Some(slot),
            _ => None,
        }).min().or_else(|| self.free_slot())
    }
    /// Accept a validated chest portion at a native insertion boundary. Existing
    /// holes remain usable, including for inventories written by older builds.
    pub(crate) fn receive_chest_portion(&self, part: &Item, slot: u16) -> Result<(Self, Item, u32), InventoryError> {
        if self.items.contains_key(&part.id) || slot > BAG_SLOTS {
            return Err(InventoryError::InvalidItem);
        }
        let mut next = self.clone();
        if let Some(target) = self.at(Location::Bag(slot)).map(|id| &self.items[&id]).filter(|i| i.stacks_with(part)) {
            let target = next.items.get_mut(&target.id).unwrap();
            let before = target.quantity;
            target.quantity = before.checked_add(part.quantity).filter(|q| *q <= target.stack_limit)
                .ok_or(InventoryError::InvalidStack)?;
            let item = target.clone();
            return Ok((next, item, before));
        }
        let pack = pack_bounds(slot.min(BAG_SLOTS-1))?;
        let free = pack.clone().find(|&index| self.bags[usize::from(index)].is_none())
            .ok_or(InventoryError::NoSpace)?;
        let slot = slot.min(free);
        for item in next.items.values_mut() {
            if let Location::Bag(index) = &mut item.location {
                if *index >= slot && *index < free { *index += 1; }
            }
        }
        let mut item = part.clone();
        item.location = Location::Bag(slot);
        next.high_water = next.high_water.max(item.id);
        next.items.insert(item.id, item.clone());
        next.reindex()?;
        Ok((next, item, 0))
    }
    fn at(&self, location: Location) -> Option<u64> {
        match location {
            Location::Bag(slot) => self.bags.get(usize::from(slot)).copied().flatten(),
            Location::Equipped(slot) if slot.is_power_of_two() && slot <= 0x400 => {
                self.equipment[slot.trailing_zeros() as usize]
            }
            Location::Equipped(_) => None,
        }
    }
    fn reindex(&mut self) -> Result<(), InventoryError> {
        self.bags.fill(None);
        self.equipment.fill(None);
        for item in self.items.values() {
            let occupied = match item.location {
                Location::Bag(slot) => self.bags.get_mut(usize::from(slot)),
                Location::Equipped(slot) if slot.is_power_of_two() && slot <= 0x400 => {
                    self.equipment.get_mut(slot.trailing_zeros() as usize)
                }
                Location::Equipped(_) => None,
            }
            .ok_or(InventoryError::StaleLocation)?;
            if occupied.replace(item.id).is_some() {
                return Err(InventoryError::StaleLocation);
            }
        }
        Ok(())
    }
    fn owned(&self, id: u64) -> Result<&Item, InventoryError> {
        self.items.get(&id).ok_or(InventoryError::NotOwned)
    }
    /// Candidate state is published by Store only after its event has been flushed.
    pub fn apply(&self, command: &Command) -> Result<Self, InventoryError> {
        if let Command::LegacyDense(old) = command { return self.apply_ordered(old, false); }
        self.apply_ordered(command, true)
    }
    fn apply_ordered(&self, command: &Command, segmented: bool) -> Result<Self, InventoryError> {
        let bounds = |slot| if segmented { pack_bounds(slot) } else { Ok(0..BAG_SLOTS) };
        let mut next = self.clone();
        match command {
            Command::LegacyDense(_) => return Err(InventoryError::InvalidItem),
            Command::ToolWear {item,previous,used} => {
                let old=self.owned(*item)?;
                let durability=crate::professions::tool_durability(old.definition).ok_or(InventoryError::InvalidItem)?;
                let creation=crate::professions::creation_tool(old.definition).is_some();
                if !(matches!(old.location,Location::Bag(_))||creation&&old.location==Location::Equipped(0x40)) || old.quantity!=1 || old.stack_limit!=1
                    || old.roll.map_or(0,|r|r.wear)!=*previous || used<=previous || u32::from(*used)>durability || !creation&&u32::from(*used)==durability {
                    return Err(InventoryError::InvalidItem);
                }
                let next=next.items.get_mut(item).unwrap();
                let r=next.roll.get_or_insert(Roll{level:1,crafted:true,..Default::default()});r.wear=*used;
            }
            Command::RepairEquipment {item,definition,mask} => {
                let old=self.owned(*item)?;
                if old.definition!=*definition || old.equipment_mask!=0
                    || old.quantity!=1 || old.stack_limit!=1
                    || !matches!(old.location,Location::Bag(_))
                    || !mask.is_power_of_two() || *mask>32 {
                    return Err(InventoryError::IncompatibleEquipment);
                }
                next.items.get_mut(item).unwrap().equipment_mask=*mask;
            }
            Command::Grant(item) => {
                // Historical material grants stored the old u16 ceiling. Restore
                // the DAT limit only for those templates and that sentinel.
                let mut item = item.clone();
                if item.stack_limit == u32::from(u16::MAX) {
                    if let Some(native)=crate::professions::stack_limit(item.definition) {
                        item.stack_limit=item.stack_limit.max(native);
                    }
                }
                let item=&item;
                if item.id <= self.high_water()
                    || item.id >> 48 != ITEM_NAMESPACE >> 48
                    || item.definition >> 24 != 0x47
                    || item.visual == 0
                    || item.quantity == 0
                    || item.stack_limit > MAX_STACK
                    || item.quantity > item.stack_limit
                    || item.equipment_mask & !0x7ff != 0
                    || item.roll.is_some_and(|r|!r.magic.valid(item,r)||r.armor>1000||r.damage>1000||r.tint>1000||!(1..=150).contains(&r.level)
                        ||item.quantity!=1||item.stack_limit!=1||if r.cache!=0 {crate::order_cache::instance(item).is_none()}else if r.crafted { !crate::professions::valid_finish(item) }else if item.definition == crate::totem::TOTEM {crate::totem::charge(item).is_none()}else if r.damage>0{!crate::treasure_weapons::valid_finish(item)}else{r.wear!=0||r.armor==0||crate::apparel::recovered_slot(item.definition,item.visual)!=Some(item.equipment_mask)})
                    || !matches!(item.location,Location::Bag(slot) if slot<BAG_SLOTS)
                {
                    return Err(InventoryError::InvalidItem);
                }
                if self.at(item.location).is_some() {
                    return Err(InventoryError::NoSpace);
                }
                next.high_water = item.id;
                next.items.insert(item.id, item.clone());
            }
            Command::Move {
                item,
                source,
                destination,
            } => {
                if *source >= BAG_SLOTS || *destination >= BAG_SLOTS {
                    return Err(InventoryError::StaleLocation);
                }
                let moved = self.owned(*item)?;
                if moved.location != Location::Bag(*source) {
                    return Err(InventoryError::StaleLocation);
                }
                if source == destination {
                    return Ok(next);
                }
                if let Some(other_id) = self.at(Location::Bag(*destination)) {
                    let other = &self.items[&other_id];
                    if (
                        moved.definition,
                        moved.visual,
                        moved.stack_limit,
                        moved.equipment_mask,
                    ) == (
                        other.definition,
                        other.visual,
                        other.stack_limit,
                        other.equipment_mask,
                    ) && moved.stack_limit > 1
                    {
                        let total = moved.quantity.checked_add(other.quantity).ok_or(InventoryError::InvalidStack)?;
                        if total > u32::from(other.stack_limit) {
                            return Err(InventoryError::InvalidStack);
                        }
                        next.items.get_mut(&other_id).unwrap().quantity = total;
                        next.items.remove(item);
                    } else {
                        next.items.get_mut(item).unwrap().location = Location::Bag(*destination);
                        next.items.get_mut(&other_id).unwrap().location = Location::Bag(*source);
                    }
                } else {
                    next.items.get_mut(item).unwrap().location = Location::Bag(*destination);
                }
            }
            Command::Reorder {
                item,
                source,
                destination,
            } => {
                let moved = self.owned(*item)?;
                if moved.location != Location::Bag(*source) {
                    return Err(InventoryError::StaleLocation);
                }
                let src = bounds(*source)?;
                let dst = bounds((*destination).min(BAG_SLOTS-1))?;
                if *destination > BAG_SLOTS { return Err(InventoryError::StaleLocation); }
                let ids = |range: std::ops::Range<u16>| -> Result<Vec<u64>,InventoryError> {
                    let slots = &self.bags[usize::from(range.start)..usize::from(range.end)];
                    let order: Vec<_> = slots.iter().flatten().copied().collect();
                    if slots[..order.len()].iter().any(Option::is_none) { return Err(InventoryError::StaleLocation); }
                    Ok(order)
                };
                let mut source_order = ids(src.clone())?;
                source_order.remove(usize::from(source-src.start));
                let (mut target_order, boundary) = if src.start==dst.start {
                    (source_order, destination-dst.start-u16::from(source<destination))
                } else {
                    for (i,id) in source_order.into_iter().enumerate() {
                        next.items.get_mut(&id).unwrap().location=Location::Bag(src.start+i as u16);
                    }
                    (ids(dst.clone())?, destination-dst.start)
                };
                if target_order.len() >= dst.len() { return Err(InventoryError::NoSpace); }
                if usize::from(boundary)>target_order.len() { return Err(InventoryError::StaleLocation); }
                target_order.insert(usize::from(boundary),*item);
                for (i,id) in target_order.into_iter().enumerate() {
                    next.items.get_mut(&id).unwrap().location=Location::Bag(dst.start+i as u16);
                }
            }
            Command::Wear { item, slot } => {
                let Location::Bag(source)=self.owned(*item)?.location else { return Err(InventoryError::StaleLocation) };
                if !self.dense_bags() || self.at(Location::Equipped(*slot)).is_some() { return Err(InventoryError::StaleLocation); }
                next = self.apply(&Command::Equip { item:*item, slot:*slot })?;
                let pack=bounds(source)?;
                for entry in next.items.values_mut() {
                    if let Location::Bag(index)=&mut entry.location {
                        if *index>source && pack.contains(index) { *index-=1; }
                    }
                }
            }
            Command::Equip { item, slot } => {
                let equipped = self.owned(*item)?;
                if !slot.is_power_of_two()
                    || *slot > 0x400
                    || equipped.equipment_mask & slot == 0
                    || equipped.quantity != 1
                {
                    return Err(InventoryError::IncompatibleEquipment);
                }
                if equipped.location == Location::Equipped(*slot) {
                    return Ok(next);
                }
                let Location::Bag(source) = equipped.location else {
                    return Err(InventoryError::StaleLocation);
                };
                if let Some(previous) = self.at(Location::Equipped(*slot)) {
                    next.items.get_mut(&previous).unwrap().location = Location::Bag(source);
                }
                next.items.get_mut(item).unwrap().location = Location::Equipped(*slot);
            }
            Command::Unequip { item } => {
                if !matches!(self.owned(*item)?.location, Location::Equipped(_)) {
                    return Err(InventoryError::StaleLocation);
                }
                let destination = self.free_slot().ok_or(InventoryError::NoSpace)?;
                next.items.get_mut(item).unwrap().location = Location::Bag(destination);
            }
            Command::UnequipAt {
                item,
                slot,
                destination,
            } => {
                let original = self.owned(*item)?;
                let pack=bounds(*destination)?;
                let used=pack.clone().filter(|&i|self.bags[usize::from(i)].is_some()).count();
                if !self.dense_bags() || original.location!=Location::Equipped(*slot)
                    || usize::from(*destination-pack.start)>used || *destination>=BAG_SLOTS {
                    return Err(InventoryError::StaleLocation);
                }
                if used>=pack.len() {return Err(InventoryError::NoSpace);}
                for entry in next.items.values_mut() {
                    if let Location::Bag(index)=&mut entry.location {
                        if *index>=*destination && pack.contains(index) { *index+=1; }
                    }
                }
                next.items.get_mut(item).unwrap().location = Location::Bag(*destination);
            }
            Command::Split {
                item,
                new_id,
                quantity,
                destination,
            } => {
                let original = self.owned(*item)?;
                if !matches!(original.location, Location::Bag(_))
                    || *quantity == 0
                    || *quantity >= original.quantity
                    || *new_id <= self.high_water()
                    || new_id >> 48 != ITEM_NAMESPACE >> 48
                    || *destination >= BAG_SLOTS
                {
                    return Err(InventoryError::InvalidStack);
                }
                if self.at(Location::Bag(*destination)).is_some() {
                    return Err(InventoryError::NoSpace);
                }
                let mut split = original.clone();
                split.id = *new_id;
                split.quantity = *quantity;
                split.location = Location::Bag(*destination);
                next.items.get_mut(item).unwrap().quantity -= quantity;
                next.items.insert(*new_id, split);
                next.high_water = *new_id;
            }
            Command::ConsumeDense { item } | Command::ConsumeStackDense { item, .. } => {
                let original = self.owned(*item)?;
                let Location::Bag(source) = original.location else {
                    return Err(InventoryError::InvalidItem);
                };
                let expected = match command {
                    Command::ConsumeStackDense { quantity, .. } => *quantity,
                    _ => 1,
                };
                if !self.dense_bags() || expected == 0 || original.quantity != expected {
                    return Err(InventoryError::InvalidStack);
                }
                next.items.remove(item);
                for entry in next.items.values_mut() {
                    if let Location::Bag(slot) = &mut entry.location {
                        if *slot > source && bounds(source)?.contains(slot) {
                            *slot -= 1;
                        }
                    }
                }
            }
            Command::Consume { item, quantity } => {
                let original = self.owned(*item)?;
                if *quantity == 0
                    || *quantity > original.quantity
                    || !matches!(original.location, Location::Bag(_))
                {
                    return Err(InventoryError::InvalidStack);
                }
                if *quantity == original.quantity {
                    next.items.remove(item);
                } else {
                    next.items.get_mut(item).unwrap().quantity -= quantity;
                }
            }
        }
        next.reindex()?;
        Ok(next)
    }
}
impl Command {
    /// Local journal format; independent of the native serialized request graphs.
    pub fn encode(&self) -> String {
        match self {
            Self::LegacyDense(old) => old.encode().trim_start_matches('p').to_owned(),
            Self::ToolWear {item,previous,used} => format!("j,{item},{previous},{used}"),
            Self::Grant(item) if item.roll.is_some_and(|r|r.magic!=Default::default()) => {
                let slot=match item.location {Location::Bag(s)|Location::Equipped(s)=>s};
                let r=item.roll.unwrap();
                format!("E,{},{},{},{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.equipment_mask,slot,r.armor,r.tint,r.level,
                    u8::from(r.crafted)*2+u8::from(r.magic.open),r.magic.spells[0],r.magic.spells[1])
            },
            Self::Grant(item) if item.roll.is_some_and(|r|r.cache!=0) => {
                let slot=match item.location {Location::Bag(s)|Location::Equipped(s)=>s};
                format!("K,{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.quantity,item.stack_limit,item.equipment_mask,slot,item.roll.unwrap().cache)
            },
            Self::Grant(item) if item.roll.is_some_and(|r|r.crafted&&r.wear>0) => {
                let r=item.roll.unwrap();format!("H,{},{},{},{},{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.quantity,item.stack_limit,item.equipment_mask,
                    match item.location{Location::Bag(s)|Location::Equipped(s)=>s},r.armor,r.tint,r.level,r.damage,r.wear)
            },
            Self::RepairEquipment {item,definition,mask} => format!("q,{item},{definition},{mask}"),
            Self::Grant(item) if item.roll.is_some_and(|r|r.crafted) => {
                let r=item.roll.unwrap();format!("F,{},{},{},{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.quantity,item.stack_limit,item.equipment_mask,
                    match item.location{Location::Bag(s)|Location::Equipped(s)=>s},r.armor,r.tint,r.level,r.damage)
            },
            Self::Grant(item) if item.roll.is_some_and(|r| r.damage > 0) => {
                let r=item.roll.unwrap();format!("W,{},{},{},{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.quantity,item.stack_limit,item.equipment_mask,
                    match item.location{Location::Bag(s)|Location::Equipped(s)=>s},r.armor,r.tint,r.level,r.damage)
            },
            Self::Grant(item) if item.roll.is_some() => {
                let r=item.roll.unwrap();format!("G,{},{},{},{},{},{},{},{},{},{}",item.id,item.definition,item.visual,item.quantity,item.stack_limit,item.equipment_mask,
                    match item.location{Location::Bag(s)|Location::Equipped(s)=>s},r.armor,r.tint,r.level)
            },
            Self::Grant(item) => format!(
                "g,{},{},{},{},{},{},{}",
                item.id,
                item.definition,
                item.visual,
                item.quantity,
                item.stack_limit,
                item.equipment_mask,
                match item.location {
                    Location::Bag(slot) => slot,
                    Location::Equipped(_) => u16::MAX,
                }
            ),
            Self::Move {
                item,
                source,
                destination,
            } => format!("m,{item},{source},{destination}"),
            Self::Reorder {
                item,
                source,
                destination,
            } => {
                format!("pr,{item},{source},{destination}")
            }
            Self::Equip { item, slot } => format!("e,{item},{slot}"),
            Self::Wear { item, slot } => format!("pw,{item},{slot}"),
            Self::Unequip { item } => format!("u,{item}"),
            Self::UnequipAt {
                item,
                slot,
                destination,
            } => format!("pn,{item},{slot},{destination}"),
            Self::Split {
                item,
                new_id,
                quantity,
                destination,
            } => format!("s,{item},{new_id},{quantity},{destination}"),
            Self::Consume { item, quantity } => format!("c,{item},{quantity}"),
            Self::ConsumeDense { item } => format!("pd,{item}"),
            Self::ConsumeStackDense { item, quantity } => format!("pb,{item},{quantity}"),
        }
    }
    pub fn decode(text: &str) -> Result<Self, InventoryError> {
        if text.len() > 256 {
            return Err(InventoryError::InvalidItem);
        }
        let mut fields = text.split(',');
        let kind = fields.next().ok_or(InventoryError::InvalidItem)?;
        let values: Vec<u64> = fields
            .map(|v| v.parse().map_err(|_| InventoryError::InvalidItem))
            .collect::<Result<_, _>>()?;
        let small = |v: u64| u16::try_from(v).map_err(|_| InventoryError::InvalidItem);
        let word = |v: u64| u32::try_from(v).map_err(|_| InventoryError::InvalidItem);
        let command = match (kind, values.as_slice()) {
            ("j",[item,previous,used])=>Self::ToolWear{item:*item,previous:small(*previous)?,used:small(*used)?},
            ("E",[id,did,visual,mask,slot,armor,tint,level,flags,a,b]) if *flags<4 && (*flags&1!=0 || *a!=0) => Self::Grant(Item{
                id:*id,definition:word(*did)?,visual:word(*visual)?,quantity:1,stack_limit:1,equipment_mask:small(*mask)?,location:Location::Bag(small(*slot)?),
                roll:Some(Roll{armor:small(*armor)?,tint:small(*tint)?,level:small(*level)?,crafted:*flags&2!=0,
                    magic:crate::armor_magic::Magic{spells:[word(*a)?,word(*b)?],open:*flags&1!=0},..Default::default()})}),
            ("K",[id,did,visual,quantity,limit,mask,slot,key])=>Self::Grant(Item{
                id:*id, definition:word(*did)?, visual:word(*visual)?, quantity:word(*quantity)?, stack_limit:word(*limit)?,
                equipment_mask:small(*mask)?, location:Location::Bag(small(*slot)?),
                roll:Some(crate::order_cache::finish(word(*key)?).ok_or(InventoryError::InvalidItem)?)}),
            ("H",[id,did,visual,quantity,limit,mask,slot,armor,tint,level,damage,wear])=>Self::Grant(Item{
                id:*id,definition:word(*did)?,visual:word(*visual)?,quantity:word(*quantity)?,stack_limit:word(*limit)?,equipment_mask:small(*mask)?,location:Location::Bag(small(*slot)?),
                roll:Some(Roll{armor:small(*armor)?,tint:small(*tint)?,level:small(*level)?,damage:small(*damage)?,wear:small(*wear)?,crafted:true,..Default::default()})}),
            ("F",[id,did,visual,quantity,limit,mask,slot,armor,tint,level,damage])=>Self::Grant(Item{
                id:*id,definition:word(*did)?,visual:word(*visual)?,quantity:word(*quantity)?,stack_limit:word(*limit)?,equipment_mask:small(*mask)?,location:Location::Bag(small(*slot)?),
                roll:Some(Roll{armor:small(*armor)?,tint:small(*tint)?,level:small(*level)?,damage:small(*damage)?,crafted:true,..Default::default()})}),
            ("W",[id,did,visual,quantity,limit,mask,slot,armor,tint,level,damage])=>Self::Grant(Item{
                id:*id,definition:word(*did)?,visual:word(*visual)?,quantity:word(*quantity)?,stack_limit:word(*limit)?,equipment_mask:small(*mask)?,location:Location::Bag(small(*slot)?),
                roll:Some(Roll{armor:small(*armor)?,tint:small(*tint)?,level:small(*level)?,damage:small(*damage)?,..Default::default()})}),
            ("G",[id,did,visual,quantity,limit,mask,slot,armor,tint,level])=>Self::Grant(Item{
                id:*id,definition:word(*did)?,visual:word(*visual)?,quantity:word(*quantity)?,stack_limit:word(*limit)?,equipment_mask:small(*mask)?,location:Location::Bag(small(*slot)?),
                roll:Some(Roll{armor:small(*armor)?,tint:small(*tint)?,level:small(*level)?,..Default::default()})}),
            ("q",[item,definition,mask]) => Self::RepairEquipment {item:*item,definition:word(*definition)?,mask:small(*mask)?},
            ("g", [id, did, visual, quantity, limit, mask, slot]) => Self::Grant(Item {roll: None,
                id: *id,
                definition: word(*did)?,
                visual: word(*visual)?,
                quantity: word(*quantity)?,
                stack_limit: word(*limit)?,
                equipment_mask: small(*mask)?,
                location: Location::Bag(small(*slot)?),
            }),
            ("m", [item, source, destination]) => Self::Move {
                item: *item,
                source: small(*source)?,
                destination: small(*destination)?,
            },
            ("pr" | "r", [item, source, destination]) => Self::Reorder {
                item: *item,
                source: small(*source)?,
                destination: small(*destination)?,
            },
            ("e", [item, slot]) => Self::Equip {
                item: *item,
                slot: small(*slot)?,
            },
            ("pw" | "w", [item, slot]) => Self::Wear {
                item: *item,
                slot: small(*slot)?,
            },
            ("u", [item]) => Self::Unequip { item: *item },
            ("pn" | "n", [item, slot, destination]) => Self::UnequipAt {
                item: *item,
                slot: small(*slot)?,
                destination: small(*destination)?,
            },
            ("s", [item, new_id, quantity, destination]) => Self::Split {
                item: *item,
                new_id: *new_id,
                quantity: word(*quantity)?,
                destination: small(*destination)?,
            },
            ("c", [item, quantity]) => Self::Consume {
                item: *item,
                quantity: word(*quantity)?,
            },
            ("pd" | "d", [item]) => Self::ConsumeDense { item: *item },
            ("pb" | "b", [item, quantity]) => Self::ConsumeStackDense {
                item: *item,
                quantity: word(*quantity)?,
            },
            _ => return Err(InventoryError::InvalidItem),
        };
        Ok(if matches!(kind,"r"|"w"|"n"|"d"|"b") {Self::LegacyDense(Box::new(command))} else {command})
    }
    pub fn allocated_id(&self) -> Option<u64> {
        match self {
            Self::Grant(item) => Some(item.id),
            Self::Split { new_id, .. } => Some(*new_id),
            _ => None,
        }
    }
}
