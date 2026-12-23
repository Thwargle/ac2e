//! Reconstructed ringway conversations. `q9` is an immutable version-one policy.
//! The three 2017 Ringway runs confirm order, timers, dialogue keys, boons
//! and XP. Keep server identities stable across client DAT revisions.
use serde::Deserialize;
use std::{collections::BTreeMap, io, sync::OnceLock};

// The 6f WStates reference the effect classes and contain their actual
// duration and stat tables. Their DIDs differ between the two retail builds.
#[derive(Clone, Copy)]
pub enum Boon { Speed, Courage, Vengeance, Ward }

impl Boon {
    pub const ALL: [Self; 4] = [Self::Speed, Self::Courage, Self::Vengeance, Self::Ward];

    pub fn effect(self) -> u32 {
        let first = if crate::data_profile::unconverted_7230() { 0x6f001df7 } else { 0x6f000259 };
        first + match self { Self::Courage => 0, Self::Speed => 1, Self::Vengeance => 2, Self::Ward => 3 }
    }
}

pub const COURAGE_HEALTH: u32 = 30;
pub const VENGEANCE_DAMAGE: u32 = 5;
pub const WARD_ARMOR: i32 = 6;
const WARD_SECONDS: u64 = 10_800;
const TAP_SECONDS: u64 = 7_200;

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub id: u32,
    pub title: String,
    pub npc: u32,
    #[serde(default)]
    pub npc_name: String,
    #[serde(default)]
    pub objectives: Vec<u32>,
    pub text: String,
    #[serde(default)]
    pub phases: Vec<String>,
    pub xp: u64,
    pub level: u16,
    pub limit_seconds: u64,
    pub repeat_seconds: u64,
}
#[derive(Deserialize)]
pub struct Catalog {
    version: u32,
    pub quests: Vec<Profile>,
    pub referral: Profile,
}
pub fn catalog() -> &'static Catalog {
    static DATA: OnceLock<Catalog> = OnceLock::new();
    DATA.get_or_init(|| {
        let c: Catalog =
            serde_json::from_str(include_str!("../content/exploration-content-v1.json"))
                .expect("exploration policy");
        assert_eq!(c.version, 1);
        assert_eq!(c.quests.len(), 3);
        let mut ids = std::collections::BTreeSet::new();
        for q in c.quests.iter().chain([&c.referral]) {
            assert!(ids.insert(q.id) && q.id >> 24 == 0x40 && q.npc >> 24 == 0x47);
            assert!(q.limit_seconds > 0 && q.repeat_seconds > 0 && q.level == 1);
            assert!(
                !crate::recovered_quests::profiles()
                    .iter()
                    .any(|old| old.id == q.id)
            );
        }
        for q in &c.quests {
            assert_eq!(q.objectives.len(), 3);
            assert_eq!(q.phases.len(), 4);
        }
        c
    })
}
pub fn profile(id: u32) -> Option<&'static Profile> {
    let c = catalog();
    c.quests.iter().chain([&c.referral]).find(|q| q.id == id)
}
pub fn supported(entity: u32) -> bool {
    let c = catalog();
    entity == c.referral.npc
        || c.quests
            .iter()
            .any(|q| q.npc == entity || q.objectives.contains(&entity))
}
// The later route moves the entire loop one stop. Replace only the four
// bundled legacy placements, before creating the cell index or spawn bytes.
// 2017 captures provide XY and rotation. Z is the local server ground.
pub(crate) fn esper_stop(id: u64, entity: u32, old_cell: u32)
    -> Option<(u32, [f32; 3], [f32; 4])> {
    let identity = [1., 0., 0., 0.];
    Some(match (id, entity, old_cell) {
        (0x8140e2e163057ee2, 0x470015a0, 0x6cb9003d) =>
            (0x66af0017, [44.747883, 131.13524, 151.00443], [-0.5, 0., 0., 0.86602545]),
        (0x8140d0004700086b, 0x4700086b, 0x5eb4002a) =>
            (0x6cb90032, [136.80324, 23.2425, 148.8515], identity),
        (0x8140d00047000865, 0x47000865, 0x5fa50036) =>
            (0x5eb4002a, [103.426804, 30.66204, 87.24299], [0.9914448, 0., 0., 0.13052632]),
        (0x8140d00047000866, 0x47000866, 0x66af0016) =>
            (0x5fa50036, [129.98445, 104.59134, 90.560135], identity),
        _ => return None,
    })
}

// Even the later English DAT retains the old portal directions.
fn esper_directions(phase: usize) -> Option<&'static str> {
    if !crate::data_profile::unconverted_7230() { return None; }
    Some(match phase {
        1 => "Use the Esper Ringway to Northeast Outpost at 37.9 N, 19.7 W. Use the Ruby Obelisk there.",
        2 => "Use the Esper Ringway to Northwest Outpost at 45.2 N, 14.6 W. Use the Sapphire Obelisk there.",
        3 => "Use the Esper Ringway to Southwest Outpost at 41.2 N, 25.8 W. Use the Emerald Obelisk there.",
        4 => "Use the Esper Ringway to Millstone Town at 29.8 N, 24.8 W. Return to the Esper Explorer.",
        _ => return None,
    })
}

pub fn speaker(entity: u32) -> &'static str {
    let c = catalog();
    for q in &c.quests {
        if q.npc == entity {
            return &q.npc_name;
        }
        if let Some(i) = q.objectives.iter().position(|e| *e == entity) {
            return ["Ruby Obelisk", "Sapphire Obelisk", "Emerald Obelisk"][i];
        }
    }
    "Arwic Mines Overseer"
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub phase: usize,
    pub started: u64,
    pub completed: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book(pub BTreeMap<u32, State>, [u64; 3]);
pub struct Conversation {
    pub book: Book,
    pub xp: u64,
    pub(crate) completed_quest: Option<u32>,
    pub text: String,
}
// Fixed XP starter quests only. 2017 search receipts give 80 at +10,
// 32 at +14 and 0 at +18. Other fixed quests give 85% at +11,
// 55% at +13 and a 1% floor. Round once after applying the floor.
pub(crate) fn starter_xp(base: u64, challenge: u16, level: u16) -> u64 {
    let excess = u64::from(level.saturating_sub(challenge + 10));
    base * 100u64.saturating_sub(15 * excess).max(1) / 100
}

impl Conversation {
    pub(crate) fn settle(&self, progression: &crate::progression::Progression) -> io::Result<crate::progression::Progression> {
        crate::quest_points::apply(progression, &self.rewards())
    }

    pub(crate) fn rewards(&self) -> Vec<crate::progression::Command> {
        self.completed_quest.map(|id| crate::quest_points::completion_rewards(id, self.xp)).unwrap_or_default()
    }
}
/// Stock NPC and journal string tables. The Icefire snapshot renumbered
/// the speakers, while the three search titles kept their original tables.
pub fn tables(entity: u32) -> Option<(u32, u32)> {
    let (speaker, journal) = match entity {
        0x4700159f => (0x1692, 0xa7e),
        0x470015a0 => (0x1693, 0xa7f),
        0x470015a1 => (0x1694, 0xa80),
        0x47000872 => (0xeaf, 0xa7e),
        0x47000877 => (0xeb3, 0xa7e),
        0x4700087b => (0xeb2, 0xa7e),
        0x4700086b => (0xeb4, 0xa7f),
        0x47000865 => (0xeb5, 0xa7f),
        0x47000866 => (0xeb6, 0xa7f),
        0x47000881 => (0xeb9, 0xa80),
        0x47000893 => (0xeba, 0xa80),
        0x4700087c => (0xebb, 0xa80),
        _ => return None,
    };
    Some((0x25000000 | speaker, 0x25000000 | journal))
}

/// HearTell in all three recordings has a nested, tagged player name and
/// identifies the actual speaking instance, including at stationary obelisks.
pub fn tell(player: &crate::store::Character, instance: u64, table: u32, key: u32)
    -> std::io::Result<Vec<u8>> {
    use ac2_net::protocol::{ScriptMessage, StringInfo, StringVariable};
    let phase = match (table,key) {
        (0x25001693,0x2ae6122c) => 1,
        (0x25000eb4..=0x25000eb6,0x9aa212db) => (table - 0x25000eb4) as usize + 2,
        _ => 0,
    };
    if let Some(text) = esper_directions(phase) {
        let name = ["Esper Explorer", "Ruby Obelisk", "Sapphire Obelisk", "Emerald Obelisk"][phase-1];
        return crate::interaction::speech(instance, name, text).map_err(io::Error::other);
    }
    let creation = player.creation.as_ref().ok_or_else(|| invalid("Missing Explorer recipient"))?;
    let tagged = ac2_db::apply_meta_tags_to_name(
        &player.name.encode_utf16().collect::<Vec<_>>(),
        creation.sex == crate::appearance::MALE,
    );
    let name = StringInfo {
        literal: Some(String::from_utf16(&tagged).map_err(io::Error::other)?),
        ..Default::default()
    };
    Ok(ScriptMessage::HearTell {
        kind: 0,
        teller: instance,
        teller_name: StringInfo { table_id: table, string_id: 0xa8607cec, ..Default::default() },
        text: StringInfo {
            table_id: table, string_id: key,
            variables: vec![(0x15b20d98, StringVariable::Nested(Box::new(name)))],
            ..Default::default()
        },
    }.to_broadcast())
}

fn invalid(message: &str) -> io::Error {
    io::Error::other(message)
}
impl State {
    fn active(&self, q: &Profile, now: u64) -> bool {
        self.completed == 0 && now >= self.started && now - self.started < q.limit_seconds
    }
    fn restartable(&self, q: &Profile, now: u64) -> bool {
        if self.completed > 0 {
            now >= self.completed && now - self.completed >= q.repeat_seconds
        } else {
            now >= self.started && now - self.started >= q.limit_seconds
        }
    }
}
impl Book {
    /// All regions grant the same four blessings. Only the corresponding
    /// ordered tap or final turn-in refreshes its own timer.
    pub fn boon(&self, boon: Boon, now: u64) -> Option<crate::effects::Lifetime> {
        let (start, duration) = match boon {
            Boon::Speed => (self.1[0], TAP_SECONDS),
            Boon::Courage => (self.1[1], TAP_SECONDS),
            Boon::Vengeance => (self.1[2], TAP_SECONDS),
            Boon::Ward => (catalog().quests.iter()
                .filter_map(|q| self.0.get(&q.id)).map(|s| s.completed)
                .filter(|s| *s <= now).max()?, WARD_SECONDS),
        };
        crate::effects::Lifetime::from_quest(start, duration, now)
    }

    pub fn guidance(q: &Profile, s: &State) -> String {
        if s.completed > 0 {
            return format!(
                "{} complete. Repeat after {} hours.",
                q.title,
                q.repeat_seconds / 3600
            );
        }
        let text = if let Some(text) = esper_directions(s.phase).filter(|_| q.id == 0x40000018) {
            text
        } else if q.id == catalog().referral.id {
            "Speak to the Arwic Mines Overseer at 44.0 N, 6.4 W."
        } else {
            q.phases.get(s.phase.saturating_sub(1)).unwrap_or(&q.text)
        };
        format!(
            "{text} Time limit: {} hours from acceptance.",
            q.limit_seconds / 3600
        )
    }
    /// Server selects the profile and reward; a client supplies only a visible
    /// object identity. Range, ownership, life and combat admission are external.
    pub fn converse(&self, entity: u32, level: u16, now: u64) -> io::Result<Conversation> {
        self.converse_version(entity, level, now, true)
    }
    // Existing q9 journals paid full XP even to over-level characters.
    pub(crate) fn converse_version(&self, entity: u32, level: u16, now: u64, scaled: bool) -> io::Result<Conversation> {
        if now == 0 || level == 0 {
            return Err(invalid("Invalid quest conversation."));
        }
        for (id, state) in &self.0 {
            let q = profile(*id).ok_or_else(|| invalid("Unknown exploration quest."))?;
            if state.started == 0
                || now < state.started
                || now < state.completed
                || !(1..=q.phases.len().max(1)).contains(&state.phase)
            {
                return Err(invalid("Invalid exploration quest state or time."));
            }
        }
        let c = catalog();
        let mut next = self.clone();
        let mut xp = 0;
        let mut completed_quest = None;
        let text;
        if entity == c.referral.npc {
            let q = &c.referral;
            match next.0.get_mut(&q.id) {
                Some(s) if s.active(q, now) => {
                    s.completed = now;
                    completed_quest = Some(q.id);
                    text = "You found the Arwic Mines Overseer. The New Arwic Mines lie northeast of town at 45.6N, 2.6W.".to_owned();
                }
                Some(s) if s.completed > 0 => text = Self::guidance(q, s),
                _ => text = "Speak to an Arwic, Esper or Lost Wish Explorer and finish their Obelisk Search before seeking this introduction.".to_owned(),
            }
        } else {
            let q = c
                .quests
                .iter()
                .find(|q| q.npc == entity || q.objectives.contains(&entity))
                .ok_or_else(|| invalid("This object has no exploration conversation."))?;
            if level < q.level {
                return Err(invalid("You do not meet this quest's level requirement."));
            }
            if entity == q.npc {
                let s = next.0.entry(q.id).or_insert(State {
                    phase: 1,
                    started: now,
                    completed: 0,
                });
                if s.restartable(q, now) {
                    *s = State {
                        phase: 1,
                        started: now,
                        completed: 0,
                    };
                }
                if s.active(q, now) && s.phase == 4 {
                    s.completed = now;
                    completed_quest = Some(q.id);
                    xp = if scaled { starter_xp(q.xp, 4, level) } else { q.xp };
                    text = format!(
                        "{} complete. You receive {} experience and the Obelisk Ward (+6 armor for three hours). My friend, the Arwic Mines Overseer at 44.0 N, 6.4 W, needs help.",
                        q.title, xp
                    );
                    let referral = &c.referral;
                    if next
                        .0
                        .get(&referral.id)
                        .is_none_or(|s| s.restartable(referral, now))
                    {
                        next.0.insert(
                            referral.id,
                            State {
                                phase: 1,
                                started: now,
                                completed: 0,
                            },
                        );
                    }
                } else {
                    text = Self::guidance(q, s);
                }
            } else {
                let s = next.0.get_mut(&q.id).ok_or_else(|| {
                    invalid("Speak to this region's Explorer before using its obelisks.")
                })?;
                if !s.active(q, now) {
                    return Err(invalid(
                        "This Obelisk Search is complete or expired. Return to its Explorer.",
                    ));
                }
                let objective = q.objectives.iter().position(|e| *e == entity).unwrap() + 1;
                if s.phase == objective {
                    s.phase += 1;
                    next.1[objective - 1] = now;
                }
                text = Self::guidance(q, s);
            }
        }
        Ok(Conversation {
            book: next,
            xp,
            completed_quest,
            text,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_search_rewards_keep_ward_and_referral_at_zero_xp() {
        for (level, xp) in [(1,80), (14,80), (15,68), (16,56), (17,44), (18,32), (19,20), (20,8), (21,0), (22,0), (50,0)] {
            for q in &catalog().quests {
                let mut b = Book::default();
                b.0.insert(q.id, State { phase: 4, started: 1, completed: 0 });
                assert_eq!(b.converse_version(q.npc, level, 5, false).unwrap().xp, 80);
                let r = b.converse(q.npc, level, 5).unwrap();
                assert_eq!(r.xp, xp);
                assert_eq!(r.completed_quest, Some(q.id));
                assert!(r.book.boon(Boon::Ward, 6).is_some());
                assert!(r.book.0.contains_key(&catalog().referral.id));
                assert_eq!(r.book.converse(q.npc, level, 6).unwrap().completed_quest, None);
            }
        }
        assert_eq!(starter_xp(150, 5, 22), 1);
    }

    #[test]
    fn ringway_stops_are_on_reachable_dry_ground() {
        for key in ["AC2_TEST_LEGIONS_PORTAL", "AC2_TEST_7230_PORTAL", "AC2_TEST_ICEFIRE_PORTAL"] {
            let Some(path) = std::env::var_os(key) else { continue };
            let mut terrain = crate::geometry::Geometry::open(std::path::Path::new(&path).parent().unwrap()).unwrap();
            let mut seen = std::collections::BTreeSet::new();
            for row in include_str!("../content/exploration-world-v1.tsv").lines().filter(|l| l.starts_with("8140")) {
                let f: Vec<_> = row.split('\t').collect();
                let did = u32::from_str_radix(f[1], 16).unwrap();
                assert!(supported(did) && seen.insert(did));
                let p = crate::movement::Placement {
                    cell: u32::from_str_radix(f[3], 16).unwrap(),
                    coordinates: std::array::from_fn(|n| f[4+n].parse().unwrap()),
                    heading: 0,
                };
                assert!(terrain.contact(p) && terrain.dry_ground(p) && terrain.body_fits(p, 0.35, 2.), "{key} {did:08x}");
            }
            assert_eq!(seen.len(), 9);
            let mut stops = std::collections::BTreeSet::new();
            for (id, entity, old) in [
                (0x8140e2e163057ee2, 0x470015a0, 0x6cb9003d),
                (0x8140d0004700086b, 0x4700086b, 0x5eb4002a),
                (0x8140d00047000865, 0x47000865, 0x5fa50036),
                (0x8140d00047000866, 0x47000866, 0x66af0016),
            ] {
                let (cell, coordinates, _) = esper_stop(id, entity, old).unwrap();
                assert!(stops.insert(cell >> 16));
                let p = crate::movement::Placement { cell, coordinates, heading: 0 };
                // Icefire's Millstone surface is 1.24 m higher than the server's.
                let ground = terrain.ground(p, 2., 2.).unwrap();
                if key != "AC2_TEST_ICEFIRE_PORTAL" || entity != 0x470015a0 {
                    assert!(terrain.contact(p), "{key} {entity:08x}");
                }
                assert!(terrain.dry_ground(ground) && terrain.body_fits(ground, 0.35, 2.));
            }
        }
    }
    #[test]
    fn all_regions_require_order_and_return_to_the_correct_explorer() {
        for q in &catalog().quests {
            let mut book = Book::default();
            assert!(book.converse(q.objectives[0], 1, 100).is_err());
            book = book.converse(q.npc, 1, 100).unwrap().book;
            let skip = book.converse(q.objectives[2], 1, 101).unwrap();
            assert_eq!(skip.book, book);
            assert_eq!(skip.xp, 0);
            for (i, entity) in q.objectives.iter().enumerate() {
                let r = book.converse(*entity, 1, 102 + i as u64).unwrap();
                assert_eq!(r.xp, 0);
                book = r.book;
                assert_eq!(book.0[&q.id].phase, i + 2);
                let boon = [Boon::Speed, Boon::Courage, Boon::Vengeance][i];
                let time = 102 + i as u64;
                let effect = book.boon(boon, time).unwrap();
                assert_eq!(effect.start, time * 1000);
                assert_eq!(effect.until, (time + TAP_SECONDS) * 1000);
                assert!(book.boon(boon, time + TAP_SECONDS).is_none());
                assert_eq!(book.converse(*entity, 1, 105).unwrap().book, book);
            }
            let r = book.converse(q.npc, 1, 106).unwrap();
            assert_eq!(r.xp, 80);
            assert_eq!(r.book.0[&q.id].completed, 106);
            assert_eq!(r.book.boon(Boon::Ward, 106), Some(crate::effects::Lifetime { rank: 0, start: 106_000, until: 10_906_000 }));
            assert_eq!(r.book.converse(q.npc, 1, 107).unwrap().xp, 0);
            let referral = &catalog().referral;
            assert_eq!(r.book.0[&referral.id].completed, 0);
            let done = r.book.converse(referral.npc, 1, 108).unwrap();
            assert_eq!(done.xp, 0);
            assert_eq!(done.book.0[&referral.id].completed, 108);
            assert_eq!(done.book.boon(Boon::Ward, 108), r.book.boon(Boon::Ward, 106));
        }
    }
    #[test]
    fn ward_refreshes_from_the_last_regional_turn_in_and_expires_offline() {
        let mut book = Book::default();
        for (q, time) in catalog().quests.iter().zip([100, 200, 300]) {
            book.0.insert(q.id, State { phase: 4, started: 1, completed: time });
        }
        assert_eq!(book.boon(Boon::Ward, 250).unwrap().start, 200_000);
        let active = book.boon(Boon::Ward, 300 + WARD_SECONDS - 1).unwrap();
        assert_eq!(active.start, 300_000);
        assert_eq!(active.until, (300 + WARD_SECONDS) * 1000);
        assert!(book.boon(Boon::Ward, 300 + WARD_SECONDS).is_none());
    }
    #[test]
    fn timers_expiry_and_other_regions_cannot_skip_objectives() {
        let q = &catalog().quests[0];
        let other = &catalog().quests[1];
        let b = Book::default().converse(q.npc, 1, 100).unwrap().book;
        assert!(b.converse(other.objectives[0], 1, 101).is_err());
        assert!(b.converse(q.objectives[0], 1, 99).is_err());
        assert!(
            b.converse(q.objectives[0], 1, 100 + q.limit_seconds)
                .is_err()
        );
        let b = b.converse(q.npc, 1, 100 + q.limit_seconds).unwrap().book;
        assert_eq!(b.0[&q.id].started, 100 + q.limit_seconds);
        let mut b = b;
        for entity in &q.objectives {
            b = b.converse(*entity, 1, 90000).unwrap().book;
        }
        b = b.converse(q.npc, 1, 90001).unwrap().book;
        assert_eq!(
            b.converse(q.npc, 1, 90001 + q.repeat_seconds - 1)
                .unwrap()
                .book,
            b
        );
        let repeat = b.converse(q.npc, 1, 90001 + q.repeat_seconds).unwrap();
        assert_eq!(repeat.xp, 0);
        assert_eq!(repeat.book.0[&q.id].phase, 1);
        assert_eq!(repeat.book.0[&q.id].completed, 0);
    }
}
