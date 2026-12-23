//! Lost Wish Curse of the Undead. Stock server DIDs, independent of client
//! edition. See the three 2017 runs in Network/test_early_captures.py.
use crate::{
    crafting::{ExecuteRequest, ValidateRequest},
    inventory::{Command, Inventory, Item, Location},
    progression::Command as Reward,
};
use std::io;

pub const QUEST: u32 = 0x40000115;
pub const LIMIT: u64 = 48 * 3600;
pub const REPEAT: u64 = 20 * 3600;
pub const XP: u64 = 500;
pub const TARGETS: [u32; 3] = [0x4700181b, 0x47001821, 0x47001820];
const GOALS: [u8; 3] = [10, 10, 5];
pub const ANTIDOTE: u32 = 0x6f001f1c;
pub const PATTERN: u32 = 0x6f001f1d;
pub const SADDLES: [u32; 3] = [0x6f001f22, 0x6f001f23, 0x6f001f24];
pub const VENOM: u32 = 0x470017fd;
pub const SLIME: u32 = 0x470017fc;
pub const SADDLE: u32 = 0x470017e1;
pub const CURE: u32 = 0x470017e2;
pub const HIDE: u32 = 0x470017e3;
pub const SCROLL: u32 = 0x470017e8;
pub const ITEMS: [(u32, u32); 9] = [
    (VENOM, 0x1f000e71),
    (SLIME, 0x1f000e70),
    (SADDLE, 0x1f000ed6),
    (CURE, 0x1f000e65),
    (HIDE, 0x1f000e66),
    (SCROLL, 0x1f000edb),
    (0x470017ed, 0x1f000e6b),
    (0x470017ee, 0x1f000e6b),
    (0x470017ef, 0x1f000e6b),
];

fn bad(text: &str) -> io::Error {
    io::Error::other(text)
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct State {
    pub started: u64,
    pub count: [u8; 3],
    pub completed: u64,
    hide: Option<u64>,
    scroll: Option<u64>,
    trained: bool,
}
impl State {
    pub fn phase(&self) -> u32 {
        if self.started == 0 || self.completed != 0 {
            0
        } else if self.scroll.is_some() {
            3
        } else if self.count == GOALS {
            2
        } else {
            1
        }
    }
    pub fn pending_hide(&self) -> bool {
        self.phase() == 2 && self.hide.is_none()
    }

    pub fn kill(&mut self, entity: u32, now: u64) {
        let Some(i) = TARGETS.iter().position(|d| *d == entity) else {
            return;
        };
        if now == 0 || now < self.started {
            return;
        }
        if self.completed > 0 && now < self.completed.saturating_add(REPEAT) {
            return;
        }
        if self.phase() == 0 || self.phase() == 1 && now >= self.started.saturating_add(LIMIT) {
            // The initial death bestows all three counters at their full values.
            *self = Self {
                started: now,
                trained: self.trained,
                ..Self::default()
            };
        } else if self.phase() == 1 && self.count[i] < GOALS[i] {
            self.count[i] += 1;
        }
    }

    pub fn guidance(&self) -> String {
        match self.phase() {
            1 => format!("Remaining in Lost Wish\nUndead Carrion Shreths {}\nEmpowered Drudge Outcasts {}\nMounted Skeletons {}\nCollect Infectious Slime, Undead Venom and a Diseased Saddle. Craft the antidote from the slime and venom.",
                GOALS[0]-self.count[0], GOALS[1]-self.count[1], GOALS[2]-self.count[2]),
            2 => "Make room in your backpack to receive the hide. Craft the Ley Ataur Saddle Pattern from an Antidote to the Curse of the Undead, your Teal Leather Hide and a Diseased Saddle.".into(),
            3 => "Double-click the Ley Ataur Saddle Pattern in your backpack to learn the saddle recipes.".into(),
            _ => "You learned the Ephemeral, Steady and Lasting Ley Ataur Saddle recipes.".into(),
        }
    }

    pub fn recipes(&self) -> Vec<u32> {
        let mut ids = Vec::new();
        if self.started != 0 {
            ids.push(ANTIDOTE);
        }
        if self.phase() == 2 && self.hide.is_some() || self.phase() == 3 {
            ids.push(PATTERN);
        }
        if self.trained {
            ids.extend(SADDLES);
        }
        ids
    }

    pub fn drop(&self, entity: u32, bag: &Inventory) -> Option<Item> {
        if !matches!(self.phase(), 1 | 2) {
            return None;
        }
        let i = TARGETS.iter().position(|d| *d == entity)?;
        let def = [SLIME, VENOM, SADDLE][i];
        if bag
            .items()
            .any(|x| x.definition == def || (def != SADDLE && x.definition == CURE))
        {
            return None;
        }
        Some(item(def, 1, 0))
    }

    pub fn valid(&self, bag: &Inventory, r: &ValidateRequest) -> bool {
        if r.spinner != 0 || r.ordinal == 0 {
            return false;
        }
        let inputs: &[u32] = match r.recipe {
            ANTIDOTE if self.started > 0 => &[VENOM, SLIME],
            PATTERN if self.phase() == 2 && self.hide.is_some() => &[CURE, HIDE, SADDLE],
            _ => return false,
        };
        inputs
            .get(r.ordinal as usize - 1)
            .is_some_and(|&d| (d != HIDE || self.hide == Some(r.item)) && owns(bag, r.item, d))
    }
}

fn owns(bag: &Inventory, id: u64, def: u32) -> bool {
    bag.items().any(|i| {
        i.id == id
            && i.definition == def
            && i.quantity == 1
            && matches!(i.location, Location::Bag(_))
            && ITEMS.contains(&(def, i.visual))
    })
}

fn item(definition: u32, id: u64, slot: u16) -> Item {
    Item {
        definition,
        id,
        visual: ITEMS.iter().find(|p| p.0 == definition).unwrap().1,
        roll: None,
        quantity: 1,
        stack_limit: 1,
        equipment_mask: 0,
        location: Location::Bag(slot),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    GrantHide,
    Mix(u64, u64),
    Craft(u64, u64, u64),
    Learn(u64),
    Saddle(u32),
}
impl Action {
    pub fn execute(request: &ExecuteRequest) -> io::Result<Self> {
        if request.spinner == 0
            && request
                .ingredients
                .keys()
                .copied()
                .eq(1..=request.ingredients.len() as u32)
        {
            let ids: Vec<_> = request.ingredients.values().copied().collect();
            match (request.recipe, ids.as_slice()) {
                (ANTIDOTE, &[a, b]) => return Ok(Self::Mix(a, b)),
                (PATTERN, &[a, b, c]) => return Ok(Self::Craft(a, b, c)),
                (r, &[]) if SADDLES.contains(&r) => return Ok(Self::Saddle(r)),
                _ => {}
            }
        }
        Err(bad(
            "Select the exact Lost Wish recipe ingredients in order.",
        ))
    }

    pub fn encode(self) -> String {
        match self {
            Self::GrantHide => "hide".to_owned(),
            Self::Mix(a, b) => format!("mix,{a},{b}"),
            Self::Craft(a, b, c) => format!("craft,{a},{b},{c}"),
            Self::Learn(a) => format!("learn,{a}"),
            Self::Saddle(r) => format!("saddle,{r}"),
        }
    }
    pub fn decode(s: &str) -> io::Result<Self> {
        let id = |v: &str| v.parse().map_err(|_| bad("Invalid Lost Wish item"));
        match s.split(',').collect::<Vec<_>>().as_slice() {
            ["hide"] => Ok(Self::GrantHide),
            ["mix", a, b] => Ok(Self::Mix(id(a)?, id(b)?)),
            ["craft", a, b, c] => Ok(Self::Craft(id(a)?, id(b)?, id(c)?)),
            ["learn", a] => Ok(Self::Learn(id(a)?)),
            ["saddle", r] => Ok(Self::Saddle(
                r.parse().map_err(|_| bad("Invalid saddle recipe"))?,
            )),
            _ => Err(bad("Invalid Lost Wish transaction")),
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
    action: Action,
    first: u64,
    now: u64,
) -> io::Result<Plan> {
    if state.started == 0 || now < state.started {
        return Err(bad("Hunt the undead in Lost Wish first."));
    }
    let mut next = state.clone();
    let mut rewards = Vec::new();
    let (inputs, output) = match action {
        Action::GrantHide if state.pending_hide() => {
            next.hide = Some(first);
            (vec![], Some(HIDE))
        }
        Action::Mix(a, b) => (vec![(a, VENOM), (b, SLIME)], Some(CURE)),
        Action::Craft(a, b, c) if state.phase() == 2 && state.hide == Some(b) => {
            next.hide = None;
            next.scroll = Some(first);
            (vec![(a, CURE), (b, HIDE), (c, SADDLE)], Some(SCROLL))
        }
        Action::Learn(id) if state.phase() == 3 && state.scroll == Some(id) => {
            next.scroll = None;
            next.trained = true;
            next.completed = now;
            rewards.push(Reward::AwardXp(XP));
            (vec![(id, SCROLL)], None)
        }
        Action::Saddle(r) if state.trained && SADDLES.contains(&r) => {
            // No material slots. Both WState graphs put the fixed gold cost in field 34.
            let n = (r - SADDLES[0]) as usize;
            rewards.push(Reward::SpendGold([60, 75, 100][n]));
            (vec![], Some(0x470017ed + n as u32))
        }
        _ => {
            return Err(bad(
                "That recipe or item is not available at this step of Lost Wish.",
            ))
        }
    };
    let mut candidate = bag.clone();
    let mut items = Vec::new();
    for (id, def) in inputs {
        if !owns(&candidate, id, def) {
            return Err(bad("Check the Lost Wish ingredients in your backpack."));
        }
        let command = Command::ConsumeDense { item: id };
        candidate = candidate.apply(&command).map_err(io::Error::other)?;
        items.push(command);
    }
    if let Some(def) = output {
        let slot = candidate
            .free_slot()
            .ok_or_else(|| bad("Make room for the Lost Wish reward."))?;
        items.push(Command::Grant(item(def, first, slot)));
    }
    Ok(Plan {
        state: next,
        items,
        rewards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{BAG_SLOTS, ITEM_NAMESPACE};
    use crate::progression::Progression;

    fn completed_hunt() -> State {
        let mut s = State::default();
        s.kill(TARGETS[0], 1);
        assert_eq!(s.count, [0; 3]);
        for (target, count) in TARGETS.into_iter().zip(GOALS) {
            for _ in 0..count {
                s.kill(target, 2);
            }
        }
        assert!(s.pending_hide());
        s
    }

    #[test]
    fn first_kill_capped_counters_expiry_and_retry_are_independent() {
        let mut s = State::default();
        s.kill(0x47001819, 1); // Prosper Marches variant
        assert_eq!(s, State::default());
        for _ in 0..15 {
            s.kill(TARGETS[2], 2);
        }
        assert_eq!(s.count, [0, 0, 5]);
        s.kill(TARGETS[0], LIMIT + 1);
        assert_eq!(s.count, [1, 0, 5]);
        s.kill(TARGETS[1], LIMIT + 2);
        assert_eq!(s.count, [0, 0, 0]);
        assert_eq!(s.started, LIMIT + 2);
        s = completed_hunt();
        s.kill(TARGETS[2], LIMIT + 3);
        assert!(s.pending_hide());
        s.completed = LIMIT + 10;
        s.trained = true;
        s.kill(TARGETS[0], LIMIT + 9 + REPEAT);
        assert_eq!(s.phase(), 0);
        s.kill(TARGETS[0], LIMIT + 10 + REPEAT);
        assert_eq!(s.phase(), 1);
        assert_eq!(s.count, [0; 3]);
        assert!(SADDLES.iter().all(|id| s.recipes().contains(id)));
    }

    #[test]
    fn full_backpack_defers_exactly_one_hide_and_consumes_only_this_runs_pattern() {
        let mut bag = Inventory::default();
        let state = completed_hunt();
        let id = |i: u16| ITEM_NAMESPACE + u64::from(i) + 1;
        for i in 0..BAG_SLOTS {
            let d = match i {
                0 => CURE,
                1 => SADDLE,
                2 => SCROLL,
                3 => HIDE,
                _ => SLIME,
            };
            bag = bag.apply(&Command::Grant(item(d, id(i), i))).unwrap();
        }
        let first = bag.high_water() + 1;
        assert!(plan(&state, &bag, Action::GrantHide, first, 3).is_err());
        bag = bag
            .apply(&Command::ConsumeDense {
                item: id(BAG_SLOTS - 1),
            })
            .unwrap();
        let p = Progression::default();
        let run = |s: &State, b: &Inventory, action| {
            let first = b.high_water() + 1;
            let plan = plan(s, b, action, first, 4)?;
            let (b, p) = crate::player_transaction::candidate(
                b,
                &p,
                &plan.items,
                &plan.rewards,
                Some(first),
            )?;
            Ok::<_, io::Error>((plan.state, b, p))
        };
        let (s, b, _) = run(&state, &bag, Action::GrantHide).unwrap();
        assert_eq!(b.free_slot(), None);
        assert!(run(&s, &b, Action::GrantHide).is_err());
        assert!(run(&s, &b, Action::Craft(id(0), id(3), id(1))).is_err());
        let (s, b, _) = run(&s, &b, Action::Craft(id(0), first, id(1))).unwrap();
        assert!(run(&s, &b, Action::Learn(id(2))).is_err());
        assert!(run(&s, &b, Action::Saddle(SADDLES[0])).is_err());
        let (s, b, p) = run(&s, &b, Action::Learn(first + 1)).unwrap();
        assert_eq!(p.xp, XP);
        assert!(run(&s, &b, Action::Learn(first + 1)).is_err());
        assert!(!s.recipes().contains(&PATTERN));
        for (r, cost) in SADDLES.into_iter().zip([60, 75, 100]) {
            let plan = plan(&s, &b, Action::Saddle(r), first + 2, 5).unwrap();
            let pay = |p: &Progression| {
                crate::player_transaction::candidate(
                    &b,
                    p,
                    &plan.items,
                    &plan.rewards,
                    Some(first + 2),
                )
            };
            assert!(pay(&p).is_err());
            assert_eq!(
                pay(&p.apply(&Reward::AwardGold(cost)).unwrap())
                    .unwrap()
                    .1
                    .gold,
                0
            );
        }
    }
}
