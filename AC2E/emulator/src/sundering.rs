//! Empyrean tower. The steps follow the dialogue in tables 250084cf..d3.
//! This is AC2E progression, not a recovered copy of the server scripts.
use crate::{
    inventory::{Command as ItemCommand, Inventory},
    movement::Placement,
    progression::Progression,
    quests::{Book, Command},
    shelter,
};
use std::io;

pub const JOURNAL: u32 = 0x800001c6; // Quest record 6f004273, also property 2cb on the heart and eye.
pub const SCENE: u32 = 0x40000067;
pub const GRUB: u32 = 0x47003e6e;
pub const WORKER: u32 = 0x47003e6f;
pub const HEART: u32 = 0x47003e43;
pub const EYE: u32 = 0x47003e41;
pub const GLYPH: u32 = 0x47003e42;
pub const SECURITY: u64 = 0x8140000000034006;
pub const RETURN: u64 = 0x8140000000034008;
pub const PORTAL: u64 = 0x8140000000034009;
pub const SHARD: u64 = 0x814000000003400b;
pub const VAULT: Placement = Placement {
    cell: 0x03d80206,
    coordinates: [-26.5889, 78.9768, 40.254],
    heading: 0,
};
pub const SERVITORS: [(u64, u32); 5] = [
    (0x8140000000034001, 0x47003e45),
    (0x8140000000034002, 0x47003e47),
    (0x8140000000034003, 0x47003e48),
    (0x8140000000034004, 0x47003e49),
    (0x814000000003400a, 0x47003e4a),
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Step {
    #[default]
    Start,
    Aleax,
    Bester,
    Calatin,
    Heart,
    Eye,
    Vault,
    Exodus,
    Complete,
    Skipped,
}
use Step::*;

impl Step {
    pub fn decode(code: &str) -> Option<Self> {
        match code {
            "1" => Some(Aleax),
            "2" => Some(Bester),
            "3" => Some(Calatin),
            "4" => Some(Heart),
            "5" => Some(Eye),
            "6" => Some(Vault),
            "7" => Some(Exodus),
            _ => None,
        }
    }
    pub fn allows(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Start, Aleax)
                | (Aleax, Bester)
                | (Bester, Calatin)
                | (Calatin, Heart)
                | (Heart, Eye)
                | (Eye, Vault)
                | (Vault, Exodus)
        )
    }
    // The durable step tracks conversations and portal crossings. Retail's
    // journal also changes at pickup, and keeps objective seven in the Vault.
    pub fn objective(self, inventory: Option<&Inventory>) -> u32 {
        let has = |definition| inventory.and_then(|bag| shelter::owned(bag, definition)).is_some();
        match self {
            Start | Complete | Skipped => 0,
            Aleax => 1,
            Bester => 2,
            Calatin => 3 + u32::from(has(HEART)),
            Heart => 5 + u32::from(has(EYE)),
            Eye | Vault => 7,
            Exodus => 8,
        }
    }

    pub fn guidance(self, inventory: Option<&Inventory>) -> &'static str {
        match self {
            Start => "Speak with Servitor Aleax near the entrance.",
            Aleax => {
                "Climb past the Training Stones to Servitor Bester in the Hall of the Long Awakening."
            }
            Bester => "Continue up the tower to Servitor Calatin in the Hall of Quickening Steps.",
            Calatin if self.objective(inventory) == 4 => {
                "Use the security portal and give the Olthoi Grub's Heart to Servitor Devlin."
            }
            Calatin => {
                "Defeat a Weakened Olthoi Grub and loot its heart. The security portal leads to Devlin."
            }
            Heart if self.objective(inventory) == 6 => "Return the Crystalline Eye to Servitor Devlin.",
            Heart => {
                "Go south into the Storage Hall. Defeat a Newborn Olthoi Worker and loot a Crystalline Eye."
            }
            Eye => "Use the Sundering Glyph on the Vault of the Sundering portal near Devlin.",
            Vault => "Speak with Servitor Exodus inside the Vault of the Sundering.",
            Exodus => {
                "Follow the passage to the Shard of the Sundering and use it to leave the tower."
            }
            Complete => "You have left the Tower of Sundering. Seek the Explorers of Dereth.",
            Skipped => "You took the Quick Exit and skipped the rest of the tower training.",
        }
    }
}

pub fn quest_item(definition: u32) -> bool {
    matches!(definition, HEART | EYE | GLYPH)
}

pub fn drop(book: &Book, bag: &Inventory, entity: u32) -> Option<u32> {
    let item = match (book.sundering, entity) {
        (Calatin, GRUB) => HEART,
        (Heart, WORKER) => EYE,
        _ => return None,
    };
    (!bag.items().any(|i| i.definition == item)).then_some(item)
}

pub fn servitor(instance: u64, entity: u32) -> bool {
    SERVITORS.contains(&(instance, entity))
}

// The speaker's own table supplies both the initial and repeat lines.
// Only an explicit gift can advance Devlin's exchanges.
pub fn dialogue(
    instance: u64,
    entity: u32,
    book: &Book,
    bag: &Inventory,
    gift: Option<u32>,
) -> io::Result<(u32, u32, Option<Command>)> {
    let index = SERVITORS
        .iter()
        .position(|&pair| pair == (instance, entity))
        .ok_or_else(|| io::Error::other("Unknown Servitor."))?;
    let stage = book.sundering;
    let table = 0x250084cf + index as u32;
    let (key, next) = match (index, stage, gift) {
        (3, Calatin, Some(HEART)) => (0x86a0560a, Some(Heart)),
        (3, Heart, Some(EYE)) => (0xd37b968a, Some(Eye)),
        (3, Heart, Some(_)) => (0x1e699d43, None),
        (3, Eye | Vault | Exodus | Complete | Skipped, Some(_)) => (0x468d3f04, None),
        (3, _, Some(_)) => (0xb8f59544, None),
        (_, _, Some(_)) => (0x42e60a37, None),
        (0, Start, _) => (0x29d5cc4e, Some(Aleax)),
        (1, Aleax, _) => (0x98a44633, Some(Bester)),
        (2, Bester, _) => (0x98a44633, Some(Calatin)),
        (4, Vault, _) => (0x466b19fd, Some(Exodus)),
        (4, Exodus | Complete, _) => (0xe5334e92, None),
        (4, _, _) => return Err(io::Error::other(stage.guidance(Some(bag)))),
        (3, Heart, _) => (0x01a0a3d3, None),
        (3, Start | Aleax | Bester | Calatin, _) => (0x4fa4a000, None),
        (_, Start, _) => (0x2f739752, None),
        (_, Aleax, _) => (0x7be5bd25, None),
        (_, Bester, _) => (0xe71a9761, None),
        (2, Calatin, _) if shelter::owned(bag, HEART).is_some() => (0xa1eeb159, None),
        (2, Calatin, _) => (0x4fa4a000, None),
        (_, Calatin, _) if shelter::owned(bag, HEART).is_none() => (0xe71a9761, None),
        (_, Calatin, _) => (0x1be08d14, None),
        (_, Heart, _) => return Err(io::Error::other(stage.guidance(Some(bag)))),
        _ => (0xbd799d64, None),
    };
    Ok((table, key, next.map(Command::Sundering)))
}

pub fn plan(
    book: &Book,
    bag: &Inventory,
    step: Step,
    first: u64,
) -> io::Result<(Vec<ItemCommand>, Vec<crate::progression::Command>, Book)> {
    let next = book
        .apply(&Command::Sundering(step))
        .map_err(io::Error::other)?;
    let mut items = Vec::new();
    let mut candidate = bag.clone();
    let mut rewards = Vec::new();
    let consume = match step {
        Heart => Some(HEART),
        Eye => Some(EYE),
        Vault => Some(GLYPH),
        _ => None,
    };
    if let Some(definition) = consume {
        let item = shelter::owned(bag, definition)
            .ok_or_else(|| io::Error::other("Required tower item missing."))?;
        let command = ItemCommand::ConsumeDense { item };
        candidate = candidate.apply(&command).map_err(io::Error::other)?;
        items.push(command);
    }
    // AC2E balance. Devlin promises potions, but their quantities and the
    // tower XP amounts are not in the recording. Use the existing starter kit.
    let grants: &[u32] = match step {
        Heart => &[0x47001583, 0x47001584, 0x47001585],
        Eye => &[GLYPH],
        _ => &[],
    };
    for (n, &did) in grants.iter().enumerate() {
        let slot = candidate
            .free_slot()
            .ok_or_else(|| io::Error::other("Make room for Devlin's three potions."))?;
        let id = first
            .checked_add(n as u64)
            .ok_or_else(|| io::Error::other("Item identity exhausted"))?;
        let grant = ItemCommand::Grant(
            shelter::item(did, id, slot).ok_or_else(|| io::Error::other("Unknown tower item"))?,
        );
        candidate = candidate.apply(&grant).map_err(io::Error::other)?;
        items.push(grant);
    }
    if matches!(step, Heart | Exodus) {
        rewards.push(crate::progression::Command::AwardXp(if step == Heart {
            40
        } else {
            65
        }));
    }
    Ok((items, rewards, next))
}

// A confirmed Quick Exit retires the current bound quest object with the
// quest. Preserve the potions and every other item in the player's bags.
pub fn abandoned_item(book: &Book, bag: &Inventory) -> io::Result<Option<(u64, Inventory)>> {
    let definition = match book.sundering {
        Calatin => HEART,
        Heart => EYE,
        Eye => GLYPH,
        _ => return Ok(None),
    };
    let Some(item) = shelter::owned(bag, definition) else {
        return Ok(None);
    };
    let next = bag
        .apply(&ItemCommand::ConsumeDense { item })
        .map_err(io::Error::other)?;
    Ok(Some((item, next)))
}

// Use the Arwic handoff recorded after the Human shard for new full
// Empyrean exits. Replaying an older sx4 must not start a fresh timer.
pub fn arrive(book: &Book, progression: &Progression, time: u64) -> io::Result<(Book, Progression)> {
    let (mut next, state) = exit(book, progression, false)?;
    if time == 0 {
        return Err(io::Error::other("Missing Arwic arrival time"));
    }
    if book.sundering == Exodus {
        next.introduce(crate::quests::Region::Arwic, time)?;
    }
    Ok((next, state))
}

pub fn exit(
    book: &Book,
    progression: &Progression,
    quick: bool,
) -> io::Result<(Book, Progression)> {
    let mut next = book.clone();
    if quick {
        shelter::check_quick_exit(book)?;
        if !matches!(book.sundering, Start | Complete) {
            next.sundering = Skipped;
        }
    } else {
        if !matches!(book.sundering, Exodus | Complete) {
            return Err(io::Error::other(
                "Speak with Servitor Exodus before using the shard.",
            ));
        }
        next.sundering = Complete;
    }
    Ok((next, progression.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{BAG_SLOTS, ITEM_NAMESPACE};

    fn add(bag: &Inventory, definition: u32) -> Inventory {
        let item =
            shelter::item(definition, bag.high_water() + 1, bag.free_slot().unwrap()).unwrap();
        bag.apply(&ItemCommand::Grant(item)).unwrap()
    }

    #[test]
    fn order_identity_and_gifts_are_checked_separately() {
        let mut book = Book::default();
        let bag = Inventory::default();
        assert!(plan(&book, &bag, Bester, ITEM_NAMESPACE + 1).is_err());
        assert!(dialogue(SERVITORS[1].0, SERVITORS[0].1, &book, &bag, None).is_err());
        for next in [Aleax, Bester, Calatin] {
            let (_, _, updated) = plan(&book, &bag, next, ITEM_NAMESPACE + 1).unwrap();
            book = updated;
            let (id, did) = SERVITORS[next as usize - 1];
            assert_eq!(dialogue(id, did, &book, &bag, None).unwrap().2, None);
        }
        let (devlin, did) = SERVITORS[3];
        assert_eq!(drop(&book, &bag, GRUB), Some(HEART));
        assert_eq!(drop(&book, &bag, WORKER), None);
        assert!(plan(&book, &bag, Heart, ITEM_NAMESPACE + 1).is_err());
        let bag = add(&bag, HEART);
        assert_eq!(drop(&book, &bag, GRUB), None);
        assert_eq!(dialogue(devlin, did, &book, &bag, None).unwrap().2, None);
        assert_eq!(
            dialogue(devlin, did, &book, &bag, Some(EYE)).unwrap(),
            (0x250084d2, 0xb8f59544, None)
        );
        assert_eq!(
            dialogue(SERVITORS[2].0, SERVITORS[2].1, &book, &bag, Some(HEART)).unwrap(),
            (0x250084d1, 0x42e60a37, None)
        );
        assert_eq!(
            dialogue(devlin, did, &book, &bag, Some(HEART)).unwrap().2,
            Some(Command::Sundering(Heart))
        );
        for step in [Aleax, Bester, Calatin, Heart, Eye, Vault, Exodus] {
            let command = Command::Sundering(step);
            assert_eq!(Command::decode(&command.encode()).unwrap(), command);
        }
        for code in ["sundering.0", "sundering.8", "sundering.9", "sundering.1x"] {
            assert!(Command::decode(code).is_err());
        }
    }

    #[test]
    fn devlin_reuses_the_hand_in_slot_and_requires_room_for_all_rewards() {
        let mut book = Book::default();
        book.sundering = Calatin;
        let mut bag = add(&Inventory::default(), HEART);
        for _ in 1..BAG_SLOTS - 2 {
            bag = add(&bag, 0x47001583);
        }
        let first = bag.high_water() + 1;
        let (items, changes, next) = plan(&book, &bag, Heart, first).unwrap();
        assert_eq!(changes.len(), 1);
        let mut result = bag.clone();
        for command in items {
            result = result.apply(&command).unwrap();
        }
        assert_eq!(result.available_slots(), 0);
        assert!(shelter::owned(&result, HEART).is_none());
        assert_eq!(drop(&next, &result, WORKER), Some(EYE));
        assert!(plan(&next, &result, Heart, result.high_water() + 1).is_err());
        for _ in 0..2 {
            bag = add(&bag, 0x47001583);
            assert!(plan(&book, &bag, Heart, bag.high_water() + 1).is_err());
            assert_eq!(shelter::owned(&bag, HEART), Some(ITEM_NAMESPACE + 1));
        }
    }
}
