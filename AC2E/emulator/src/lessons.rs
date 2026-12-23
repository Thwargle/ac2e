//! Recorded Cavendo errands and 7230 Drudge apprenticeships. Server IDs are stock.
use crate::{
    inventory::{Command, Inventory, Item, Location},
    osteth::{Plan, State},
    progression::Command as Reward,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};

#[path = "kanten_drudges.rs"]
mod kills;
#[path = "island_trophies.rs"]
pub mod islands;
pub const STEALTH: u32 = 0x400001b5;
pub const EXPERIMENT: u32 = 0x400001b9;
pub const RECLUSE: u32 = 0x47001c23;
pub const KANTEN: u32 = crate::recovered_quests::KANTEN;
pub const CHEX: u32 = 0x4700453a;
pub const CLACKETY: u32 = 0x47004543;
pub const CLICK: u32 = 0x47004559;
pub const CEDAR: u32 = 0x47004582;
pub const KYBEE: u32 = 0x47004547;
pub const CROTCHET: u32 = 0x4700455a;
pub const CASK: u32 = 0x47004553;
pub const WALTER: u32 = 0x47004536;
pub const MRS_KING: u32 = 0x47004549;
pub const CORN: u32 = 0x47004546;
pub const VELD: u32 = 0x4700448b;
pub const ARMOR: u32 = 0x6f005bcb;
pub const WEAPON: u32 = 0x6f005bcc;
pub const DYE: u32 = 0x4000017b;
pub const HELM: u32 = 0x800002fa;
pub const SPELL: u32 = 0x800002fb;
pub const MARTIAL: u32 = 0x80000303;
pub const BRONZE: u32 = 0x4700171c;
pub const BROWN: u32 = 0x4700171d;
const SPIKE: u32 = 0x470010a4;
const DRUM: u32 = 0x47000eff;
const TOOTH: u32 = 0x47004539;
const HEART: u32 = 0x4700454a;
const FUR: u32 = 0x47004482;
const WOOD: u32 = 0x47004533;
const SPIKES: u32 = 0x4700453c;
const ATHAME: u32 = 0x47002de3;
const SILK: u32 = 0x47004548;
const COMPOUND: u32 = 0x47004545;
const COUPON: u32 = 0x47004555;
const JUG: u32 = 0x47004556;
const FULL: u32 = 0x47004558;
const MEAL: u32 = 0x47004554;
const NAILS: u32 = 0x47004557;
const PRACTICE: [u32; 5] = [0x4700453b, 0x47004544, 0x47004537, 0x47004551, 0x47000f74];

pub struct Job {
    pub id: u32,
    pub npc: u32,
    pub title: &'static str,
    pub limit: u64,
    pub xp: u64,
    pub gold: u32,
    pub key: u32,
    needs: &'static [(u32, u32, &'static str)],
}
pub const JOBS: &[Job] = &[
    Job { id: islands::ANCIENT, npc: islands::POLAURI, title: "Ancient Amulet", limit: 86400,
        xp: 100000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::INTERDICTION, npc: islands::KERANUA, title: "Burun Interdiction", limit: 7200,
        xp: 180000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::PUNISHMENT, npc: islands::KERANUA, title: "Burun Punishment", limit: 7200,
        xp: 180000, gold: 2000, key: 0xa8607cec, needs: &[] },
    Job { id: islands::ORDERS, npc: islands::KERANUA, title: "Burun Orders", limit: 86400,
        xp: 50000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::GLISSNA, npc: islands::SANDUTO, title: "Punish the Glissna Nefane", limit: 0,
        xp: 43000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::CROP, npc: islands::KOMEUA, title: "Improve the Honey Crop", limit: 0,
        xp: 43000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::FLOWERS, npc: islands::KOMEUA, title: "Fetch Dried Flowers", limit: 0,
        xp: 43000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::ASSHMAK, npc: islands::GRUU, title: "The Sieve of Asshmak", limit: 0,
        xp: 130000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::BRAVEST, npc: islands::KAHUAWA, title: "Who's the Bravest Warrior?", limit: 604800,
        xp: 200000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::CUNNING, npc: islands::KOMLUK, title: "Shenua the Cunning", limit: 0,
        xp: 130000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::REVOKE, npc: islands::JEPAURI, title: "Revoke the Rea-Bal", limit: 0,
        xp: 15000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::HEBIAN, npc: islands::SEUNAWA, title: "The Ruins of Hebian-To", limit: 0,
        xp: 43000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::LIN, npc: islands::BURIGAWA, title: "The Ruins of Lin", limit: 0,
        xp: 43000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::BAISHI, npc: islands::LEZAWA, title: "The Ruins of Baishi", limit: 0,
        xp: 215000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::MARSH, npc: islands::BALTOR, title: "Thin the Marsh Armoredillos", limit: 0,
        xp: 44000, gold: 0, key: 0xbed0de0b, needs: &[] },
    Job { id: islands::AWARO, npc: islands::XAMITA, title: "Release the Awaro-bal", limit: 0,
        xp: 100000, gold: 0, key: 0xc9e4347f, needs: &[] },
    Job { id: islands::TREATS, npc: islands::BARTHOLIS, title: "Ranger's Best Friend - Lasher Treats", limit: 0,
        xp: 200000, gold: 0, key: 0xdc005f6c, needs: &[] },
    Job { id: islands::MISSING, npc: islands::BARTHOLIS, title: "Ranger's Best Friend - Missing!", limit: 0,
        xp: 200000, gold: 0, key: 0xdc003f6c, needs: &[] },
    Job { id: islands::ULU, npc: islands::SISTER, title: "Eliminate the Ulu Sclavus", limit: 0,
        xp: 22000, gold: 0, key: 0x1bb6efe0, needs: &[] },
    Job { id: islands::FAISI, npc: islands::SISTER, title: "Eliminate the Faisi Sclavus", limit: 0,
        xp: 30000, gold: 0, key: 0xc2ca63d7, needs: &[] },
    Job { id: islands::REMAINS_JOB, npc: islands::ANDAURI, title: "Ero-Bal Remains", limit: 0,
        xp: 15000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::TOU, npc: islands::EHRIETAWA, title: "The Ruins of Tou-Tou", limit: 0,
        xp: 1500000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::YANSHI, npc: islands::EHRIETAWA, title: "The Ruins of Yanshi", limit: 0,
        xp: 215000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::COLLAR, npc: islands::BARTHOLIS, title: "Ranger's Best Friend - Lasher Collar", limit: 0,
        xp: 200000, gold: 0, key: 0xdc001f6c, needs: &[] },
    Job { id: islands::MANIA, npc: islands::POLAURI, title: "Moarsman Mania", limit: 86400,
        xp: 170000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::JOURNAL, npc: islands::REKEMEUA, title: "The First Hivekeeper's Journal", limit: 0,
        xp: 60000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job { id: islands::STING, npc: islands::REKEMEUA, title: "The Exultant Sting", limit: 0,
        xp: 60000, gold: 0, key: 0xa8607cec, needs: &[] },
    Job {
        id: 0x40000175,
        npc: KANTEN,
        title: "Reedshark Crisis",
        limit: 7200,
        xp: 500,
        gold: 125,
        key: 0x3fff6b27,
        needs: &[(SPIKE, 1, "Reedshark Spike")],
    },
    Job {
        id: 0x40000179,
        npc: KANTEN,
        title: "Fuel the Forge",
        limit: 1800,
        xp: 500,
        gold: 250,
        key: 0x3fff6ba7,
        needs: &[(0x47002ad4, 250, "Coal")],
    },
    Job {
        id: 0x4000017a,
        npc: KANTEN,
        title: "I Got A Customer",
        limit: 1800,
        xp: 500,
        gold: 500,
        key: 0x3fff6b2b,
        needs: &[(DRUM, 1, "Stump Drum")],
    },
    Job {
        id: DYE,
        npc: KANTEN,
        title: "Dye Another Day",
        limit: 3600,
        xp: 500,
        gold: 400,
        key: 0x7fff6b2b,
        needs: &[
            (BRONZE, 1, "Bronze Dye Plant (Siennan)"),
            (BROWN, 1, "Brown Dye Plant (Berimphur)"),
        ],
    },
    Job {
        id: 0x40000180,
        npc: KANTEN,
        title: "Crafting Love",
        limit: 7200,
        xp: 1000,
        gold: 500,
        key: 0xbfff6b2a,
        needs: &[(0x470010fa, 20, "Flawless Pyreal")],
    },
    Job {
        id: STEALTH,
        npc: KANTEN,
        title: "Stealth and Speed",
        limit: 1800,
        xp: 3000,
        gold: 0,
        key: 0x3fff6be7,
        needs: &[],
    },
    Job {
        id: EXPERIMENT,
        npc: KANTEN,
        title: "Mucor Mushroom Experiment",
        limit: 7200,
        xp: 1500,
        gold: 0,
        key: 0x3fff6b29,
        needs: &[],
    },
    Job {
        id: HELM,
        npc: CHEX,
        title: "Helmsmithing by Chex",
        limit: 0,
        xp: 935,
        gold: 0,
        key: 0xa8607cec,
        needs: &[
            (0x4700453b, 1, "Carved Drudge Fetish"),
            (0x470010f3, 300, "Iron"),
            (TOOTH, 3, "Carenzi Teeth"),
            (WOOD, 10, "Weald Wood from Walter"),
            (SPIKES, 1, "Iron Spikes from Cedar"),
        ],
    },
    Job {
        id: SPELL,
        npc: CLACKETY,
        title: "Spellbinding by Clackety",
        limit: 0,
        xp: 935,
        gold: 0,
        key: 0xa8607cec,
        needs: &[
            (0x47004544, 1, "Drudge Manikin"),
            (0x4700141f, 200, "Sinew"),
            (0x470027a3, 200, "Hide"),
            (HEART, 3, "Carenzi Hearts"),
        ],
    },
    Job {
        id: MARTIAL,
        npc: CLICK,
        title: "Weaponsmithing by Click",
        limit: 0,
        xp: 935,
        gold: 0,
        key: 0xa8607cec,
        needs: &[
            (0x47004551, 1, "Drudge Voodoo Doll"),
            (0x470010f5, 200, "Wood"),
            (FUR, 4, "Patches of Carenzi Fur"),
        ],
    },
];
fn bad(t: &str) -> io::Error {
    io::Error::other(t)
}
impl Job {
    pub fn table(&self) -> u32 {
        match self.id {
            islands::ANCIENT => 0x25001501,
            islands::INTERDICTION => 0x25001503,
            islands::PUNISHMENT => 0x25001506,
            islands::ORDERS => 0x25001505,
            islands::GLISSNA => 0x25001716,
            islands::CROP => 0x25001712,
            islands::FLOWERS => 0x2500170f,
            islands::ASSHMAK => 0x25001718,
            islands::BRAVEST => 0x25001707,
            islands::CUNNING => 0x25001717,
            islands::REVOKE => 0x25001819,
            islands::HEBIAN => 0x25001813,
            islands::LIN => 0x25001814,
            islands::BAISHI => 0x25001812,
            islands::MARSH => 0x25008af3,
            islands::AWARO => 0x25008adf,
            islands::TREATS => 0x250013d7,
            islands::MISSING => 0x250013d7,
            islands::ULU => 0x25008af1,
            islands::FAISI => 0x25008af2,
            islands::REMAINS_JOB => 0x25001817,
            islands::TOU => 0x25001815,
            islands::YANSHI => 0x25001816,
            islands::COLLAR => 0x250013d7,
            islands::MANIA => 0x2500150b,
            islands::JOURNAL => 0x25001710,
            islands::STING => 0x2500170e,
            HELM => 0x25001782,
            SPELL => 0x25001785,
            MARTIAL => 0x25001791,
            _ => 0x250017c8,
        }
    }
    pub fn trainer(&self) -> &'static str {
        match self.id {
            islands::ANCIENT => "Polauri",
            islands::INTERDICTION => "Keranua",
            islands::PUNISHMENT => "Keranua",
            islands::ORDERS => "Keranua",
            islands::GLISSNA => "Sanduto",
            islands::CROP => "Komeua",
            islands::FLOWERS => "Komeua",
            islands::ASSHMAK => "Subchieftan Gruu",
            islands::BRAVEST => "Shi Kahuawa",
            islands::CUNNING => "Komluk",
            islands::REVOKE => "Shi Jepauri",
            islands::HEBIAN => "Shi Seunawa",
            islands::LIN => "Shi Burigawa",
            islands::BAISHI => "Shi Lezawa",
            islands::MARSH => "Baltor Vultu",
            islands::AWARO => "Xamita",
            islands::TREATS => "Bartholis",
            islands::MISSING => "Bartholis",
            islands::ULU => "Sister Nell Palnos",
            islands::FAISI => "Sister Nell Palnos",
            islands::REMAINS_JOB => "Shi Andauri",
            islands::YANSHI | islands::TOU => "Shi Ehrietawa",
            islands::COLLAR => "Bartholis",
            islands::MANIA => "Polauri",
            islands::JOURNAL | islands::STING => "Rekemeua",
            HELM => "Chex",
            SPELL => "Clackety",
            MARTIAL => "Click",
            _ => "Kanten",
        }
    }
    pub fn level(&self) -> u32 {
        match self.npc {
            islands::JEPAURI => return 22,
            islands::SEUNAWA => return 25,
            islands::BURIGAWA => return 25,
            islands::LEZAWA => return 30,
            islands::BALTOR => return 25,
            islands::XAMITA => return 28,
            islands::BARTHOLIS => return 30,
            islands::SISTER => return if self.id==islands::ULU {23} else {24},
            islands::ANDAURI => return 22,
            islands::EHRIETAWA => return if self.id==islands::TOU {35} else {30},
            islands::POLAURI | islands::KERANUA => return 30,
            islands::SANDUTO | islands::KOMEUA => return 25,
            islands::KAHUAWA | islands::GRUU | islands::KOMLUK => return 29,
            islands::REKEMEUA => return 26,
            _ => {}
        }
        if self.npc == KANTEN {
            15
        } else {
            13
        }
    }
    pub fn retry(&self) -> u64 {
        if islands::target(self.npc) {
            return match self.id {
                islands::INTERDICTION | islands::ORDERS => 0,
                islands::ULU | islands::FAISI | islands::MARSH | islands::AWARO => 72000,
                islands::PUNISHMENT => 3 * 86400,
                _ => islands::RETRY,
            };
        }
        if self.npc == KANTEN {
            7200
        } else {
            0
        }
    }
    pub fn guidance(&self, r: &Run) -> String {
        if r.ended > 0 {
            return if r.phase == 0 {
                if self.id == STEALTH && r.ended < r.started.saturating_add(self.limit) {
                    "You killed a Drudge before reaching the Recluse.".into()
                } else {
                    "Time ran out.".into()
                }
            } else {
                format!("You completed {}.", self.title)
            };
        }
        if let Some(text) = islands::guidance(self.id, r) { return text; }
        match self.id {
            STEALTH => return "Speak to the Drudge Recluse at 20.4N, 19.9E within 30 minutes. Do not kill any Drudges.".into(),
            islands::MANIA if r.phase == 1 => return "Use the Moarsman Shrine at 6.2N, 79.0E. Defeat the Deacon and take the Ancient Temple Amulet.".into(),
            islands::MANIA => return "Give the Ancient Temple Amulet to Polauri in Hakata.".into(),
            islands::JOURNAL | islands::STING if r.phase == 1 => return "Speak to Rekemeua again.".into(),
            islands::JOURNAL if r.helper == 2 => return "Give the Mysterious Book to Rekemeua.".into(),
            islands::JOURNAL if r.helper == 1 => return "Open the Battered Chest and take the Mysterious Book.".into(),
            islands::JOURNAL => return "Use the Battered Key on the Battered Chest in the Crumbled Sanctuary.".into(),
            islands::STING if r.helper == 1 => return "Give The Exultant Sting to Rekemeua.".into(),
            islands::STING => return "Defeat the Sentient Master Swarm near 33.3N, 63.4E and bring its nest to Rekemeua.".into(),
            EXPERIMENT if r.phase==1 => return "Give one Mucor Mushroom to the Cauldron of Tanacha.".into(),
            EXPERIMENT => return "Return to Kanten in Cavendo with the results of the experiment.".into(),
            _=>{}
        }
        if r.phase == 2 && self.id == SPELL {
            return if r.helper & 3 == 3 {
                "Give Kybee's Secret Compound to Clackety.".into()
            } else {
                format!(
                    "Help Kybee in Shoushi. {}{}",
                    if r.helper & 1 == 0 {
                        "Give her an Athame. "
                    } else {
                        ""
                    },
                    if r.helper & 2 != 0 {
                        ""
                    } else if r.helper & 4 != 0 {
                        "Give the Corn Silk to Kybee."
                    } else if r.helper & 8 != 0 {
                        "Collect Corn Silk at 10.7N, 5.7E and give it to Kybee."
                    } else {
                        "Pay Mrs. King 75 gold, collect Corn Silk at 10.7N, 5.7E and give it to Kybee."
                    }
                )
            };
        }
        if r.phase == 2 && self.id == MARTIAL {
            return if r.helper == 0 {
                "Visit Crotchet at 1.9S, 17.0E to ask for nails.".into()
            } else if r.helper & 6 == 6 {
                "Give the Bag of Iron Nails to Click.".into()
            } else {
                "Fill Crotchet's jug at Cedar's Cask and give Cedar the coupon. Return the full jug and shwarma to Crotchet.".into()
            };
        }
        let mut lines = vec![format!("Bring {} the following items.", self.trainer())];
        for (i, (_, qty, name)) in self.needs.iter().enumerate() {
            if !r.has(i) {
                lines.push(format!("{} {name}", qty - r.partial[i]));
                if self.id == DYE {
                    break;
                }
            }
        }
        if self.npc != KANTEN {
            lines.push("Use a Drudge practice recipe near a crafting workshop. Hunt Veld Carenzi in Omishan.".into());
        }
        lines.join("\n")
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub started: u64,
    pub ended: u64,
    pub phase: u32,
    delivered: u8,
    partial: [u32; 5],
    helper: u8,
}
impl Run {
    fn has(&self, i: usize) -> bool {
        self.delivered & (1 << i) != 0
    }
    pub fn due(&self, j: &Job, now: u64) -> bool {
        self.ended == 0 && j.limit > 0 && now >= self.started.saturating_add(j.limit)
    }
    fn active(&self, j: &Job, now: u64) -> bool {
        self.ended == 0 && now >= self.started && !self.due(j, now)
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Book(pub BTreeMap<u32, Run>);
impl Book {
    pub fn report_due(&self, now: u64) -> bool {
        self.0
            .get(&EXPERIMENT)
            .is_some_and(|r| r.phase == 2 && r.active(job(EXPERIMENT), now))
    }
    // Same authoritative kill transaction as the other Osteth objectives.
    // Use the installed Kanten Drudge kill family, independent of names and loot.
    pub fn killed(&mut self, entity: u32, now: u64) {
        islands::kill(self,entity,now);
        if let Some(r) = self
            .0
            .get_mut(&STEALTH)
            .filter(|r| r.active(job(STEALTH), now))
        {
            if kills::DRUDGES.binary_search(&entity).is_ok() {
                r.phase = 0;
                r.ended = now;
            }
        }
    }
    pub fn expired(&self, now: u64) -> bool {
        JOBS.iter()
            .any(|j| self.0.get(&j.id).is_some_and(|r| r.due(j, now)))
    }
    pub fn recipes(&self) -> Vec<u32> {
        let mut v = vec![];
        if islands::assembling(self) { v.push(islands::ASSEMBLE); }
        if self.0.contains_key(&HELM) || self.0.contains_key(&SPELL) {
            v.push(ARMOR)
        }
        if self.0.contains_key(&MARTIAL) {
            v.push(WEAPON)
        }
        for (&id, r) in &self.0 {
            if r.ended == 0 || r.phase == 0 {
                continue;
            }
            match id {
                HELM => v.extend(0x6f005bbd..=0x6f005bc0),
                SPELL => v.extend([0x6f005c64, 0x6f005c65]),
                MARTIAL => v.extend(0x6f005bc4..=0x6f005bca),
                _ => {}
            }
        }
        v
    }
    pub fn eligible(&self, j: &Job, now: u64) -> bool {
        self.0.get(&j.id).is_none_or(|r| {
            r.ended != 0 && ((j.retry() > 0 && now >= r.ended.saturating_add(j.retry()))
                || (r.phase == 0 && matches!(j.id, islands::INTERDICTION | islands::ORDERS)))
        })
    }
    // 7230 does not load the Legions loot catalog. Use observed-loot.tsv
    // monster/item pairs only for an active job with a missing delivery.
    pub fn reedshark(&self, entity: u32, bag: &Inventory, now: u64) -> Option<(Item, u64)> {
        for def in [SPIKE, DRUM] {
            if !matches!(
                (entity, def),
                (0x47000f97 | 0x47000f98, SPIKE) | (0x47000f96 | 0x47000f97, DRUM)
            ) {
                continue;
            }
            if let Some((start, _)) = self.missing_trophy(def, now) {
                if !bag.items().any(|i| i.definition == def) {
                    return Some((make(def, 1, 1, 0), start));
                }
            }
        }
        None
    }
    fn missing_trophy(&self, def: u32, now: u64) -> Option<(u64, u32)> {
        let j = job(match def {
            SPIKE => 0x40000175,
            DRUM => 0x4000017a,
            TOOTH => HELM,
            HEART => SPELL,
            FUR => MARTIAL,
            _ => return None,
        });
        let r = self.0.get(&j.id)?;
        let i = j.needs.iter().position(|z| z.0 == def)?;
        (r.active(j, now) && r.phase == 1 && !r.has(i))
            .then(|| (r.started, j.needs[i].1 - r.partial[i]))
    }
    pub fn active_drop(&self, def: u32, now: u64) -> Option<u64> {
        if def == islands::MUCOR_CLAW { return islands::claw_run(self,now); }
        if def == islands::MEAT { return islands::meat_run(self,now); }
        if def == islands::NOTE { return islands::orders_run(self, now); }
        self.missing_trophy(def, now).map(|(start, _)| start)
    }
    pub fn carenzi(&self, bag: &Inventory, now: u64) -> Option<(Item, u64)> {
        for def in [TOOTH, HEART, FUR] {
            if let Some((start, needed)) = self.missing_trophy(def, now) {
                let have: u64 = bag
                    .items()
                    .filter(|x| x.definition == def)
                    .map(|x| u64::from(x.quantity))
                    .sum();
                if have < u64::from(needed) {
                    return Some((make(def, 1, 1, 0), start));
                }
            }
        }
        None
    }
}
pub(crate) fn stock_lesson_weapon(d: u32) -> bool {
    matches!(d, SPIKE | DRUM)
}
pub fn trophy(d: u32) -> bool {
    matches!(d, TOOTH | HEART | FUR | islands::NOTE | islands::MEAT | islands::MUCOR_CLAW)
        || (crate::data_profile::unconverted_7230() && stock_lesson_weapon(d))
}
pub fn requires_lesson(id: u32) -> bool {
    matches!(id,islands::ASSEMBLE | 0x6f005bbd..=0x6f005bc0 | 0x6f005bc4..=0x6f005bcc | 0x6f005c64 | 0x6f005c65)
}
pub fn target(d: u32) -> bool {
    // These three trainers and their four kill callbacks predate 7230.
    if matches!(d,islands::SISTER | islands::BALTOR | islands::XAMITA) { return true; }
    if islands::target(d) { return crate::data_profile::unconverted_7230(); }
    matches!(
        d,
        KANTEN
            | RECLUSE
            | BRONZE
            | BROWN
            | CHEX
            | CLACKETY
            | CLICK
            | CEDAR
            | KYBEE
            | CROTCHET
            | CASK
            | WALTER
            | MRS_KING
            | CORN
    )
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    Use(u32),
    Give { npc: u32, item: u64, amount: u32 },
    Expire,
    IslandTake(u32),
    AssembleTachi([u64;5]),
    VisitEhrietawa { lighthouse_open: bool },
}
fn make(definition: u32, quantity: u32, id: u64, slot: u16) -> Item {
    if definition == crate::item_services::POTION_DEFINITION {
        return crate::item_services::potion(id, slot);
    }
    let visual = match definition {
        DRUM => 0x1f00005c,
        SPIKE => 0x1f0001cf,
        BRONZE => 0x1f000e27,
        BROWN => 0x1f000e28,
        WOOD => 0x1f000234,
        0x47004537 => 0x1f000262,
        0x4700453b | 0x47004544 | 0x47004551 | 0x47000f74 => 0x1f0001cf,
        _ => 0x1f000f1c,
    };
    let stack_limit = match definition {
        BRONZE | BROWN => 50,
        WOOD => 1000000,
        SPIKE | TOOTH | HEART | FUR | SPIKES | 0x47000f74 => 1000,
        _ => 1,
    };
    Item {
        id,
        definition,
        visual,
        quantity,
        stack_limit,
        location: Location::Bag(slot),
        equipment_mask: 0,
        roll: None,
    }
}
pub fn metadata(
    dat: &mut crate::dat::Dat,
) -> io::Result<Vec<(u32, crate::inventory_request::Metadata)>> {
    let mut ids = vec![SPIKE, DRUM, 0x47002ad4, 0x470010fa, BRONZE, BROWN];
    if crate::data_profile::unconverted_7230() {
        ids.extend(PRACTICE);
        ids.extend_from_slice(islands::ITEMS);
        ids.extend([islands::NEST, islands::AMULET, islands::KEY, islands::BOOK]);
        ids.extend([
            WOOD, SPIKES, TOOTH, HEART, FUR, COMPOUND, SILK, NAILS, FULL, JUG, MEAL, COUPON,
            ATHAME, 0x470010f3, 0x4700141f, 0x470027a3, 0x470010f5,
        ]);
    }
    ids.into_iter()
        .map(|d| {
            crate::inventory_request::Metadata::load(dat, d)
                .map(|m| (d, m))
                .map_err(|e| io::Error::other(format!("Lesson item {d:08x}: {e}")))
        })
        .collect()
}
fn consume(
    bag: &mut Inventory,
    items: &mut Vec<Command>,
    id: u64,
    d: u32,
    n: u32,
) -> io::Result<()> {
    let x = bag
        .items()
        .find(|x| {
            x.id == id
                && x.definition == d
                && matches!(x.location, Location::Bag(_))
                && x.quantity >= n
                && n > 0
        })
        .ok_or_else(|| bad("Check the item and required quantity in your backpack."))?;
    let c = Command::ConsumeStackDense {
        item: x.id,
        quantity: n,
    };
    *bag = bag.apply(&c).map_err(io::Error::other)?;
    items.push(c);
    Ok(())
}
pub fn plan(
    old: &State,
    inventory: &Inventory,
    level: u16,
    action: Action,
    first: u64,
    now: u64,
) -> io::Result<Plan> {
    if matches!(action, Action::IslandTake(_) | Action::AssembleTachi(_) | Action::VisitEhrietawa { .. }) ||
        matches!(action, Action::Use(d) | Action::Give {npc: d, ..} if islands::target(d)) {
        return islands::plan(old, inventory, level, action, first, now);
    }
    let mut state = old.clone();
    let mut bag = inventory.clone();
    let mut items = vec![];
    let mut rewards = vec![];
    let mut outputs = vec![];
    let book = &mut state.lessons;
    match action {
        Action::IslandTake(_) | Action::AssembleTachi(_) | Action::VisitEhrietawa { .. } => unreachable!(),
        Action::Expire => {
            if !book.expired(now) {
                return Err(bad("No expired job."));
            }
            for j in JOBS {
                if let Some(r) = book.0.get_mut(&j.id).filter(|r| r.due(j, now)) {
                    r.phase = 0;
                    r.ended = r.started + j.limit;
                }
            }
        }
        Action::Use(RECLUSE) => {
            let j = job(STEALTH);
            let r = book
                .0
                .get_mut(&STEALTH)
                .filter(|r| r.active(j, now) && r.phase == 1)
                .ok_or_else(|| bad("You need an active Stealth and Speed assignment."))?;
            r.phase = 2;
            r.ended = now;
            rewards.push(Reward::AwardXp(j.xp));
        }
        Action::Use(KANTEN) if book.report_due(now) => {
            book.0.get_mut(&EXPERIMENT).unwrap().ended = now;
            outputs.push((crate::item_services::POTION_DEFINITION, 1));
            rewards.push(Reward::AwardXp(job(EXPERIMENT).xp));
        }
        Action::Use(npc) if JOBS.iter().any(|j| j.npc == npc) => {
            if level < (if npc == KANTEN { 11 } else { 15 }) {
                return Err(bad(if npc == KANTEN {
                    "Reach level 11 to help Kanten."
                } else {
                    "Reach level 15 to begin this apprenticeship."
                }));
            }
            // Keep the order stable, even when reconnecting. The capture shows
            // simultaneous errands, but does not reveal the server's selection weights.
            let j = JOBS.iter().find(|j| j.npc == npc && book.eligible(j, now));
            let Some(j) = j else {
                if let Some((j, r)) = JOBS.iter().filter(|j| j.npc == npc).find_map(|j| {
                    book.0
                        .get(&j.id)
                        .filter(|r| r.active(j, now))
                        .map(|r| (j, r))
                }) {
                    return Err(bad(&j.guidance(r)));
                }
                return Err(bad("There is no more work available here right now."));
            };
            book.0.insert(
                j.id,
                Run {
                    started: now,
                    phase: 1,
                    ..Run::default()
                },
            );
        }
        Action::Use(d @ (BRONZE | BROWN)) => {
            let r = book
                .0
                .get_mut(&DYE)
                .filter(|r| r.active(job(DYE), now))
                .ok_or_else(|| bad("Ask Kanten about dye plants first."))?;
            let bit = if d == BRONZE { 1 } else { 2 };
            if r.helper & bit != 0 || r.delivered & bit != 0 {
                return Err(bad("You have already collected that dye plant."));
            }
            r.helper |= bit;
            outputs.push((d, 1));
        }
        Action::Use(npc) => {
            let (qid, phase, bit, cost, d, qty) = match npc {
                CROTCHET => (MARTIAL, 2, 1, 0, JUG, 1),
                CEDAR => (HELM, 1, 1, 50, SPIKES, 1),
                WALTER => (HELM, 1, 2, 300, WOOD, 10),
                MRS_KING => (SPELL, 2, 8, 75, SILK, 0),
                CORN => (SPELL, 2, 4, 0, SILK, 1),
                _ => return Err(bad("Give the requested item to this helper.")),
            };
            let r = book
                .0
                .get_mut(&qid)
                .filter(|r| r.active(job(qid), now) && r.phase == phase && r.helper & bit == 0)
                .ok_or_else(|| bad("That supply is not available at this step."))?;
            if job(qid)
                .needs
                .iter()
                .position(|z| z.0 == d)
                .is_some_and(|i| r.has(i))
            {
                return Err(bad("You already turned that in."));
            }
            r.helper |= bit;
            if npc == CORN && r.helper & 8 == 0 {
                return Err(bad(
                    "Visit Mrs. King and pay 75 gold before gathering Corn Silk.",
                ));
            }
            if cost != 0 {
                rewards.push(Reward::SpendGold(cost))
            }
            if qty > 0 {
                outputs.push((d, qty));
            }
            if npc == CROTCHET {
                outputs.push((COUPON, 1))
            }
        }
        Action::Give {
            npc: crate::osteth::CAULDRON,
            item,
            amount: 1,
        } => {
            let r = book
                .0
                .get_mut(&EXPERIMENT)
                .filter(|r| r.active(job(EXPERIMENT), now) && r.phase == 1)
                .ok_or_else(|| bad("Ask Kanten for the Mucor Mushroom Experiment first."))?;
            consume(&mut bag, &mut items, item, crate::crafting::MUCOR, 1)?;
            r.phase = 2;
        }
        Action::Give { npc, item, amount } => {
            let held = inventory
                .items()
                .find(|x| {
                    x.id == item
                        && matches!(x.location, Location::Bag(_))
                        && amount > 0
                        && x.quantity >= amount
                })
                .ok_or_else(|| bad("Offer an item from your backpack."))?;
            let d = held.definition;
            let j = JOBS
                .iter()
                .find(|j| j.npc == npc && (npc != KANTEN || j.needs.iter().any(|z| z.0 == d)))
                .or_else(|| match npc {
                    KYBEE => Some(job(SPELL)),
                    CROTCHET | CASK | CEDAR => Some(job(MARTIAL)),
                    _ => None,
                })
                .ok_or_else(|| bad("That item is not needed here."))?;
            let r = book
                .0
                .get_mut(&j.id)
                .filter(|r| r.active(j, now))
                .ok_or_else(|| bad("You need an active assignment for that item."))?;
            let mut done = false;
            if r.phase == 1 {
                if npc != j.npc {
                    return Err(bad("Visit the trainer before this helper."));
                }
                let i = j
                    .needs
                    .iter()
                    .position(|&(def, _, _)| d == def)
                    .filter(|&i| !r.has(i) && (j.id != DYE || i == 0))
                    .ok_or_else(|| bad(&j.guidance(r)))?;
                let required = j.needs[i].1;
                let remaining = required - r.partial[i];
                // Require a full ingredient line before accepting its first stack.
                // Individual corpse pickups can occupy separate backpack slots.
                if amount > remaining
                    || (amount < remaining
                        && (npc == KANTEN
                            || inventory
                                .items()
                                .filter(|x| {
                                    x.definition == d && matches!(x.location, Location::Bag(_))
                                })
                                .map(|x| u64::from(x.quantity))
                                .sum::<u64>()
                                < u64::from(remaining)))
                {
                    return Err(bad(&j.guidance(r)));
                }
                r.partial[i] += amount;
                if r.partial[i] == required {
                    r.delivered |= 1 << i;
                }
                if j.id == DYE {
                    r.phase = 2
                } else if r.delivered == (1 << j.needs.len()) - 1 {
                    if matches!(j.id, SPELL | MARTIAL) {
                        r.phase = 2
                    } else {
                        done = true
                    }
                }
            } else if amount == 1 {
                match (j.id, npc, d) {
                    (DYE, KANTEN, BROWN) if r.delivered == 1 => done = true,
                    (SPELL, KYBEE, ATHAME | SILK) => {
                        let bit = if d == ATHAME { 1 } else { 2 };
                        if r.helper & bit != 0 {
                            return Err(bad("Kybee already received that item."));
                        }
                        r.helper |= bit;
                        if r.helper & 3 == 3 {
                            outputs.push((COMPOUND, 1))
                        }
                    }
                    (SPELL, CLACKETY, COMPOUND) if r.helper & 3 == 3 => done = true,
                    (MARTIAL, CASK, JUG) if r.helper & 9 == 1 => {
                        r.helper |= 8;
                        outputs.push((FULL, 1))
                    }
                    (MARTIAL, CEDAR, COUPON) if r.helper & 17 == 1 => {
                        r.helper |= 16;
                        outputs.push((MEAL, 1))
                    }
                    (MARTIAL, CROTCHET, FULL | MEAL) => {
                        let bit = if d == FULL { 2 } else { 4 };
                        if r.helper & (bit * 4) == 0 || r.helper & bit != 0 {
                            return Err(bad("Crotchet needs the filled jug and shwarma."));
                        }
                        r.helper |= bit;
                        if r.helper & 6 == 6 {
                            outputs.push((NAILS, 1))
                        }
                    }
                    (MARTIAL, CLICK, NAILS) if r.helper & 6 == 6 => done = true,
                    _ => return Err(bad(&j.guidance(r))),
                }
            } else {
                return Err(bad("Give one of the requested items."));
            }
            if held.quantity > amount {
                // A partial Give moves a new IID. The original stack remains in its slot.
                let c = Command::Split {
                    item,
                    new_id: first,
                    quantity: amount,
                    destination: bag
                        .free_slot()
                        .ok_or_else(|| bad("Make room to split the stack."))?,
                };
                bag = bag.apply(&c).map_err(io::Error::other)?;
                items.push(c);
                consume(&mut bag, &mut items, first, d, amount)?;
            } else {
                consume(&mut bag, &mut items, item, d, amount)?;
            }
            if done {
                r.ended = now;
                rewards.push(Reward::AwardXp(j.xp));
                if j.gold > 0 {
                    rewards.push(Reward::AwardGold(j.gold))
                }
            }
        }
    }
    let mut next = first
        .checked_add(items.iter().filter(|c| c.allocated_id().is_some()).count() as u64)
        .ok_or_else(|| bad("Inventory identity limit"))?;
    for (d, n) in outputs {
        let slot = bag
            .free_slot()
            .ok_or_else(|| bad("Make room for the quest items."))?;
        let cmd = Command::Grant(make(d, n, next, slot));
        bag = bag.apply(&cmd).map_err(io::Error::other)?;
        items.push(cmd);
        next = next
            .checked_add(1)
            .ok_or_else(|| bad("Inventory identity limit"))?;
    }
    Ok(Plan {
        state,
        items,
        rewards,
    })
}
pub fn job(id: u32) -> &'static Job {
    JOBS.iter().find(|j| j.id == id).expect("known lesson")
}

#[cfg(test)]
mod tests {
    use super::*;
    const FIRST: u64 = crate::inventory::ITEM_NAMESPACE + 1;

    fn active_errands() -> State {
        let mut state = State::default();
        for id in [STEALTH, EXPERIMENT] {
            state.lessons.0.insert(
                id,
                Run {
                    started: 10,
                    phase: 1,
                    ..Run::default()
                },
            );
        }
        state
    }

    #[test]
    fn stealth_is_lost_on_a_drudge_kill_and_cannot_pay_twice() {
        let bag = Inventory::default();
        let mut state = active_errands();
        state.killed(0x47000f98, 12, &bag);
        assert_eq!(state.lessons.0[&STEALTH].phase, 1);
        let visit = |s: &State, t| plan(s, &bag, 11, Action::Use(RECLUSE), FIRST, t);
        assert!(visit(&state, 1810).is_err());
        let mut completed = visit(&state, 1809).unwrap();
        assert_eq!(completed.rewards, vec![Reward::AwardXp(3000)]);
        completed.state.killed(0x4700158b, 1810, &bag);
        assert_eq!(completed.state.lessons.0[&STEALTH].phase, 2);
        assert!(visit(&completed.state, 1811).is_err());

        // Neither the localized name nor corpse availability determines credit.
        for d in [0x4700158b, 0x47000fab] {
            let mut failed = state.clone();
            failed.killed(d, 13, &bag);
            assert!(visit(&failed, 14).is_err());
            assert_eq!(failed.lessons.0[&STEALTH].phase, 0);
            assert_eq!(failed.lessons.0[&EXPERIMENT].phase, 1);
            assert!(!failed.lessons.eligible(job(STEALTH), 7212));
            assert!(failed.lessons.eligible(job(STEALTH), 7213));
        }
    }

    #[test]
    fn mushroom_uses_one_item_without_changing_broth_and_defers_payment_until_report() {
        use crate::osteth::{self, Action::Give, CAULDRON};
        let mut bag = Inventory::default()
            .apply(&Command::Grant(crate::merchants::mucor(FIRST, 0)))
            .unwrap();
        let cauldron = |s: &State, a| osteth::plan(s, &bag, 11, 1, a, FIRST + 1, 12);
        assert!(cauldron(&State::default(), Give(CAULDRON, FIRST)).is_err());
        let s = cauldron(&active_errands(), osteth::Action::Use(CAULDRON))
            .unwrap()
            .state;
        assert!(cauldron(&s, Give(CAULDRON, FIRST + 1)).is_err());
        let given = cauldron(&s, Give(CAULDRON, FIRST)).unwrap();
        assert!(given.rewards.is_empty());
        assert_eq!(given.state.brew, s.brew);
        assert!(cauldron(&given.state, Give(CAULDRON, FIRST)).is_err());
        let report = |s: &State, b: &Inventory, now| {
            plan(s, b, 11, Action::Use(KANTEN), b.high_water() + 1, now)
        };
        assert!(!given.state.lessons.report_due(7210));
        bag = bag.apply(&given.items[0]).unwrap();
        let paid = report(&given.state, &bag, 13).unwrap();
        assert_eq!(paid.rewards, vec![Reward::AwardXp(1500)]);
        assert_eq!(paid.items.len(), 1);
        assert!(
            matches!(&paid.items[0],Command::Grant(i) if i.definition==crate::item_services::POTION_DEFINITION)
        );
        assert!(report(&paid.state, &bag, 14).unwrap().rewards.is_empty());
        for slot in 0..crate::inventory::BAG_SLOTS {
            bag = bag
                .apply(&Command::Grant(crate::merchants::mucor(
                    bag.high_water() + 1,
                    slot,
                )))
                .unwrap();
        }
        assert!(report(&given.state, &bag, 13).is_err());
        assert!(given.state.lessons.report_due(14));
    }

    #[test]
    fn clackety_checks_the_exact_source_and_consumes_all_four_inputs_on_a_real_roll() {
        use crate::{
            crafting::{ExecuteRequest, ValidateRequest},
            inventory::Roll,
            professions as p, totem,
        };
        let info = crate::inventory_request::Metadata {
            icon: 0,
            physical: totem::TOTEM,
            equipment: None,
            implement: None,
        };
        let metadata = BTreeMap::from([(totem::TOTEM, Some(info))]);
        for (recipe, spinner, glass, other, count) in [
            (0x6f005c64, 1, 3, 0x470010fa, 1),
            (0x6f005c65, 20, 48, 0x470027a2, 2),
        ] {
            let mut bag = Inventory::default();
            let mut inputs = BTreeMap::new();
            let mut add = |x: Item| {
                bag = bag.apply(&Command::Grant(x)).unwrap();
            };
            for n in 0..2 {
                add(Item {
                    id: FIRST + n,
                    definition: 0x4700458d,
                    visual: 0x1f001be8,
                    location: Location::Bag(n as u16),
                    quantity: 1,
                    stack_limit: 1,
                    equipment_mask: 1,
                    roll: Some(Roll {
                        crafted: true,
                        level: 1,
                        armor: 10 + 3 * n as u16,
                        ..Default::default()
                    }),
                });
            }
            inputs.insert(1, FIRST + 1);
            for (slot, d, n) in [
                (2, 0x47000f74, 1),
                (3, 0x470027a4, glass),
                (4, other, count),
            ] {
                let def = p::definitions().find(|v| v.id == d).unwrap();
                let id = FIRST + u64::from(slot);
                inputs.insert(slot, id);
                add(Item {
                    id,
                    definition: d,
                    visual: def.visual,
                    location: Location::Bag(slot as u16),
                    quantity: n + 1,
                    stack_limit: def.stack,
                    equipment_mask: 0,
                    roll: None,
                });
            }
            let req = ExecuteRequest {
                recipe,
                spinner,
                primary: FIRST + 1,
                ingredients: inputs,
            };
            let check = |item| {
                p::allowed(
                    &ValidateRequest {
                        recipe,
                        spinner,
                        item,
                        ordinal: 1,
                    },
                    &bag,
                )
            };
            assert!(!check(FIRST) && check(FIRST + 1));
            let mut book = p::Book::default();
            let rank = p::value(&p::recipe(recipe).unwrap().difficulty, spinner) as u32;
            book.0.entry(0x6f00282d).or_default().level = rank;
            let run =
                |r: &ExecuteRequest, roll| p::plan(&book, &bag, r, FIRST + 5, roll, 100, &metadata);
            let mut wrong = req.clone();
            wrong.ingredients.insert(1, FIRST);
            wrong.primary = FIRST;
            assert!(run(&wrong, 0).is_err());
            wrong = req.clone();
            wrong.ingredients.insert(2, FIRST + 4);
            assert!(run(&wrong, 0).is_err());
            if spinner == 20 {
                assert!(p::plan(
                    &p::Book::default(),
                    &bag,
                    &req,
                    FIRST + 5,
                    0,
                    100,
                    &metadata
                )
                .is_err());
            }
            // Two different spellcraft ranks on looted Rags. Minor uses
            // a random selection independent of the chance ticket. Major
            // produces one separate, round-trippable token per effect.
            // Burning has two modifiers but occupies one charge.
            let spells = [(9 << 16) | 0x979, (54 << 16) | 0x26ea];
            let mut treasure = Inventory::default();
            for mut item in bag.items().cloned() {
                if item.id == FIRST + 1 {
                    item.definition = 0x47003e06;
                    item.visual = 0x1f0001cf;
                    item.equipment_mask = 2;
                    let r = item.roll.as_mut().unwrap();
                    r.crafted = false;
                    r.magic.spells = spells;
                }
                treasure = treasure.apply(&Command::Grant(item)).unwrap();
            }
            for entropy in [0, 1 << 31, 99] {
                let plan =
                    p::plan(&book, &treasure, &req, FIRST + 5, entropy, 100, &metadata).unwrap();
                let moved = plan.items.iter().fold(treasure.clone(), |b, c| {
                    b.apply(&Command::decode(&c.encode()).unwrap()).unwrap()
                });
                assert!(!moved.items().any(|i| i.id == FIRST + 1));
                let found: Vec<_> = moved
                    .items()
                    .filter(|i| totem::charge(i).is_some())
                    .map(|i| i.roll.unwrap().magic.spells[0])
                    .collect();
                if entropy == 99 {
                    assert!(found.is_empty());
                } else if spinner == 1 {
                    assert_eq!(found, [spells[(entropy >> 31) as usize]]);
                } else {
                    assert_eq!(found, spells);
                }
            }
            while let Some(slot) = treasure.free_slot() {
                treasure = treasure
                    .apply(&Command::Grant(crate::merchants::mucor(
                        treasure.high_water() + 1,
                        slot,
                    )))
                    .unwrap();
            }
            // The source frees one slot, all three stack remainders survive.
            // Reject the whole attempt before revealing success or failure.
            for entropy in [0, 99] {
                let result = p::plan(
                    &book,
                    &treasure,
                    &req,
                    treasure.high_water() + 1,
                    entropy,
                    100,
                    &metadata,
                );
                assert_eq!(result.is_ok(), spinner == 1);
            }
            for roll in [0, 99] {
                let plan = run(&req, roll).unwrap();
                assert_eq!(plan.success, roll == 0);
                let result = plan
                    .items
                    .iter()
                    .fold(bag.clone(), |b, c| b.apply(c).unwrap());
                assert!(result.items().any(|x| x.id == FIRST));
                assert!(!result.items().any(|x| x.id == FIRST + 1));
                for d in [0x47000f74, 0x470027a4, other] {
                    assert_eq!(
                        result.items().find(|x| x.definition == d).unwrap().quantity,
                        1
                    );
                }
                assert_eq!(
                    result.items().filter_map(totem::charge).count(),
                    usize::from(plan.success)
                );
            }
        }
    }

    #[test]
    fn deadlines_fail_only_active_jobs_and_restart_with_empty_objectives() {
        let bag = Inventory::default();
        let mut state = State::default();
        assert!(plan(&state, &bag, 10, Action::Use(KANTEN), FIRST, 10).is_err());
        for j in JOBS.iter().filter(|j| j.npc == KANTEN) {
            state = plan(&state, &bag, 11, Action::Use(KANTEN), FIRST, 10)
                .unwrap()
                .state;
            assert_eq!(state.lessons.0[&j.id].phase, 1);
        }
        assert!(!state.lessons.expired(1809));
        let before = state.clone();
        let expired = plan(&state, &bag, 11, Action::Expire, FIRST, 1810).unwrap();
        assert!(expired.items.is_empty() && expired.rewards.is_empty());
        state = expired.state;
        assert_eq!(state.lessons.0[&DYE].phase, 1);
        let mut journal = crate::quests::Book::default();
        journal.osteth = before;
        let mut next = journal.clone();
        next.osteth = state.clone();
        let updates = next.updates_since(&journal).unwrap();
        assert_eq!(updates.len(), 3);
        for w in updates {
            assert!(w.ends_with(&0x40000000u32.to_le_bytes()));
        }
        assert!(plan(&state, &bag, 11, Action::Use(KANTEN), FIRST, 9009).is_err());
        let restarted = plan(&state, &bag, 11, Action::Use(KANTEN), FIRST, 9010).unwrap();
        let run = &restarted.state.lessons.0[&0x40000179];
        assert_eq!(
            (run.phase, run.started, run.ended, run.delivered),
            (1, 9010, 0, 0)
        );
    }

    #[test]
    fn dye_sequence_and_late_gives_are_authoritative() {
        let mut state = State::default();
        state.lessons.0.insert(
            DYE,
            Run {
                phase: 1,
                started: 20,
                ..Default::default()
            },
        );
        let bag = Inventory::default()
            .apply(&Command::Grant(make(BROWN, 1, FIRST, 0)))
            .unwrap()
            .apply(&Command::Grant(make(BRONZE, 1, FIRST + 1, 1)))
            .unwrap();
        let give = |state: &State, item, now| {
            plan(
                state,
                &bag,
                11,
                Action::Give {
                    npc: KANTEN,
                    item,
                    amount: 1,
                },
                FIRST + 2,
                now,
            )
        };
        assert!(give(&state, FIRST, 21).is_err());
        let phase_two = give(&state, FIRST + 1, 21).unwrap().state;
        assert!(give(&phase_two, FIRST + 1, 23).is_err());
        assert!(give(&phase_two, FIRST, 3620).is_err());
        let done = give(&phase_two, FIRST, 3619).unwrap();
        assert_eq!(done.rewards.len(), 2);
        assert!(give(&done.state, FIRST, 3619).is_err());
    }

    #[test]
    fn practice_is_shared_and_partial_trophies_count_once() {
        let mut bag = Inventory::default();
        assert!(plan(&State::default(), &bag, 14, Action::Use(CHEX), FIRST, 11).is_err());
        let mut s = plan(&State::default(), &bag, 15, Action::Use(CHEX), FIRST, 11)
            .unwrap()
            .state;
        s = plan(&s, &bag, 15, Action::Use(CLACKETY), FIRST, 12)
            .unwrap()
            .state;
        assert_eq!(s.lessons.recipes(), [ARMOR]);
        assert!(plan(&s, &bag, 15, Action::Use(CHEX), FIRST, 13).is_err());
        assert!(plan(&s, &bag, 15, Action::Use(CORN), FIRST, 13).is_err());
        for n in 0..3 {
            let (mut drop, start) = s.lessons.carenzi(&bag, 13).unwrap();
            assert_eq!((drop.definition, start), (TOOTH, 11));
            drop.id = FIRST + n;
            drop.location = Location::Bag(n as u16);
            bag = bag.apply(&Command::Grant(drop)).unwrap();
            if n < 2 {
                assert!(plan(
                    &s,
                    &bag,
                    15,
                    Action::Give {
                        npc: CHEX,
                        item: FIRST,
                        amount: 1
                    },
                    FIRST + 4,
                    14
                )
                .is_err());
            }
        }
        for n in 0..3 {
            let give = Action::Give {
                npc: CHEX,
                item: FIRST + n,
                amount: 1,
            };
            let p = plan(&s, &bag, 15, give, FIRST + 4, 14 + n).unwrap();
            assert!(p.rewards.is_empty());
            s = p.state;
            bag = bag.apply(&p.items[0]).unwrap();
        }
        assert_eq!(s.lessons.active_drop(TOOTH, 18), None);
        assert_eq!(s.lessons.carenzi(&bag, 18).unwrap().0.definition, HEART);
    }

    #[test]
    fn drudge_inputs_are_gated_by_requested_level() {
        use crate::professions::{drudge, recipe, value};
        assert_eq!(drudge().recipes.len(), 15);
        for r in &drudge().recipes {
            assert!(requires_lesson(r.id));
            assert!(crate::professions::skill(r.skill).is_some());
            for level in r.minimum..=r.maximum {
                let inputs = r.inputs(level);
                assert!(!inputs.is_empty());
                assert!(inputs.iter().all(|v| value(&v.quantities, level) > 0));
            }
            if r.kind == "extract" {
                assert_eq!(r.ingredients.len(), 4);
                assert!(r.outputs.is_empty());
                continue;
            }
            assert_eq!(r.outputs.last().unwrap().threshold, 1000.);
            assert!(r
                .outputs
                .iter()
                .all(|o| drudge().items.iter().any(|d| d.id == o.item)));
        }
        for id in [ARMOR, WEAPON] {
            let r = recipe(id).unwrap();
            assert_eq!(value(&r.inputs(1)[0].quantities, 1), 13);
            assert_eq!(r.inputs(9).len(), 1);
            assert_eq!(r.inputs(10).len(), 2);
            assert_eq!(r.inputs(34).len(), 2);
            assert_eq!(r.inputs(35).len(), 3);
            assert_eq!(r.outputs.len(), 5);
        }
    }
}
