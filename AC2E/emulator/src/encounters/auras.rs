//! Reapply the DAT child bundle without performing another paid skill action.
use super::*;

// 12,139 of 12,817 observed pairs were 120–130 s apart. Schedule from
// actual service time, never burst missed pulses after a stall.
const INTERVAL_MS: u64 = 120_000;
const RANGE_METRES: f32 = 300.0; // AuraEffect field 35 stores the square.

#[derive(Clone)]
pub(super) struct Aura {
    start: u64,
    next: u64,
    initial: bool,
    rank: u16,
    ratings: Vec<RatingEffect>,
    regen: Vec<Regen>,
}

impl Encounters {
    /// Called after a successful self cast. The cast itself installed the
    /// owner's initial children. Do not duplicate those on the first tick.
    pub(crate) fn remember_aura(
        &mut self,
        caster: u64,
        skill: u32,
        ratings: &[RatingEffect],
        regen: &[Regen],
        now: u64,
    ) {
        let Some(def) = crate::buff_priority::aura(skill) else {
            return;
        };
        let mut children = ratings
            .iter()
            .map(|v| (v.effect, v.rank, v.duration_ms))
            .chain(regen.iter().map(|v| (v.effect, v.rank, v.duration_ms)));
        let Some((_, rank, _)) = children.clone().next() else {
            return;
        };
        if rank == 0
            || !children.all(|(did, level, duration)| {
                def.children.contains(&did) && level == rank && duration == 180_000
            })
        {
            return;
        }
        let start = self
            .auras
            .get(&(caster, skill))
            .filter(|a| a.rank == rank)
            .map_or(now, |a| a.start);
        self.auras.insert(
            (caster, skill),
            Aura {
                start,
                next: now.saturating_add(INTERVAL_MS),
                initial: true,
                rank,
                ratings: ratings.to_vec(),
                regen: regen.to_vec(),
            },
        );
    }

    pub(super) fn pulse_auras(
        &mut self,
        now: u64,
        active: &[u64],
        scene: &Scene,
        store: &Store,
        groups: Option<&crate::groups::Runtime>,
    ) {
        if self.auras.is_empty() {
            return;
        }
        let alive = |id| {
            active.contains(&id)
                && store
                    .characters
                    .get(&id)
                    .is_some_and(|c| !c.deleted && c.progression.alive())
        };
        let mut stopped = std::collections::BTreeSet::new();
        self.auras.retain(|&(caster, skill), _| {
            let keep = alive(caster) && store.characters[&caster].skills.get(skill).is_some();
            if !keep {
                stopped.insert((caster, skill));
            }
            keep
        });
        // The owner's hidden effects end with the toggle. Existing timed
        // grants to other players expire normally when the source leaves.
        if !stopped.is_empty() {
            let keep = |who, source: BuffSource| {
                who != source.caster || !stopped.contains(&(who, source.skill))
            };
            self.ratings
                .retain(|&(who, source, _, _)| keep(who, source));
            self.regen.retain(|&(who, source, _, _)| keep(who, source));
        }
        for (&(caster, skill), aura) in &mut self.auras {
            if (!aura.initial && now < aura.next) || scene.player_placement(caster).is_none() {
                continue;
            }
            let renew = now >= aura.next;
            aura.initial = false;
            if renew {
                aura.next = now.saturating_add(INTERVAL_MS);
            }
            let members = groups.map(|g| g.members(caster)).unwrap_or_default();
            for who in renew
                .then_some(caster)
                .into_iter()
                .chain(members.into_iter().filter(|&who| who != caster))
            {
                if !alive(who)
                    || !in_range(
                        scene.player_placement(caster),
                        scene.player_placement(who),
                        RANGE_METRES,
                    )
                {
                    continue;
                }
                // Never partially apply a compound pulse or displace
                // another grant if the bounded ledgers are full.
                if self.ratings.len() + aura.ratings.len() > MAX_TIMED
                    || self.regen.len() + aura.regen.len() > MAX_TIMED
                {
                    continue;
                }
                let ratings = aura.ratings.iter().map(|e| (*e, e.effect, e.duration_ms));
                let regen = aura.regen.iter().map(|e| (*e, e.effect, e.duration_ms));
                admit_bundle(&mut self.ratings, caster, who, skill, now, ratings)
                    .expect("pulse rating capacity checked");
                admit_bundle(&mut self.regen, caster, who, skill, now, regen)
                    .expect("pulse regeneration capacity checked");
            }
        }
    }

    pub(super) fn aura_effects(&self, player: u64, result: &mut crate::effects::Snapshot) {
        for (&(caster, skill), aura) in self.auras.range((player, 0)..=(player, u32::MAX)) {
            let def = crate::buff_priority::aura(skill).unwrap();
            result.insert(
                (caster, skill, def.parent, 0),
                crate::effects::Lifetime {
                    rank: aura.rank,
                    start: aura.start,
                    until: u64::MAX,
                },
            );
        }
    }
}
