//! Server schedule for the reviewed ActiveSkill attack hooks. Times are measured
//! from the single story start, never from the previous damage tick.
use std::{
    collections::{BTreeMap, VecDeque},
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug)]
struct Cue {
    index: u8,
    time: u64,
    speed: u32,
    slot: u16,
}

fn schedules() -> &'static BTreeMap<(u32, u32, bool), Vec<Cue>> {
    static DATA: OnceLock<BTreeMap<(u32, u32, bool), Vec<Cue>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut result = BTreeMap::new();
        let extra =
            crate::data_profile::table("", include_str!("../../content/7230/skill-sequences.tsv"));
        let team = crate::data_profile::table(
            include_str!("../../content/team-sequences.tsv"),
            include_str!("../../content/7230/team-sequences.tsv"),
        );
        for (line, martial) in include_str!("../../content/skill-sequences.tsv")
            .lines()
            .chain(extra.lines())
            .chain(team.lines())
            .map(|line| (line, false))
            .chain(include_str!("../../content/claw-sequences.tsv").lines().map(|line| (line, true)))
        {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let columns: Vec<_> = line.split('\t').collect();
            assert_eq!(columns.len(), 6);
            let id = u32::from_str_radix(columns[0], 16).unwrap();
            let behavior = u32::from_str_radix(columns[3], 16).unwrap();
            let cues: Vec<_> = columns[4]
                .split(',')
                .map(|entry| {
                    let fields: Vec<_> = entry.split(':').collect();
                    assert_eq!(fields.len(), if martial { 5 } else { 4 });
                    // The hand interpretation is inferred from single-hand hooks.
                    let slot = match fields.get(4).copied() {
                        None | Some("2002") => 64,
                        Some("1002") => 128,
                        _ => panic!("unknown martial-arts hook mask"),
                    };
                    Cue {
                        slot,
                        index: fields[0].parse().unwrap(),
                        time: fields[2].parse().unwrap(),
                        speed: fields[3].parse().unwrap(),
                    }
                })
                .collect();
            assert!((2..=8).contains(&cues.len()));
            assert!(
                cues.iter()
                    .all(|c| (1..=15000).contains(&c.time) && c.speed <= 1000)
            );
            assert!(
                cues.windows(2)
                    .all(|p| p[0].time <= p[1].time && p[0].index < p[1].index)
            );
            // Martial arts and one-handed attacks can share a behavior but
            // select different clips in the animation map.
            assert!(result.insert((id, behavior, martial), cues).is_none());
        }
        result
    })
}

#[derive(Clone, Default)]
pub(super) struct Sequence {
    cues: VecDeque<Cue>,
    pub(super) applied_hit_effects: bool,
    pub(super) claws: Option<[u64; 2]>,
    pub(super) auto: Option<(u32, u32)>,
    pub(super) auto_interval: Option<u64>,
}

pub(super) enum Step {
    Release(u64, f32),
    Impact(u8, u16),
}

impl Sequence {
    pub(super) fn for_weapons(skill: u32, behavior: u32, now: u64, claws: Option<[u64; 2]>) -> Option<Self> {
        let table = schedules();
        let plan = claws.and_then(|_| table.get(&(skill, behavior, true)))
            .or_else(|| table.get(&(skill, behavior, false)))?;
        Some(Self {
            cues: plan
                .iter()
                .map(|c| Cue {
                    time: now.saturating_add(c.time),
                    ..*c
                })
                .collect(),
            applied_hit_effects: false,
            claws,
            auto_interval: None,
            auto: (0x330..=0x332).contains(&skill).then_some((skill, behavior)),
        })
    }

    // Apply the same behavior time scale as the attack story. Scale offsets
    // from story start independently so shared keys cannot drift apart.
    pub(super) fn time_auto(&mut self, now: u64, interval: u64, roll: f64, flurry: bool) -> f32 {
        let (skill, _) = self.auto.expect("paired auto schedule");
        // The capture quartiles relative to each actor's median are 0.950
        // and 1.050. Approximate the unmodified spread with one uniform
        // draw per story. Both hands share the actual f32 sent to clients.
        let rate = ((0.9 + 0.2 * roll) * if flurry { 1.2 } else { 1. }) as f32;
        let scaled = |ms: u64| (ms as f64 / f64::from(rate)).ceil() as u64;
        for cue in &mut self.cues {
            cue.time = now.saturating_add(scaled(cue.time - now));
        }
        // The last hit precedes the end of the animation. Both Tumerok
        // rigs have the same clip lengths. Retain a slower configured
        // interval and snapshot Flurry at the start of the swing.
        let clip_ms = if skill == 0x331 { 2042 } else { 1875 };
        self.auto_interval = Some(scaled(interval.max(clip_ms)));
        rate
    }

    pub fn next(&self) -> Option<u64> {
        self.cues.front().map(|c| c.time)
    }

    // Queue flight and impact separately. A second release can precede the
    // first arrival. Equal-time hooks retain their original order.
    pub fn advance(&mut self, distance: f32) -> Step {
        let mut cue = self.cues.pop_front().expect("scheduled skill cue");
        if cue.speed == 0 {
            return Step::Impact(cue.index, cue.slot);
        }
        let speed = cue.speed as f32;
        let flight = crate::projectiles::flight_ms(distance, speed);
        cue.time = cue.time.saturating_add(flight);
        cue.speed = 0;
        let at = self
            .cues
            .iter()
            .position(|c| c.time > cue.time)
            .unwrap_or(self.cues.len());
        self.cues.insert(at, cue);
        Step::Release(flight, speed)
    }
}

// Paired Attack and Bruise use independent second-hit curves.
pub(super) fn bonus(skill: u32, index: u8, rank: u16, original: u32) -> u32 {
    match (skill, index) {
        (0xe4, 1) => 3 + 8 * u32::from(rank.clamp(1, 10) - 1),
        (0x2db, 1) => {
            // Bruise's second hook uses the same table as Shred Hope.
            let r = f32::from(rank.clamp(1, 150));
            let cap = if crate::data_profile::unconverted_7230() {
                500.
            } else {
                400.
            };
            if r <= 50. {
                (3. + 72. * (r - 1.) / 49.).round() as u32
            } else {
                (75. + (cap - 75.) * (r - 50.) / 100.).round() as u32
            }
        }
        _ => original,
    }
}

// The DAT descriptions give the required side and percentage. Sector
// boundaries and integer rounding are AC2E policy. AC2 headings increase
// clockwise from north. Use the victim's facing, not the caster's.
pub(super) fn directional_damage(
    skill: u32,
    damage: u32,
    caster: super::Placement,
    victim: super::Placement,
) -> u32 {
    let (side, percent) = match skill {
        0xa3 => (180., 20), // Backstab
        0xaf => (90., 25),  // Peripheral Blow
        0xae => (270., 30), // Kidney Strike
        0xa7 => (0., 40),   // Cutthroat
        _ => return damage,
    };
    let Some([dx, dy, _]) = victim.offset_to(caster) else {
        return damage;
    };
    if dx.hypot(dy) < 0.001 {
        return damage;
    }
    let heading = f32::from(victim.heading) * 360. / 255.;
    let bearing = (dx.atan2(dy).to_degrees() - heading - side + 45.).rem_euclid(360.);
    if bearing >= 90. {
        return damage;
    }
    damage.saturating_add((u64::from(damage) * percent / 100) as u32)
}

pub(super) fn absorbable(skill: u32, armor: u32, damage: u32, bonus: u32) -> u32 {
    match skill {
        0x147 | 0x141 | 0x143 | 0x13e => (u64::from(armor) * 7 / 10) as u32,
        // Devastate protects the bonus, leaving the base hit subject to armor.
        0x2d6 => armor.min(damage.saturating_sub(bonus)),
        _ => armor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn human_chain_uses_victim_relative_facing() {
        let mut victim = super::super::Placement::HUMAN_START;
        for heading in [0, 64, 128, 192, 255] {
            victim.heading = heading;
            for (skill, side, expected) in [
                (0xa3, 180., 120),
                (0xaf, 90., 125),
                (0xae, 270., 130),
                (0xa7, 0., 140),
            ] {
                let angle = (f32::from(heading) * 360. / 255. + side).to_radians();
                let mut caster = victim;
                caster.coordinates[0] += angle.sin() * 2.;
                caster.coordinates[1] += angle.cos() * 2.;
                assert_eq!(directional_damage(skill, 100, caster, victim), expected);
                assert_eq!(directional_damage(skill, 100, victim, victim), 100);
                caster.coordinates[0] -= angle.sin() * 4.;
                caster.coordinates[1] -= angle.cos() * 4.;
                assert_eq!(directional_damage(skill, 100, caster, victim), 100);
            }
        }
        assert_eq!(absorbable(0x2d6, 50, 28, 12), 16);
        assert_eq!(absorbable(0x2d6, 5, 28, 12), 5);
        assert_eq!(absorbable(0x147, 100, 200, 3), 70);
        assert_eq!(absorbable(0x144, 100, 200, 3), 100);
    }
}
