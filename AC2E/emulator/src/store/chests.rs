use super::{Character, Store, invalid};
use crate::inventory::{Command, Inventory, Item, Location};
use std::{collections::BTreeMap, io};

pub(super) type Contents = BTreeMap<u64, Vec<Item>>;
// Bounds the number of object creations queued when opening a public chest.
pub(crate) const CHEST_ITEM_LIMIT: usize = 256;

#[derive(Clone, Copy)]
pub(crate) enum ChestMove {
    Deposit(u16),
    Take,
    Withdraw(u16),
}

pub(crate) struct StackTransfer {
    pub source: u64,
    pub source_quantity: u32,
    pub moved: u32,
    pub previous_target: u32,
}

pub(crate) struct Transfer {
    pub stack: Option<StackTransfer>,
    pub item: Item,
    pub bag: Inventory,
    pub contents: Vec<Item>,
    pub chest_slot: u16,
    character: u64,
    chest: u64,
    operation: ChestMove,
}

fn check_deposit(saved: &Character, item: &Item) -> io::Result<()> {
    if matches!(
        item.definition,
        crate::warder_notebook::NOTEBOOK | crate::esper_camp::BONE
        | crate::pumping_iron::BROKEN | crate::pumping_iron::REPAIRED | crate::pumping_iron::FERROUS
    ) || crate::warder_missions::protected(item.definition) || crate::sundering::quest_item(item.definition) || saved
        .professions
        .1
        .jobs
        .get(&item.id)
        .is_some_and(|job| job.point.is_none())
    {
        return Err(invalid("This item must stay with its owner."));
    }
    Ok(())
}

fn prepare(
    character: u64,
    saved: &Character,
    chest: u64,
    existing: &[Item],
    id: u64,
    quantity: u32,
    operation: ChestMove,
) -> io::Result<Transfer> {
    if saved.deleted
        || !saved.progression.alive()
        || chest == 0
        || chest == id
        || chest == character
    {
        return Err(invalid("Invalid chest transfer."));
    }
    let mut contents = existing.to_vec();
    let (bag, item, index) = match operation {
        ChestMove::Deposit(slot) => {
            let item = saved
                .inventory
                .items()
                .find(|i| {
                    i.id == id && i.quantity == quantity && matches!(i.location, Location::Bag(_))
                })
                .ok_or_else(|| invalid("The backpack stack changed."))?
                .clone();
            check_deposit(saved, &item)?;
            if existing.len() >= CHEST_ITEM_LIMIT || existing.iter().any(|i| i.id == id) {
                return Err(invalid("This chest cannot accept the item."));
            }
            let index = usize::from(slot).min(contents.len());
            let bag = saved
                .inventory
                .apply(&Command::ConsumeStackDense { item: id, quantity })
                .map_err(io::Error::other)?;
            contents.insert(index, item.clone());
            (bag, item, index)
        }
        ChestMove::Withdraw(_) => return Err(invalid("Expected a whole-stack transfer.")),
        ChestMove::Take => {
            let index = existing
                .iter()
                .position(|i| i.id == id && i.quantity == quantity)
                .ok_or_else(|| invalid("The chest stack changed."))?;
            let bag = saved
                .inventory
                .receive_stored(&contents[index])
                .map_err(io::Error::other)?;
            let item = bag.items().find(|i| i.id == id).unwrap().clone();
            contents.remove(index);
            (bag, item, index)
        }
    };
    Ok(Transfer {
        stack: None,
        item,
        bag,
        contents,
        chest_slot: index as u16,
        character,
        chest,
        operation,
    })
}

fn stack_deposit(
    saved: &Character,
    chest: u64,
    existing: &[Item],
    source_id: u64,
    quantity: u32,
    slot: u16,
    capacity: usize,
    next_id: impl FnOnce() -> io::Result<u64>,
) -> io::Result<Transfer> {
    let source = saved
        .inventory
        .items()
        .find(|i| i.id == source_id && matches!(i.location, Location::Bag(_)))
        .ok_or_else(|| invalid("The backpack stack changed."))?;
    if saved.deleted
        || !saved.progression.alive()
        || chest == 0
        || chest == source.id
        || chest == saved.id
        || quantity == 0
        || quantity > source.quantity
        || existing.iter().any(|i| i.id == source.id)
    {
        return Err(invalid("The backpack stack changed."));
    }
    check_deposit(saved, source)?;
    let index = usize::from(slot).min(existing.len());
    let target = existing.get(index).filter(|i| source.stacks_with(i));
    if target.is_none() && existing.len() >= capacity.min(CHEST_ITEM_LIMIT) {
        return Err(invalid("The chest is full."));
    }
    let partial = quantity < source.quantity;
    if !partial && target.is_none() {
        return prepare(
            saved.id,
            saved,
            chest,
            existing,
            source.id,
            quantity,
            ChestMove::Deposit(slot),
        );
    }
    let mut bag = saved
        .inventory
        .apply(&if partial {
            Command::Consume {
                item: source.id,
                quantity,
            }
        } else {
            Command::ConsumeStackDense {
                item: source.id,
                quantity,
            }
        })
        .map_err(io::Error::other)?;
    let mut contents = existing.to_vec();
    let previous_target = target.map_or(0, |i| i.quantity);
    if let Some(target) = target {
        contents[index].quantity = target
            .quantity
            .checked_add(quantity)
            .filter(|q| *q <= target.stack_limit)
            .ok_or_else(|| invalid("The destination stack cannot hold that quantity."))?;
    } else {
        let mut part = source.clone();
        part.id = next_id()?;
        bag.reserve_split_id(part.id).map_err(io::Error::other)?;
        part.quantity = quantity;
        contents.insert(index, part);
    }
    Ok(Transfer {
        item: contents[index].clone(),
        bag,
        contents,
        chest_slot: index as u16,
        character: saved.id,
        chest,
        operation: ChestMove::Deposit(slot),
        stack: Some(StackTransfer {
            source: source.id,
            source_quantity: source.quantity,
            moved: quantity,
            previous_target,
        }),
    })
}

fn stack_withdraw(
    saved: &Character,
    chest: u64,
    existing: &[Item],
    source_id: u64,
    quantity: u32,
    destination: u16,
    next_id: impl FnOnce() -> io::Result<u64>,
) -> io::Result<Transfer> {
    let index = existing
        .iter()
        .position(|i| i.id == source_id)
        .ok_or_else(|| invalid("The item is no longer in this chest."))?;
    let source = &existing[index];
    if saved.deleted
        || !saved.progression.alive()
        || chest == 0
        || chest == saved.id
        || chest == source_id
        || quantity == 0
        || quantity > source.quantity
        || saved.inventory.items().any(|i| i.id == source_id)
    {
        return Err(invalid("The chest stack changed."));
    }
    let mut part = source.clone();
    part.quantity = quantity;
    let merges = saved
        .inventory
        .items()
        .any(|i| i.location == Location::Bag(destination) && source.stacks_with(i));
    if !merges && quantity < source.quantity {
        part.id = next_id()?;
    }
    let (bag, item, previous_target) = saved
        .inventory
        .receive_chest_portion(&part, destination)
        .map_err(io::Error::other)?;
    let mut contents = existing.to_vec();
    if quantity == source.quantity {
        contents.remove(index);
    } else {
        contents[index].quantity -= quantity;
    }
    Ok(Transfer {
        stack: Some(StackTransfer {
            source: source_id,
            source_quantity: source.quantity,
            moved: quantity,
            previous_target,
        }),
        item,
        bag,
        contents,
        chest_slot: index as u16,
        character: saved.id,
        chest,
        operation: ChestMove::Withdraw(destination),
    })
}

/// One durable change for the whole button press. Replay uses the selected IIDs
/// and the awarded amount recorded at commit, independent of later DAT updates.
pub(crate) struct BulkTransfer {
    pub bag: Inventory,
    pub state: crate::progression::Progression,
    pub contents: Vec<Item>,
    pub moved: Vec<(u16, Item)>,
    pub absorbed: BTreeMap<u64, (u64, u32)>,
    pub full: Vec<u64>,
    character: u64,
    chest: u64,
    gold: Option<u32>,
}

impl BulkTransfer {
    fn prepare(
        saved: &Character,
        chest: u64,
        existing: &[Item],
        ids: &[u64],
        gold: Option<u32>,
        stack_pickups: bool,
    ) -> io::Result<Self> {
        if saved.deleted
            || !saved.progression.alive()
            || chest == 0
            || chest == saved.id
            || existing.len() > CHEST_ITEM_LIMIT
        {
            return Err(invalid("Invalid bulk chest transfer."));
        }
        let mut bag = saved.inventory.clone();
        let mut contents = Vec::new();
        let mut moved = Vec::new();
        let mut absorbed = BTreeMap::new();
        let mut full = Vec::new();
        let mut selected = ids.iter().copied().peekable();
        // Preserve the chest order. Each type-20 move reports the slot at
        // the moment of removal, after the preceding successful moves.
        for stored in existing {
            if selected.peek() != Some(&stored.id) {
                contents.push(stored.clone());
                continue;
            }
            selected.next();
            let mut item = stored.clone();
            if gold.is_none() && stack_pickups {
                let Some(slot) = bag.pickup_slot(stored) else {
                    full.push(stored.id);
                    contents.push(stored.clone());
                    continue;
                };
                let (next, target, before) = bag
                    .receive_chest_portion(stored, slot)
                    .map_err(io::Error::other)?;
                item.location = Location::Bag(slot);
                if before > 0 {
                    absorbed.insert(stored.id, (target.id, target.quantity));
                }
                bag = next;
            } else if gold.is_none() {
                let slot = bag
                    .free_slot()
                    .ok_or_else(|| invalid("Your backpack is full."))?;
                bag = bag.receive_stored(stored).map_err(io::Error::other)?;
                item.location = Location::Bag(slot);
            }
            moved.push((contents.len() as u16, item));
        }
        if selected.next().is_some() || (moved.is_empty() && gold.unwrap_or(0) != 0) {
            return Err(invalid("Chest contents changed."));
        }
        let state = match gold {
            Some(n) if n > 0 => saved
                .progression
                .apply(&crate::progression::Command::AwardGold(n))
                .map_err(io::Error::other)?,
            _ => saved.progression.clone(),
        };
        Ok(Self {
            bag,
            state,
            contents,
            moved,
            absorbed,
            full,
            character: saved.id,
            chest,
            gold,
        })
    }

    fn publish(self, characters: &mut BTreeMap<u64, Character>, chests: &mut Contents) {
        let owner = characters.get_mut(&self.character).unwrap();
        owner.inventory = self.bag;
        owner.progression = self.state;
        if self.contents.is_empty() {
            chests.remove(&self.chest);
        } else {
            chests.insert(self.chest, self.contents);
        }
    }
}

impl Transfer {
    fn publish(self, characters: &mut BTreeMap<u64, Character>, chests: &mut Contents) {
        characters.get_mut(&self.character).unwrap().inventory = self.bag;
        if self.contents.is_empty() {
            chests.remove(&self.chest);
        } else {
            chests.insert(self.chest, self.contents);
        }
    }
}
impl Store {
    #[cfg(test)]
    pub(crate) fn chest_transfer(
        &self,
        account: &str,
        character: u64,
        chest: u64,
        item: u64,
        quantity: u32,
        operation: ChestMove,
    ) -> io::Result<Transfer> {
        let saved = self
            .characters
            .get(&character)
            .filter(|c| c.account == account)
            .ok_or_else(|| invalid("Invalid chest owner."))?;
        prepare(
            character,
            saved,
            chest,
            self.chests.get(&chest).map_or(&[], Vec::as_slice),
            item,
            quantity,
            operation,
        )
    }
    pub(crate) fn chest_deposit(
        &self,
        account: &str,
        character: u64,
        chest: u64,
        source: u64,
        quantity: u32,
        slot: u16,
        capacity: usize,
    ) -> io::Result<Transfer> {
        let saved = self
            .characters
            .get(&character)
            .filter(|c| c.account == account)
            .ok_or_else(|| invalid("Invalid chest owner."))?;
        stack_deposit(
            saved,
            chest,
            self.chests.get(&chest).map_or(&[], Vec::as_slice),
            source,
            quantity,
            slot,
            capacity,
            || self.next_item_id(),
        )
    }

    pub(crate) fn chest_withdraw(
        &self,
        account: &str,
        character: u64,
        chest: u64,
        source: u64,
        quantity: u32,
        destination: u16,
    ) -> io::Result<Transfer> {
        let saved = self
            .characters
            .get(&character)
            .filter(|c| c.account == account)
            .ok_or_else(|| invalid("Invalid chest owner."))?;
        stack_withdraw(
            saved,
            chest,
            self.chests.get(&chest).map_or(&[], Vec::as_slice),
            source,
            quantity,
            destination,
            || self.next_item_id(),
        )
    }

    pub(crate) fn bulk_chest_candidate(
        &self,
        account: &str,
        character: u64,
        chest: u64,
        ids: &[u64],
        gold: Option<u32>,
    ) -> io::Result<BulkTransfer> {
        let saved = self
            .characters
            .get(&character)
            .filter(|c| c.account == account)
            .ok_or_else(|| invalid("Invalid bulk chest owner."))?;
        BulkTransfer::prepare(
            saved,
            chest,
            self.chests.get(&chest).map_or(&[], Vec::as_slice),
            ids,
            gold,
            true,
        )
    }

    pub(crate) fn commit_bulk_chest(&mut self, transfer: BulkTransfer) -> io::Result<()> {
        if transfer.moved.is_empty() {
            return Ok(());
        }
        let ids = transfer
            .moved
            .iter()
            .map(|(_, i)| match transfer.absorbed.get(&i.id) {
                Some((target, total)) => format!("{}:{target}:{total}", i.id),
                None => i.id.to_string(),
            })
            .collect::<Vec<_>>()
            .join(",");
        let amount = transfer
            .gold
            .map_or_else(|| "-".to_owned(), |n| n.to_string());
        let event = if transfer.absorbed.is_empty() {
            "cb1"
        } else {
            "cb2"
        };
        self.append_record(&format!(
            "{event}\t{}\t{}\t{amount}\t{ids}",
            transfer.character, transfer.chest
        ))?;
        transfer.publish(&mut self.characters, &mut self.chests);
        Ok(())
    }

    pub(crate) fn commit_chest(&mut self, transfer: Transfer) -> io::Result<()> {
        if let Some(s) = &transfer.stack {
            let (event, slot) = match transfer.operation {
                ChestMove::Withdraw(slot) => ("cw1", slot),
                _ => ("cs1", transfer.chest_slot),
            };
            self.append_record(&format!(
                "{event}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                transfer.character,
                transfer.chest,
                s.source,
                s.source_quantity,
                s.moved,
                slot,
                transfer.item.id,
                s.previous_target
            ))?;
            transfer.publish(&mut self.characters, &mut self.chests);
            return Ok(());
        }
        let event = match transfer.operation {
            ChestMove::Deposit(_) => "cd1",
            ChestMove::Take => "ct1",
            ChestMove::Withdraw(_) => return Err(invalid("Missing chest withdrawal details.")),
        };
        self.append_record(&format!(
            "{event}\t{}\t{}\t{}\t{}\t{}",
            transfer.character,
            transfer.chest,
            transfer.item.id,
            transfer.item.quantity,
            transfer.chest_slot
        ))?;
        transfer.publish(&mut self.characters, &mut self.chests);
        Ok(())
    }
}
pub(super) fn replay(
    fields: &[&str],
    characters: &mut BTreeMap<u64, Character>,
    chests: &mut Contents,
) -> io::Result<()> {
    let bad = |_| invalid("Invalid chest journal field.");
    let character = fields[1].parse().map_err(bad)?;
    let chest = fields[2].parse().map_err(bad)?;
    if matches!(fields[0], "cs1" | "cw1") {
        let source = fields[3].parse().map_err(bad)?;
        let before: u32 = fields[4].parse().map_err(bad)?;
        let quantity = fields[5].parse().map_err(bad)?;
        let slot = fields[6].parse().map_err(bad)?;
        let destination: u64 = fields[7].parse().map_err(bad)?;
        let previous_target: u32 = fields[8].parse().map_err(bad)?;
        let saved = characters
            .get(&character)
            .ok_or_else(|| invalid("Missing chest depositor."))?;
        let next_id = || {
            let high = characters
                .values()
                .map(|c| c.inventory.high_water())
                .max()
                .unwrap_or_default();
            high.checked_add(1)
                .ok_or_else(|| invalid("Item identity exhausted."))
        };
        let existing: &[Item] = chests.get(&chest).map_or(&[], Vec::as_slice);
        let withdrawal = fields[0] == "cw1";
        let transfer = if withdrawal {
            stack_withdraw(saved, chest, existing, source, quantity, slot, next_id)?
        } else {
            stack_deposit(
                saved,
                chest,
                existing,
                source,
                quantity,
                slot,
                CHEST_ITEM_LIMIT,
                next_id,
            )?
        };
        if (!withdrawal && transfer.chest_slot != slot)
            || transfer.item.id != destination
            || !transfer.stack.as_ref().is_some_and(|s| {
                s.source_quantity == before && s.previous_target == previous_target
            })
        {
            return Err(invalid("Stale chest stack transaction."));
        }
        transfer.publish(characters, chests);
        return Ok(());
    }
    if matches!(fields[0], "cb1" | "cb2") {
        let gold = if fields[3] == "-" {
            None
        } else {
            Some(fields[3].parse().map_err(bad)?)
        };
        let mut ids = Vec::new();
        let mut absorbed = BTreeMap::new();
        for entry in fields[4].split(',') {
            let mut parts = entry.split(':');
            let source = parts.next().unwrap().parse().map_err(bad)?;
            if let Some(target) = parts.next() {
                if fields[0] != "cb2" {
                    return Err(invalid("Unexpected bulk merge."));
                }
                let count = parts
                    .next()
                    .ok_or_else(|| invalid("Missing merge count."))?;
                absorbed.insert(
                    source,
                    (target.parse().map_err(bad)?, count.parse().map_err(bad)?),
                );
                if parts.next().is_some() {
                    return Err(invalid("Invalid merge entry."));
                }
            }
            ids.push(source);
        }
        let saved = characters
            .get(&character)
            .ok_or_else(|| invalid("Missing bulk chest owner."))?;
        let bulk = BulkTransfer::prepare(
            saved,
            chest,
            chests.get(&chest).map_or(&[], Vec::as_slice),
            &ids,
            gold,
            fields[0] == "cb2",
        )?;
        if !bulk.full.is_empty() || bulk.absorbed != absorbed {
            return Err(invalid("Stale bulk chest transaction."));
        }
        bulk.publish(characters, chests);
        return Ok(());
    }
    let item = fields[3].parse().map_err(bad)?;
    let quantity = fields[4].parse().map_err(bad)?;
    let slot = fields[5].parse().map_err(bad)?;
    let operation = if fields[0] == "cd1" {
        ChestMove::Deposit(slot)
    } else {
        ChestMove::Take
    };
    let saved = characters
        .get(&character)
        .ok_or_else(|| invalid("Missing chest transaction character."))?;
    let transfer = prepare(
        character,
        saved,
        chest,
        chests.get(&chest).map_or(&[], Vec::as_slice),
        item,
        quantity,
        operation,
    )?;
    if transfer.chest_slot != slot {
        return Err(invalid("Stale chest journal slot."));
    }
    transfer.publish(characters, chests);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{BAG_SLOTS, ITEM_NAMESPACE};

    #[test]
    fn deposits_respect_stack_and_chest_limits_and_do_not_reuse_split_ids() {
        let path = std::env::temp_dir().join(format!("ac2e-chest-splits-{}", std::process::id()));
        let mut store = Store::open(&path).unwrap();
        let c = store.create("chest", "Stack Keeper").unwrap().id;
        let chest = crate::content::NAMESPACE + 1;
        let grant = |store: &mut Store, qty: u32| {
            let id = store.next_item_id().unwrap();
            let item = Item {
                id,
                definition: 0x470027a3,
                visual: 0x1f000234,
                quantity: qty,
                stack_limit: 1_000_000,
                equipment_mask: 0,
                location: Location::Bag(store.characters[&c].inventory.free_slot().unwrap()),
                roll: None,
            };
            store
                .inventory_command("chest", c, Command::Grant(item))
                .unwrap();
            id
        };
        let source = grant(&mut store, 1_000_000);
        let split = store
            .chest_deposit("chest", c, chest, source, 999_990, 0, 1)
            .unwrap();
        let dest = split.item.id;
        assert_ne!(dest, source);
        store.commit_chest(split).unwrap();
        let other = grant(&mut store, 20);
        assert!(other > dest);
        let deposit =
            |store: &Store, qty, slot| store.chest_deposit("chest", c, chest, other, qty, slot, 1);
        assert!(deposit(&store, 1, 1).is_err());
        assert!(deposit(&store, 11, 0).is_err());
        assert!(deposit(&store, 0, 0).is_err());
        let merge = deposit(&store, 10, 0).unwrap();
        assert_eq!((merge.item.id, merge.item.quantity), (dest, 1_000_000));
        store.commit_chest(merge).unwrap();
        assert!(deposit(&store, 1, 0).is_err());
        drop(store);
        let store = Store::open(&path).unwrap();
        let quantity = |id| {
            store.characters[&c]
                .inventory
                .items()
                .find(|i| i.id == id)
                .unwrap()
                .quantity
        };
        assert_eq!((quantity(source), quantity(other)), (10, 10));
        assert_eq!(
            (store.chests[&chest][0].id, store.chests[&chest][0].quantity),
            (dest, 1_000_000)
        );
        assert_eq!(store.next_item_id().unwrap(), other + 1);
        let mut store = store;
        let withdraw = |store: &Store, qty| store.chest_withdraw("chest", c, chest, dest, qty, 0);
        for invalid_amount in [0, 999_991, 1_000_001] {
            assert!(withdraw(&store, invalid_amount).is_err());
        }
        let merge = withdraw(&store, 999_990).unwrap();
        assert_eq!((merge.item.id, merge.item.quantity), (source, 1_000_000));
        store.commit_chest(merge).unwrap();
        assert!(withdraw(&store, 1).is_err());
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.chests[&chest][0].id, dest);
        assert_eq!(store.chests[&chest][0].quantity, 10);
        let restored = store.characters[&c]
            .inventory
            .items()
            .find(|i| i.id == source)
            .unwrap();
        assert_eq!(restored.quantity, 1_000_000);
        assert_eq!(store.next_item_id().unwrap(), other + 1);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn legacy_material_limit_and_rejected_full_bag_pickup() {
        let path = std::env::temp_dir().join(format!("ac2e-chest-full-{}", std::process::id()));
        let mut store = Store::open(&path).unwrap();
        let character = store.create("chest", "Chest Keeper").unwrap().id;
        let id = store.next_item_id().unwrap();
        let old = format!("g,{id},{},{},65535,65535,0,0", 0x470027a3u32, 0x1f000234u32);
        store
            .inventory_command("chest", character, Command::decode(&old).unwrap())
            .unwrap();
        let chest = crate::content::NAMESPACE + 1;
        let transfer = store
            .chest_transfer("chest", character, chest, id, 65535, ChestMove::Deposit(0))
            .unwrap();
        assert_eq!(transfer.item.stack_limit, 1_000_000);
        store.commit_chest(transfer).unwrap();
        let mut bag = Inventory::default();
        for slot in 0..BAG_SLOTS {
            let item = crate::item_services::potion(ITEM_NAMESPACE + 100 + u64::from(slot), slot);
            bag = bag.apply(&Command::Grant(item)).unwrap();
        }
        let mut full = store.characters[&character].clone();
        full.inventory = bag;
        assert!(
            prepare(
                character,
                &full,
                chest,
                &store.chests[&chest],
                id,
                65535,
                ChestMove::Take
            )
            .is_err()
        );
        drop(store);
        let mut store = Store::open(&path).unwrap();
        let take = store
            .chest_transfer("chest", character, chest, id, 65535, ChestMove::Take)
            .unwrap();
        assert_eq!(take.item.id, id);
        store.commit_chest(take).unwrap();
        assert_eq!(store.next_item_id().unwrap(), id + 1);
        assert!(store.chests.is_empty());
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}
