//! Native 7230 pickup quests. Keep the quest flag separate from the item's
//! identity: the two trophies are returned after the Give on the same IID.
use super::{Action, Book, Command, Inventory, Item, Location, Plan, Reward, Run, State, bad, job};
use std::io;
#[path = "island_quests.rs"]
mod chain;
pub use chain::*;

pub const MANIA: u32 = 0x80000324;
pub const JOURNAL: u32 = 0x80000344;
pub const STING: u32 = 0x80000342;
pub const POLAURI: u32 = 0x4700462f;
pub const REKEMEUA: u32 = 0x470045dd;
pub const SHRINE: u32 = 0x47004658;
pub const CHEST: u32 = 0x4700460a;
pub const CHEST_INSTANCE: u64 = 0x8140d70300000006;
pub const DEACON_POINT: u64 = 0x8140d70300000003;
pub const DEACON: u32 = 0x470045ff;
pub const MASTER: u32 = 0x47004614;
pub const AMULET: u32 = 0x470045b9;
pub const NEST: u32 = 0x470045e8;
pub const KEY: u32 = 0x47004609;
pub const BOOK: u32 = 0x470045e7;
pub const RETRY: u64 = 6 * 86400;

pub fn item(definition: u32, id: u64, slot: u16) -> Item {
    let (visual, equipment_mask) = match definition {
        AMULET | SHINY | LASHER_COLLAR => (0x1f000f1c, 1024),
        ARROW | JADE | MUCOR_CLAW | BLADE | WHEEL | LOST_KEY | NOTE | TRANSLATED | SIEVE
        | SPITTLE | DUST | BUCKET | WATER => (0x1f000f1c, 0),
        REMAINS => (0x1f0001cf, 0),
        TACHI => (0x1f001dca, 64),
        LEFT | RIGHT => (0x1f001300, 192),
        BLOSSOM => (0x1f001275, 0),
        MEAT => (0x1f00104a, 0),
        HONEY => (0x1f00002c, 0),
        NEST => (0x1f001dc7, 64),
        KEY => (0x1f0010d4, 0),
        BOOK => (0x1f0018af, 0),
        _ => unreachable!(),
    };
    Item {
        definition,
        visual,
        equipment_mask,
        id,
        quantity: 1,
        stack_limit: match definition {
            BLOSSOM => 10,
            MUCOR_CLAW => 6,
            REMAINS => 5,
            _ => 1,
        },
        location: Location::Bag(slot),
        roll: None,
    }
}

pub fn sting(i: &Item) -> bool {
    (i.definition, i.visual, i.equipment_mask) == (NEST, 0x1f001dc7, 64)
}

pub fn wielded(bag: &Inventory) -> bool {
    bag.items()
        .any(|i| i.location == Location::Equipped(64) && sting(i))
}

// 150 damage at 20% variance. Use the same inclusive roll as cache weapons.
pub fn damage(unit: f64) -> u32 {
    120 + ((unit * 31.) as u32).min(30)
}

pub fn health_factor(bag: &Inventory) -> f32 {
    // Exultant Pain, 0x30106 multiply. Combine before rounding the tick.
    if wielded(bag) { 1.8 } else { 1. }
}

pub fn target(d: u32) -> bool {
    accepts(d) || matches!(d, POLAURI | SHRINE | REKEMEUA | CHEST)
}

pub fn trophy(d: u32) -> bool {
    matches!(d, AMULET | NEST)
}

pub fn returns(npc: u32, d: u32) -> bool {
    retained(npc, d) || matches!((npc, d), (POLAURI, AMULET) | (REKEMEUA, NEST))
}

fn active(book: &Book, quest: u32, now: u64) -> Option<&Run> {
    book.0.get(&quest).filter(|r| r.active(job(quest), now))
}

pub fn unlocked(book: &Book, now: u64) -> bool {
    active(book, JOURNAL, now).is_some_and(|r| r.helper == 1)
}

// 0x80000347, status CanBeBestowed, is a hidden pickup objective, not
// the journal ID. Approximate its once-per-run check with the saved helper.
pub fn can_take_sting(book: &Book, bag: &Inventory, now: u64) -> bool {
    active(book, STING, now).is_some_and(|r| r.phase == 2 && r.helper == 0)
        && !bag.items().any(|i| i.definition == NEST)
}

fn start(book: &mut Book, id: u32, now: u64) -> io::Result<()> {
    if !book.eligible(job(id), now) {
        return Err(bad("This quest is not yet available again."));
    }
    book.0.insert(
        id,
        Run {
            started: now,
            phase: 1,
            ..Run::default()
        },
    );
    Ok(())
}

pub fn plan(
    old: &State,
    bag: &Inventory,
    level: u16,
    action: Action,
    first: u64,
    now: u64,
) -> io::Result<Plan> {
    if matches!(action, Action::AssembleTachi(_) | Action::VisitEhrietawa { .. })
        || matches!(action, Action::Use(d) | Action::Give{npc:d,..} if accepts(d))
        || matches!(action, Action::Use(POLAURI) if active(&old.lessons, ANCIENT, now).is_some())
    {
        return chain::exchange(old, bag, level, action, first, now);
    }
    let mut state = old.clone();
    let book = &mut state.lessons;
    let mut items = vec![];
    let mut rewards = vec![];
    let grant = |d| -> io::Result<Command> {
        let slot = bag
            .free_slot()
            .ok_or_else(|| bad("Make room in your backpack."))?;
        Ok(Command::Grant(item(d, first, slot)))
    };
    let has = |d| bag.items().any(|i| i.definition == d);
    match action {
        Action::Use(POLAURI) => {
            if level < 25 {
                return Err(bad("Reach level 25 to help Polauri."));
            }
            if active(book, MANIA, now).is_some() {
                return Err(bad("Bring the Ancient Temple Amulet to Polauri."));
            }
            start(book, MANIA, now)?;
            if has(AMULET) {
                book.0.get_mut(&MANIA).unwrap().phase = 2;
            }
        }
        Action::Use(REKEMEUA) => {
            if level < 26 {
                return Err(bad("Reach level 26 to help Rekemeua."));
            }
            if let Some(r) = active(book, JOURNAL, now) {
                if r.phase != 1 {
                    return Err(bad("Return the Mysterious Book to Rekemeua."));
                }
                if !has(KEY) {
                    items.push(grant(KEY)?);
                }
                book.0.get_mut(&JOURNAL).unwrap().phase = 2;
            } else if let Some(r) = active(book, STING, now) {
                if r.phase != 1 {
                    return Err(bad("Bring The Exultant Sting to Rekemeua."));
                }
                book.0.get_mut(&STING).unwrap().phase = 2;
            } else if book
                .0
                .get(&JOURNAL)
                .is_some_and(|r| r.ended != 0 && r.phase != 0)
                && book.eligible(job(STING), now)
            {
                start(book, STING, now)?;
            } else {
                start(book, JOURNAL, now)?;
            }
        }
        Action::Give {
            npc,
            item: id,
            amount: 1,
        } => {
            let held = bag
                .items()
                .find(|i| i.id == id && matches!(i.location, Location::Bag(_)))
                .ok_or_else(|| bad("Offer the item from your backpack."))?;
            let quest = match (npc, held.definition) {
                (CHEST, KEY) | (REKEMEUA, BOOK) => JOURNAL,
                (REKEMEUA, NEST) => STING,
                (POLAURI, AMULET) => MANIA,
                _ => return Err(bad("This is not the requested item.")),
            };
            let run = book
                .0
                .get_mut(&quest)
                .filter(|r| r.active(job(quest), now) && r.phase == 2)
                .ok_or_else(|| bad("You do not have the required active objective."))?;
            if npc == CHEST {
                if run.helper != 0 {
                    return Err(bad("The Battered Chest has already been unlocked."));
                }
                run.helper = 1;
            } else {
                if quest == JOURNAL && run.helper != 2 {
                    return Err(bad("Recover the book from the Battered Chest."));
                }
                run.ended = now;
                rewards.push(Reward::AwardXp(job(quest).xp));
                if quest == MANIA && book.eligible(job(ANCIENT), now) {
                    start(book, ANCIENT, now)?;
                }
            }
            if !returns(npc, held.definition) {
                items.push(Command::ConsumeStackDense {
                    item: id,
                    quantity: 1,
                });
            }
        }
        Action::IslandTake(d) => {
            match d {
                NEST if can_take_sting(book, bag, now) => {
                    book.0.get_mut(&STING).unwrap().helper = 1
                }
                NOTE if orders_run(book, now).is_some() && !has(NOTE) && !has(TRANSLATED) => {}
                BOOK if unlocked(book, now) => book.0.get_mut(&JOURNAL).unwrap().helper = 2,
                AMULET if !has(AMULET) => {
                    if let Some(run) = book.0.get_mut(&MANIA).filter(|r| r.active(job(MANIA), now))
                    {
                        run.phase = 2;
                    }
                }
                _ => return Err(bad("This quest item is no longer available.")),
            }
            items.push(grant(d)?);
        }
        _ => return Err(bad("That interaction is unavailable.")),
    }
    Ok(Plan {
        state,
        items,
        rewards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: u64 = crate::inventory::ITEM_NAMESPACE + 1;

    #[test]
    fn mania_pickup_is_atomic_and_completion_is_not_repeatable() {
        let empty = Inventory::default();
        let begin = |level| {
            plan(
                &State::default(),
                &empty,
                level,
                Action::Use(POLAURI),
                ID,
                50,
            )
        };
        assert!(begin(24).is_err());
        let old = begin(25).unwrap().state;
        let take = Action::IslandTake(AMULET);
        let mut full = empty.clone();
        for slot in 0..crate::inventory::BAG_SLOTS {
            full = full
                .apply(&Command::Grant(item(BOOK, ID + u64::from(slot), slot)))
                .unwrap();
        }
        assert!(plan(&old, &full, 25, take, ID + 1000, 51).is_err());
        assert_eq!(old.lessons.0[&MANIA].phase, 1);
        let acquired = plan(&old, &empty, 25, take, ID, 51).unwrap();
        let bag = empty.apply(&acquired.items[0]).unwrap();
        assert_eq!(acquired.state.lessons.0[&MANIA].phase, 2);
        assert!(plan(&acquired.state, &bag, 25, take, ID + 1, 52).is_err());
        let give = Action::Give {
            npc: POLAURI,
            item: ID,
            amount: 1,
        };
        assert!(plan(&acquired.state, &bag, 25, give, ID + 1, 50 + 86400).is_err());
        let done = plan(&acquired.state, &bag, 25, give, ID + 1, 52).unwrap();
        assert!(done.items.is_empty());
        assert!(matches!(done.rewards.as_slice(), [Reward::AwardXp(170000)]));
        assert!(plan(&done.state, &bag, 25, give, ID + 1, 53).is_err());
        assert!(!done.state.lessons.eligible(job(MANIA), 52 + RETRY - 1));
        assert!(done.state.lessons.eligible(job(MANIA), 52 + RETRY));
    }

    #[test]
    fn sting_pickup_and_exultant_pain_follow_their_own_lifetimes() {
        let mut state = State::default();
        let empty = Inventory::default();
        let take = Action::IslandTake(NEST);
        assert!(plan(&state, &empty, 26, take, ID, 10).is_err());
        start(&mut state.lessons, STING, 10).unwrap();
        assert!(!can_take_sting(&state.lessons, &empty, 10));
        let active = plan(&state, &empty, 26, Action::Use(REKEMEUA), ID, 11)
            .unwrap()
            .state;
        let acquired = plan(&active, &empty, 26, take, ID, 12).unwrap();
        assert!(!can_take_sting(&acquired.state.lessons, &empty, 13));
        let bag = empty.apply(&acquired.items[0]).unwrap();
        assert_eq!(health_factor(&bag), 1.);
        let held = bag.apply(&Command::Wear { item: ID, slot: 64 }).unwrap();
        assert_eq!(health_factor(&held), 1.8);
        assert_eq!((damage(0.), damage(0.5), damage(1.)), (120, 135, 150));
        assert_eq!(
            health_factor(&held.apply(&Command::Unequip { item: ID }).unwrap()),
            1.
        );
    }
}
