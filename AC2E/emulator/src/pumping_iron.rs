//! 40000330. January 2017 captures 1485657679 and 1484337616.
//! A pi1 transaction replays the level, item exchange and quest as one action.
use crate::{
    inventory::{Command, Inventory, Item, Location},
    quests::Book,
    windmill::MILLER,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};

pub const QUEST: u32 = 0x40000330;
pub const JOMER: u32 = 0x47002884;
pub const WELL: u32 = 0x4700288b;
pub const BROKEN: u32 = 0x47002898;
pub const REPAIRED: u32 = 0x4700288c;
pub const FERROUS: u32 = 0x470019da;
pub const GEM: u32 = 0x470022ec;
pub const SITE: u64 = 0x8140d500470019da;
pub const REPEAT: u64 = 518400;
const MAX_XP: u64 = 6_352_899;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub phase: u32,
    pub started: u64,
    pub completed: u64,
    pub xp: u64,
    last_action: u64,
    collected: bool,
}

impl State {
    pub fn guidance(&self) -> String {
        match self.phase {
            1 => "Try to repair the Olvidan Well next to Jomer.".into(),
            2 => "Give the Broken Pump Mechanism to the Miller of Kehan at 42.6N, 11.2E.".into(),
            3 => "Give one Ferrous Pyreal to the Miller. Look for a ground deposit near 8.2N, 1.6E in Prosper Marches.".into(),
            4 => "Give one Anthracite Gem to the Miller. Gather eight Withered Blossoms in Naderu Greenwood. Take them to the Shrine of Black Mother Earth. Trade the Scented Blossom to the Outcast Wasp Queen, then visit Digger 'Dillo Mama and the Grutt Gourmand.".into(),
            5 => "Return the Repaired Pump Mechanism to the Olvidan Well at 18.1S, 18.3W.".into(),
            6 => "Report your success to Jomer Olvidan.".into(),
            7 => format!("You repaired the Olvidan Well and earned {} experience. You may repeat this quest after six days.", self.xp),
            _ => "Speak with Jomer Olvidan at level 40.".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Jomer,
    Well,
    Gather,
    Give { recipient: u32, item: u64 },
}
impl Action {
    pub fn encode(self) -> String {
        serde_json::to_string(&self).unwrap()
    }
    pub fn decode(s: &str) -> io::Result<Self> {
        serde_json::from_str(s).map_err(io::Error::other)
    }
}

fn bad(message: &str) -> io::Error {
    io::Error::other(message)
}

pub fn validate(
    dat: &mut crate::dat::Dat,
) -> io::Result<BTreeMap<u32, crate::inventory_request::Metadata>> {
    let mut meta = BTreeMap::new();
    for (id, visual, physical) in [
        (BROKEN, 0x1f000f1c, 0x47000261),
        (REPAIRED, 0x1f000f1c, 0x47000261),
        (FERROUS, 0x1f001020, 0x47001b5d),
    ] {
        for did in [id, visual, physical, 0x81000000 | (id & 0xffffff)] {
            dat.read(did)?;
        }
        meta.insert(
            id,
            crate::inventory_request::Metadata {
                implement: None,
                icon: 0,
                physical,
                equipment: None,
            },
        );
    }
    let quest = dat.read(0x6f002c7c)?;
    if quest.get(104..108) != Some(QUEST.to_le_bytes().as_slice()) {
        return Err(bad("Unexpected Pumping Iron quest identity"));
    }
    Ok(meta)
}

pub struct Plan {
    pub quests: Book,
    pub items: Vec<Command>,
    pub rewards: Vec<crate::progression::Command>,
}

fn grant(bag: &Inventory, definition: u32, id: u64) -> io::Result<Command> {
    let slot = bag
        .free_slot()
        .ok_or_else(|| bad("Make room in your backpack for the pump quest."))?;
    Ok(Command::Grant(Item {
        id,
        definition,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: 0,
        visual: if definition == FERROUS {
            0x1f001020
        } else {
            0x1f000f1c
        },
        location: Location::Bag(slot),
        roll: None,
    }))
}

pub fn plan(
    book: &Book,
    bag: &Inventory,
    level: u16,
    action: Action,
    first: u64,
    time: u64,
) -> io::Result<Plan> {
    if level < 40 {
        return Err(bad("Reach level 40 to help Jomer Olvidan."));
    }
    if time == 0 || time < book.pump.last_action || !bag.dense_bags() {
        return Err(bad("Invalid Pumping Iron time or inventory"));
    }
    let mut quests = book.clone();
    let state = &mut quests.pump;
    let mut items = Vec::new();
    let mut rewards = Vec::new();
    match action {
        Action::Jomer
            if state.phase == 0
                || state.completed > 0 && time.saturating_sub(state.completed) >= REPEAT =>
        {
            *state = State {
                phase: 1,
                started: time,
                ..State::default()
            };
        }
        Action::Jomer if state.phase == 6 => {
            state.phase = 7;
            state.completed = time;
            state.xp = (crate::progression::quest_level_span(level) / 10).min(MAX_XP);
            rewards.push(crate::progression::Command::AwardXp(state.xp));
        }
        Action::Well if state.phase == 1 => {
            items.push(grant(bag, BROKEN, first)?);
            state.phase = 2;
        }
        Action::Gather
            if state.phase == 3
                && !state.collected
                && !bag.items().any(|i| i.definition == FERROUS) =>
        {
            items.push(grant(bag, FERROUS, first)?);
            state.collected = true;
        }
        Action::Give { recipient, item } => {
            let expected = match (state.phase, recipient) {
                (2, MILLER) => BROKEN,
                (3, MILLER) => FERROUS,
                (4, MILLER) => GEM,
                (5, WELL) => REPAIRED,
                _ => return Err(bad(&state.guidance())),
            };
            let held = bag
                .items()
                .find(|i| {
                    i.id == item
                        && i.definition == expected
                        && matches!(i.location, Location::Bag(_))
                        && i.quantity > 0
                })
                .ok_or_else(|| bad(&state.guidance()))?;
            let mut after = bag.clone();
            let mut next = first;
            if held.quantity > 1 {
                // The Miller takes one, retaining the original stack and slot.
                let split = Command::Split {
                    item,
                    new_id: first,
                    quantity: 1,
                    destination: bag
                        .free_slot()
                        .ok_or_else(|| bad("Make room for the repaired pump."))?,
                };
                after = after.apply(&split).map_err(io::Error::other)?;
                items.push(split);
                next = next
                    .checked_add(1)
                    .ok_or_else(|| bad("Pump identity overflow"))?;
            }
            let take = Command::ConsumeDense {
                item: if held.quantity > 1 { first } else { item },
            };
            after = after.apply(&take).map_err(io::Error::other)?;
            items.push(take);
            if expected == GEM {
                items.push(grant(&after, REPAIRED, next)?);
            }
            state.phase += 1;
        }
        _ => return Err(bad(&state.guidance())),
    }
    state.last_action = time;
    Ok(Plan {
        quests,
        items,
        rewards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_gem_keeps_the_stack_and_a_replayed_gift_cannot_spend_another() {
        let mut book = Book::default();
        book.pump.phase = 4;
        book.pump.started = 1;
        let id = crate::inventory::ITEM_NAMESPACE + 1;
        let gem = Item {
            id,
            definition: GEM,
            quantity: 8,
            stack_limit: 10,
            location: Location::Bag(0),
            visual: 0x1f00126d,
            equipment_mask: 0,
            roll: None,
        };
        let bag = Inventory::default().apply(&Command::Grant(gem)).unwrap();
        let gift = Action::Give {
            recipient: MILLER,
            item: id,
        };
        let p = plan(&book, &bag, 42, gift, id + 1, 100).unwrap();
        let after = p
            .items
            .iter()
            .try_fold(bag.clone(), |bag, item| bag.apply(item))
            .unwrap();
        assert!(
            after
                .items()
                .any(|i| i.id == id && i.quantity == 7 && i.location == Location::Bag(0))
        );
        assert!(
            after
                .items()
                .any(|i| i.id == id + 2 && i.definition == REPAIRED)
        );
        assert!(plan(&p.quests, &after, 42, gift, id + 3, 101).is_err());
        assert!(
            plan(
                &book,
                &bag,
                42,
                Action::Give {
                    recipient: WELL,
                    item: id
                },
                id + 1,
                100
            )
            .is_err()
        );
        let mut full = bag;
        for n in 1..crate::inventory::BAG_SLOTS {
            full = full
                .apply(&grant(&full, FERROUS, id + u64::from(n)).unwrap())
                .unwrap();
        }
        assert!(plan(&book, &full, 42, gift, full.high_water() + 1, 100).is_err());
        assert!(full.items().any(|i| i.id == id && i.quantity == 8));
    }

    #[test]
    fn captured_rewards_cooldown_and_no_early_repair() {
        let mut book = Book::default();
        let bag = Inventory::default();
        let first = crate::inventory::ITEM_NAMESPACE + 1;
        assert!(plan(&book, &bag, 39, Action::Jomer, first, 1).is_err());
        assert!(plan(&book, &bag, 42, Action::Well, first, 1).is_err());
        assert!(plan(&book, &bag, 42, Action::Gather, first, 1).is_err());
        book.pump.phase = 6;
        book.pump.started = 10;
        for (level, xp) in [(42, 2_707_670), (45, 6_352_899), (50, 6_352_899)] {
            let p = plan(&book, &bag, level, Action::Jomer, first, 100).unwrap();
            assert_eq!(p.quests.pump.xp, xp);
            assert!(plan(&p.quests, &bag, level, Action::Jomer, first, 99 + REPEAT).is_err());
            let repeat = plan(&p.quests, &bag, level, Action::Jomer, first, 100 + REPEAT).unwrap();
            assert_eq!(repeat.quests.pump.phase, 1);
            assert!(repeat.rewards.is_empty());
        }
    }
}
