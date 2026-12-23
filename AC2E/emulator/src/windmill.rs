//! Starter route from Arwic through Kehan to Esper. Versioned `w1` and `w2` journal policy.
//! Native map/gear/glyph and journal identities; reconstructed server transitions.
use crate::{
    inventory::{Command, Inventory, Item, Location},
    quests::Book,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, sync::OnceLock};
pub const QUEST: u32 = 0x400000c7;
pub const CHALLENGE: u16 = 6;
const BASE_XP: u64 = 200;
pub const FIND_MILLER: u32 = 0x400000c2;
pub const FIND_WARDER: u32 = 0x400000cb;
pub const MILLER: u32 = 0x470015c4;
pub const WARDER: u32 = 0x470015c2;
pub const WINDMILL: u32 = 0x470015ce;
// Includes the two recorded approach distances (5.17 m and 6.97 m).
pub const MILL_REACH: f32 = 7.;
pub const MAP: u32 = 0x47002fa8;
pub const GEAR: u32 = 0x470015b0;
pub const GLYPH: u32 = 0x470010a0;
pub const STONE: u32 = 0x470010f4;
pub const MAP_RECIPE: u32 = 0x6f005d72;
pub const WARDER_LIMIT: u64 = 172800;
pub const LIMIT: u64 = 86400;
pub const REPEAT: u64 = 72000;
// Renewed Focus, stat 0x40108: additive field 36 magnitude and field 0 duration.
pub const RENEWED_FOCUS_VIGOR: u32 = 40;
const RENEWED_FOCUS_SECONDS: u64 = 10800;

pub fn renewed_focus_effect() -> u32 {
    if crate::data_profile::unconverted_7230() { 0x6f001b1f } else { 0x6f00022a }
}
fn bad(s: &str) -> io::Error {
    io::Error::other(s)
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub phase: u32,
    pub started: u64,
    pub completed: u64,
    // Reconstructed from the pre-turn-in level during journal replay.
    pub repair_xp: u64,
    pub last_action: u64,
    pub miller_started: u64,
    pub miller_completed: u64,
    // January 2017 uses an untimed introduction. Earlier standalone
    // referrals in saved journals retain their original 48-hour deadline.
    pub open_ended: bool,
    pub timed_warder: bool,
    pub map_recipe: bool,
    pub warder_started: u64,
    pub warder_completed: u64,
}
#[derive(Deserialize)]
pub struct Asset {
    pub id: u32,
    pub name: String,
    pub visual: u32,
    pub physical: u32,
    quality_hash: String,
}
#[derive(Deserialize)]
pub struct Content {
    pub items: Vec<Asset>,
    pub map_location: [f64; 4],
    pub map_radius: f32,
}
pub fn content() -> &'static Content {
    static C: OnceLock<Content> = OnceLock::new();
    C.get_or_init(|| {
        serde_json::from_str(include_str!("../content/windmill-v1.json")).expect("windmill policy")
    })
}
pub fn validate(
    dat: &mut crate::dat::Dat,
) -> io::Result<BTreeMap<u32, crate::inventory_request::Metadata>> {
    let mut result = BTreeMap::new();
    for a in &content().items {
        let raw = dat.read(0x81000000 | (a.id & 0xffffff))?;
        let h = raw.iter().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        });
        if format!("{h:016x}") != a.quality_hash {
            return Err(bad("Windmill DAT profile changed"));
        }
        for did in [a.id, a.visual, a.physical] {
            dat.read(did)?;
        }
        result.insert(
            a.id,
            crate::inventory_request::Metadata {
                implement: None,
                icon: 0,
                physical: a.physical,
                equipment: None,
            },
        );
    }
    Ok(result)
}
pub fn item(definition: u32, id: u64, slot: u16) -> io::Result<Item> {
    let a = content()
        .items
        .iter()
        .find(|a| a.id == definition)
        .ok_or_else(|| bad("Unknown windmill item"))?;
    Ok(Item {
        id,
        definition,
        visual: a.visual,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: 0,
        location: Location::Bag(slot),
        roll: None,
    })
}
/// A map bearing is transient. Do not share it across players, replacement
/// maps or logins. The quarry position and actual discovery are durable.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bearing {
    item: u64,
    x: f32,
    y: f32,
    distance: f32,
}
impl Bearing {
    pub fn new(item: u64, point: crate::movement::Placement, distance: f32) -> Self {
        Self {
            item,
            x: (point.cell >> 24) as f32 * 160. + point.coordinates[0],
            y: ((point.cell >> 16) & 255) as f32 * 160. + point.coordinates[1],
            distance,
        }
    }

    // Retail sends two DisplayStringInfo messages. Interpolate the bands
    // between recorded bearings in 1484598119 and 1485087416.
    fn keys(self, previous: Option<Self>) -> [u32; 2] {
        let range = if self.distance <= 100. { 0xee1d47e8 }
            else if self.distance <= 200. { 0x81ebe5bb }
            else if self.distance <= 400. { 0x382785d1 }
            else { 0x9cf9a076 };
        let progress = match previous.filter(|p| p.item == self.item) {
            None => 0x0b6b893e,
            Some(p) if (p.x - self.x).hypot(p.y - self.y) < 5. => 0x8d4763b1,
            Some(p) => {
                let delta = p.distance - self.distance;
                if delta.abs() < 5. { 0xfcce9d30 }
                else if delta >= 100. { 0x9a8f597a }
                else if delta > 0. { 0x6e289969 }
                else if delta <= -100. { 0x928fe97c }
                else { 0x682099d9 }
            }
        };
        [range, progress]
    }
    pub fn messages(self, previous: Option<Self>) -> Vec<Vec<u8>> {
        use ac2_net::protocol::{ScriptMessage, StringInfo};
        self.keys(previous).into_iter().map(|string_id| ScriptMessage::DisplayStringInfo {
            function: crate::script::CHAT_STRING,
            kind: 1,
            text: StringInfo { table_id: 0x25007c5c, string_id, ..Default::default() },
        }.to_broadcast()).collect()
    }
}

pub fn map_target() -> [i32; 2] {
    let p = content().map_location;
    let cell = p[0] as u32;
    [
        ((cell >> 24) * 160) as i32 + p[1] as i32,
        (((cell >> 16) & 255) * 160) as i32 + p[2] as i32,
    ]
}
pub fn survey_map() -> &'static crate::harvesting::Map {
    static M: OnceLock<crate::harvesting::Map> = OnceLock::new();
    M.get_or_init(|| {
        let p = map_target();
        crate::harvesting::Map {
            id: MAP,
            region: 0,
            mine: 0x47002c6b,
            bounds: [p[0], p[1], p[0], p[1]],
            radius: content().map_radius as u32,
        }
    })
}
impl State {
    pub fn renewed_focus(&self, now: u64) -> Option<crate::effects::Lifetime> {
        crate::effects::Lifetime::from_quest(self.completed, RENEWED_FOCUS_SECONDS, now)
    }
    pub fn active(&self, time: u64) -> bool {
        (1..=4).contains(&self.phase) && time >= self.started && time - self.started < LIMIT
    }
    pub fn warder_pending(&self, now: u64) -> bool {
        self.warder_started != 0 && self.warder_completed == 0 && now >= self.warder_started
            && (!self.timed_warder || now - self.warder_started < WARDER_LIMIT)
    }
    pub fn needs_referral(&self, time: u64, arwic_completed: u64) -> bool {
        self.miller_started == 0
            || (!self.open_ended && self.miller_completed == 0 && time.saturating_sub(self.miller_started) >= 172800)
            || (self.miller_completed > 0
                && arwic_completed > self.miller_started
                && time.saturating_sub(self.miller_completed) >= REPEAT)
    }
    pub fn guidance(&self) -> &'static str {
        match self.phase {
            1 if self.map_recipe => "Craft the Starter Stone Surveyor's Map of Osteth or ask the Miller for a map. Use it south of Kehan. Drag the unused map onto the Miller for a portal partway there. Bring a Rock Hammer for the quarry.",
            1 => {
                "Use The Miller's Map south of Kehan to find a Stone Quarry. Drag the unused map onto the Miller for a portal partway there. Craft a Rock Hammer under Starter Tools, harvest Stone, then select the Miller and use one Stone from your bag. You have 24 hours from acceptance."
            }
            2 => {
                "Harvest the quarry with a Rock Hammer. Return to the Miller of Kehan and use one Stone from your bag while she is selected."
            }
            3 => {
                "Take the Massive Gear to the Windmill north of Kehan, near 46.9N, 11.5E. Select the Windmill and use the gear from your bag."
            }
            4 => "You repaired the Windmill. Return to the Miller of Kehan for your reward.",
            5 => {
                "You received 150 quest points, a Lost Wish Glyph and Renewed Focus. Your maximum vigor increases by 40 for three hours. Speak to the Esper Warder in Millstone at 37.5N, 19.9W. The windmill task can be repeated after 20 hours."
            }
            _ => "Speak to the Miller of Kehan in Kehan at 42.6N, 11.2E.",
        }
    }
    pub fn entries(&self) -> Vec<(u32, &'static str, String, u32, u64, u64, u64)> {
        let mut entries = Vec::new();
        if self.miller_started > 0 {
            entries.push((
                FIND_MILLER,
                "Find the Miller of Kehan",
                if self.miller_completed > 0 {
                    "You found the Miller of Kehan. Earned 30 experience.".into()
                } else if self.open_ended {
                    "Speak to the Miller of Kehan at 42.6N, 11.2E.".into()
                } else {
                    "Speak to the Miller of Kehan at 42.5N, 11.2E within 48 hours.".into()
                },
                1,
                self.miller_started,
                self.miller_completed,
                if self.open_ended { 0 } else { 172800 },
            ));
        }
        if self.phase > 0 {
            entries.push((
                QUEST,
                "Kehan Windmill Quest",
                if self.completed != 0 {
                    format!("You earned {} experience. {}", self.repair_xp, self.guidance())
                } else {
                    self.guidance().into()
                },
                self.phase,
                self.started,
                self.completed,
                LIMIT,
            ));
        }
        if self.warder_started > 0 {
            entries.push((
                FIND_WARDER,
                "Find the Esper Reaches Warder",
                if self.warder_completed > 0 {
                    "You found the Esper Warder. Ask about the Drudge Outcast Camp.".into()
                } else {
                    "Speak to the Esper Warder in Millstone at 37.5N, 19.9W.".into()
                },
                1,
                self.warder_started,
                self.warder_completed,
                if self.timed_warder { WARDER_LIMIT } else { 0 },
            ));
        }
        entries
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Action {
    Refer,
    Talk,
    TeachMap,
    CraftMap,
    GiveStone { item: u64, quantity: u32 },
    Stone(u64),
    Gear(u64),
    Locate { item: u64, point: [u32; 4] },
    Warder,
}
impl Action {
    pub fn encode(self) -> String {
        serde_json::to_string(&self).unwrap()
    }
    pub fn decode(s: &str) -> io::Result<Self> {
        serde_json::from_str(s).map_err(io::Error::other)
    }
}
pub struct Plan {
    pub items: Vec<Command>,
    pub rewards: Vec<crate::progression::Command>,
    pub quests: Book,
    pub professions: crate::professions::Book,
}
fn owned(bag: &Inventory, definition: u32) -> Option<&Item> {
    bag.items()
        .find(|i| i.definition == definition && matches!(i.location, Location::Bag(_)))
}
fn grant(
    bag: &mut Inventory,
    commands: &mut Vec<Command>,
    definition: u32,
    id: u64,
) -> io::Result<()> {
    let slot = bag
        .free_slot()
        .ok_or_else(|| bad("Make room in your backpack for the quest item."))?;
    let c = Command::Grant(item(definition, id, slot)?);
    *bag = bag.apply(&c).map_err(io::Error::other)?;
    commands.push(c);
    Ok(())
}
fn consume(
    bag: &mut Inventory,
    commands: &mut Vec<Command>,
    id: u64,
    definition: u32,
) -> io::Result<Item> {
    let i = bag
        .items()
        .find(|i| {
            i.id == id && i.definition == definition && matches!(i.location, Location::Bag(_))
        })
        .cloned()
        .ok_or_else(|| bad("The required quest item must be in your backpack."))?;
    let c = Command::ConsumeStackDense {
        item: id,
        quantity: i.quantity,
    };
    *bag = bag.apply(&c).map_err(io::Error::other)?;
    commands.push(c);
    Ok(i)
}
fn give_map(bag: &mut Inventory, items: &mut Vec<Command>, jobs: &mut crate::professions::Book, first: u64) -> io::Result<()> {
    grant(bag, items, MAP, first)?;
    jobs.1.jobs.insert(first, crate::harvesting::Job {
        definition: MAP, target: map_target(), point: None, remaining: 3, expires: 0,
    });
    Ok(())
}

pub fn plan(
    book: &Book,
    inventory: &Inventory,
    professions: &crate::professions::Book,
    action: Action,
    first: u64,
    time: u64,
) -> io::Result<Plan> {
    plan_version(book, inventory, professions, action, first, time, None)
}

pub(crate) fn current_plan(
    book: &Book, inventory: &Inventory, professions: &crate::professions::Book,
    level: u16, action: Action, first: u64, time: u64,
) -> io::Result<Plan> {
    plan_version(book, inventory, professions, action, first, time, Some(level))
}

// Replay w1 using the original grant order, clocks and split semantics.
// w2 records the selected map path in the action, independent of the DAT at replay.
fn plan_version(
    book: &Book, inventory: &Inventory, professions: &crate::professions::Book,
    action: Action, first: u64, time: u64, level: Option<u16>,
) -> io::Result<Plan> {
    if time == 0 || time < book.windmill.last_action || !inventory.dense_bags() {
        return Err(bad("Invalid windmill state or clock"));
    }
    let mut next = book.clone();
    let mut bag = inventory.clone();
    let mut jobs = professions.clone();
    let mut items = vec![];
    let mut rewards = vec![];
    let s = &mut next.windmill;
    match action {
        Action::Refer => {
            if book.arwic.phase != 5 {
                return Err(bad("Complete the Arwic Mines lesson first."));
            }
            if s.needs_referral(time, book.arwic.completed) {
                s.open_ended = false;
                s.miller_started = time;
                s.miller_completed = 0;
            }
        }
        Action::Talk | Action::TeachMap => {
            if s.miller_started > 0 && s.miller_completed == 0 && (s.open_ended || time - s.miller_started < 172800) {
                s.miller_completed = time;
                rewards.extend(crate::quest_points::completion_rewards(FIND_MILLER, 30));
            }
            if s.phase == 0
                || (s.phase == 5 && time >= s.completed + REPEAT)
                || ((1..=4).contains(&s.phase) && !s.active(time))
            {
                // Retire only this player's old maps, deposits and unspent gear.
                let old: Vec<_> = bag
                    .items()
                    .filter(|i| {
                        matches!(i.definition, MAP | GEAR) && matches!(i.location, Location::Bag(_))
                    })
                    .map(|i| (i.id, i.definition))
                    .collect();
                for (id, d) in old {
                    consume(&mut bag, &mut items, id, d)?;
                }
                jobs.1.jobs.retain(|_, j| j.definition != MAP);
                if jobs.1.jobs.len() >= 12 {
                    return Err(bad("Finish an existing survey before accepting this map."));
                }
                s.map_recipe = matches!(action, Action::TeachMap);
                if !s.map_recipe {
                    give_map(&mut bag, &mut items, &mut jobs, first)?;
                }
                s.phase = 1;
                s.started = time;
                s.completed = 0;
                s.repair_xp = 0;
            } else if s.phase == 4 {
                grant(&mut bag, &mut items, GLYPH, first)?;
                s.repair_xp = level.map_or(BASE_XP, |level| {
                    crate::exploration_quests::starter_xp(BASE_XP, CHALLENGE, level)
                });
                rewards.push(crate::progression::Command::AwardXp(s.repair_xp));
                rewards.extend(crate::quest_points::award(QUEST));
                s.phase = 5;
                s.completed = time;
                if s.warder_started == 0 || (level.is_some() && s.warder_completed == 0 && !s.warder_pending(time)) {
                    s.timed_warder = level.is_some();
                    s.warder_started = time;
                }
            } else if (s.phase == 1 && owned(&bag, MAP).is_none())
                || (s.phase == 2
                    && owned(&bag, STONE).is_none()
                    && !jobs
                        .1
                        .jobs
                        .values()
                        .any(|j| j.definition == MAP && j.expires > time && j.remaining > 0))
            {
                // Recover an accidentally sold/destroyed unused map, without duplicating a deposit.
                jobs.1.jobs.retain(|_, j| j.definition != MAP);
                if jobs.1.jobs.len() >= 12 {
                    return Err(bad(
                        "Finish an existing survey before requesting another map.",
                    ));
                }
                give_map(&mut bag, &mut items, &mut jobs, first)?;
                s.phase = 1;
            } else if s.phase == 3 && owned(&bag, GEAR).is_none() {
                grant(&mut bag, &mut items, GEAR, first)?;
            }
        }
        Action::CraftMap => {
            if !s.map_recipe || !s.active(time) || s.phase != 1 || owned(&bag, MAP).is_some()
                || jobs.1.jobs.values().any(|j| j.definition == MAP) || jobs.1.jobs.len() >= 12 {
                return Err(bad("You need the Miller's current recipe and space for a new survey."));
            }
            give_map(&mut bag, &mut items, &mut jobs, first)?;
        }
        Action::Locate { item, point } => {
            if !s.active(time) || s.phase != 1 {
                return Err(bad(
                    "Ask the Miller for a current windmill task before surveying.",
                ));
            }
            consume(&mut bag, &mut items, item, MAP)?;
            let cooldown = jobs.1.cooldown;
            jobs.1
                .apply(&crate::harvesting::Activity::Locate { item, point }, time)?;
            // A quest map must not clear a pending profession survey cooldown.
            jobs.1.cooldown = cooldown;
            s.phase = 2;
        }
        Action::Stone(id) | Action::GiveStone { item: id, .. } => {
            if !s.active(time) || !matches!(s.phase, 1 | 2) {
                return Err(bad(
                    "The Miller is not waiting for Stone. Speak to her to begin or renew the task.",
                ));
            }
            let mut next_id = first;
            if level.is_some() {
                let quantity = match action { Action::GiveStone { quantity, .. } => quantity, _ => 1 };
                let stone = bag.items().find(|i| i.id == id && i.definition == STONE
                    && matches!(i.location, Location::Bag(_)) && quantity > 0 && quantity <= i.quantity)
                    .ok_or_else(|| bad("Give Stone from your backpack to the Miller."))?;
                if quantity < stone.quantity {
                    // A split Give transfers a new IID. Keep the original stack
                    // in its slot, then use the vacated split slot for the gear.
                    let split = Command::Split { item: id, new_id: first, quantity,
                        destination: bag.free_slot().ok_or_else(|| bad("Make room for the Massive Gear."))? };
                    bag = bag.apply(&split).map_err(io::Error::other)?;
                    items.push(split);
                    consume(&mut bag, &mut items, first, STONE)?;
                    next_id = first.checked_add(1).ok_or_else(|| bad("Item identity overflow"))?;
                } else {
                    consume(&mut bag, &mut items, id, STONE)?;
                }
                s.map_recipe = false;
            } else {
                let stone = consume(&mut bag, &mut items, id, STONE)?;
                if stone.quantity > 1 {
                    let mut remainder = stone;
                    remainder.quantity -= 1;
                    remainder.id = next_id;
                    remainder.location =
                        Location::Bag(bag.free_slot().ok_or_else(|| bad("Backpack is full."))?);
                    let c = Command::Grant(remainder);
                    bag = bag.apply(&c).map_err(io::Error::other)?;
                    items.push(c);
                    next_id = next_id
                        .checked_add(1)
                        .ok_or_else(|| bad("Item identity overflow"))?;
                }
            }
            grant(&mut bag, &mut items, GEAR, next_id)?;
            s.phase = 3;
        }
        Action::Gear(id) => {
            if !s.active(time) || s.phase != 3 {
                return Err(bad(
                    "Bring the Miller's replacement gear before repairing this Windmill.",
                ));
            }
            consume(&mut bag, &mut items, id, GEAR)?;
            s.phase = 4;
        }
        Action::Warder => {
            if s.warder_started == 0 {
                return Err(bad(
                    "The Miller of Kehan will introduce you after you repair her Windmill.",
                ));
            }
            if s.warder_completed == 0 {
                if level.is_some() && !s.warder_pending(time) {
                    return Err(bad("The Miller's introduction to the Esper Warder has expired."));
                }
                s.warder_completed = time;
                rewards.extend(crate::quest_points::award(FIND_WARDER));
            }
        }
    }
    if level.is_some() && matches!(action, Action::Warder) && book.windmill.warder_pending(time)
        && (book.esper.phase == 0 || (book.esper.phase == 4 && time.saturating_sub(book.esper.completed) >= crate::esper_camp::REPEAT)) {
        next.esper = crate::esper_camp::State { phase: 1, started: time, last_action: time, ..Default::default() };
    }
    if next.windmill != book.windmill || !items.is_empty() {
        next.windmill.last_action = time;
    }
    Ok(Plan {
        items,
        rewards,
        quests: next,
        professions: jobs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{BAG_SLOTS, ITEM_NAMESPACE};
    fn run(
        q: &mut Book,
        b: &mut Inventory,
        p: &mut crate::professions::Book,
        a: Action,
        t: u64,
    ) -> io::Result<Vec<crate::progression::Command>> {
        let out = plan(q, b, p, a, b.high_water() + 1, t)?;
        for c in out.items {
            *b = b.apply(&c).unwrap();
        }
        *q = out.quests;
        *p = out.professions;
        Ok(out.rewards)
    }
    fn stone(id: u64, slot: u16, quantity: u32) -> Item {
        Item {
            id,
            definition: STONE,
            visual: 0x1f000434,
            quantity,
            stack_limit: crate::professions::stack_limit(STONE).expect("catalog material"),
            equipment_mask: 0,
            location: Location::Bag(slot),
            roll: None,
        }
    }
    #[test]
    fn starter_route_requires_explicit_items_and_pays_once() {
        let (mut q, mut b, mut p) = (
            Book::default(),
            Inventory::default(),
            crate::professions::Book::default(),
        );
        assert!(run(&mut q, &mut b, &mut p, Action::Refer, 100).is_err());
        q.arwic.phase = 5;
        run(&mut q, &mut b, &mut p, Action::Refer, 100).unwrap();
        assert!(matches!(
            run(&mut q, &mut b, &mut p, Action::Talk, 101)
                .unwrap()
                .as_slice(),
            [crate::progression::Command::AwardXp(30)]
        ));
        let map = owned(&b, MAP).unwrap().id;
        assert_eq!(p.1.jobs[&map].target, map_target());
        run(&mut q, &mut b, &mut p, Action::Talk, 102).unwrap();
        assert_eq!(b.items().count(), 1);
        let c = content().map_location;
        let point = [
            c[0] as u32,
            (c[1] as f32).to_bits(),
            (c[2] as f32).to_bits(),
            (c[3] as f32).to_bits(),
        ];
        p.1.cooldown = [900, 901, 902];
        assert!(
            run(
                &mut q,
                &mut b,
                &mut p,
                Action::Locate {
                    item: map + 1,
                    point
                },
                103
            )
            .is_err()
        );
        run(
            &mut q,
            &mut b,
            &mut p,
            Action::Locate { item: map, point },
            103,
        )
        .unwrap();
        assert_eq!(p.1.cooldown, [900, 901, 902]);
        assert_eq!(q.windmill.phase, 2);
        assert!(p.1.jobs[&map].point.is_some());
        let id = b.high_water() + 1;
        b = b.apply(&Command::Grant(stone(id, 0, 28))).unwrap();
        run(&mut q, &mut b, &mut p, Action::Talk, 104).unwrap();
        assert_eq!(owned(&b, STONE).unwrap().quantity, 28);
        run(&mut q, &mut b, &mut p, Action::Stone(id), 105).unwrap();
        assert_eq!(owned(&b, STONE).unwrap().quantity, 27);
        assert!(run(&mut q, &mut b, &mut p, Action::Stone(id), 106).is_err());
        let gear = owned(&b, GEAR).unwrap().id;
        run(&mut q, &mut b, &mut p, Action::Gear(gear), 106).unwrap();
        assert!(q.windmill.renewed_focus(106).is_none());
        assert!(matches!(
            run(&mut q, &mut b, &mut p, Action::Talk, 107)
                .unwrap()
                .as_slice(),
            [crate::progression::Command::AwardXp(200), crate::progression::Command::AwardQuestPoints(150)]
        ));
        assert_eq!(q.windmill.phase, 5);
        assert!(owned(&b, GLYPH).is_some());
        assert!(
            run(&mut q, &mut b, &mut p, Action::Talk, 108)
                .unwrap()
                .is_empty()
        );
        run(&mut q, &mut b, &mut p, Action::Warder, 109).unwrap();
        let expected = crate::effects::Lifetime { rank: 0, start: 107_000, until: 10_907_000 };
        assert_eq!(q.windmill.renewed_focus(107), Some(expected));
        assert_eq!(q.windmill.renewed_focus(10_906), Some(expected));
        assert_eq!(q.windmill.renewed_focus(10_907), None);
        assert_eq!(q.windmill.warder_completed, 109);
        run(&mut q, &mut b, &mut p, Action::Warder, 110).unwrap();
        assert_eq!(q.windmill.warder_completed, 109);
        assert_eq!(q.windmill.entries().len(), 3);
        q.list_graph().unwrap();
        q.updates().unwrap();
        run(&mut q, &mut b, &mut p, Action::Talk, 107 + REPEAT).unwrap();
        assert_eq!(q.windmill.phase, 1);
    }
    #[test]
    fn expiration_and_full_bag_never_consume_stone_or_advance() {
        let (mut q, mut b, mut p) = (
            Book::default(),
            Inventory::default(),
            crate::professions::Book::default(),
        );
        run(&mut q, &mut b, &mut p, Action::Talk, 100).unwrap();
        let id = b.high_water() + 1;
        b = b.apply(&Command::Grant(stone(id, 1, 28))).unwrap();
        for slot in 2..BAG_SLOTS {
            b = b
                .apply(&Command::Grant(
                    item(GLYPH, ITEM_NAMESPACE + 1 + u64::from(slot), slot).unwrap(),
                ))
                .unwrap();
        }
        let before = (q.clone(), b.clone(), p.clone());
        let give = |quantity| current_plan(&q, &b, &p, 6,
            Action::GiveStone { item: id, quantity }, b.high_water() + 1, 101);
        for qty in [0, 1, 27, 29] {
            assert!(give(qty).is_err());
        }
        // Giving all 28 vacates a slot, so a full bag is sufficient.
        let all = give(28).unwrap();
        let mut after = b.clone();
        for c in &all.items { after = after.apply(c).unwrap(); }
        assert!(owned(&after, STONE).is_none());
        assert!(owned(&after, GEAR).is_some());
        assert_eq!(all.quests.windmill.phase, 3);
        assert!(run(&mut q, &mut b, &mut p, Action::Stone(id), 101).is_err());
        assert_eq!((q.clone(), b.clone(), p.clone()), before);
        assert!(run(&mut q, &mut b, &mut p, Action::Stone(id), 100 + LIMIT).is_err());
        // Retrying an expired quest replaces the old map instead of piling up maps.
        run(&mut q, &mut b, &mut p, Action::Talk, 100 + LIMIT).unwrap();
        assert_eq!(p.1.jobs.len(), 1);
        assert_eq!(owned(&b, STONE).unwrap().quantity, 28);
        assert!(run(&mut q, &mut b, &mut p, Action::Talk, 99).is_err());
    }
    #[test]
    fn map_craft_needs_a_live_lesson_and_only_one_survey() {
        let q = Book::default();
        let b = Inventory::default();
        let p = crate::professions::Book::default();
        let first = b.high_water() + 1;
        let craft = |q: &Book, t| current_plan(q, &b, &p, 6, Action::CraftMap, first, t);
        assert!(craft(&q, 100).is_err());
        let lesson = current_plan(&q, &b, &p, 6, Action::TeachMap, first, 100).unwrap();
        assert!(lesson.items.is_empty());
        assert!(craft(&lesson.quests, 100 + LIMIT).is_err());
        let result = craft(&lesson.quests, 101).unwrap();
        assert_eq!(result.professions.1.jobs[&first].target, map_target());
        let bag = b.apply(&result.items[0]).unwrap();
        assert!(current_plan(&result.quests, &bag, &result.professions,
            6, Action::CraftMap, first + 1, 102).is_err());
    }

    #[test]
    fn windmill_scales_only_the_repair_and_keeps_the_original_receipt() {
        let mut q = Book::default();
        q.windmill.phase = 4;
        q.windmill.started = 50;
        let b = Inventory::default();
        let p = crate::professions::Book::default();
        let first = b.high_water() + 1;
        for (level, xp) in [(5,200), (10,200), (16,200), (17,170), (18,140),
                            (19,110), (20,80), (21,50), (22,20), (23,2), (150,2)] {
            let r = current_plan(&q, &b, &p, level, Action::Talk, first, 100).unwrap();
            assert_eq!(r.quests.windmill.repair_xp, xp);
            assert_eq!(r.rewards, crate::quest_points::completion_rewards(QUEST, xp));
            let again = current_plan(&r.quests, &b, &p, 150, Action::Talk, first+1, 101).unwrap();
            assert!(again.rewards.is_empty());
            assert_eq!(again.quests.windmill.repair_xp, xp);
            assert!(again.quests.windmill.entries()[0].2.contains(&format!("{xp} experience.")));
        }
        assert_eq!(plan(&q, &b, &p, Action::Talk, first, 100).unwrap().quests.windmill.repair_xp, BASE_XP);
    }
    #[test]
    fn survey_remembers_distance_only_for_the_same_map() {
        let start = Bearing { item: 1, x: 0., y: 0., distance: 284. };
        let closer = Bearing { x: 50., distance: 230., ..start };
        let near = Bearing { x: 125., distance: 155., ..start };
        let final_check = Bearing { x: 195., distance: 75., ..start };
        assert_eq!(start.keys(None), [0x382785d1,0x0b6b893e]);
        assert_eq!(start.keys(Some(start))[1], 0x8d4763b1);
        assert_eq!(closer.keys(Some(start)), [0x382785d1,0x6e289969]);
        assert_eq!(near.keys(Some(closer)), [0x81ebe5bb,0x6e289969]);
        assert_eq!(final_check.keys(Some(closer)), [0xee1d47e8,0x9a8f597a]);
        assert_eq!(closer.keys(Some(near))[1],0x682099d9);
        assert_eq!(Bearing { item: 2, ..near }.keys(Some(closer))[1],0x0b6b893e);
        assert_eq!(Bearing { y: 10., ..near }.keys(Some(near))[1],0xfcce9d30);
    }
    #[test]
    fn warder_deadline_is_independent_of_repair_and_camp() {
        let mut q = Book::default();
        let b = Inventory::default();
        let p = crate::professions::Book::default();
        let first = b.high_water() + 1;
        q.windmill.phase = 4;
        q.windmill.started = 50;
        let finished = current_plan(&q, &b, &p, 17, Action::Talk, first, 100).unwrap();
        assert!(matches!(finished.rewards.first(), Some(crate::progression::Command::AwardXp(170))));
        let q = &finished.quests;
        let end = 100 + WARDER_LIMIT;
        let talk = |time| current_plan(q, &b, &p, 17, Action::Warder, first, time);
        assert!(talk(end).is_err());
        let direct = crate::esper_camp::plan(q, &b, crate::esper_camp::Action::Talk, first, end).unwrap();
        assert_eq!(direct.quests.windmill.warder_completed, 0);
        assert_eq!(direct.quests.esper.phase, 1);
        let accepted = talk(end - 1).unwrap();
        assert_eq!(accepted.quests.windmill.warder_completed, end - 1);
        assert_eq!(accepted.quests.esper.started, end - 1);
        let repeat = current_plan(&accepted.quests, &b, &p, 17, Action::Warder, first, end).unwrap();
        assert_eq!(accepted.quests, repeat.quests);
        assert!(repeat.rewards.is_empty());
    }

    #[test]
    fn miller_referral_repeats_only_after_another_arwic_completion() {
        let (mut q, mut b, mut p) = (
            Book::default(),
            Inventory::default(),
            crate::professions::Book::default(),
        );
        q.arwic.phase = 5;
        q.arwic.completed = 99;
        run(&mut q, &mut b, &mut p, Action::Refer, 100).unwrap();
        assert!(!q.windmill.needs_referral(101, 99));
        run(&mut q, &mut b, &mut p, Action::Talk, 101).unwrap();
        assert!(!q.windmill.needs_referral(101 + REPEAT, 99));
        run(&mut q, &mut b, &mut p, Action::Refer, 101 + REPEAT).unwrap();
        assert_eq!(q.windmill.miller_completed, 101);
        q.arwic.completed = 102 + REPEAT;
        assert!(q.windmill.needs_referral(103 + REPEAT, q.arwic.completed));
        run(&mut q, &mut b, &mut p, Action::Refer, 103 + REPEAT).unwrap();
        assert_eq!(q.windmill.miller_completed, 0);
        assert!(matches!(
            run(&mut q, &mut b, &mut p, Action::Talk, 104 + REPEAT)
                .unwrap()
                .as_slice(),
            [crate::progression::Command::AwardXp(30)]
        ));
        assert!(
            run(&mut q, &mut b, &mut p, Action::Talk, 105 + REPEAT)
                .unwrap()
                .is_empty()
        );
    }
}
