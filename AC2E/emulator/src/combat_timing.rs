//! Body animation timings for the AC2E actions emitted by combat_visual.
//! Milliseconds at rate 1. Source: AC2VRSmoke's decoded behavior duration
//! and first StoryManager hook on both 7160 and 7230. These are animation
//! cues, not estimates of server cooldowns from packet arrival times.
use crate::appearance::{HUMAN, LUGIAN, TUMEROK, DRUDGE, EMPYREAN, FEMALE};
use crate::combat_visual::{MELEE_AUTO, MELEE_NORMAL, MISSILE_AUTO, MAGIC_AUTO};

/// Starter maneuvers in both skill-effects.tsv files. The normal and
/// automatic attacks use different clips even when the implement is identical.
pub(crate) fn starter_behavior(skill: u32) -> Option<u32> {
    Some(match skill {
        0xb0 | 0x2cc | 0x77a | 0x840 => MELEE_NORMAL,
        0x166 => 0x41000091,
        0xcf | 0x316 | 0x621 => 0x4100007a,
        0x1a0 => 0x410000e9,
        0x60 | 0x111 => 0x410000b9,
        0x2a0 | 0x5e9 => 0x410000bc,
        _ => return None,
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Timing {
    pub hook: Option<u64>,
    pub period: u64,
}

impl Timing {
    /// Legions StoryManager::HandleBehaviorDone (00503500) calls FinishStory
    /// (00503380) on success, draining all outstanding animation hooks.
    pub fn release_ms(self) -> u64 {
        self.hook.unwrap_or(self.period)
    }
}

pub(crate) fn timing(race: u32, sex: u32, behavior: u32) -> Option<Timing> {
    let (hook, period) = match (race, behavior) {
        (HUMAN, MELEE_AUTO) => (520, 1417),
        (HUMAN, MELEE_NORMAL) => (584, 1417),
        (HUMAN, MISSILE_AUTO) => (880, 1583),
        (HUMAN, 0x4100007a) => (1126, 1833),
        (HUMAN, MAGIC_AUTO | 0x410000b9) => (798, 1417),
        (HUMAN, 0x410000b6) => (1042, 2042),
        (LUGIAN, MELEE_AUTO) => (670, 1417),
        (LUGIAN, 0x41000091) => (757, 1542),
        (LUGIAN, MISSILE_AUTO) => (734, 1417),
        (LUGIAN, 0x410000e9) => (1373, 2042),
        (LUGIAN, MAGIC_AUTO) => (636, 1250),
        (LUGIAN, 0x410000b9) => (1415, 2042),
        (TUMEROK, MELEE_AUTO) => (704, 1417),
        (TUMEROK, MELEE_NORMAL) => (907, 1708),
        (TUMEROK, MISSILE_AUTO) => (670, 1417),
        (TUMEROK, 0x4100007a) => (1284, 2042),
        (TUMEROK, MAGIC_AUTO) => (699, 1417),
        (TUMEROK, 0x410000bc) => (832, 1417),
        (DRUDGE, MELEE_AUTO) => (694, 1100),
        (DRUDGE, MELEE_NORMAL) => (475, 1167),
        (EMPYREAN, MELEE_AUTO) if sex == FEMALE => (367, 1000),
        (EMPYREAN, MELEE_NORMAL) if sex == FEMALE => (399, 967),
        (EMPYREAN, MELEE_AUTO) => (520, 1417),
        (EMPYREAN, MELEE_NORMAL) => (584, 1417),
        (EMPYREAN, MAGIC_AUTO) => (1048, 1967),
        (EMPYREAN, 0x410000bc) => (597, 1300),
        // Orb story triggers are on the attached three-bone track (187 / d6).
        (EMPYREAN, MISSILE_AUTO) => (1134, 1433),
        (EMPYREAN, 0x4100007a) => (837, 1300),
        _ => return None,
    };
    Some(Timing { hook: (hook != 0).then_some(hook), period })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_timings_cover_both_profiles_and_all_bodies() {
        for body in crate::appearance::bodies() {
            for &id in body.starters {
                let behavior = starter_behavior(id).unwrap();
                for table in [include_str!("../content/skill-effects.tsv"), include_str!("../content/7230/skill-effects.tsv")] {
                    let row = table.lines().find(|l| l.starts_with(&format!("{id:x}\t"))).unwrap();
                    assert_eq!(u32::from_str_radix(row.split('\t').nth(9).unwrap(), 16), Ok(behavior));
                }
                let cue = timing(body.race, body.sex, behavior).unwrap();
                assert!(cue.period > 0);
                if id == 0x621 {
                    assert_eq!(cue.release_ms(), 837);
                    assert_eq!(timing(body.race, body.sex, MISSILE_AUTO).unwrap().release_ms(), 1134);
                }
                else { assert!(cue.hook.is_some_and(|t| t > 0 && t < cue.period)); }
            }
        }
    }
}
