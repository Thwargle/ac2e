//! Successful attacks put a timed class on a particular creature. A matching
//! attack can also be used without that class; only its conditional child
//! changes. This is separate from the attempted-use gates in abilities.rs.
use crate::{abilities::Table, encounters::Over, status_fx::Effect};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Deserialize)]
struct KillXp {
    effect_class: u32,
    percent: u32,
}

#[derive(Deserialize)]
pub(crate) struct TeamAttack {
    pub race: u32,
    pub targets: u32,
    pub right: u32,
    pub left: u32,
    pub reset_ms: u64,
    pub vigor: u32,
    pub range: f32,
    pub story: u32,
    pub fx: u32,
    pub damage: Table,
    pub presentation: crate::skill_presentation::Profile,
}

pub(crate) fn team_attacks() -> &'static BTreeMap<u32, TeamAttack> {
    &catalog().team_attacks
}

#[derive(Deserialize)]
struct Catalog {
    team_attacks: BTreeMap<u32, TeamAttack>,
    kill_xp: Option<KillXp>,
    skills: BTreeMap<u32, Vec<Rule>>,
    record_sha256: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Rule {
    effect: u32,
    hook: Option<u8>,
    requires: Option<u32>,
    yes: Child,
    no: Option<Child>,
}

#[derive(Deserialize)]
struct Child {
    #[serde(default)]
    damage: Table,
    grant: Option<u32>,
    #[serde(default)]
    seconds: Table,
    fx: u32,
    periodic: Option<Periodic>,
    #[serde(default)]
    impulse: Table,
}

#[derive(Deserialize)]
struct Periodic {
    effect: u32,
    damage: Table,
    fx: u32,
    seconds: Table,
    period: f32,
}

// Reserve the largest possible conditional addition before admitting the swing.
// The three Phantom gates point to one shared child on 7230.
pub(crate) fn extra_capacity(skill: u32) -> (usize, usize) {
    match skill {
        0x146 if crate::data_profile::unconverted_7230() => (1, 1),
        0x319 | 0x781 => (0, 1),
        _ => (0, 0),
    }
}

fn catalog_for(later: bool) -> &'static Catalog {
    static RELEASE: OnceLock<Catalog> = OnceLock::new();
    static LEGIONS: OnceLock<Catalog> = OnceLock::new();
    let (cell, data) = if later {
        (&RELEASE, include_str!("../content/7230/hit-combos.json"))
    } else {
        (&LEGIONS, include_str!("../content/hit-combos.json"))
    };
    cell.get_or_init(|| serde_json::from_str(data).expect("checked-in hit conditions"))
}

fn catalog() -> &'static Catalog {
    catalog_for(crate::data_profile::unconverted_7230())
}

pub(crate) fn validate_assets(portal: &mut crate::dat::Dat) -> std::io::Result<()> {
    use sha2::{Digest, Sha256};
    for (id, digest) in &catalog().record_sha256 {
        let did = u32::from_str_radix(id, 16).map_err(std::io::Error::other)?;
        if format!("{:x}", Sha256::digest(portal.read(did)?)) != *digest {
            return Err(std::io::Error::other(format!(
                "hit combo record changed: {id}, regenerate hit-combos.json"
            )));
        }
    }
    Ok(())
}

pub(crate) fn handles(skill: u32, effect: u32) -> bool {
    catalog()
        .skills
        .get(&skill)
        .is_some_and(|rules| rules.iter().any(|r| r.effect == effect))
}

#[derive(Clone, Default)]
pub(crate) struct Marks {
    // Caster, victim, effect class. Marks never survive evasion or respawn.
    live: BTreeMap<(u64, u64, u32), u64>,
}

#[derive(Default)]
pub(crate) struct Impact {
    pub extra: u32,
    pub impulse: f32,
    pub fx: Vec<u32>,
    pub periodic: Option<Over>,
    pub status: Option<Effect>,
    grants: Vec<(u32, u64)>,
}

impl Marks {
    pub fn retain(&mut self, now: u64, active: impl Fn(u64, u64) -> bool) {
        self.live
            .retain(|&(source, target, _), until| *until > now && active(source, target));
    }
    pub fn remove(&mut self, id: u64) {
        self.live
            .retain(|&(source, target, _), _| source != id && target != id);
    }
    fn on_victim(&self, target: u64, class: u32, now: u64) -> bool {
        self.live
            .iter()
            .any(|(&(_, victim, mark), &until)| victim == target && mark == class && now < until)
    }

    /// The second child precedes both damage children in the compound.
    /// Include it on lethal contact before grants are committed. Reapplying
    /// the same class never multiplies the reward a second time.
    pub fn kill_xp(&self, target: u64, now: u64, contact: &Impact, base: u64) -> u64 {
        let Some(bonus) = &catalog().kill_xp else {
            return base;
        };
        if !contact
            .grants
            .iter()
            .any(|&(class, until)| class == bonus.effect_class && now < until)
            && !self.on_victim(target, bonus.effect_class, now)
        {
            return base;
        }
        // Whole XP, rounded down once before splitting among fellows.
        let total = u128::from(base) * u128::from(bonus.percent) / 100;
        u64::try_from(total).unwrap_or(u64::MAX)
    }

    // Build once per encounter tick instead of scanning every mark per creature.
    // Pin only stops movement. Blindside and the compound also stop attacks.
    pub fn restraints(&self, now: u64) -> BTreeMap<u64, bool> {
        let mut result = BTreeMap::new();
        for (&(_, target, class), &until) in &self.live {
            if now < until && matches!(class, 0x366 | 0x303d | 0x2ef3) {
                *result.entry(target).or_default() |= class != 0x366;
            }
        }
        result
    }

    // Evaluate before damage, commit only after the progression/loot transaction.
    pub fn evaluate(
        &self,
        source: u64,
        target: u64,
        now: u64,
        skill: u32,
        rank: u16,
        hook: u8,
        first: bool,
    ) -> Impact {
        self.resolve(catalog(), source, target, now, skill, rank, hook, first)
    }
    fn resolve(
        &self,
        data: &Catalog,
        source: u64,
        target: u64,
        now: u64,
        skill: u32,
        rank: u16,
        hook: u8,
        first: bool,
    ) -> Impact {
        let mut impact = Impact::default();
        let Some(rules) = data.skills.get(&skill) else {
            return impact;
        };
        for rule in rules {
            // Field 58 is cast-wide. An explicit AttackHook[24] list belongs
            // solely to that zero-based hook, including simultaneous hits.
            if !rule.hook.map_or(first, |index| index == hook) {
                continue;
            }
            let eligible = rule.requires.is_none_or(|class| {
                // Each of the three setup pairs crosses race boundaries.
                if matches!(class, 0x2f65..=0x2f67 | 0x2f6c..=0x2f6e) {
                    return self.on_victim(target, class, now);
                }
                self.live
                    .get(&(source, target, class))
                    .is_some_and(|&until| until > now)
            });
            let child = if eligible {
                &rule.yes
            } else if let Some(no) = &rule.no {
                no
            } else {
                continue;
            };
            impact.impulse += child.impulse.at(rank);
            if let Some(dot) = &child.periodic {
                // Multiple simultaneous prerequisites resolve the same effect
                // class once. In particular, never triple the immediate hit.
                if impact.periodic.is_some() {
                    continue;
                }
                let duration_ms = (dot.seconds.at(rank) * 1000.).round() as u64;
                impact.periodic = Some(Over {
                    effect: dot.effect,
                    health: (-dot.damage.at(rank)).round() as u32,
                    vigor: 0,
                    period_ms: (dot.period * 1000.).round() as u64,
                    duration_ms,
                });
                impact.status = Some(Effect {
                    fx: dot.fx,
                    duration_ms,
                });
            }
            if let Some(class) = child.grant {
                // An immune target still takes damage and receives the team
                // mark. Repeated casts cannot renew their own immunity.
                let immunity = match class {
                    0x366 | 0x465 => Some(0x465),
                    0x303d | 0x466 => Some(0x466),
                    _ => None,
                };
                if immunity.is_some_and(|id| self.on_victim(target, id, now)) {
                    continue;
                }
                let duration = (child.seconds.at(rank) * 1000.).round() as u64;
                if duration > 0 {
                    impact.grants.push((class, now.saturating_add(duration)));
                    // The importer verifies the hold and XP timers match.
                    if class == 0x2ef3 {
                        if let Some(bonus) = &data.kill_xp {
                            impact
                                .grants
                                .push((bonus.effect_class, now.saturating_add(duration)));
                        }
                    }
                    if matches!(class, 0x366 | 0x303d) {
                        impact.status = Some(Effect {
                            fx: child.fx,
                            duration_ms: duration,
                        });
                    }
                }
            }
            impact.extra = impact
                .extra
                .saturating_add((-child.damage.at(rank)).round() as u32);
            // Unconditional marker FX already travel through the timed status path.
            if child.fx != 0 && rule.requires.is_some() {
                impact.fx.push(child.fx);
            }
        }
        impact
    }
    pub fn commit(&mut self, source: u64, target: u64, impact: &Impact) {
        for &(class, until) in &impact.grants {
            self.live.insert((source, target, class), until);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_committed_hit_on_this_life_of_this_target_qualifies() {
        for later in [false, true] {
            let data = catalog_for(later);
            let mut marks = Marks::default();
            let resolve = |marks: &Marks, source, target, time, skill| {
                marks.resolve(data, source, target, time, skill, 1, 0, true)
            };
            let mark = resolve(&marks, 1, 2, 10, 0x2fe);
            assert_eq!(resolve(&marks, 1, 2, 11, 0x2fc).extra, 0);
            marks.commit(1, 2, &mark);
            assert_eq!(resolve(&marks, 1, 3, 12, 0x2fc).extra, 0);
            assert_eq!(resolve(&marks, 3, 2, 12, 0x2fc).extra, 0);
            let bonus = resolve(&marks, 1, 2, 5009, 0x2fc);
            assert_eq!((bonus.extra, bonus.fx), (80, vec![0x4100003e]));
            assert_eq!(resolve(&marks, 1, 2, 5010, 0x2fc).extra, 0);
            marks.remove(2);
            assert_eq!(resolve(&marks, 1, 2, 20, 0x2fc).extra, 0);
        }
    }
    #[test]
    fn pin_immunity_expires_without_hiding_the_team_mark() {
        for later in [false, true] {
            let data = catalog_for(later);
            let mut marks = Marks::default();
            let pin =
                |marks: &Marks, source, t| marks.resolve(data, source, 7, t, 0x319, 1, 0, true);
            let first = pin(&marks, 1, 0);
            assert_eq!(first.status.unwrap().duration_ms, 3000);
            marks.commit(1, 7, &first);
            assert_eq!(marks.restraints(2999).get(&7), Some(&false));
            assert!(marks.restraints(3000).is_empty());
            let immune = pin(&marks, 2, 4500);
            assert!(immune.status.is_none());
            assert_eq!(immune.grants, [(0x2f65, 5500)]);
            marks.commit(2, 7, &immune);
            let earth = |victim, t| marks.resolve(data, 3, victim, t, 0x1ac, 1, 0, true);
            assert!(
                earth(7, 4501)
                    .grants
                    .iter()
                    .any(|&(class, _)| class == 0x2f6c)
            );
            assert!(earth(8, 4501).grants.is_empty());
            assert!(earth(7, 5500).grants.is_empty());
            assert!(pin(&marks, 3, 4999).status.is_none());
            assert!(pin(&marks, 3, 5000).status.is_some());
        }
    }

    #[test]
    fn team_chain_gates_are_per_victim_and_checked_at_first_contact() {
        for later in [false, true] {
            let data = catalog_for(later);
            for (opener, follow, grant) in [(0x4b8, 0x61b, 0x2f6d), (0x781, 0x839, 0x2f6e)] {
                let mut marks = Marks::default();
                let hit = |m: &Marks, player, target, t, skill, first| {
                    m.resolve(data, player, target, t, skill, 1, 1, first)
                };
                let open = hit(&marks, 1, 9, 0, opener, true);
                // Uncommitted (missed) hits do not open anything.
                assert!(hit(&marks, 2, 9, 1, follow, true).grants.is_empty());
                marks.commit(1, 9, &open);
                assert!(hit(&marks, 2, 8, 10, follow, true).grants.is_empty());
                assert!(hit(&marks, 2, 9, 1000, follow, true).grants.is_empty());
                assert!(hit(&marks, 2, 9, 999, follow, false).grants.is_empty());
                let landed = hit(&marks, 2, 9, 999, follow, true);
                assert_eq!(landed.grants, [(grant, 1999)]);
                marks.commit(2, 9, &landed);
                assert_eq!(hit(&marks, 3, 9, 1998, 0x146, true).fx.len(), 1);
                assert!(hit(&marks, 3, 9, 1999, 0x146, true).fx.is_empty());
                marks.remove(9);
                assert!(hit(&marks, 3, 9, 1000, 0x146, true).fx.is_empty());
            }
        }
    }

    #[test]
    fn phantom_resolves_each_eligible_class_but_never_triples_the_same_compound() {
        for later in [false, true] {
            let data = catalog_for(later);
            let mut marks = Marks::default();
            let blow = |marks: &Marks, victim, rank| {
                marks.resolve(data, 4, victim, 100, 0x146, rank, 0, true)
            };
            for class in 0x2f6c..=0x2f6e {
                marks.live.insert((1, 7, class), 101);
                let hit = blow(&marks, 7, 50);
                assert_eq!(hit.extra, if later { 500 } else { 0 });
                assert_eq!(hit.periodic.is_some(), later);
                if !later {
                    assert!(hit.grants.contains(&(class + 3, 10100)));
                }
            }
            let ordinary = blow(&marks, 8, 50);
            assert_eq!(ordinary.grants, [(0x27b, 10100)]);
            assert_eq!(ordinary.extra, 0);
            assert!(ordinary.fx.is_empty() && ordinary.periodic.is_none());
            if later {
                for (rank, damage, tick) in [(1, 10, 2), (50, 500, 6), (150, 1500, 18)] {
                    let hit = blow(&marks, 7, rank);
                    assert_eq!(hit.extra, damage);
                    assert_eq!(hit.fx, [0x41000674]);
                    let burn = hit.periodic.unwrap();
                    assert_eq!(
                        (burn.health, burn.period_ms, burn.duration_ms),
                        (tick, 1000, 30000)
                    );
                    assert!(hit.grants.contains(&(0x2ef3, 2600)));
                }
            }
        }
    }

    #[test]
    fn both_tables_resolve_all_reviewed_damage_branches() {
        for later in [false, true] {
            let data = catalog_for(later);
            for (a, b) in [
                (0xa5, 0xa9),
                (0x310, 0x314),
                (0x2db, 0x2e3),
                (0x2e3, 0x2e5),
                (0x15e, 0x161),
                (0x2fe, 0x2fc),
                (0x14, 0x18),
                (0x2d, 0x29),
                (0x38, 0x33),
                (0x146, 0x14c),
            ] {
                let mut marks = Marks::default();
                let hook = u8::from(later && b == 0x2e5);
                let ordinary = marks.resolve(data, 1, 2, 10, b, 50, hook, true);
                let first = marks.resolve(data, 1, 2, 11, a, 50, 0, true);
                marks.commit(1, 2, &first);
                let boosted = marks.resolve(data, 1, 2, 12, b, 50, hook, true);
                assert!(boosted.extra > ordinary.extra, "{a:x}->{b:x}");
                if b == 0x2e5 {
                    assert_eq!((ordinary.extra, boosted.extra), (75, 300));
                    if later {
                        assert_eq!(marks.resolve(data, 1, 2, 12, b, 50, 0, true).extra, 0);
                    }
                } else {
                    assert_eq!(marks.resolve(data, 1, 2, 12, b, 50, 1, false).extra, 0);
                }
            }
        }
    }
}
