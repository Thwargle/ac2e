//! Server-owned population slots. A captured creature is evidence for one point,
//! not for a retail generator's radius, child mix, density or regeneration time.
//! Each point owns at most one child lifetime (including its lootable corpse).
//! Fixed services and scripted actors never enter this controller.
use std::{cmp::Reverse, collections::{BTreeMap, BinaryHeap}, io};

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub initial_delay_ms: u64,
    pub regeneration_ms: u64,
}
impl Policy {
    pub fn valid(self) -> bool {
        self.initial_delay_ms <= 86_400_000 && (1_000..=86_400_000).contains(&self.regeneration_ms)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Spawn(u64), Remove(u64) }

#[derive(Clone, Copy, Debug)]
enum State {
    Dormant,
    Live,
    Waiting { due: u64 },
    Spawning,
    Corpse { remove_at: u64, refill_at: u64 },
    Removing { refill_at: u64 },
}
impl State {
    fn deadline(self) -> Option<u64> {
        match self {
            Self::Waiting { due } => Some(due),
            Self::Corpse { remove_at, .. } => Some(remove_at),
            _ => None,
        }
    }
}
#[derive(Clone)]
struct Point { policy: Policy, state: State }
#[derive(Clone)]
struct Group { capacity:usize, members:Vec<u64>, roaming:bool }

#[derive(Clone, Default)]
pub struct Spawners {
    points: BTreeMap<u64, Point>,
    // Poll only pending work. Thousands of occupied generators need no timer scan.
    due: BinaryHeap<Reverse<(u64, u64)>>,
    groups:BTreeMap<u64,Group>,
    baseline:BTreeMap<u64,Group>,
    membership:BTreeMap<u64,u64>,
}
impl Spawners {
    /// Adopt the initial content lifetimes. Server bootstrap withdraws those
    /// monsters before exposing the scene, then schedules their initial spawn.
    pub fn new(points: impl Iterator<Item = (u64, Policy)>) -> io::Result<Self> {
        let mut result = Self::default();
        for (id, policy) in points {
            if id == 0 || id == u64::MAX || !policy.valid() || result.points.len() >= 16384
                || result.points.insert(id, Point { policy, state: State::Live }).is_some()
            {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid or duplicate point spawner"));
            }
        }
        Ok(result)
    }
    pub fn len(&self) -> usize { self.points.len() }
    pub fn group_count(&self) -> usize { self.groups.len() }
    pub fn is_empty(&self) -> bool { self.points.is_empty() }
    pub fn owns(&self, id: u64) -> bool { self.points.contains_key(&id) }
    /// Explicit verified child roster only: capacity never creates coordinates
    /// or duplicates an actor. Several simultaneous children are supported.
    pub fn group(&mut self,id:u64,capacity:usize,members:Vec<u64>)->io::Result<()> {
        self.register_group(id,capacity,members,false)
    }
    /// One encounter shared by several authored locations. Its living actor,
    /// corpse and pending refill reserve the entire encounter across all homes.
    pub fn roaming_group(&mut self,id:u64,members:Vec<u64>)->io::Result<()> {
        self.register_group(id,1,members,true)
    }
    fn register_group(&mut self,id:u64,capacity:usize,members:Vec<u64>,roaming:bool)->io::Result<()> {
        self.insert_group(id,capacity,members.clone(),roaming)?;
        self.baseline.insert(id,Group{capacity,members,roaming});
        Ok(())
    }
    fn insert_group(&mut self,id:u64,capacity:usize,members:Vec<u64>,roaming:bool)->io::Result<()> {
        let unique=members.iter().copied().collect::<std::collections::BTreeSet<_>>();
        if id==0 || id==u64::MAX || self.groups.contains_key(&id) || capacity==0 || capacity>members.len() || members.len()>64
            || unique.len()!=members.len() || members.iter().any(|id|!self.points.contains_key(id)||self.membership.contains_key(id)) {
            return Err(io::Error::other("invalid spawner group or child roster"));
        }
        for &member in &members{self.membership.insert(member,id);}
        self.groups.insert(id,Group{capacity,members,roaming});Ok(())
    }
    fn has_capacity(&self,id:u64)->bool {
        let Some(group)=self.membership.get(&id).and_then(|id|self.groups.get(id)) else{return true};
        group.members.iter().filter(|id|!matches!(self.points[id].state,State::Waiting{..})).count()<group.capacity
    }
    fn roaming_roster(&self,id:u64)->Option<&[u64]> {
        self.membership.get(&id).and_then(|group|self.groups.get(group))
            .filter(|group|group.roaming).map(|group|group.members.as_slice())
    }
    // Standby homes keep their original deadlines while another home is
    // occupied. Restore their timers on removal, blocked admission or live edit.
    fn wake_roaming(&mut self,id:u64,earliest:u64) {
        let Some(members)=self.roaming_roster(id).map(<[u64]>::to_vec) else {return};
        for member in members {
            if let Some(Point{state:State::Waiting{due},..})=self.points.get_mut(&member) {
                *due=(*due).max(earliest);
                self.due.push(Reverse((*due,member)));
            }
        }
    }
    pub fn live(&self) -> usize {
        self.points.values().filter(|p| matches!(p.state, State::Live)).count()
    }
    /// Only at startup, after removing the imported monster lifetimes.
    pub fn initialize(&mut self, now: u64) {
        self.due.clear();
        for (&id, point) in &mut self.points {
            if crate::warder_missions::reinforcement(id) || id == crate::lessons::islands::DEACON_POINT {
                point.state = State::Dormant;
                continue;
            }
            let due = now.saturating_add(point.policy.initial_delay_ms);
            point.state = State::Waiting { due };
            self.due.push(Reverse((due, id)));
        }
    }
    pub fn activate_deacon(&mut self, now: u64) -> bool {
        let id = crate::lessons::islands::DEACON_POINT;
        let Some(point) = self.points.get_mut(&id) else { return false };
        if !matches!(point.state, State::Dormant) { return false; }
        point.state = State::Waiting { due: now };
        self.due.push(Reverse((now, id)));
        true
    }
    pub fn died(&mut self, id: u64, now: u64, corpse_ms: u64) -> bool {
        let Some(point) = self.points.get_mut(&id) else { return false };
        if !matches!(point.state, State::Live) { return false; }
        let remove_at = now.saturating_add(corpse_ms);
        let refill_at = now.saturating_add(point.policy.regeneration_ms);
        point.state = State::Corpse { remove_at, refill_at };
        self.due.push(Reverse((remove_at, id)));
        for child in crate::warder_missions::sentry_helpers(id) {
            if let Some(p) = self.points.get_mut(child).filter(|p| matches!(p.state, State::Dormant)) {
                p.state = State::Waiting { due: now };
                self.due.push(Reverse((now, *child)));
            }
        }
        true
    }
    /// Acknowledge actual world removal, including a child removed by a script.
    /// Visibility loss, movement, player logout and looting are NOT removal.
    pub fn removed(&mut self, id: u64, now: u64) {
        let Some(point) = self.points.get_mut(&id) else { return };
        let due = match point.state {
            State::Corpse { refill_at, .. } | State::Removing { refill_at } => refill_at.max(now),
            State::Live => now.saturating_add(point.policy.regeneration_ms),
            _ => return, // Repeated notifications must not postpone regeneration.
        };
        if crate::warder_missions::reinforcement(id) || id == crate::lessons::islands::DEACON_POINT {
            point.state = State::Dormant;
            return;
        }
        point.state = State::Waiting { due };
        self.due.push(Reverse((due, id)));
        self.wake_roaming(id,due);
    }
    pub fn spawned(&mut self, id: u64) -> bool {
        let Some(point) = self.points.get_mut(&id) else { return false };
        if !matches!(point.state, State::Spawning) { return false; }
        point.state = State::Live;
        true
    }
    /// The authored anchor is temporarily occupied. Release the pending group
    /// slot and retry without creating a lifetime or changing the home/timer policy.
    pub fn defer_spawn(&mut self, id: u64, now: u64) -> bool {
        let Some(point) = self.points.get_mut(&id) else { return false };
        if !matches!(point.state, State::Spawning) { return false; }
        let due = now.saturating_add(1000);
        point.state = State::Waiting { due };
        self.due.push(Reverse((due, id)));
        self.wake_roaming(id,now);
        true
    }
    /// Live edit: a new point whose first child is due at `now`.
    pub fn add_point(&mut self, id: u64, policy: Policy, now: u64) -> io::Result<()> {
        if id == 0 || id == u64::MAX || !policy.valid() || self.points.len() >= 16384 || self.points.contains_key(&id) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid or duplicate point spawner"));
        }
        let due = now.saturating_add(policy.initial_delay_ms);
        self.points.insert(id, Point { policy, state: State::Waiting { due } });
        self.due.push(Reverse((due, id)));
        Ok(())
    }
    /// Live edit: forget a point and its group membership. Stale heap entries are skipped.
    pub fn remove_point(&mut self, id: u64) {
        self.points.remove(&id);
        self.wake_roaming(id,0);
        if let Some(group) = self.membership.remove(&id) {
            self.leave_group(group, id);
        }
    }
    fn leave_group(&mut self, group: u64, id: u64) {
        let Some(entry) = self.groups.get_mut(&group) else { return };
        entry.members.retain(|member| *member != id);
        entry.capacity = entry.capacity.min(entry.members.len());
        if entry.members.is_empty() { self.groups.remove(&group); }
    }
    /// Live edit: future timers use the new policy; pending deadlines stand.
    pub fn set_policy(&mut self, id: u64, policy: Policy) {
        if let Some(point) = self.points.get_mut(&id).filter(|_| policy.valid()) { point.policy = policy; }
    }
    pub fn policy(&self, id: u64) -> Option<Policy> { self.points.get(&id).map(|point| point.policy) }
    /// Rebuild effective groups from the original rosters and current overrides.
    /// Keep the baseline even when a member is temporarily deleted or overridden.
    /// Group IDs in captured packs also have the high bit: never identify ownership
    /// by that bit alone. A rejected rebuild leaves capacities and timers unchanged.
    pub fn replace_groups(&mut self, tag: u64, groups: Vec<(u64, usize, Vec<u64>)>) -> io::Result<()> {
        let mut next=self.clone();
        next.groups.clear();next.membership.clear();
        let owned=groups.iter().flat_map(|(_,_,m)|m.iter().copied()).collect::<std::collections::BTreeSet<_>>();
        for (&id,group) in &self.baseline {
            let members=group.members.iter().copied().filter(|m|self.points.contains_key(m)&&!owned.contains(m)).collect::<Vec<_>>();
            if !members.is_empty(){next.insert_group(id,group.capacity.min(members.len()),members,group.roaming)?;}
        }
        for (id,capacity,members) in groups {
            if id==0 || id&tag!=0 || id|tag==u64::MAX || capacity==0 {
                return Err(io::Error::other("invalid operator group identity or capacity"));
            }
            let members=members.into_iter().filter(|m|self.points.contains_key(m)).collect::<Vec<_>>();
            if !members.is_empty(){next.insert_group(id|tag,capacity.min(members.len()),members,false)?;}
        }
        // A baseline child can be detached or reattached by an operator. Wake
        // parked deadlines only in rosters affected by this successful edit.
        for (&id,group) in &self.groups {
            if group.roaming && next.groups.get(&id).is_none_or(|g|!g.roaming || g.members!=group.members) {
                for member in &group.members {
                    if let Some(Point{state:State::Waiting{due},..})=self.points.get(member) {
                        self.due.push(Reverse((*due,*member)));
                    }
                }
            }
        }
        self.groups=next.groups;self.membership=next.membership;
        Ok(())
    }
    pub fn poll(&mut self, now: u64) -> Vec<Action> {
        let mut actions = Vec::new();
        while self.due.peek().is_some_and(|Reverse((due, _))| *due <= now) {
            let Reverse((due, id)) = self.due.pop().unwrap();
            if !self.points.contains_key(&id) { continue; } // Removed by a live edit.
            let state=self.points[&id].state;
            if state.deadline() != Some(due) { continue; } // Superseded corpse deadline.
            match state {
                State::Waiting { .. } => {
                    if !self.has_capacity(id) {
                        if self.roaming_roster(id).is_none() {
                            let due=now.saturating_add(1000);
                            self.points.get_mut(&id).unwrap().state=State::Waiting{due};
                            self.due.push(Reverse((due,id)));
                        }
                        continue;
                    }
                    let child=if let Some(members)=self.roaming_roster(id) {
                        // Hash with fresh keys so the lowest IID or first row
                        // does not win each time, including after server restart.
                        use std::hash::{BuildHasher, RandomState};
                        let choice=RandomState::new();
                        members.iter().copied().filter(|m|matches!(self.points[m].state,State::Waiting{due} if due<=now))
                            .min_by_key(|m|choice.hash_one(m)).unwrap()
                    } else {id};
                    self.points.get_mut(&child).unwrap().state=State::Spawning;
                    actions.push(Action::Spawn(child));
                }
                State::Corpse { refill_at, .. } => {
                    self.points.get_mut(&id).unwrap().state = State::Removing { refill_at };
                    actions.push(Action::Remove(id));
                }
                _ => unreachable!(),
            }
        }
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn population() -> Spawners {
        Spawners::new([(7, Policy { initial_delay_ms: 500, regeneration_ms: 3000 }),
            (8, Policy { initial_delay_ms: 0, regeneration_ms: 5000 })].into_iter()).unwrap()
    }
    #[test]
    fn sentry_death_wakes_only_its_dormant_pair_and_never_clones_a_live_helper() {
        let id=0x8140e8f462e0303f;
        let [first,second]=*<&[u64;2]>::try_from(crate::warder_missions::sentry_helpers(id)).unwrap();
        let other=crate::warder_missions::sentry_helpers(0x8140fa3d4b34de61)[0];
        let policy=Policy{initial_delay_ms:0,regeneration_ms:1000};
        let mut sp=Spawners::new([id,first,second,other].map(|id|(id,policy)).into_iter()).unwrap();
        sp.initialize(0);
        assert_eq!(sp.poll(0),vec![Action::Spawn(id)]);
        assert!(sp.spawned(id) && sp.died(id,1,100));
        assert!(!sp.died(id,2,100));
        assert_eq!(sp.poll(2),vec![Action::Spawn(first),Action::Spawn(second)]);
        assert!(sp.spawned(first) && sp.spawned(second));
        sp.removed(first,4);
        sp.removed(id,4);
        assert_eq!(sp.poll(1500),vec![Action::Spawn(id)]);
        assert!(sp.spawned(id) && sp.died(id,1501,100));
        assert_eq!(sp.poll(1501),vec![Action::Spawn(first)]);
    }
    #[test]
    fn roaming_homes_share_admission_corpse_and_regeneration() {
        let homes=[11,12,13];
        let policy=Policy{initial_delay_ms:0,regeneration_ms:5000};
        let mut sp=Spawners::new(homes.map(|id|(id,policy)).into_iter()).unwrap();
        sp.roaming_group(20,homes.to_vec()).unwrap();
        sp.initialize(0);
        let mut tried=std::collections::BTreeSet::new();
        let mut chosen=0;
        for now in 0..3 {
            let choices=sp.poll(now);
            let [Action::Spawn(id)]=choices.as_slice() else {panic!("expected one home, got {choices:?}")};
            chosen=*id;
            assert!(tried.insert(chosen));
            assert!(sp.poll(now).is_empty(),"pending placement reserves all homes");
            if now<2 {assert!(sp.defer_spawn(chosen,now));}
        }
        assert!(sp.spawned(chosen));
        assert!(sp.poll(2000).is_empty());
        assert!(sp.died(chosen,2000,1000));
        assert!(sp.poll(2999).is_empty());
        assert_eq!(sp.poll(3000),vec![Action::Remove(chosen)]);
        assert!(sp.poll(3500).is_empty(),"removal requires world acknowledgement");
        sp.removed(chosen,3500);
        assert!(sp.poll(6999).is_empty(),"standby homes must await the same refill");
        assert!(matches!(sp.poll(7000).as_slice(),[Action::Spawn(id)] if homes.contains(id)));
    }
    #[test]
    fn editing_a_roaming_group_wakes_its_parked_siblings() {
        let homes=[11,12,13];
        let policy=Policy{initial_delay_ms:0,regeneration_ms:5000};
        let mut sp=Spawners::new(homes.map(|id|(id,policy)).into_iter()).unwrap();
        sp.roaming_group(20,homes.to_vec()).unwrap();
        sp.initialize(0);
        let [Action::Spawn(id)]=sp.poll(0)[..] else {panic!()};
        assert!(sp.spawned(id));
        sp.replace_groups(1<<63,vec![(5,1,vec![id])]).unwrap();
        let [Action::Spawn(other)]=sp.poll(1)[..] else {panic!()};
        assert_ne!(id,other);
        sp.remove_point(other);
        let [Action::Spawn(third)]=sp.poll(2)[..] else {panic!()};
        assert_ne!(id,third);
        assert_ne!(other,third);
        sp.replace_groups(1<<63,vec![]).unwrap();
        assert!(sp.poll(5000).is_empty());
    }
    #[test]
    fn occupied_anchor_retries_without_duplicating_or_holding_group_capacity() {
        let mut p=population();p.group(10,1,vec![7,8]).unwrap();p.initialize(0);
        assert_eq!(p.poll(0),vec![Action::Spawn(8)]);
        assert!(p.defer_spawn(8,0));assert!(!p.defer_spawn(8,100));
        assert_eq!(p.poll(500),vec![Action::Spawn(7)],"A blocked child releases group capacity");
        assert!(p.spawned(7));assert!(!p.defer_spawn(7,500),"Live children cannot be postponed");
        assert!(p.poll(1000).is_empty());
        assert!(p.died(7,1000,0));assert_eq!(p.poll(1000),vec![Action::Remove(7)]);
        assert!(!p.defer_spawn(7,1000),"Corpse removal is not a pending spawn");
        p.removed(7,1000);
        assert_eq!(p.poll(2000),vec![Action::Spawn(8)]);
        assert!(p.spawned(8));assert!(!p.spawned(8));assert!(p.poll(5000).is_empty());
        assert_eq!(p.policy(8).unwrap().regeneration_ms,5000);
    }
    #[test]
    fn overrides_preserve_and_restore_high_bit_native_groups() {
        let mut p=population();
        let baseline=0x8140c00000000100;
        let tag=1<<63;
        p.group(baseline,1,vec![7,8]).unwrap();
        p.replace_groups(tag,vec![]).unwrap();
        assert_eq!(p.membership[&7],baseline);
        p.replace_groups(tag,vec![(1,1,vec![7])]).unwrap();
        assert_eq!(p.membership[&7],tag|1);
        assert_eq!(p.membership[&8],baseline);
        assert!(p.replace_groups(tag,vec![(2,1,vec![7,7])]).is_err());
        assert_eq!(p.membership[&7],tag|1,"failed rebuild is atomic");
        p.remove_point(7);
        p.add_point(7,Policy{initial_delay_ms:0,regeneration_ms:3000},0).unwrap();
        p.replace_groups(tag,vec![]).unwrap();
        assert_eq!(p.membership[&7],baseline);
        p.initialize(0);
        assert_eq!(p.poll(500).len(),1,"original capacity restored after deleting the override");
    }
    #[test]
    fn initial_population_is_delayed_and_capacity_waits_for_world_acknowledgement() {
        let mut p=population();p.initialize(100);
        assert_eq!(p.poll(100),vec![Action::Spawn(8)]);
        assert_eq!(p.live(),0);assert!(p.poll(599).is_empty());
        assert_eq!(p.poll(600),vec![Action::Spawn(7)]);
        assert!(p.poll(100000).is_empty()); // An unacknowledged spawn cannot duplicate.
        assert!(p.spawned(7));assert!(!p.spawned(7));assert!(p.spawned(8));
        assert_eq!(p.live(),2);assert!(p.poll(200000).is_empty());
        assert!(!p.owns(9));assert!(!p.died(9,200000,0));
    }
    #[test]
    fn corpse_and_regeneration_deadlines_are_independent_and_never_overlap_lifetimes() {
        let mut p=population();assert!(p.died(7,1000,60000));
        assert!(!p.died(7,2000,60000)); // Duplicate kill cannot extend timers.
        assert!(p.poll(60999).is_empty());
        assert_eq!(p.poll(61000),vec![Action::Remove(7)]);
        assert!(p.poll(90000).is_empty()); // Must actually remove the corpse first.
        p.removed(7,90000);assert_eq!(p.poll(90000),vec![Action::Spawn(7)]);
        assert!(p.spawned(7));assert_eq!(p.live(),2);
        assert!(p.died(7,91000,500));assert_eq!(p.poll(91500),vec![Action::Remove(7)]);
        p.removed(7,91500);assert!(p.poll(93999).is_empty());
        assert_eq!(p.poll(94000),vec![Action::Spawn(7)]);
    }
    #[test]
    fn early_removal_does_not_leave_a_stale_corpse_event_or_duplicate_child() {
        let mut p=population();p.died(7,1000,60000);p.removed(7,2000);p.removed(7,2500);
        assert_eq!(p.poll(4000),vec![Action::Spawn(7)]);assert!(p.spawned(7));
        assert!(p.poll(61000).is_empty());assert_eq!(p.live(),2);
        p.removed(7,62000);p.removed(7,63000);
        assert_eq!(p.poll(65000),vec![Action::Spawn(7)]);assert!(p.spawned(7));
    }
    #[test]
    fn restart_reinitializes_each_slot_once_and_rejects_invalid_owners() {
        let mut p=population();p.died(7,1000,60000);p.initialize(2000);
        assert_eq!(p.poll(2000),vec![Action::Spawn(8)]);p.spawned(8);
        assert_eq!(p.poll(2500),vec![Action::Spawn(7)]);p.spawned(7);
        assert!(p.poll(61000).is_empty());
        let policy=Policy{initial_delay_ms:0,regeneration_ms:3000};
        assert!(Spawners::new([(7,policy),(7,policy)].into_iter()).is_err());
        assert!(Spawners::new([(0,policy)].into_iter()).is_err());
        assert!(!Policy{initial_delay_ms:0,regeneration_ms:0}.valid());
    }
    #[test]
    fn explicit_groups_fill_multiple_children_without_exceeding_capacity() {
        let policy=Policy{initial_delay_ms:0,regeneration_ms:1000};
        let mut p=Spawners::new([7,8,9].into_iter().map(|id|(id,policy))).unwrap();
        p.group(1,2,vec![7,8,9]).unwrap();p.initialize(0);
        assert_eq!(p.poll(0),vec![Action::Spawn(7),Action::Spawn(8)]);
        assert!(p.poll(5000).is_empty(),"unacknowledged children occupy capacity");
        p.spawned(7);p.spawned(8);assert_eq!(p.live(),2);
        p.died(7,5000,1000);assert_eq!(p.poll(6000),vec![Action::Remove(7)]);
        p.removed(7,6000);assert_eq!(p.poll(6000),vec![Action::Spawn(7)]);p.spawned(7);
        assert!(p.poll(10000).is_empty());assert_eq!(p.live(),2);
        assert!(p.group(2,3,vec![7,8]).is_err());assert!(p.group(2,1,vec![10]).is_err());
        assert!(p.group(2,1,vec![7,7]).is_err());
    }
    #[test]
    fn live_points_and_groups_change_without_disturbing_living_children() {
        let policy=Policy{initial_delay_ms:0,regeneration_ms:1000};
        let mut p=Spawners::new([7,8].into_iter().map(|id|(id,policy))).unwrap();
        p.initialize(0);assert_eq!(p.poll(0).len(),2);p.spawned(7);p.spawned(8);
        p.add_point(9,policy,100).unwrap();assert!(p.add_point(9,policy,100).is_err());
        assert_eq!(p.poll(100),vec![Action::Spawn(9)]);p.spawned(9);
        const TAG:u64=1<<63;
        p.replace_groups(TAG,vec![(1,1,vec![7,8,9])]).unwrap();
        assert_eq!(p.live(),3,"lowering capacity never kills living children");
        p.died(7,200,0);assert_eq!(p.poll(200),vec![Action::Remove(7)]);p.removed(7,200);
        assert!(p.poll(5000).is_empty(),"group full: no refill");
        p.died(8,6000,0);p.poll(6000);p.removed(8,6000);p.died(9,6000,0);p.poll(6000);p.removed(9,6000);
        assert_eq!(p.poll(7000),vec![Action::Spawn(7)],"one refill under capacity 1");
        p.remove_point(8);p.remove_point(9);assert!(p.poll(100000).is_empty(),"stale deadlines are skipped");
        p.replace_groups(TAG,vec![]).unwrap();assert_eq!(p.group_count(),0);
        p.set_policy(7,Policy{initial_delay_ms:0,regeneration_ms:9000});assert_eq!(p.policy(7).unwrap().regeneration_ms,9000);
    }
}
