//! Early Osteth item quests. All DIDs here refer to the stock server data.
use crate::{
    inventory::{Command, Inventory, Item, Location},
    progression::Command as Reward,
};
use std::io;

pub const BROTH: u32 = 0x40000022;
pub const MIST: u32 = 0x4000005b;
pub const CAULDRON: u32 = 0x47000892;
pub const SHRINE: u32 = 0x470012f8;
pub const FOUNT: u32 = 0x470012f7;
pub const POTION: u32 = 0x4700117c;
pub const BOON: u32 = 0x700006e9;
pub const CRACKED: u32 = 0x4700119c;
pub const OPAL: u32 = 0x4700119b;
pub const REPEAT: u64 = 72000;
pub const BREW_TIME: u64 = 21600;
pub const MIST_TIME: u64 = 7200;
pub const BROTH_XP: u64 = 850;
pub const MIST_XP: u64 = 800;

// QuestBrothOfTanacha 23..27. Use a stable display order as the recorded key order varies.
const INGREDIENTS: [(u32, u32, &str, &str); 5] = [
    (0x47001276, 0x4700109e, "Fierce Sandy Armoredillo", "Scale"),
    (0x47000fc0, 0x47000f79, "Shear Beetle", "Flesh"),
    (0x47000f96, 0x47000f58, "Elder Reedshark", "Tendon"),
    (0x47000f8d, 0x47000f55, "Hamekh Scraven", "Oil"),
    (0x47000f8b, 0x47000f53, "Carrion Shreth", "Blood"),
];
pub fn ingredient(def: u32) -> bool {
    INGREDIENTS.iter().any(|row| row.1 == def)
}
fn boots(race: u32) -> io::Result<u32> {
    Ok(match race {
        1 => 0x47001198,
        2 => 0x47001199,
        4 => 0x4700119a,
        16 => 0x47003822,
        8 => 0x470046e3,
        _ => return Err(bad("Unknown Opal Boots race.")),
    })
}
fn item(definition: u32, id: u64, slot: u16) -> Item {
    let visual = match definition {
        POTION => 0x1f00002c,
        0x47001199 => 0x1f00059a,
        0x47003822 => 0x1f0019d4,
        0x470046e3 => 0x1f000f1c,
        _ => 0x1f0001cf,
    };
    Item {
        definition,
        id,
        visual,
        roll: None,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: crate::apparel::recovered_slot(definition, visual).unwrap_or(0),
        location: Location::Bag(slot),
    }
}
fn bad(s: &str) -> io::Error {
    io::Error::other(s)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Hunt,
    Loot,
    Carry(u64),
    Given,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brew {
    pub started: u64,
    pub completed: u64,
    steps: [Step; 5],
}
impl Brew {
    pub fn phase(&self) -> u32 {
        if self.completed != 0 || self.started == 0 {
            0
        } else if self.steps == [Step::Given; 5] {
            2
        } else {
            1
        }
    }
    fn active(&self, now: u64) -> bool {
        self.phase() != 0 && now >= self.started && now - self.started < BREW_TIME
    }
    fn kill(&mut self, entity: u32, now: u64, bag: &Inventory) {
        if !self.active(now) {
            return;
        }
        if let Some(i) = INGREDIENTS.iter().position(|row| row.0 == entity) {
            // A destroyed or misplaced ingredient can be earned again on
            // another kill. An old copy cannot satisfy the new identity.
            if self.steps[i] == Step::Hunt
                || matches!(self.steps[i],Step::Carry(id) if !bag.items().any(|x|x.id==id))
            {
                self.steps[i] = Step::Loot;
            }
        }
    }
    pub fn drop(&self, entity: u32, now: u64) -> Option<Item> {
        let i = INGREDIENTS.iter().position(|row| row.0 == entity)?;
        (self.active(now) && self.steps[i] == Step::Loot).then(|| item(INGREDIENTS[i].1, 1, 0))
    }
    pub fn can_claim(&self, def: u32, now: u64) -> bool {
        self.active(now)
            && INGREDIENTS
                .iter()
                .zip(self.steps)
                .any(|(row, s)| row.1 == def && s == Step::Loot)
    }
    pub fn guidance(&self) -> String {
        match self.phase() {
            1 => INGREDIENTS
                .iter()
                .zip(self.steps)
                .filter_map(|((_, _, creature, name), step)| {
                    Some(match step {
                        Step::Hunt => format!("Hunt the {creature} for its {name}."),
                        Step::Loot => format!("Loot the {name} from the {creature}."),
                        Step::Carry(_) => format!("Give the {name} to the Cauldron of Tanacha."),
                        Step::Given => return None,
                    })
                })
                .collect::<Vec<_>>()
                .join("\n"),
            2 => "Use the Cauldron of Tanacha to brew your broth.".into(),
            _ => "You brewed the Broth of Tanacha.".into(),
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mist {
    pub started: u64,
    pub ended: u64,
    pub phase: u32,
    stone: u64,
}
impl Mist {
    pub fn underway(&self) -> bool {
        self.started != 0 && self.ended == 0
    }
    pub fn overdue(&self, now: u64) -> bool {
        self.underway() && now >= self.started.saturating_add(MIST_TIME)
    }
    pub fn guidance(&self) -> &'static str {
        match self.phase {
            1 => "Bring the Cracked Opal to the Misty Fount. Stay alive on your journey.",
            2 => "Return the Mist Opal to the Mist Shrine.",
            3 => "You returned the Mist Opal and received Opal Boots.",
            _ => "The Mist Opal quest failed.",
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub lessons: crate::lessons::Book,
    pub brew: Brew,
    pub mist: Mist,
    pub incursion: Incursion,
    drank: u64,
    pub source: u64,
}
impl State {
    pub fn boon(&self, now: u64) -> Option<crate::effects::Lifetime> {
        crate::effects::Lifetime::from_quest(self.drank, 3600, now)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Lesson(crate::lessons::Action),
    Use(u32),
    Take(u32),
    Give(u32, u64),
    Drink(u64),
    Fail,
}
impl Action {
    pub fn encode(self) -> String {
        match self {
            Self::Lesson(a) => format!(
                "lesson,{}",
                serde_json::to_string(&a).expect("numeric lesson fields")
            ),
            Self::Use(d) => format!("use,{d}"),
            Self::Take(d) => format!("take,{d}"),
            Self::Give(d, id) => format!("give,{d},{id}"),
            Self::Drink(id) => format!("drink,{id}"),
            Self::Fail => "fail".into(),
        }
    }
    pub fn decode(s: &str) -> io::Result<Self> {
        if let Some(detail) = s.strip_prefix("lesson,") {
            return serde_json::from_str(detail)
                .map(Self::Lesson)
                .map_err(io::Error::other);
        }
        let did = |s: &str| s.parse().map_err(|_| bad("Osteth definition"));
        let id = |s: &str| s.parse().map_err(|_| bad("Osteth item"));
        match s.split(',').collect::<Vec<_>>().as_slice() {
            ["use", d] => Ok(Self::Use(did(d)?)),
            ["take", d] => Ok(Self::Take(did(d)?)),
            ["give", d, i] => Ok(Self::Give(did(d)?, id(i)?)),
            ["drink", i] => Ok(Self::Drink(id(i)?)),
            ["fail"] => Ok(Self::Fail),
            _ => Err(bad("Osteth action")),
        }
    }
}

pub struct Plan {
    pub state: State,
    pub items: Vec<Command>,
    pub rewards: Vec<Reward>,
}
pub fn plan(
    state: &State,
    bag: &Inventory,
    level: u16,
    race: u32,
    action: Action,
    first: u64,
    now: u64,
) -> io::Result<Plan> {
    use Action::*;
    let mut next = state.clone();
    let mut rewards = Vec::new();
    let brew = &mut next.brew;
    let mist = &mut next.mist;
    let mut input = None;
    let mut output = None;
    if now == 0 || now < brew.started.max(mist.started) {
        return Err(bad("Invalid quest time."));
    }
    match action {
        Lesson(a) => return crate::lessons::plan(state, bag, level, a, first, now),
        Use(CAULDRON) if brew.active(now) => {
            if brew.phase() != 2 {
                return Err(bad(&brew.guidance()));
            }
            brew.completed = now;
            output = Some(POTION);
            rewards = crate::quest_points::completion_rewards(BROTH, BROTH_XP);
        }
        Use(CAULDRON) => {
            if level < 8 {
                return Err(bad("Reach level 8 to begin Broth of Tanacha."));
            }
            if brew.completed != 0 && now < brew.completed.saturating_add(REPEAT) {
                return Err(bad("The Cauldron of Tanacha is not ready yet."));
            }
            *brew = Brew {
                started: now,
                ..Default::default()
            };
        }
        Take(def) if brew.can_claim(def, now) => {
            let i = INGREDIENTS.iter().position(|row| row.1 == def).unwrap();
            brew.steps[i] = Step::Carry(first);
            output = Some(def);
        }
        Give(CAULDRON, id)
            if bag
                .items()
                .any(|x| x.id == id && x.definition == crate::crafting::MUCOR) =>
        {
            return crate::lessons::plan(
                state,
                bag,
                level,
                crate::lessons::Action::Give {
                    npc: CAULDRON,
                    item: id,
                    amount: 1,
                },
                first,
                now,
            )
        }
        Give(CAULDRON, id) if brew.active(now) => {
            let i = brew
                .steps
                .iter()
                .position(|s| *s == Step::Carry(id))
                .ok_or_else(|| bad("The cauldron needs a current quest ingredient."))?;
            input = Some((id, INGREDIENTS[i].1));
            brew.steps[i] = Step::Given;
        }
        Drink(id) => {
            input = Some((id, POTION));
            next.drank = now;
            next.source = id;
            rewards.push(Reward::SetTanachaBoon(true));
        }
        Use(SHRINE) => {
            if mist.underway() {
                return Err(bad(mist.guidance()));
            }
            if level < 11 {
                return Err(bad("Reach level 11 to seek the Mist Opal."));
            }
            if mist.ended != 0 && now < mist.ended.saturating_add(REPEAT) {
                return Err(bad("The Mist Shrine is not ready yet."));
            }
            *mist = Mist {
                started: now,
                phase: 1,
                stone: first,
                ended: 0,
            };
            output = Some(CRACKED);
        }
        Give(FOUNT, id) if mist.phase == 1 && mist.stone == id && !mist.overdue(now) => {
            mist.phase = 2;
            mist.stone = first;
            input = Some((id, CRACKED));
            output = Some(OPAL);
        }
        Give(SHRINE, id) if mist.phase == 2 && mist.stone == id && !mist.overdue(now) => {
            mist.phase = 3;
            mist.ended = now;
            mist.stone = 0;
            input = Some((id, OPAL));
            output = Some(boots(race)?);
            rewards = crate::quest_points::completion_rewards(MIST, MIST_XP);
        }
        Fail if mist.underway() => {
            mist.phase = 0;
            mist.ended = now;
            mist.stone = 0;
        }
        _ => {
            return Err(bad(
                "Check your quest journal and the item you are offering.",
            ))
        }
    }
    let mut items = vec![];
    let mut candidate = bag.clone();
    if let Some((id, def)) = input {
        if !bag.items().any(|i| {
            i.id == id
                && i.definition == def
                && i.visual == item(def, id, 0).visual
                && matches!(i.location, Location::Bag(_))
                && i.quantity == 1
        }) {
            return Err(bad("You need the quest item in your backpack."));
        }
        let cmd = Command::ConsumeDense { item: id };
        candidate = bag.apply(&cmd).map_err(io::Error::other)?;
        items.push(cmd);
    }
    if let Some(def) = output {
        let slot = candidate
            .free_slot()
            .ok_or_else(|| bad("Make space in your backpack first."))?;
        items.push(Command::Grant(item(def, first, slot)));
    }
    Ok(Plan {
        state: next,
        items,
        rewards,
    })
}

impl Plan {
    pub fn candidate(
        &self,
        bag: &Inventory,
        progression: &crate::progression::Progression,
        first: u64,
    ) -> io::Result<(Inventory, crate::progression::Progression)> {
        if self.items.is_empty() && self.rewards.is_empty() {
            return Ok((bag.clone(), progression.clone()));
        }
        crate::player_transaction::candidate(
            bag,
            progression,
            &self.items,
            &self.rewards,
            Some(first),
        )
    }
}
pub fn metadata(
    dat: &mut crate::dat::Dat,
) -> io::Result<Vec<(u32, crate::inventory_request::Metadata)>> {
    let mut result = Vec::new();
    for d in INGREDIENTS
        .iter()
        .map(|r| r.1)
        .chain([CRACKED, OPAL, POTION])
    {
        // The potion has a nested localized name. Validate the native appearance
        // and physics links directly, independent of its localized arguments.
        let (icon, physical): (u32, u32) = if d == POTION {
            (0x20000268, 0x4700030d)
        } else {
            (0x20000021, 0x4700026a)
        };
        let bytes = dat.read(0x81000000 | (d & 0xffffff))?;
        for link in [icon, physical] {
            if !bytes.chunks_exact(4).any(|w| w == link.to_le_bytes()) {
                return Err(bad("Osteth quest item profile changed"));
            }
            dat.read(link)?;
        }
        dat.read(item(d, 1, 0).visual)?;
        result.push((
            d,
            crate::inventory_request::Metadata {
                icon,
                physical,
                implement: None,
                equipment: None,
            },
        ));
    }
    Ok(result)
}

pub const INCURSION: u32 = 0x4000008c;
pub const SPYMASTER: u32 = 0x470016a7;
pub const INCURSION_XP: u64 = 1100;
pub const RAID_TIME: u64 = 3600;
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Incursion {
    pub started: u64,
    pub completed: u64,
    pub prowlers: u8,
    pub slinkers: u8,
}
impl Incursion {
    // DeathEffect3 in both releases separates the Spymaster bestowal
    // from the two different counter increments. No pooled kill total.
    fn kill(&mut self, entity: u32, now: u64) -> bool {
        if now == 0 || now < self.started {
            return false;
        }
        if self.started == 0 || self.completed != 0 || now - self.started >= RAID_TIME {
            if entity == SPYMASTER
                && (self.completed == 0 || now >= self.completed.saturating_add(REPEAT))
            {
                *self = Self {
                    started: now,
                    ..Self::default()
                };
            }
            return false;
        }
        match entity {
            0x47001079 | 0x4700128a if self.prowlers < 5 => self.prowlers += 1,
            0x47001075 | 0x47001076 if self.slinkers < 5 => self.slinkers += 1,
            _ => return false,
        }
        if self.prowlers == 5 && self.slinkers == 5 {
            self.completed = now;
            return true;
        }
        false
    }
    pub fn guidance(&self) -> String {
        if self.completed != 0 {
            return "You defeated both groups of Cobalt Drudges.".into();
        }
        format!(
            "Cobalt Drudge Prowlers remaining: {}\nCobalt Drudge Slinkers remaining: {}",
            5 - self.prowlers,
            5 - self.slinkers
        )
    }
}
impl State {
    pub fn killed(&mut self, entity: u32, now: u64, bag: &Inventory) -> Vec<Reward> {
        self.lessons.killed(entity, now);
        self.brew.kill(entity, now, bag);
        if self.incursion.kill(entity, now) {
            return crate::quest_points::completion_rewards(INCURSION, INCURSION_XP);
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::{BAG_SLOTS, ITEM_NAMESPACE},
        progression::Progression,
    };
    fn act(s: &State, b: &Inventory, a: Action, now: u64) -> io::Result<Plan> {
        assert_eq!(Action::decode(&a.encode())?, a);
        plan(s, b, 13, 1, a, b.high_water() + 1, now)
    }
    fn fill(mut b: Inventory) -> Inventory {
        while let Some(slot) = b.free_slot() {
            b = b
                .apply(&Command::Grant(item(CRACKED, b.high_water() + 1, slot)))
                .unwrap();
        }
        assert_eq!(b.items().count(), usize::from(BAG_SLOTS));
        b
    }
    #[test]
    fn broth_requires_distinct_drops_current_identity_and_a_final_use() {
        use Action::*;
        let mut b = Inventory::default();
        let mut s = act(&State::default(), &b, Use(CAULDRON), 1).unwrap().state;
        for (target, def, _, _) in INGREDIENTS.into_iter().rev() {
            assert!(act(&s, &b, Take(def), 2).is_err());
            s.killed(target, 2, &b);
            let drop = s.brew.drop(target, 2).unwrap();
            assert_eq!(drop.definition, def);
            let full = fill(b.clone());
            assert!(act(&s, &full, Take(def), 2).is_err());
            let grab = act(&s, &b, Take(def), 2).unwrap();
            b = b.apply(&grab.items[0]).unwrap();
            s = grab.state;
            s.killed(target, 2, &b);
            assert!(!s.brew.can_claim(def, 2));
            assert!(act(&s, &b, Use(CAULDRON), 2).is_err());
            let id = b.high_water();
            assert!(act(&s, &b, Give(CAULDRON, id + 1), 2).is_err());
            let mut lost = s.clone();
            let empty = b.apply(&Command::ConsumeDense { item: id }).unwrap();
            lost.killed(target, 2, &empty);
            assert!(lost.brew.can_claim(def, 2));
            assert!(act(&lost, &b, Give(CAULDRON, id), 2).is_err());
            let give = act(&s, &b, Give(CAULDRON, id), 2).unwrap();
            assert!(give.rewards.is_empty());
            b = b.apply(&give.items[0]).unwrap();
            s = give.state;
            assert!(act(&s, &b, Give(CAULDRON, id), 2).is_err());
        }
        assert_eq!(s.brew.phase(), 2);
        assert!(act(&s, &fill(b.clone()), Use(CAULDRON), 3).is_err());
        let late = act(&s, &b, Use(CAULDRON), 1 + BREW_TIME).unwrap();
        assert_eq!(late.state.brew.phase(), 1);
        assert!(late.items.is_empty() && late.rewards.is_empty());
        let served = act(&s, &b, Use(CAULDRON), 4).unwrap();
        let (b, p) = served
            .candidate(&b, &Progression::default(), b.high_water() + 1)
            .unwrap();
        assert_eq!((p.xp, p.quest_points), (850, 800));
        assert!(act(&served.state, &b, Use(CAULDRON), 4 + REPEAT - 1).is_err());
        assert!(act(&served.state, &b, Use(CAULDRON), 4 + REPEAT).is_ok());
        let drink = act(&served.state, &b, Drink(b.high_water()), 5).unwrap();
        let (b, active) = drink.candidate(&b, &p, b.high_water() + 1).unwrap();
        assert_eq!(active.max_vigor(), p.max_vigor() + 100);
        assert!(act(&drink.state, &b, Drink(b.high_water()), 5).is_err());
        assert!(drink.state.boon(3604).is_some() && drink.state.boon(3605).is_none());
        let filled = Progression {
            vigor: active.max_vigor(),
            ..active
        };
        assert_eq!(
            filled.apply(&Reward::SetTanachaBoon(false)).unwrap().vigor,
            p.max_vigor()
        );
    }
    #[test]
    fn opal_full_pack_exchange_failure_retry_and_race_selection() {
        use Action::*;
        let mut b = Inventory::default();
        assert!(act(&State::default(), &fill(b.clone()), Use(SHRINE), 10).is_err());
        let start = act(&State::default(), &b, Use(SHRINE), 10).unwrap();
        b = fill(b.apply(&start.items[0]).unwrap());
        let first = ITEM_NAMESPACE + 1;
        assert!(act(&start.state, &b, Give(FOUNT, first + 1), 11).is_err());
        assert!(act(&start.state, &b, Give(FOUNT, first), 7210).is_err());
        let fail = act(&start.state, &b, Fail, 11).unwrap();
        assert!(fail.rewards.is_empty() && !fail.state.mist.underway());
        assert!(act(&fail.state, &b, Give(FOUNT, first), 12).is_err());
        assert!(act(&fail.state, &b, Use(SHRINE), REPEAT + 10).is_err());
        let mend = act(&start.state, &b, Give(FOUNT, first), 7209).unwrap();
        let (b, p) = mend
            .candidate(&b, &Progression::default(), b.high_water() + 1)
            .unwrap();
        assert_eq!(b.available_slots(), 0);
        for race in [1, 2, 4, 8, 16] {
            let n = b.high_water() + 1;
            let result = plan(&mend.state, &b, 13, race, Give(SHRINE, n - 1), n, 7209).unwrap();
            let (bag, player) = result.candidate(&b, &p, n).unwrap();
            assert_eq!((player.xp, player.quest_points), (800, 250));
            let boots = bag.items().find(|i| i.id == n).unwrap();
            assert_eq!(crate::apparel::slot(boots, race), Some(16));
            assert_eq!(
                crate::apparel::slot(boots, if race == 1 { 2 } else { 1 }),
                None
            );
            assert!(act(&result.state, &bag, Give(SHRINE, n - 1), 7209).is_err());
        }
    }
    #[test]
    fn spymaster_starts_independent_counters() {
        let mut s = State::default();
        let b = Inventory::default();
        s.killed(0x47001079, 1, &b);
        assert_eq!(s.incursion.started, 0);
        s.killed(SPYMASTER, 2, &b);
        for _ in 0..11 {
            assert!(s.killed(0x4700128a, 3, &b).is_empty());
        }
        s.killed(SPYMASTER, 4, &b);
        for _ in 0..4 {
            assert!(s.killed(0x47001075, 5, &b).is_empty());
        }
        assert_eq!((s.incursion.prowlers, s.incursion.slinkers), (5, 4));
        assert_eq!(s.killed(0x47001076, 6, &b), vec![Reward::AwardXp(1100)]);
        assert!(s.killed(0x47001076, 7, &b).is_empty());
        s.killed(SPYMASTER, 8, &b);
        assert_eq!(s.incursion.completed, 6);
        s.killed(SPYMASTER, 6 + REPEAT, &b);
        assert_eq!(s.incursion.prowlers, 0);
        s.killed(0x47001079, 6 + REPEAT + RAID_TIME, &b);
        assert_eq!(s.incursion.prowlers, 0);
    }
}
