//! Warder missions tied to the January 2017 quest transitions. wm1 records
//! the interaction, never a client-supplied stage, reward or destination.
use crate::{
    inventory::{Command as I, Inventory, Item, Location},
    progression::Command as P,
    quests::Book,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io};
pub const CRAG: u32 = 0x400000d3;
pub const FORT: u32 = 0x400000d4;
pub const RAID: u32 = 0x400000c6;
pub const SEEK: u32 = 0x400000cd;
pub const BOOK: u32 = 0x400000d5;
pub const VAULT: u32 = 0x40000038;
pub const WARDER: u32 = 0x470015c0;
pub const CORPORAL: u32 = 0x470015c6;
pub use crate::slavetaker::DANTRY;
pub use crate::warder_notebook::CAPTAIN;
pub const GUARD: u32 = 0x470015e5;
pub const MYSTIC: u32 = 0x470015d1;
pub const KEEPER: u32 = 0x470007a1;
pub const RECIPE: u32 = 0x6f001f15;
pub const PARTS: [u32; 3] = [0x470015d9, 0x470015db, 0x470015dd];
pub const SEAL: u32 = 0x470015d4;
pub const PLANS: u32 = 0x470015b9;
pub const MAP: u32 = 0x470015e1;
pub const KEY: u32 = 0x470015e2;
pub const POTION: u32 = 0x470015e3;
pub const MANUSCRIPT: u32 = 0x470015ee;
pub const CHEST: u32 = 0x470015d5;
const PURIFIED: u32 = 0x470015e4;
const SIGIL: u32 = 0x4700156c;
const COBALT: u32 = 0x470010bb;
const CITADEL: u32 = 0x470010a7;
pub const LIBRARY: u64 = 0x8140d50100000001;
pub const TUNNEL: u64 = 0x8140d50100000004;
pub const ESPER: u64 = 0x8140a0b0f886ea41;
pub const BOSS: u64 = 0x8140d50100000009;
pub const CACHE: u64 = 0x8140d50100000010;
// Paired 1485557660/1485555779 show a kill-related quest update at
// ~61 m player separation. 64 m is an AC2E policy, not a recovered cutoff.
pub const CREDIT_RANGE: f32 = 64.0;
pub fn in_credit_range(a: crate::movement::Placement, b: crate::movement::Placement) -> bool {
    a.distance(b).is_some_and(|d| d <= CREDIT_RANGE)
}
const WATCHES: [(u64, [u64; 2]); 2] = [
    (0x8140e8f462e0303f, [CACHE + 1, CACHE + 2]),
    (0x8140fa3d4b34de61, [CACHE + 3, CACHE + 4]),
];
pub fn sentry_helpers(id: u64) -> &'static [u64] {
    WATCHES
        .iter()
        .find(|(parent, _)| *parent == id)
        .map_or(&[], |(_, children)| children.as_slice())
}
pub fn reinforcement(id: u64) -> bool {
    WATCHES.iter().any(|(_, pair)| pair.contains(&id))
}
pub const SHARD: u64 = 0x8140fc1000aea451;
pub const SCENE: u32 = 0x4000000b;
pub const RETURN: u64 = 0x8140d5010000000a;
pub const GLYPH_REWARD: u32 = 0x4000010a;
pub const SCOUT_REWARD: u32 = 0x4000010b;
pub const POTION_REWARD: u32 = 0x4000010c;
pub const SIGIL_REWARD: u32 = 0x4000010d;
pub fn is_reward(id: u32) -> bool {
    (GLYPH_REWARD..=SIGIL_REWARD).contains(&id)
}
fn reward_for(npc: u32) -> Option<u32> {
    match npc {
        CORPORAL => Some(GLYPH_REWARD),
        crate::warder_notebook::SCOUT => Some(SCOUT_REWARD),
        CAPTAIN => Some(POTION_REWARD),
        DANTRY => Some(SIGIL_REWARD),
        _ => None,
    }
}
fn reward_items(id: u32) -> &'static [u32] {
    match id {
        GLYPH_REWARD => &[COBALT],
        SCOUT_REWARD => &crate::warder_notebook::REWARDS,
        POTION_REWARD => &[PURIFIED, CITADEL],
        SIGIL_REWARD => &[SIGIL],
        _ => &[],
    }
}
pub const REPEAT: u64 = 72000;
fn bad(s: &str) -> io::Error {
    io::Error::other(s)
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub phase: u32,
    pub started: u64,
    pub done: u64,
}
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Log {
    pub entries: BTreeMap<u32, State>,
    pub unlocked_until: u64,
    pub raid_credit: bool,
    pub flurry_until: u64,
}
pub struct Info {
    pub title: &'static str,
    pub level: u32,
    pub limit: u64,
    pub steps: &'static [&'static str],
    pub xp: u64,
}
pub fn info(id: u32) -> Info {
    match id {
        CRAG => Info {
            title: "Old Cragstone Excavation", level: 10, limit: 0, xp: 1000,
            steps: &[
                "Enter the excavation at 32.2N, 7.1W. Collect a seal fragment from one of the Drudges.",
                "Fuse a Jagged, Sharp and Small Seal Fragment under Quest Recipes.",
                "Use your Cragstone Library Seal on the Old Cragstone Library Portal.",
                "Enter the library and collect the Cragstone Blueprints.",
                "Give the Blueprints to the Warder of Cragstone at 32.8N, 12.7W.",
            ],
        },
        FORT => Info {
            title: "Isle of Tears Drudge Fort", level: 12, limit: 0, xp: 1700,
            steps: &[
                "Recover the Manuscript inside the Drudge Fort at 26.5N, 0.5E.",
                "Enter the Underground Tunnels with the Manuscript. Defeat a Profound Drudge Mystic.",
                "Give the Manuscript to the Warder Corporal near Rithwic.",
            ],
        },
        RAID => Info {
            title: "Drudge Potion Raid", level: 12, limit: 86400, xp: 1500,
            steps: &[
                "Kill a Drudge Potion Guard in the fort at 19.5N, 21.0E.",
                "Take the Drudge Potion Chest Key from the guard.",
                "Use the key on the Drudge Potion Chest, then open the chest to collect a potion.",
                "Give the potion to the Warder Captain inside the hideout at 20.6N, 14.0E.",
            ],
        },
        SEEK => Info {
            title: "Seek out Dantry the Warder", level: (-999i32) as u32, limit: 172800, xp: 600,
            steps: &[
                "Find Dantry the First Warder at 7.4N, 15.4E in Prosper Marches.",
            ],
        },
        BOOK => Info {
            title: "The Illuminated Manuscript", level: 15, limit: 86400, xp: 4000,
            steps: &[
                "Find the Illuminated Drudge's Manuscript behind the boss in the cave at 4.0N, 16.8E.",
                "Give the Illuminated Drudge's Manuscript to Dantry the First Warder.",
            ],
        },
        GLYPH_REWARD | SCOUT_REWARD | POTION_REWARD | SIGIL_REWARD => {
            let (title,steps):(&str,&[&str])=match id {
                GLYPH_REWARD=>("Talk to the Warder Corporal",&["Speak to the Warder Corporal for your Cobalt Glyph."]),
                SCOUT_REWARD=>("Talk to the Warder Scout",&["Speak to the Warder Scout for your Emblem of Order and glyphs."]),
                POTION_REWARD=>("Talk to the Warder Captain",&["Speak to the Warder Captain for your potion and glyph."]),
                _=>("Talk to Dantry the Warder",&["Speak to Dantry for your Asheron's Sigil."]),
            };
            Info{title,steps,level:(-999i32) as u32,limit:3600,xp:0}
        }
        VAULT => Info {
            title: "Slay the Drudge Keeper", level: 7, limit: 0, xp: 800,
            steps: &[
                "Enter the Esper Vault and slay the Drudge Keeper beyond the inner portal.",
            ],
        },
        _ => unreachable!(),
    }
}
impl Log {
    pub fn phase(&self, id: u32, time: u64) -> u32 {
        self.entries
            .get(&id)
            .filter(|s| {
                s.done == 0
                    && time >= s.started
                    && (info(id).limit == 0 || time - s.started < info(id).limit)
            })
            .map_or(0, |s| s.phase)
    }
    fn start(&mut self, id: u32, t: u64) -> bool {
        if self.phase(id, t) > 0
            || self
                .entries
                .get(&id)
                .is_some_and(|s| t < s.started || s.done != 0 && t < s.done.saturating_add(REPEAT))
        {
            return false;
        }
        self.entries.insert(
            id,
            State {
                phase: 1,
                started: t,
                done: 0,
            },
        );
        true
    }
    fn require(&self, id: u32, phase: u32, t: u64) -> io::Result<()> {
        if self.phase(id, t) != phase {
            return Err(bad(
                "Check your journal. This is not your current objective.",
            ));
        }
        Ok(())
    }
    fn step(&mut self, id: u32, phase: u32) {
        self.entries.get_mut(&id).unwrap().phase = phase;
    }
    fn finish(&mut self, id: u32, t: u64, rewards: &mut Vec<P>) {
        let s = self.entries.get_mut(&id).unwrap();
        s.done = t;
        s.phase = 0;
        rewards.extend(crate::quest_points::completion_rewards(id, info(id).xp));
        if id == VAULT {
            rewards.push(P::AwardQuestPoints(400));
        }
    }
    // Retail starts a separate one-hour quest even for the player who
    // hands in the item. The journal emits both edges of an immediate claim.
    pub(crate) fn offer_reward(&mut self, id: u32, t: u64, claimed: bool) {
        debug_assert!(is_reward(id));
        self.entries.insert(
            id,
            State {
                phase: u32::from(!claimed),
                started: t,
                done: if claimed { t } else { 0 },
            },
        );
    }
    pub fn claim_for(&self, npc: u32, t: u64) -> Option<u32> {
        reward_for(npc).filter(|&id| self.phase(id, t) == 1)
    }
    pub fn instructions(&self, id: u32, t: u64) -> String {
        let q = info(id);
        match self.phase(id, t) {
            0 if is_reward(id) => "Reward collected.".into(),
            0 => format!("{} complete. You earned {} experience.", q.title, q.xp),
            phase => q.steps[(phase - 1) as usize].into(),
        }
    }
    pub fn killed(&mut self, entity: u32, time: u64) -> Vec<P> {
        let mut rewards = Vec::new();
        match entity {
            MYSTIC if self.phase(FORT, time) == 2 => self.step(FORT, 3),
            GUARD if self.phase(RAID, time) == 1 => self.step(RAID, 2),
            KEEPER if self.phase(VAULT, time) == 1 => self.finish(VAULT, time, &mut rewards),
            _ => {}
        }
        rewards
    }
    pub fn key_run(&self, t: u64) -> Option<u64> {
        (self.phase(RAID, t) == 2).then(|| self.entries[&RAID].started)
    }
    pub fn gate(&self, target: u64, bag: &Inventory, t: u64) -> io::Result<()> {
        match target {
            LIBRARY if self.phase(CRAG, t) < 4 => {
                Err(bad("Use a Cragstone Library Seal on this portal."))
            }
            TUNNEL if self.phase(FORT, t) < 2 || owned(bag, MAP).is_none() => Err(bad(
                "Find the Manuscript before entering the Underground Tunnels.",
            )),
            RETURN if !self.entries.get(&VAULT).is_some_and(|s| s.done != 0) => Err(bad(
                "Defeat the Drudge Keeper before entering the shard chamber.",
            )),
            ESPER | BOSS if self.phase(VAULT, t) != 1 => {
                Err(bad("Use an Esper Glyph on the Esper Vault Dungeon portal."))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Credit {
    Kill(u32),
    Library,
    MeetDantry,
    ReadManuscript,
    HandIn(u32),
}
impl Credit {
    pub fn eligible(self, book: &Book, t: u64) -> bool {
        let m = &book.missions;
        let n = &book.notebook;
        use crate::warder_notebook::{BANDIT, SCOUT};
        match self {
            Self::Kill(BANDIT) => n.phase == 1 && n.active(t),
            Self::Kill(MYSTIC) => m.phase(FORT, t) == 2,
            Self::Kill(GUARD) => m.phase(RAID, t) == 1,
            Self::Kill(KEEPER) => m.phase(VAULT, t) == 1,
            Self::MeetDantry => m.raid_credit && m.phase(SEEK, t) == 1,
            Self::ReadManuscript => m.phase(BOOK, t) == 1,
            Self::Library => matches!(m.phase(CRAG, t), 1..=3),
            Self::HandIn(WARDER) => matches!(m.phase(CRAG, t), 4 | 5),
            Self::HandIn(SCOUT) => n.phase >= 2 && n.active(t),
            Self::HandIn(CORPORAL) => m.phase(FORT, t) == 3,
            Self::HandIn(CAPTAIN) => m.phase(RAID, t) >= 2,
            Self::HandIn(DANTRY) => m.phase(BOOK, t) >= 1,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Assist(Credit),
    // Replay older wm1 records with deferred Sigil delivery. Direct gifts now use Give.
    ReturnManuscript(u64),
    Talk(u32),
    Give(u32, u64),
    Take(u32),
    Fuse([u64; 3]),
    Unlock(u64, u64),
    Open,
}
pub struct Plan {
    pub items: Vec<I>,
    pub rewards: Vec<P>,
    pub quests: Book,
    pub text: String,
}
fn owned(bag: &Inventory, def: u32) -> Option<u64> {
    crate::arwic_mines::owned(bag, def)
}
pub fn protected(def: u32) -> bool {
    matches!(def, KEY | MAP | POTION | PLANS | SEAL | MANUSCRIPT)
}
// Stock physical and visual IDs. The bridge resolves 7230 art by definition + visual.
const ITEMS: &[(u32, u32, u32)] = &[
    (PARTS[0], 0xd99, 0x15da),
    (PARTS[1], 0xd9a, 0x15dc),
    (PARTS[2], 0xd9b, 0x15de),
    (SEAL, 0xd9c, 0x15df),
    (PLANS, 0xd98, 0x15d8),
    (MAP, 0xda5, 0x15ed),
    (KEY, 0x1cf, 0x26a),
    (POTION, 0xda7, 0x15f1),
    (PURIFIED, 0xda7, 0x15f1),
    (MANUSCRIPT, 0xda8, 0x15ef),
    (SIGIL, 0xd9f, 0x15e7),
    (COBALT, 0x1cf, 0x26a),
    (CITADEL, 0x1cf, 0x26a),
];
pub fn validate(
    dat: &mut crate::dat::Dat,
) -> io::Result<BTreeMap<u32, crate::inventory_request::Metadata>> {
    let mut result = BTreeMap::new();
    for &(id, v, p) in ITEMS {
        let physical = 0x47000000 | p;
        for did in [id, 0x1f000000 | v, physical, 0x81000000 | (id & 0xffffff)] {
            dat.read(did)?;
        }
        result.insert(
            id,
            crate::inventory_request::Metadata {
                implement: None,
                icon: 0,
                physical,
                equipment: None,
            },
        );
    }
    Ok(result)
}
pub fn item(def: u32, id: u64, slot: u16) -> Item {
    let visual = ITEMS.iter().find(|a| a.0 == def).unwrap().1 | 0x1f000000;
    Item {
        id,
        definition: def,
        visual,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: 0,
        location: Location::Bag(slot),
        roll: None,
    }
}

pub fn plan(
    book: &Book,
    bag: &Inventory,
    level: u16,
    action: Action,
    first: u64,
    t: u64,
) -> io::Result<Plan> {
    if t == 0
        || !bag.dense_bags()
        || book
            .missions
            .entries
            .values()
            .any(|s| s.started > t || s.done > t)
    {
        return Err(bad("Invalid Warder inventory or clock."));
    }
    let mut quests = book.clone();
    let mut rewards = Vec::new();
    let mut items = Vec::new();
    let mut text = String::new();
    let mut working = bag.clone();
    let mut serial = first;
    let mut apply = |command: I| -> io::Result<()> {
        working = working.apply(&command).map_err(io::Error::other)?;
        items.push(command);
        Ok(())
    };
    let consume = |def: u32, id: u64| -> io::Result<I> {
        if !bag.items().any(|x| {
            x.id == id
                && x.definition == def
                && x.quantity == 1
                && matches!(x.location, Location::Bag(_))
        }) {
            return Err(bad("Offer the required item from your backpack."));
        }
        Ok(I::ConsumeDense { item: id })
    };
    let mut grants = Vec::new();
    let delayed = matches!(action, Action::ReturnManuscript(_));
    let action = if let Action::ReturnManuscript(id) = action {
        Action::Give(DANTRY, id)
    } else {
        action
    };
    let objective = match action {
        Action::Assist(c) if !c.eligible(book, t) => {
            return Err(bad("No matching fellowship objective."))
        }
        Action::Assist(Credit::Kill(entity)) => {
            quests.notebook = quests.notebook.killed(entity, t);
            rewards.extend(quests.missions.killed(entity, t));
            None
        }
        Action::Assist(Credit::ReadManuscript) => {
            quests.missions.step(BOOK, 2);
            Some(BOOK)
        }
        Action::Assist(Credit::Library) => {
            quests.missions.step(CRAG, 4);
            Some(CRAG)
        }
        Action::Assist(Credit::HandIn(crate::warder_notebook::SCOUT)) => {
            quests.notebook.complete(t, &mut rewards);
            quests.missions.offer_reward(SCOUT_REWARD, t, false);
            Some(SCOUT_REWARD)
        }
        Action::Talk(npc) if quests.missions.claim_for(npc, t).is_some() => {
            let id = quests.missions.claim_for(npc, t).unwrap();
            grants.extend_from_slice(reward_items(id));
            let state = quests.missions.entries.get_mut(&id).unwrap();
            state.phase = 0;
            state.done = t;
            Some(id)
        }
        Action::Talk(npc @ (WARDER | CORPORAL)) => {
            let c = book
                .warder
                .converse(npc, level, book.esper.completed > 0, t)?;
            quests.warder = c.book;
            rewards.extend(c.rewards);
            text = c.text;
            let id = if npc == WARDER { CRAG } else { FORT };
            if id == CRAG && level < 7 {
                text.push_str(" Reach level 7 to help at the excavation.");
                None
            } else {
                quests.missions.start(id, t);
                Some(id)
            }
        }
        Action::Talk(CAPTAIN) => {
            let p = crate::warder_notebook::plan(
                book,
                bag,
                level,
                crate::warder_notebook::Action::Captain,
                first,
                t,
            )?;
            quests = p.quests;
            rewards = p.rewards;
            text = p.text;
            if quests.notebook.captain_completed == 0 {
                None
            } else {
                if quests.missions.start(RAID, t) {
                    quests.missions.unlocked_until = 0;
                    for x in bag.items().filter(|x| matches!(x.definition, KEY | POTION)) {
                        apply(consume(x.definition, x.id)?)?;
                    }
                }
                if quests.missions.raid_credit
                    && quests
                        .missions
                        .entries
                        .get(&SEEK)
                        .is_some_and(|s| s.done == 0)
                {
                    quests.missions.start(SEEK, t);
                }
                Some(RAID)
            }
        }
        Action::Talk(DANTRY) | Action::Assist(Credit::MeetDantry)
            if quests.missions.raid_credit =>
        {
            if quests.missions.phase(SEEK, t) == 1 {
                quests.missions.finish(SEEK, t, &mut rewards);
            }
            if quests.missions.start(BOOK, t) {
                if let Some(i) = owned(bag, MANUSCRIPT) {
                    apply(consume(MANUSCRIPT, i)?)?;
                }
            }
            Some(BOOK)
        }
        Action::Take(def) if PARTS.contains(&def) => {
            if quests.missions.phase(CRAG, t) == 1 {
                quests.missions.step(CRAG, 2);
            }
            grants.push(def);
            (quests.missions.phase(CRAG, t) == 2).then_some(CRAG)
        }
        Action::Fuse(ids) => {
            quests.missions.require(CRAG, 2, t)?;
            for def in PARTS {
                let id = ids
                    .into_iter()
                    .find(|i| bag.items().any(|x| x.id == *i && x.definition == def))
                    .ok_or_else(|| {
                        bad("Choose one Jagged, one Sharp and one Small Seal Fragment.")
                    })?;
                apply(consume(def, id)?)?;
            }
            grants.push(SEAL);
            quests.missions.step(CRAG, 3);
            Some(CRAG)
        }
        Action::Unlock(target, id) if crate::order_cache::site(target).is_some() => {
            let emblem = bag
                .items()
                .find(|x| {
                    x.id == id
                        && x.definition == crate::warder_notebook::REWARDS[0]
                        && matches!(x.location, Location::Bag(_))
                })
                .ok_or_else(|| bad("Use an Emblem of Order from your backpack."))?;
            if emblem.quantity > 1 {
                apply(I::Split {
                    item: id,
                    new_id: first,
                    quantity: 1,
                    destination: bag
                        .free_slot()
                        .ok_or_else(|| bad("Make room to split the Emblem stack."))?,
                })?;
                apply(I::ConsumeDense { item: first })?;
            } else {
                apply(I::ConsumeDense { item: id })?;
            }
            None
        }
        Action::Unlock(LIBRARY, id) => {
            quests.missions.require(CRAG, 3, t)?;
            apply(consume(SEAL, id)?)?;
            quests.missions.step(CRAG, 4);
            Some(CRAG)
        }
        Action::Unlock(ESPER, id) => {
            if level < 6 {
                return Err(bad("Reach level 6 to enter the Esper Vault."));
            }
            if !quests.missions.start(VAULT, t) {
                return Err(bad("The Esper Vault is already active or on cooldown."));
            }
            apply(consume(crate::esper_camp::GLYPH, id)?)?;
            Some(VAULT)
        }
        Action::Take(def @ (PLANS | MAP | MANUSCRIPT | KEY)) => {
            let (q, phase) = match def {
                PLANS => (CRAG, 4),
                MAP => (FORT, 1),
                MANUSCRIPT => (BOOK, 1),
                _ => (RAID, 2),
            };
            // If separated from the carrier, a fellow can still retrieve
            // their own copy at the manuscript, without a second phase change.
            let shared_book = def == MANUSCRIPT && quests.missions.phase(BOOK, t) == 2;
            if !shared_book {
                quests.missions.require(q, phase, t)?;
            }
            // A fellow can still have their personal copy when another
            // player returned the group's map or blueprints. Revisit the
            // pickup in the new run without duplicating the protected item.
            if owned(bag, def).is_none() {
                grants.push(def);
            } else if !matches!(def, MAP | PLANS) {
                return Err(bad("You already carry that quest item."));
            }
            quests.missions.step(q, phase + 1);
            Some(q)
        }
        Action::Unlock(CHEST_INSTANCE, id) => {
            quests.missions.require(RAID, 3, t)?;
            if owned(bag, KEY) != Some(id) {
                return Err(bad("Use your Drudge Potion Chest Key."));
            }
            quests.missions.unlocked_until = t.saturating_add(60);
            text = "The chest is unlocked. Open it now to take the potion.".into();
            None
        }
        Action::Open => {
            quests.missions.require(RAID, 3, t)?;
            if quests.missions.unlocked_until <= t {
                return Err(bad("Use the Drudge Potion Chest Key on the chest first."));
            }
            apply(consume(
                KEY,
                owned(bag, KEY).ok_or_else(|| bad("Recover the key."))?,
            )?)?;
            quests.missions.unlocked_until = 0;
            grants.push(POTION);
            quests.missions.step(RAID, 4);
            Some(RAID)
        }
        Action::Give(npc, _) | Action::Assist(Credit::HandIn(npc)) => {
            let (q, phase, def) = match npc {
                WARDER => (CRAG, 5, PLANS),
                CORPORAL => (FORT, 3, MAP),
                CAPTAIN => (RAID, 4, POTION),
                DANTRY => (BOOK, 2, MANUSCRIPT),
                _ => return Err(bad("This is not the right recipient.")),
            };
            let claim_now = matches!(action, Action::Give(..)) && !delayed;
            if let Action::Give(_, id) = action {
                quests.missions.require(q, phase, t)?;
                apply(consume(def, id)?)?;
            }
            quests.missions.finish(q, t, &mut rewards);
            if let Some(id) = reward_for(npc) {
                quests.missions.offer_reward(id, t, claim_now);
                if claim_now {
                    grants.extend_from_slice(reward_items(id));
                } else {
                    text = format!("{} You have one hour.", info(id).steps[0]);
                }
            }
            match q {
                CRAG => {
                    quests.missions.flurry_until = t.saturating_add(10800);
                }
                FORT => {}
                RAID => {
                    quests.missions.unlocked_until = 0;
                    quests.missions.raid_credit = true;
                    quests.missions.start(SEEK, t);
                }
                BOOK => {
                    if level >= 13 && !quests.recovered.0.contains_key(&crate::slavetaker::SEEK) {
                        let (_, changes, next) = crate::slavetaker::plan(
                            &quests.recovered,
                            bag,
                            DANTRY,
                            None,
                            level,
                            t,
                            first,
                        )?;
                        quests.recovered = next;
                        rewards.extend(changes);
                    }
                }
                _ => unreachable!(),
            }
            Some(q)
        }
        _ => return Err(bad("This item cannot be used for that task.")),
    };
    for def in grants {
        let slot = working
            .free_slot()
            .ok_or_else(|| bad("Make room in your backpack for the reward."))?;
        let command = I::Grant(if crate::warder_notebook::REWARDS.contains(&def) {
            crate::warder_notebook::item(def, serial, slot)?
        } else {
            item(def, serial, slot)
        });
        working = working.apply(&command).map_err(io::Error::other)?;
        items.push(command);
        serial = serial
            .checked_add(1)
            .ok_or_else(|| bad("Item ID overflow"))?;
    }
    if let Some(id) = objective {
        text.push(' ');
        text.push_str(&quests.missions.instructions(id, t));
    }
    Ok(Plan {
        items,
        rewards,
        quests,
        text: text.trim().into(),
    })
}
pub const CHEST_INSTANCE: u64 = 0x8140d50100000006;
pub fn pickup(id: u64) -> Option<u32> {
    match id {
        0x8140d50100000003 => Some(PLANS),
        0x8140d50100000005 => Some(MAP),
        0x8140d50100000007 => Some(MANUSCRIPT),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::ITEM_NAMESPACE;

    #[test]
    fn wrong_or_duplicate_gifts_do_not_settle_a_mission() {
        let mut book = Book::default();
        let id = ITEM_NAMESPACE + 1;
        let bag = Inventory::default()
            .apply(&I::Grant(item(MAP, id, 0)))
            .unwrap();
        book.missions.start(FORT, 10);
        book.missions.step(FORT, 2);
        assert!(plan(&book, &bag, 20, Action::Give(CORPORAL, id), id + 1, 11).is_err());
        book.missions.killed(MYSTIC, 12);
        assert!(plan(&book, &bag, 20, Action::Give(WARDER, id), id + 1, 13).is_err());
        let result = plan(&book, &bag, 20, Action::Give(CORPORAL, id), id + 1, 13).unwrap();
        assert_eq!(result.items.len(), 2);
        assert!(plan(
            &result.quests,
            &bag,
            20,
            Action::Give(CORPORAL, id),
            id + 1,
            14
        )
        .is_err());
        let mut log = result.quests.missions;
        assert!(!log.start(FORT, 13 + REPEAT - 1));
        assert!(log.start(FORT, 13 + REPEAT));
    }

    #[test]
    fn raid_relocks_and_expires_without_losing_the_key() {
        let mut book = Book::default();
        let id = ITEM_NAMESPACE + 1;
        let bag = Inventory::default()
            .apply(&I::Grant(item(KEY, id, 0)))
            .unwrap();
        book.missions.start(RAID, 1);
        book.missions.killed(GUARD, 2);
        assert_eq!(book.missions.key_run(2), Some(1));
        book.missions.step(RAID, 3);
        let p = plan(
            &book,
            &bag,
            15,
            Action::Unlock(CHEST_INSTANCE, id),
            id + 1,
            5,
        )
        .unwrap();
        assert!(p.items.is_empty());
        assert!(plan(&p.quests, &bag, 15, Action::Open, id + 1, 64).is_ok());
        assert!(plan(&p.quests, &bag, 15, Action::Open, id + 1, 65).is_err());
        assert_eq!(p.quests.missions.phase(RAID, 86401), 0);
        assert!(plan(
            &p.quests,
            &bag,
            15,
            Action::Unlock(CHEST_INSTANCE, id),
            id + 1,
            86401
        )
        .is_err());
    }

    #[test]
    fn full_pack_retains_the_potion_and_no_referral() {
        let mut book = Book::default();
        book.missions.start(RAID, 1);
        book.missions.step(RAID, 4);
        let mut bag = Inventory::default();
        let mut next = ITEM_NAMESPACE + 1;
        while let Some(slot) = bag.free_slot() {
            bag = bag
                .apply(&I::Grant(item(
                    if slot == 0 { POTION } else { PARTS[0] },
                    next,
                    slot,
                )))
                .unwrap();
            next += 1;
        }
        assert!(plan(
            &book,
            &bag,
            20,
            Action::Give(CAPTAIN, ITEM_NAMESPACE + 1),
            next,
            20
        )
        .is_err());
        assert!(owned(&bag, POTION).is_some());
        assert!(!book.missions.raid_credit);
        assert_eq!(book.missions.phase(SEEK, 20), 0);
    }

    #[test]
    fn fellowship_stages_require_an_active_quest_and_claim_once_at_the_right_npc() {
        let empty = Inventory::default();
        let first = ITEM_NAMESPACE + 1;
        for (quest, phase, npc, reward) in [
            (FORT, 3, CORPORAL, GLYPH_REWARD),
            (RAID, 2, CAPTAIN, POTION_REWARD),
            (BOOK, 1, DANTRY, SIGIL_REWARD),
        ] {
            let mut b = Book::default();
            let action = Action::Assist(Credit::HandIn(npc));
            assert!(plan(&b, &empty, 20, action, first, 9).is_err());
            b.missions.start(quest, 10);
            b.missions.step(quest, phase);
            let given = plan(&b, &empty, 20, action, first, 20).unwrap();
            assert!(!given.rewards.is_empty() && given.items.is_empty());
            let b = given.quests;
            assert!(plan(&b, &empty, 20, action, first, 21).is_err());
            assert_eq!(b.missions.claim_for(npc, 3619), Some(reward));
            assert_eq!(b.missions.claim_for(WARDER, 21), None);
            assert_eq!(b.missions.claim_for(npc, 3620), None);
            let claim = plan(&b, &empty, 20, Action::Talk(npc), first, 3619).unwrap();
            assert!(claim.rewards.is_empty());
            assert_eq!(claim.items.len(), reward_items(reward).len());
            for (command, d) in claim.items.iter().zip(reward_items(reward)) {
                assert!(matches!(command,I::Grant(item) if item.definition==*d));
            }
            assert_eq!(claim.quests.missions.claim_for(npc, 3619), None);
        }
    }

    #[test]
    fn fellow_can_repeat_the_fort_with_their_unspent_manuscript() {
        let mut b = Book::default();
        b.missions.start(FORT, 1);
        b.missions.step(FORT, 2);
        let first = ITEM_NAMESPACE + 1;
        let bag = Inventory::default()
            .apply(&I::Grant(item(MAP, first, 0)))
            .unwrap();
        for (action, t) in [(Credit::Kill(MYSTIC), 2), (Credit::HandIn(CORPORAL), 3)] {
            b = plan(&b, &bag, 20, Action::Assist(action), first + 1, t)
                .unwrap()
                .quests;
        }
        assert!(b.missions.start(FORT, REPEAT + 3));
        let again = plan(&b, &bag, 20, Action::Take(MAP), first + 1, REPEAT + 4).unwrap();
        assert!(again.items.is_empty());
        assert!(again.quests.missions.gate(TUNNEL, &bag, REPEAT + 4).is_ok());
    }

    #[test]
    fn full_pack_does_not_spend_a_deferred_reward() {
        let mut b = Book::default();
        b.missions.offer_reward(POTION_REWARD, 1, false);
        let mut bag = Inventory::default();
        let mut next = ITEM_NAMESPACE + 1;
        while bag.available_slots() > 1 {
            bag = bag
                .apply(&I::Grant(item(PARTS[0], next, bag.free_slot().unwrap())))
                .unwrap();
            next += 1;
        }
        assert!(plan(&b, &bag, 20, Action::Talk(CAPTAIN), next, 3).is_err());
        let claim = plan(
            &b,
            &Inventory::default(),
            20,
            Action::Talk(CAPTAIN),
            next,
            4,
        )
        .unwrap();
        assert_eq!(claim.items.len(), 2);
    }

    #[test]
    fn party_passage_and_keeper_credit_are_scoped_to_live_runs() {
        let mut b = Book::default();
        let bag = Inventory::default();
        let credit = |b: &Book, c| plan(b, &bag, 20, Action::Assist(c), ITEM_NAMESPACE + 1, 10);
        assert!(credit(&b, Credit::Library).is_err());
        b.missions.start(CRAG, 2);
        b = credit(&b, Credit::Library).unwrap().quests;
        assert!(b.missions.gate(LIBRARY, &bag, 10).is_ok());
        let complete = credit(&b, Credit::HandIn(WARDER)).unwrap();
        assert_eq!(complete.quests.missions.flurry_until, 10810);
        assert!(b.missions.gate(RETURN, &bag, 10).is_err());
        b.missions.start(VAULT, 2);
        let keeper = credit(&b, Credit::Kill(KEEPER)).unwrap();
        assert_eq!(keeper.rewards.len(), 2);
        assert!(keeper.quests.missions.gate(RETURN, &bag, 10).is_ok());
        assert!(credit(&keeper.quests, Credit::Kill(KEEPER)).is_err());
    }

    #[test]
    fn order_cache_consumes_only_one_emblem_and_never_a_sigil() {
        let id = ITEM_NAMESPACE + 1;
        let mut emblem =
            crate::warder_notebook::item(crate::warder_notebook::REWARDS[0], id, 0).unwrap();
        emblem.quantity = 3;
        let mut bag = Inventory::default().apply(&I::Grant(emblem)).unwrap();
        bag = bag.apply(&I::Grant(item(SIGIL, id + 1, 1))).unwrap();
        let unlock = |n| {
            plan(
                &Book::default(),
                &bag,
                20,
                Action::Unlock(CACHE, n),
                id + 2,
                10,
            )
        };
        assert!(unlock(id + 1).is_err());
        let p = unlock(id).unwrap();
        for command in p.items {
            bag = bag.apply(&command).unwrap();
        }
        assert_eq!(bag.items().find(|i| i.id == id).unwrap().quantity, 2);
        assert_eq!(bag.items().count(), 2);
    }

    #[test]
    fn credit_crosses_outdoor_cells_but_not_the_range_or_another_dungeon() {
        use crate::movement::Placement;
        let p = |cell, x, z| Placement {
            cell,
            coordinates: [x, 30., z],
            heading: 0,
        };
        let a = p(0x7a950006, 0., 20.);
        assert!(in_credit_range(a, p(0x79950026, 96., 20.)));
        assert!(!in_credit_range(a, p(0x79950026, 95.99, 20.)));
        assert!(!in_credit_range(a, p(0x79950026, 96., 21.)));
        assert!(!in_credit_range(a, p(0x7a950100, 0., 20.)));
        assert!(!in_credit_range(
            p(0x7a950100, 0., 20.),
            p(0x79950100, 0., 20.)
        ));
        assert!(in_credit_range(
            p(0x07f2013e, 60., 1.),
            p(0x07f2013d, 20., 1.)
        ));
    }

    #[test]
    fn paired_book_claims_match_the_carrier_and_helper() {
        let empty = Inventory::default();
        let first = ITEM_NAMESPACE + 1;
        let mut b = Book::default();
        b.missions.raid_credit = true;
        b.missions.start(SEEK, 1);
        for (i, c) in [Credit::MeetDantry, Credit::ReadManuscript]
            .into_iter()
            .enumerate()
        {
            let p = plan(&b, &empty, 20, Action::Assist(c), first, 2 + i as u64).unwrap();
            assert!(p.items.is_empty());
            b = p.quests;
            assert_eq!(b.missions.phase(BOOK, 4), i as u32 + 1);
            assert!(!c.eligible(&b, 4));
        }
        let helper = plan(
            &b,
            &empty,
            20,
            Action::Assist(Credit::HandIn(DANTRY)),
            first,
            5,
        )
        .unwrap();
        assert!(helper.items.is_empty());
        assert_eq!(
            helper.quests.missions.claim_for(DANTRY, 6),
            Some(SIGIL_REWARD)
        );
        let carrying = empty.apply(&I::Grant(item(MANUSCRIPT, first, 0))).unwrap();
        let give = plan(&b, &carrying, 20, Action::Give(DANTRY, first), first + 1, 5).unwrap();
        assert!(matches!(give.items.last(),Some(I::Grant(it)) if it.definition==SIGIL));
        assert_eq!(give.quests.missions.claim_for(DANTRY, 6), None);
        let old = plan(
            &b,
            &carrying,
            20,
            Action::ReturnManuscript(first),
            first + 1,
            5,
        )
        .unwrap();
        assert_eq!(old.quests.missions.claim_for(DANTRY, 6), Some(SIGIL_REWARD));
    }

    #[test]
    fn sealed_routes_and_keeper_are_gated() {
        let mut log = Log::default();
        let bag = Inventory::default();
        for gate in [LIBRARY, TUNNEL, ESPER, BOSS] {
            assert!(log.gate(gate, &bag, 1).is_err());
        }
        assert!(log.killed(KEEPER, 1).is_empty());
        log.start(VAULT, 2);
        assert!(log.gate(BOSS, &bag, 2).is_ok());
        assert_eq!(log.killed(KEEPER, 3).len(), 2);
        assert!(log.killed(KEEPER, 4).is_empty());
    }
}
