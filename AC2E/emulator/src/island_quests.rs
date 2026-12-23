//! Island quests. The Ikeras and Hakata hunts also exist on Legions.
use super::*;
pub const ANCIENT: u32 = 0x8000031c;
pub const INTERDICTION: u32 = 0x8000031e;
pub const PUNISHMENT: u32 = 0x80000321;
pub const ORDERS: u32 = 0x80000348;
pub const GLISSNA: u32 = 0x80000385;
pub const CROP: u32 = 0x80000346;
pub const FLOWERS: u32 = 0x80000343;
pub const ASSHMAK: u32 = 0x80000377;
pub const BRAVEST: u32 = 0x80000374;
pub const CUNNING: u32 = 0x80000376;
pub const KERANUA: u32 = 0x47004631;
pub const AKKILEA: u32 = 0x47001a98;
pub const ARIATAH: u32 = 0x47004646;
pub const TUAMOA: u32 = 0x47002797;
pub const DERU: u32 = 0x4700089a;
pub const SANDUTO: u32 = 0x47004702;
pub const KOMEUA: u32 = 0x470045d0;
pub const KAHUAWA: u32 = 0x470046ab;
pub const DUELIST: u32 = 0x470046a9;
pub const GRUU: u32 = 0x470046ad;
pub const SIEVE: u32 = 0x470046c9;
pub const KOMLUK: u32 = 0x470046aa;
pub const SHENUA: u32 = 0x470046ac;
pub const GEYSER: u32 = 0x47001aaf;
pub const SHINY: u32 = 0x470045be;
pub const NOTE: u32 = 0x470045ba;
pub const TRANSLATED: u32 = 0x47004633;
pub const HONEY: u32 = 0x470045e9;
pub use crate::nature_gathering::BLOSSOM;
pub const SPITTLE: u32 = 0x470046a3;
pub const DUST: u32 = 0x470046a6;
pub const BUCKET: u32 = 0x470046a7;
pub const WATER: u32 = 0x470046a8;
pub const LEFT: u32 = 0x470046a4;
pub const RIGHT: u32 = 0x470046a5;
pub const REVOKE: u32 = 0x80000360;
pub const HEBIAN: u32 = 0x80000363;
pub const LIN: u32 = 0x80000364;
pub const BAISHI: u32 = 0x8000038d;
pub const MARSH: u32 = 0x800000ca;
pub const AWARO: u32 = 0x800000b6;
pub const TREATS: u32 = 0x80000379;
pub const MISSING: u32 = 0x8000037a;
pub const JEPAURI: u32 = 0x470045ce;
pub const SEUNAWA: u32 = 0x47004678;
pub const HEBIAN_SPIRIT: u32 = 0x4700467b;
pub const UNEARTHED: u32 = 0x4700467d;
pub const BURIGAWA: u32 = 0x47004682;
pub const LIN_SPIRIT: u32 = 0x47004681;
pub const DECREPIT: u32 = 0x47004698;
pub const LEZAWA: u32 = 0x4700469b;
pub const BAISHI_SPIRIT: u32 = 0x47004699;
pub const FORSAKEN: u32 = 0x470046e0;
pub const BARTHOLIS: u32 = 0x4700470d;
pub const DEN: u32 = 0x4700470e;
pub const SCRAPS: u32 = 0x47004711;
pub const BALTOR: u32 = 0x4700430a;
pub const XAMITA: u32 = 0x470042f4;
pub const BLADE: u32 = 0x4700467c;
pub const WHEEL: u32 = 0x47004688;
pub const LOST_KEY: u32 = 0x47004687;
pub const MEAT: u32 = 0x47001bc0;
pub const ULU: u32 = 0x800000c8;
pub const FAISI: u32 = 0x800000c9;
pub const YANSHI: u32 = 0x8000038f;
pub const COLLAR: u32 = 0x8000037b;
pub const SISTER: u32 = 0x47004308;
pub const EHRIETAWA: u32 = 0x470046de;
pub const SHAMAN_CACHE: u32 = 0x470046e1;
pub const HIGH_SHAMAN: u32 = 0x470046e2;
pub const JADE: u32 = 0x47004685;
pub const MUCOR_CLAW: u32 = 0x4700470f;
pub const LASHER_COLLAR: u32 = 0x47004710;
pub const REMAINS_JOB: u32 = 0x8000035e;
pub const ANDAURI: u32 = 0x47004637;
pub const GRAVE: u32 = 0x47004649;
pub const REMAINS: u32 = 0x4700464a;
pub const TOU: u32 = 0x8000038e;
pub const SAPPER: u32 = 0x470046e9;
pub const DUSTY: u32 = 0x470046ea;
pub const ARROW: u32 = 0x47004686;
pub const TACHI: u32 = 0x470046ed;
pub const ASSEMBLE: u32 = 0x6f00603f;
pub const RELICS: [u32; 5] = [BLADE, WHEEL, LOST_KEY, JADE, ARROW];
pub const ITEMS: &[u32] = &[
    REMAINS,
    ARROW,
    TACHI,
    JADE,
    MUCOR_CLAW,
    LASHER_COLLAR,
    BLADE,
    WHEEL,
    LOST_KEY,
    MEAT,
    SHINY,
    NOTE,
    TRANSLATED,
    HONEY,
    BLOSSOM,
    SPITTLE,
    DUST,
    BUCKET,
    WATER,
    LEFT,
    RIGHT,
    SIEVE,
];

// These quests use the same persisted lesson runs and native Give receipts
// as the trophy quests. The trainer gate lives in lessons::target.
pub const SCOUT: u32 = 0x470045fd;
// Honey Goodness (44fe) and Moarsman Vim (45e4) in both 7230 tables.
pub const HONEY_HEALTH: u32 = 250;
pub const VIM_VIGOR: u32 = 50;
pub fn shiny_worn(bag: &Inventory) -> bool {
    bag.items().any(|i| {
        i.definition == SHINY
            && i.visual == 0x1f000f1c
            && i.equipment_mask == 1024
            && i.location == Location::Equipped(1024)
    })
}
pub fn peaceful(d: u32, bag: &Inventory) -> bool {
    matches!(d,0x470007be|0x470007bf|0x4700081d|0x4700081e|0x47001024|0x47001025|
        0x47001049|0x470012a7|0x470012a8|0x470013b5|0x470016ca|0x47001815|
        0x47002fd0..=0x47002fd2|0x47003ab7..=0x47003abb|0x470045ff)
        && shiny_worn(bag)
}
pub fn lasher_collar(i: &Item) -> bool {
    i.definition == LASHER_COLLAR && i.visual == 0x1f000f1c && i.equipment_mask == 1024
}
pub fn claw(i: &Item) -> bool {
    matches!(i.definition, LEFT | RIGHT) && i.visual == 0x1f001300 && i.equipment_mask == 192
}
pub fn earned_claws(book: &Book) -> bool {
    finished(book, CUNNING)
}
pub fn main_claw(bag: &Inventory) -> bool {
    bag.items()
        .any(|i| i.location == Location::Equipped(64) && claw(i))
}
pub fn claw_damage(roll: f64) -> u32 {
    // 155 max, 25% variance for each weapon contact.
    (155. * (0.75 + roll.clamp(0., 1.) * 0.25)).round() as u32
}
// The per-weapon modifiers 41000327 and 41000328 are both 1.10.
// Each attack hook selects its own equipped weapon. A reward's name
// identifies its family bonus, independent of the hand holding it.
pub fn paired_claws(bag: &Inventory) -> Option<[u64; 2]> {
    let held = |slot| bag.items().find(|i| i.location == Location::Equipped(slot) && claw(i));
    Some([held(64)?.id, held(128)?.id])
}

pub fn claw_hit(bag: &Inventory, slot: u16, family: u32, roll: f64) -> u32 {
    let damage = claw_damage(roll);
    if bag.items().any(|i| {
        i.location == Location::Equipped(slot)
            && claw(i)
            && matches!((i.definition, family), (LEFT, 2) | (RIGHT, 3))
    }) {
        (damage * 11 + 5) / 10
    } else {
        damage
    }
}
pub fn accepts(d: u32) -> bool {
    matches!(
        d,
        SISTER
            | ANDAURI
            | GRAVE
            | DUSTY
            | EHRIETAWA
            | SHAMAN_CACHE
            | JEPAURI
            | SEUNAWA
            | HEBIAN_SPIRIT
            | UNEARTHED
            | BURIGAWA
            | LIN_SPIRIT
            | DECREPIT
            | LEZAWA
            | BAISHI_SPIRIT
            | FORSAKEN
            | BARTHOLIS
            | DEN
            | SCRAPS
            | BALTOR
            | XAMITA
            | KERANUA
            | AKKILEA
            | ARIATAH
            | TUAMOA
            | DERU
            | SANDUTO
            | KOMEUA
            | KAHUAWA
            | GRUU
            | SIEVE
            | KOMLUK
            | SHENUA
            | GEYSER
    )
}
pub fn retained(n: u32, d: u32) -> bool {
    matches!(
        (n, d),
        (EHRIETAWA, JADE | ARROW)
            | (SEUNAWA | BURIGAWA, BLADE)
            | (BURIGAWA, WHEEL)
            | (LEZAWA, LOST_KEY)
            | (TUAMOA, AMULET | SHINY)
            | (KERANUA, NOTE | TRANSLATED)
    )
}
pub fn guidance(id: u32, r: &Run) -> Option<String> {
    let phase = r.phase;
    Some(
        match id {
            REMAINS_JOB => {
                if phase == 1 {
                    "Give five Ero-Bal Remains to the Tumerok Grave southwest of Zu (10.5N, 68.0E)."
                } else {
                    "Report back to Shi Andauri in Zu."
                }
            }
            TOU => match phase {
                1 => "Defeat the Slithis Life Sapper in the Tou-Tou Lighthouse Catacombs.",
                2 => "Retrieve the Broken Arrow from the Dusty Chest.",
                3 => "Show the Broken Arrow to Shi Ehrietawa in Zu.",
                _ => "Use the five artifacts to assemble Ben Ten's Tachi.",
            },
            ULU | FAISI | REVOKE | MARSH | AWARO => {
                let mob = match id {
                    ULU => "Ulu Sclavus",
                    FAISI => "Faisi Sclavus",
                    REVOKE => "Rea-bal",
                    AWARO => "Awaro-bal",
                    _ => "Marsh Armoredillos",
                };
                return Some(if phase < 11 {
                    format!("Defeat {mob} ({}/10).", phase - 1)
                } else {
                    format!("Report to {}.", job(id).trainer())
                });
            }
            HEBIAN => match phase {
                1 => "Find the Restless Spirit in Hebian-To.",
                2 => "Search the Unearthed Chest.",
                _ => "Show the Rusty Blade to Shi Seunawa.",
            },
            LIN => match phase {
                1 => "Find the Restless Spirit in Lin.",
                2 => return Some(format!("Defeat Listris Nefane ({}/5).", r.helper)),
                3 => "Search the Decrepit Chest.",
                _ => "Show the Muddy Wheel to Shi Burigawa.",
            },
            BAISHI => match phase {
                1 => "Find the Restless Spirit in Baishi.",
                2 => "Enter the cellar near the spirit and search the Forsaken Chest.",
                _ => "Show the Lost Key to Shi Lezawa.",
            },
            YANSHI => match phase {
                1 => "Defeat the Burun High Shaman in Blackmire.",
                2 => "Search the High Shaman's Cache.",
                _ => "Show the Aged Jade to Shi Ehrietawa.",
            },
            COLLAR => match phase {
                1 => {
                    return Some(format!(
                        "Bring Mucor Claws from Degenerate Mucors to Bartholis ({}/6).",
                        r.partial[0]
                    ))
                }
                2 => return Some(format!("Defeat Devolved Mucors ({}/15).", r.helper)),
                _ => "Return to Bartholis.",
            },
            TREATS => "Give Olthoi Grub Meat to Bartholis in Ankoro.",
            MISSING => match phase {
                1 => "Search the Shady Den for Scraps.",
                2 => "Report back to Bartholis.",
                _ => "Speak to Scraps beside Bartholis.",
            },
            ANCIENT => match phase {
                1 => "Show the Ancient Temple Amulet to Tuamoa.",
                2 => "Give the amulet to the Great Deru Shrine.",
                3 => "Show the Shiny Temple Amulet to Tuamoa.",
                _ => "Return to Polauri.",
            },
            INTERDICTION | PUNISHMENT if phase < 21 => {
                return Some(format!("Defeat Burun Scouts ({}/20).", phase - 1))
            }
            INTERDICTION | PUNISHMENT => "Report to Keranua.",
            ORDERS => match phase {
                1 => "Bring the Burun Orders to Akkilea.",
                2 => "Show the translated orders to Keranua.",
                _ => "Take the translated orders to Ariatah.",
            },
            GLISSNA if phase < 11 => {
                return Some(format!("Defeat Glissna Nefane ({}/10).", phase - 1))
            }
            GLISSNA => "Report to Sanduto.",
            CROP if phase < 11 => return Some(format!("Defeat Ulu Sclavus ({}/10).", phase - 1)),
            CROP => "Return to Komeua.",
            FLOWERS => {
                return Some(format!(
                "Gather Withered Blossoms from Flowering Bushes and give them to Komeua ({}/10).",
                r.partial[0]
            ))
            }
            ASSHMAK => match phase {
                1 => "Speak to Subchieftan Gruu again.",
                2 => "Find and use the Sieve of Asshmak.",
                _ => "Take the Sieve of Asshmak to Subchieftan Gruu.",
            },
            BRAVEST if phase == 1 => {
                return Some(format!("Defeat Marsh Armoredillos ({}/10).", r.helper))
            }
            BRAVEST if phase == 4 => "Defeat Shi Kahuawa in the arena.",
            BRAVEST => "Speak to Shi Kahuawa.",
            CUNNING => match phase {
                1 => "Find Shenua.",
                2 => {
                    "Fill Shenua's Empty Bucket at the Atolu Geyser and bring the water to Shenua."
                }
                3 => "Bring the Bag of Fang Dust to Shenua.",
                _ => "Bring Asshmak Spittle to Shenua.",
            },
            _ => return None,
        }
        .into(),
    )
}

pub fn kill(book: &mut Book, d: u32, now: u64) {
    // One Marsh Armoredillo can credit both Baltor and Shi Kahuawa.
    let hunt = match d {
        0x470007c9 | 0x47000f92 | 0x47001016 => Some(ULU),
        0x470007ca | 0x47000899 => Some(FAISI),
        0x4700101a => Some(MARSH),
        0x47001019 => Some(REVOKE),
        0x47000823 => Some(AWARO),
        _ => None,
    };
    if let Some(id) = hunt {
        if let Some(r) = book
            .0
            .get_mut(&id)
            .filter(|r| r.active(job(id), now) && r.phase < 11)
        {
            r.phase += 1;
        }
    }
    if d == SAPPER {
        if let Some(run) = book
            .0
            .get_mut(&TOU)
            .filter(|r| r.active(job(TOU), now) && r.phase == 1)
        {
            run.phase = 2;
        }
    }
    if d == HIGH_SHAMAN {
        if let Some(r) = book
            .0
            .get_mut(&YANSHI)
            .filter(|r| r.active(job(YANSHI), now) && r.phase == 1)
        {
            r.phase = 2;
        }
    }
    if let Some((id, count)) = match d {
        0x4700101c => Some((LIN, 5)),
        0x4700102b => Some((COLLAR, 15)),
        _ => None,
    } {
        if let Some(r) = book
            .0
            .get_mut(&id)
            .filter(|r| r.active(job(id), now) && r.phase == 2)
        {
            r.helper += 1;
            if r.helper == count {
                r.phase = 3;
            }
        }
    }
    let (id, limit) = match d {
        SCOUT if active(book, INTERDICTION, now).is_some() => (INTERDICTION, 21),
        SCOUT => (PUNISHMENT, 21),
        0x4700103d => (GLISSNA, 11),
        0x470007c9 | 0x47000f92 | 0x47001016 => (CROP, 11),
        0x4700101a | DUELIST => (BRAVEST, 5),
        _ => return,
    };
    if let Some(r) = book
        .0
        .get_mut(&id)
        .filter(|r| r.active(job(id), now) && r.phase < limit)
    {
        if id != BRAVEST {
            r.phase += 1
        } else if d == DUELIST && r.phase == 4 {
            r.phase = 5
        } else if d != DUELIST && r.phase == 1 {
            r.helper += 1;
            if r.helper == 10 {
                r.phase = 2;
            }
        }
    }
}

fn finished(book: &Book, id: u32) -> bool {
    book.0
        .get(&id)
        .is_some_and(|r| r.ended != 0 && r.phase != 0)
}
fn offers_tou(book: &Book, bag: &Inventory, now: u64) -> bool {
    finished(book, YANSHI)
        && book.eligible(job(TOU), now)
        && RELICS[..4]
            .iter()
            .all(|d| bag.items().any(|i| i.definition == *d))
}
pub fn assembling(book: &Book) -> bool {
    book.0
        .get(&TOU)
        .is_some_and(|r| r.ended == 0 && r.phase == 4)
}
pub fn ingredient(bag: &Inventory, ordinal: u32, id: u64) -> bool {
    ordinal
        .checked_sub(1)
        .and_then(|i| RELICS.get(i as usize))
        .is_some_and(|&def| {
            bag.items().any(|i| {
                i.id == id
                    && i.definition == def
                    && i.quantity == 1
                    && matches!(i.location, Location::Bag(_))
            })
        })
}
pub fn earned_tachi(book: &Book) -> bool {
    finished(book, TOU)
}
pub fn tachi(i: &Item) -> bool {
    i.definition == TACHI && i.visual == 0x1f001dca && i.equipment_mask == 64
}
pub fn using_tachi(bag: &Inventory) -> bool {
    bag.items()
        .any(|i| i.location == Location::Equipped(64) && tachi(i))
}
pub fn claw_run(book: &Book, now: u64) -> Option<u64> {
    active(book, COLLAR, now)
        .filter(|r| r.phase == 1)
        .map(|r| r.started)
}
pub fn mucor_drop(book: &Book, d: u32, bag: &Inventory, now: u64) -> Option<(Item, u64)> {
    if d != 0x47001028 {
        return None;
    }
    let start = claw_run(book, now)?;
    let held = bag
        .items()
        .filter(|i| i.definition == MUCOR_CLAW)
        .map(|i| i.quantity)
        .sum::<u32>();
    (held + book.0[&COLLAR].partial[0] < 6).then(|| (item(MUCOR_CLAW, 1, 0), start))
}

pub fn meat_run(book: &Book, now: u64) -> Option<u64> {
    active(book, TREATS, now).map(|r| r.started)
}

pub fn grub_drop(book: &Book, d: u32, bag: &Inventory, now: u64) -> Option<(Item, u64)> {
    if !matches!(d, 0x47001c53 | 0x47001f52) || bag.items().any(|i| i.definition == MEAT) {
        return None;
    }
    Some((item(MEAT, 1, 0), meat_run(book, now)?))
}

pub fn orders_run(book: &Book, now: u64) -> Option<u64> {
    if active(book, ORDERS, now).is_some() || finished(book, ORDERS) {
        return None;
    }
    [INTERDICTION, PUNISHMENT].into_iter().find_map(|id| {
        active(book, id, now)
            .filter(|r| r.phase >= 20)
            .map(|r| r.started)
    })
}
pub fn orders_drop(book: &Book, d: u32, bag: &Inventory, now: u64) -> Option<(Item, u64)> {
    // One sample at kill 19. Keep a recovery opportunity through kill 20.
    if d != SCOUT
        || bag
            .items()
            .any(|i| matches!(i.definition, NOTE | TRANSLATED))
    {
        return None;
    }
    Some((item(NOTE, 1, 0), orders_run(book, now)?))
}

fn advance(book: &mut Book, id: u32, phase: u32, now: u64) -> io::Result<&mut Run> {
    let r = book
        .0
        .get_mut(&id)
        .filter(|r| r.active(job(id), now) && r.phase == phase)
        .ok_or_else(|| bad("Check your journal for the current objective."))?;
    r.phase += 1;
    Ok(r)
}
fn finish(
    book: &mut Book,
    id: u32,
    phase: u32,
    now: u64,
    rewards: &mut Vec<Reward>,
) -> io::Result<()> {
    let j = job(id);
    let r = book
        .0
        .get_mut(&id)
        .filter(|r| r.active(j, now) && r.phase == phase)
        .ok_or_else(|| bad("Finish the current objective first."))?;
    r.ended = now;
    rewards.push(Reward::AwardXp(j.xp));
    if j.gold != 0 {
        rewards.push(Reward::AwardGold(j.gold));
    }
    Ok(())
}

pub(super) fn exchange(
    old: &State,
    bag: &Inventory,
    level: u16,
    action: Action,
    first: u64,
    now: u64,
) -> io::Result<Plan> {
    let mut state = old.clone();
    let b = &mut state.lessons;
    let mut items = vec![];
    let mut rewards = vec![];
    let mut grants = vec![];
    let has = |d| bag.items().any(|i| i.definition == d);
    // An unavailable lighthouse must not block a repeat visit for Yanshi.
    let (action, lighthouse_open) = match action {
        Action::VisitEhrietawa { lighthouse_open } => (Action::Use(EHRIETAWA), lighthouse_open),
        action => (action, false),
    };
    match action {
        Action::Use(SISTER) if level >= 25 => {
            if active(b, ULU, now).is_some() {
                finish(b, ULU, 11, now, &mut rewards)?;
            } else if active(b, FAISI, now).is_some() {
                finish(b, FAISI, 11, now, &mut rewards)?;
            } else if level >= 26 && finished(b, ULU) && b.eligible(job(FAISI), now) {
                start(b, FAISI, now)?;
            } else {
                start(b, ULU, now)?;
            }
        }
        Action::Use(ANDAURI) if active(b, REMAINS_JOB, now).is_some() => {
            finish(b, REMAINS_JOB, 2, now, &mut rewards)?;
        }
        Action::Use(ANDAURI) if level >= 22 => start(b, REMAINS_JOB, now)?,
        Action::Use(ANDAURI) => return Err(bad("Return at level 22.")),
        Action::Use(GRAVE) => return Err(bad("Offer five Ero-Bal Remains together.")),
        Action::AssembleTachi(ids) => {
            if !ids
                .iter()
                .enumerate()
                .all(|(i, &id)| ingredient(bag, i as u32 + 1, id))
            {
                return Err(bad("Place each of the five relics in its recipe slot."));
            }
            finish(b, TOU, 4, now, &mut rewards)?;
            for id in ids {
                items.push(Command::ConsumeStackDense {
                    item: id,
                    quantity: 1,
                });
            }
            grants.push(TACHI);
        }
        Action::Use(EHRIETAWA) if level < 31 => {
            return Err(bad("Reach level 31 to search the ruins of Yanshi."));
        }
        Action::Use(LEZAWA) if level < 27 => {
            return Err(bad("Reach level 27 to search the ruins of Baishi."));
        }
        Action::Use(LEZAWA) if !finished(b, LIN) => {
            return Err(bad("Complete the Ruins of Lin first."));
        }
        Action::Use(EHRIETAWA) if !finished(b, BAISHI) => {
            return Err(bad("Complete the Ruins of Baishi first."));
        }
        Action::Use(SISTER | SEUNAWA) if level < 25 => return Err(bad("Return at level 25.")),
        Action::Use(BARTHOLIS) if level < 30 => return Err(bad("Return at level 30.")),
        Action::Use(EHRIETAWA) if active(b, TOU, now).is_some() => {
            return Err(bad("Check your journal for the current Tou-Tou objective."));
        }
        Action::Use(EHRIETAWA) if lighthouse_open && level >= 35 && offers_tou(b, bag, now) => {
            start(b, TOU, now)?;
        }
        Action::Use(EHRIETAWA) => start(b, YANSHI, now)?,
        Action::Use(n @ (JEPAURI | BALTOR | XAMITA)) => {
            let (id, minimum) = match n {
                JEPAURI => (REVOKE, 22),
                BALTOR => (MARSH, 27),
                _ => (AWARO, 31),
            };
            if active(b, id, now).is_some() {
                finish(b, id, 11, now, &mut rewards)?;
            } else if level >= minimum {
                start(b, id, now)?;
            } else {
                return Err(io::Error::other(format!(
                    "Reach level {minimum} to start this hunt."
                )));
            }
        }
        Action::Use(SEUNAWA) if level >= 25 => start(b, HEBIAN, now)?,
        Action::Use(LEZAWA) => start(b, BAISHI, now)?,
        Action::Use(n @ (HEBIAN_SPIRIT | LIN_SPIRIT | BAISHI_SPIRIT)) => {
            let id = match n {
                HEBIAN_SPIRIT => HEBIAN,
                LIN_SPIRIT => LIN,
                _ => BAISHI,
            };
            advance(b, id, 1, now)?;
        }
        Action::Use(n @ (UNEARTHED | DECREPIT | FORSAKEN | SHAMAN_CACHE | DUSTY)) => {
            // These templates gate on quest status 0x10000002/3/2. The
            // recovered item advances its own phase once acquired.
            let (id, phase, relic) = match n {
                UNEARTHED => (HEBIAN, 2, BLADE),
                DECREPIT => (LIN, 3, WHEEL),
                SHAMAN_CACHE => (YANSHI, 2, JADE),
                DUSTY => (TOU, 2, ARROW),
                _ => (BAISHI, 2, LOST_KEY),
            };
            advance(b, id, phase, now)?;
            if !has(relic) {
                grants.push(relic);
            }
        }
        Action::Use(BARTHOLIS) if level >= 30 => {
            if active(b, COLLAR, now).is_some() {
                finish(b, COLLAR, 3, now, &mut rewards)?;
                grants.push(LASHER_COLLAR);
            } else if active(b, MISSING, now).is_some() {
                advance(b, MISSING, 2, now)?;
            } else if finished(b, MISSING)
                && b.0[&MISSING].ended > b.0.get(&COLLAR).map_or(0, |r| r.ended)
            {
                start(b, COLLAR, now)?;
            } else if finished(b, TREATS)
                && b.0[&TREATS].ended > b.0.get(&MISSING).map_or(0, |r| r.ended)
            {
                start(b, MISSING, now)?;
            } else {
                start(b, TREATS, now)?;
            }
        }
        Action::Use(DEN) => {
            advance(b, MISSING, 1, now)?;
        }
        Action::Use(SCRAPS) => finish(b, MISSING, 3, now, &mut rewards)?,
        Action::Use(POLAURI) => finish(b, ANCIENT, 4, now, &mut rewards)?,
        Action::Use(KERANUA) => {
            if level < 25 {
                return Err(bad("Reach level 25 to help Keranua."));
            }
            let id = if finished(b, INTERDICTION) {
                PUNISHMENT
            } else {
                INTERDICTION
            };
            if active(b, id, now).is_some() {
                finish(b, id, 21, now, &mut rewards)?
            } else {
                start(b, id, now)?
            }
        }
        Action::Use(SANDUTO) => {
            if level < 27 {
                return Err(bad("Reach level 27 to help Sanduto."));
            }
            if active(b, GLISSNA, now).is_some() {
                finish(b, GLISSNA, 11, now, &mut rewards)?
            } else {
                start(b, GLISSNA, now)?
            }
        }
        Action::Use(KOMEUA) => {
            if level < 25 {
                return Err(bad("Reach level 25 to help Komeua."));
            }
            if active(b, CROP, now).is_some() {
                finish(b, CROP, 11, now, &mut rewards)?;
                grants.push(HONEY)
            } else if active(b, FLOWERS, now).is_some() {
                return Err(bad("Bring ten Withered Blossoms to Komeua."));
            } else if finished(b, CROP) && b.eligible(job(FLOWERS), now) {
                start(b, FLOWERS, now)?
            } else {
                start(b, CROP, now)?
            }
        }
        Action::Use(GRUU) => {
            if level < 27 {
                return Err(bad("Reach level 27 to help Subchieftan Gruu."));
            }
            if active(b, ASSHMAK, now).is_some() {
                advance(b, ASSHMAK, 1, now)?;
            } else {
                start(b, ASSHMAK, now)?
            }
        }
        Action::Use(SIEVE) => {
            advance(b, ASSHMAK, 2, now)?;
            if !has(SIEVE) {
                grants.push(SIEVE)
            }
        }
        Action::Use(KAHUAWA) => {
            if level < 27 {
                return Err(bad("Reach level 27 to challenge Shi Kahuawa."));
            }
            match active(b, BRAVEST, now).map(|r| r.phase) {
                None => start(b, BRAVEST, now)?,
                Some(p @ (2 | 3)) => {
                    advance(b, BRAVEST, p, now)?;
                }
                Some(4) => {} // re-enter after disconnect
                Some(5) => {
                    finish(b, BRAVEST, 5, now, &mut rewards)?;
                    grants.push(DUST);
                }
                _ => return Err(bad("Defeat ten Marsh Armoredillos first.")),
            }
        }
        Action::Use(KOMLUK) => {
            if level < 27 {
                return Err(bad("Reach level 27 to help Komluk."));
            }
            start(b, CUNNING, now)?;
        }
        Action::Use(SHENUA) => {
            advance(b, CUNNING, 1, now)?;
            if !has(BUCKET) && !has(WATER) {
                grants.push(BUCKET)
            }
        }
        Action::Give {
            npc,
            item: id,
            amount,
        } => {
            let held = bag
                .items()
                .find(|i| i.id == id && matches!(i.location, Location::Bag(_)))
                .ok_or_else(|| bad("Offer the item from your backpack."))?;
            let d = held.definition;
            if amount == 0
                || amount > held.quantity
                || (amount != 1 && !matches!(d, BLOSSOM | MUCOR_CLAW | REMAINS))
            {
                return Err(bad("Invalid hand-in quantity."));
            }
            match (npc, d) {
                (GRAVE, REMAINS) if amount == 5 => {
                    advance(b, REMAINS_JOB, 1, now)?;
                }
                (GRAVE, REMAINS) => return Err(bad("Offer five Ero-Bal Remains together.")),
                (EHRIETAWA, ARROW) => {
                    advance(b, TOU, 3, now)?;
                }
                (EHRIETAWA, JADE) => finish(b, YANSHI, 3, now, &mut rewards)?,
                (BARTHOLIS, MUCOR_CLAW) => {
                    let r = b
                        .0
                        .get_mut(&COLLAR)
                        .filter(|r| {
                            r.active(job(COLLAR), now) && r.phase == 1 && amount <= 6 - r.partial[0]
                        })
                        .ok_or_else(|| bad("Check the remaining Mucor Claw count."))?;
                    r.partial[0] += amount;
                    if r.partial[0] == 6 {
                        r.phase = 2;
                    }
                }
                (SEUNAWA, BLADE) => finish(b, HEBIAN, 3, now, &mut rewards)?,
                (BURIGAWA, BLADE) if level >= 25 && finished(b, HEBIAN) => start(b, LIN, now)?,
                (BURIGAWA, WHEEL) => finish(b, LIN, 4, now, &mut rewards)?,
                (LEZAWA, LOST_KEY) => finish(b, BAISHI, 3, now, &mut rewards)?,
                (BARTHOLIS, MEAT) => finish(b, TREATS, 1, now, &mut rewards)?,
                (TUAMOA, AMULET) => {
                    advance(b, ANCIENT, 1, now)?;
                }
                (DERU, AMULET) => {
                    advance(b, ANCIENT, 2, now)?;
                    grants.push(SHINY)
                }
                (TUAMOA, SHINY) => {
                    advance(b, ANCIENT, 3, now)?;
                }
                (KERANUA, NOTE) if level >= 25 && finished(b, INTERDICTION) => {
                    start(b, ORDERS, now)?
                }
                (AKKILEA, NOTE) => {
                    advance(b, ORDERS, 1, now)?;
                    grants.push(TRANSLATED)
                }
                (KERANUA, TRANSLATED) => {
                    advance(b, ORDERS, 2, now)?;
                }
                (ARIATAH, TRANSLATED) => finish(b, ORDERS, 3, now, &mut rewards)?,
                (KOMEUA, BLOSSOM) => {
                    let r =
                        b.0.get_mut(&FLOWERS)
                            .filter(|r| r.active(job(FLOWERS), now) && amount <= 10 - r.partial[0])
                            .ok_or_else(|| bad("Check the remaining Withered Blossom count."))?;
                    r.partial[0] += amount;
                    if r.partial[0] == 10 {
                        finish(b, FLOWERS, 1, now, &mut rewards)?
                    }
                }
                (GRUU, SIEVE) => {
                    finish(b, ASSHMAK, 3, now, &mut rewards)?;
                    grants.push(SPITTLE)
                }
                (GEYSER, BUCKET) if active(b, CUNNING, now).is_some_and(|r| r.phase == 2) => {
                    grants.push(WATER)
                }
                (SHENUA, WATER) => {
                    advance(b, CUNNING, 2, now)?;
                }
                (SHENUA, DUST) => {
                    advance(b, CUNNING, 3, now)?;
                }
                (SHENUA, SPITTLE) => {
                    finish(b, CUNNING, 4, now, &mut rewards)?;
                    grants.extend([LEFT, RIGHT])
                }
                _ => return Err(bad("This is not the requested item.")),
            }
            if !retained(npc, d) {
                // Partial delivery uses the same temporary IID as the native
                // Give receipt. The original stack stays in its existing slot.
                let consume = if amount < held.quantity {
                    items.push(Command::Split {
                        item: id,
                        new_id: first,
                        quantity: amount,
                        destination: bag
                            .free_slot()
                            .ok_or_else(|| bad("Make room to split the stack."))?,
                    });
                    first
                } else {
                    id
                };
                items.push(Command::ConsumeStackDense {
                    item: consume,
                    quantity: amount,
                });
            }
        }
        _ => return Err(bad("Check your journal for the next delivery.")),
    }
    // Account for slots freed by this exchange before reserving both claws.
    if !grants.is_empty() {
        let mut next = bag.clone();
        for cmd in &items {
            next = next.apply(cmd).map_err(io::Error::other)?;
        }
        for (n, d) in grants.into_iter().enumerate() {
            let id = first
                .checked_add(n as u64)
                .ok_or_else(|| bad("No item IDs available."))?;
            let slot = next
                .free_slot()
                .ok_or_else(|| bad("Make room in your backpack."))?;
            let cmd = Command::Grant(item(d, id, slot));
            next = next.apply(&cmd).map_err(io::Error::other)?;
            items.push(cmd);
        }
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
    struct Trip {
        state: State,
        bag: Inventory,
        next: u64,
        now: u64,
    }
    impl Trip {
        fn new() -> Self {
            Self {
                state: State::default(),
                bag: Inventory::default(),
                next: crate::inventory::ITEM_NAMESPACE + 1,
                now: 100,
            }
        }
        fn act(&mut self, a: Action) -> io::Result<Vec<Reward>> {
            let p = super::super::plan(&self.state, &self.bag, 30, a, self.next, self.now)?;
            self.now += 1;
            for c in &p.items {
                self.bag = self.bag.apply(c).unwrap();
                if matches!(c, Command::Grant(_)) {
                    self.next += 1;
                }
            }
            self.state = p.state;
            Ok(p.rewards)
        }
        fn talk(&mut self, d: u32) -> Vec<Reward> {
            self.act(Action::Use(d)).unwrap()
        }
        fn mob(&mut self, d: u32, n: u32) {
            for _ in 0..n {
                self.state.killed(d, self.now, &self.bag);
            }
        }
        fn id(&self, d: u32) -> u64 {
            self.bag.items().find(|i| i.definition == d).unwrap().id
        }
        fn give(&mut self, npc: u32, d: u32) -> io::Result<Vec<Reward>> {
            self.act(Action::Give {
                npc,
                item: self.id(d),
                amount: 1,
            })
        }
        fn put(&mut self, d: u32) {
            self.bag = self
                .bag
                .apply(&Command::Grant(item(
                    d,
                    self.next,
                    self.bag.free_slot().unwrap(),
                )))
                .unwrap();
            self.next += 1;
        }
    }
    #[test]
    fn patrols_and_orders_follow_independent_journal_entries() {
        let mut t = Trip::new();
        t.talk(KERANUA);
        t.mob(SCOUT, 18);
        assert!(orders_drop(&t.state.lessons, SCOUT, &t.bag, t.now).is_none());
        t.mob(SCOUT, 1);
        assert_eq!(
            orders_drop(&t.state.lessons, SCOUT, &t.bag, t.now)
                .unwrap()
                .0
                .definition,
            NOTE
        );
        t.put(NOTE);
        assert!(t.give(KERANUA, NOTE).is_err());
        assert!(t.act(Action::Use(KERANUA)).is_err());
        t.mob(SCOUT, 1);
        assert_eq!(t.talk(KERANUA), [Reward::AwardXp(180000)]);
        t.talk(KERANUA);
        let id = t.id(NOTE);
        t.give(KERANUA, NOTE).unwrap();
        assert_eq!(t.id(NOTE), id);
        t.give(AKKILEA, NOTE).unwrap();
        let translated = t.id(TRANSLATED);
        assert_ne!(id, translated);
        assert!(t.give(ARIATAH, TRANSLATED).is_err());
        t.give(KERANUA, TRANSLATED).unwrap();
        assert_eq!(translated, t.id(TRANSLATED));
        assert_eq!(
            t.give(ARIATAH, TRANSLATED).unwrap(),
            [Reward::AwardXp(50000)]
        );
        t.mob(SCOUT, 22);
        assert_eq!(
            t.talk(KERANUA),
            [Reward::AwardXp(180000), Reward::AwardGold(2000)]
        );
        assert!(t.act(Action::Use(KERANUA)).is_err());
        t.now += 259200;
        t.talk(KERANUA);
        assert!(orders_drop(&t.state.lessons, SCOUT, &t.bag, t.now).is_none());
    }
    #[test]
    fn village_kills_and_flowers_are_independent() {
        let mut t = Trip::new();
        t.talk(KOMEUA);
        t.talk(SANDUTO);
        t.mob(0x47002f7f, 1);
        t.mob(0x47000f92, 7);
        t.mob(0x470007c9, 2);
        assert!(t.act(Action::Use(KOMEUA)).is_err());
        t.mob(0x47001016, 1);
        t.mob(0x4700103d, 10);
        assert_eq!(t.talk(SANDUTO), [Reward::AwardXp(43000)]);
        assert_eq!(t.talk(KOMEUA), [Reward::AwardXp(43000)]);
        assert!(t.id(HONEY) > 0);
        t.talk(KOMEUA);
        for _ in 0..10 {
            t.put(BLOSSOM);
        }
        for _ in 0..9 {
            assert!(t.give(KOMEUA, BLOSSOM).unwrap().is_empty());
        }
        assert_eq!(t.give(KOMEUA, BLOSSOM).unwrap(), [Reward::AwardXp(43000)]);
        assert!(t.act(Action::Use(KOMEUA)).is_err());
    }
    #[test]
    fn only_arena_kill_after_challenge_counts_and_claws_are_atomic() {
        let mut t = Trip::new();
        t.talk(KOMLUK);
        t.talk(SHENUA);
        t.give(GEYSER, BUCKET).unwrap();
        t.give(SHENUA, WATER).unwrap();
        t.talk(GRUU);
        assert!(t.act(Action::Use(SIEVE)).is_err());
        t.talk(GRUU);
        t.talk(SIEVE);
        assert!(t.act(Action::Use(SIEVE)).is_err());
        assert_eq!(t.give(GRUU, SIEVE).unwrap(), [Reward::AwardXp(130000)]);
        assert!(t.give(SHENUA, SPITTLE).is_err());
        t.talk(KAHUAWA);
        t.mob(DUELIST, 1);
        t.mob(0x4700101a, 9);
        assert!(t.act(Action::Use(KAHUAWA)).is_err());
        t.mob(0x4700101a, 1);
        t.talk(KAHUAWA);
        t.talk(KAHUAWA);
        assert!(t.talk(KAHUAWA).is_empty());
        t.mob(DUELIST, 1);
        assert_eq!(t.talk(KAHUAWA), [Reward::AwardXp(200000)]);
        t.give(SHENUA, DUST).unwrap();
        let spare = t.bag.clone();
        while t.bag.free_slot().is_some() {
            t.put(BOOK);
        }
        assert!(t.give(SHENUA, SPITTLE).is_err());
        assert_eq!(t.state.lessons.0[&CUNNING].ended, 0);
        assert_eq!(t.id(SPITTLE), spare.items().next().unwrap().id);
        t.bag = spare;
        assert_eq!(t.give(SHENUA, SPITTLE).unwrap(), [Reward::AwardXp(130000)]);
        assert_ne!(t.id(LEFT), t.id(RIGHT));
    }
    #[test]
    fn relic_handoffs_and_early_kills_cannot_skip_ruins() {
        let mut t = Trip::new();
        t.talk(SEUNAWA);
        assert!(t.act(Action::Use(UNEARTHED)).is_err());
        t.talk(HEBIAN_SPIRIT);
        t.talk(UNEARTHED);
        assert!(t.act(Action::Use(UNEARTHED)).is_err());
        let blade = t.id(BLADE);
        assert!(t.give(BURIGAWA, BLADE).is_err());
        assert_eq!(t.give(SEUNAWA, BLADE).unwrap(), [Reward::AwardXp(43000)]);
        t.give(BURIGAWA, BLADE).unwrap();
        assert_eq!(blade, t.id(BLADE));
        t.mob(0x4700101c, 5);
        t.talk(LIN_SPIRIT);
        t.mob(0x4700101c, 4);
        assert!(t.act(Action::Use(DECREPIT)).is_err());
        t.mob(0x4700101c, 1);
        t.talk(DECREPIT);
        t.give(BURIGAWA, WHEEL).unwrap();
        assert!(t.act(Action::Use(EHRIETAWA)).is_err());
        t.talk(LEZAWA);
        t.talk(BAISHI_SPIRIT);
        t.talk(FORSAKEN);
        t.give(LEZAWA, LOST_KEY).unwrap();
        assert!(t.act(Action::Use(EHRIETAWA)).is_err()); // still level 30
    }
    #[test]
    fn ranger_deposit_is_limited_to_six_and_only_later_kills_count() {
        let mut t = Trip::new();
        t.talk(BARTHOLIS);
        assert!(t.act(Action::Use(DEN)).is_err());
        t.put(MEAT);
        t.give(BARTHOLIS, MEAT).unwrap();
        t.talk(BARTHOLIS);
        t.talk(DEN);
        assert!(t.act(Action::Use(SCRAPS)).is_err());
        t.talk(BARTHOLIS);
        t.talk(SCRAPS);
        t.talk(BARTHOLIS);
        t.mob(0x4700102b, 15);
        assert!(mucor_drop(&t.state.lessons, 0x47001028, &t.bag, t.now).is_some());
        for _ in 0..6 {
            t.put(MUCOR_CLAW);
            t.give(BARTHOLIS, MUCOR_CLAW).unwrap();
        }
        assert!(mucor_drop(&t.state.lessons, 0x47001028, &t.bag, t.now).is_none());
        t.mob(0x4700102b, 14);
        assert!(t.act(Action::Use(BARTHOLIS)).is_err());
        t.mob(0x4700102b, 1);
        assert_eq!(t.talk(BARTHOLIS), [Reward::AwardXp(200000)]);
        assert!(t.act(Action::Use(BARTHOLIS)).is_err());
        assert_eq!(
            t.bag
                .items()
                .filter(|i| i.definition == LASHER_COLLAR)
                .count(),
            1
        );
    }
    #[test]
    fn shenua_bonus_uses_only_the_wielded_claw_and_matching_family() {
        for (def, target) in [(LEFT, 2), (RIGHT, 3)] {
            let mut t = Trip::new();
            t.put(def);
            let other = if def == LEFT { RIGHT } else { LEFT };
            t.put(other);
            assert_eq!(claw_hit(&t.bag, 64, target, 1.), 155);
            let equipped = t
                .bag
                .apply(&Command::Equip {
                    item: t.id(def),
                    slot: 64,
                })
                .unwrap();
            let equipped = equipped.apply(&Command::Equip {
                item: t.id(other),
                slot: 128,
            }).unwrap();
            for family in 0..=4 {
                assert_eq!(
                    claw_hit(&equipped, 128, family, 1.),
                    if 5 - target == family { 171 } else { 155 }
                );
                assert_eq!(
                    claw_hit(&equipped, 64, family, 1.),
                    if target == family { 171 } else { 155 }
                );
                assert_eq!(
                    claw_hit(&equipped, 64, family, 0.),
                    if target == family { 128 } else { 116 }
                );
            }
        }
    }

    #[test]
    fn grave_refuses_short_stacks_and_only_andauri_pays_once() {
        let mut t = Trip::new();
        let mut stack = item(REMAINS, t.next, 0);
        stack.quantity = 5;
        t.bag = t.bag.apply(&Command::Grant(stack)).unwrap();
        let offer = |amount| Action::Give {
            npc: GRAVE,
            item: crate::inventory::ITEM_NAMESPACE + 1,
            amount,
        };
        assert!(t.act(offer(5)).is_err());
        t.talk(ANDAURI);
        assert!(t.act(offer(4)).is_err());
        assert!(t.act(Action::Use(ANDAURI)).is_err());
        assert!(t.act(offer(5)).unwrap().is_empty());
        assert!(t.bag.items().next().is_none());
        assert!(matches!(
            t.talk(ANDAURI).as_slice(),
            [Reward::AwardXp(15000)]
        ));
        assert!(t.act(Action::Use(ANDAURI)).is_err());
    }

    #[test]
    fn yanshi_can_repeat_if_the_lighthouse_is_unavailable() {
        let mut t = Trip::new();
        for d in &RELICS[..4] {
            t.put(*d);
        }
        for quest in [BAISHI, YANSHI] {
            start(&mut t.state.lessons, quest, t.now).unwrap();
            t.state.lessons.0.get_mut(&quest).unwrap().ended = t.now;
        }
        t.now += super::super::RETRY;
        for (lighthouse_open, level, expected) in
            [(false, 35, YANSHI), (true, 34, YANSHI), (true, 35, TOU)]
        {
            let plan = super::super::plan(
                &t.state,
                &t.bag,
                level,
                Action::VisitEhrietawa { lighthouse_open },
                t.next,
                t.now,
            )
            .unwrap();
            let book = &plan.state.lessons;
            assert_eq!(active(book, expected, t.now).unwrap().phase, 1);
            assert_ne!(
                active(book, TOU, t.now).is_some(),
                active(book, YANSHI, t.now).is_some()
            );
        }
    }

    #[test]
    fn assembly_requires_the_correct_relic_in_each_slot_and_an_active_recipe() {
        let mut t = Trip::new();
        for d in RELICS {
            t.put(d);
        }
        let ids = RELICS.map(|d| t.id(d));
        assert!(t.act(Action::AssembleTachi(ids)).is_err());
        start(&mut t.state.lessons, TOU, t.now).unwrap();
        t.state.lessons.0.get_mut(&TOU).unwrap().phase = 4;
        assert_eq!(t.state.lessons.recipes(), [ASSEMBLE]);
        let mut invalid = ids;
        invalid.swap(1, 2);
        assert!(t.act(Action::AssembleTachi(invalid)).is_err());
        assert_eq!(t.bag.items().count(), 5);
        assert!(matches!(
            t.act(Action::AssembleTachi(ids)).unwrap().as_slice(),
            [Reward::AwardXp(1500000)]
        ));
        assert_eq!(t.bag.items().count(), 1);
        assert!(tachi(t.bag.items().next().unwrap()));
        assert!(t.state.lessons.recipes().is_empty());
        assert!(t.act(Action::AssembleTachi(ids)).is_err());
    }

    #[test]
    fn remembrance_of_scraps_benefits_exactly_two_skills_when_equipped() {
        let mut t = Trip::new();
        t.put(LASHER_COLLAR);
        let bonus = |bag: &Inventory, skill| crate::armor_magic::worn(bag, 1, skill).rank;
        assert_eq!(bonus(&t.bag, 0xe6), 0);
        t.bag = t
            .bag
            .apply(&Command::Equip {
                item: t.id(LASHER_COLLAR),
                slot: 1024,
            })
            .unwrap();
        assert_eq!(
            (
                bonus(&t.bag, 0xe6),
                bonus(&t.bag, 0xea),
                bonus(&t.bag, 0xe7)
            ),
            (3, 3, 0)
        );
    }
    #[test]
    fn only_worn_shiny_amulet_prevents_moarsman_acquisition() {
        let mut t = Trip::new();
        t.put(SHINY);
        assert!(!peaceful(DEACON, &t.bag));
        t.bag = t
            .bag
            .apply(&Command::Equip {
                item: t.id(SHINY),
                slot: 1024,
            })
            .unwrap();
        assert!(peaceful(DEACON, &t.bag));
        assert!(peaceful(0x470007be, &t.bag));
        assert!(!peaceful(SCOUT, &t.bag));
        assert_eq!((claw_damage(0.), claw_damage(1.)), (116, 155));
    }
}
