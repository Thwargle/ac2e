//! Durable authored development quest state and native build-7148 journal data.
//!
//! Native layout: gmQuestInfo::StreamPack 0060af00 and PList<gmQuestInfo>::Pack
//! 0060b500. Status semantics: gmQuestInfo::InqExtraText 0060aca0. The training
//! objective/rewards are explicit development policy, not original quest rules.
//! Later captures carry an extra maxed-out word absent from 7148; it is omitted.
use crate::{dat::Dat, script, world, world::WorldError};
use std::io;

pub const UPDATE: u32 = 0x82130024;
// Immutable authored profile. Changing rewards requires a new journal revision.
pub const TRAINING_QUEST: u32 = 0x4000ff01;
pub const TARGET_ENTITY: u32 = 0x470007d1;
pub const GOAL: u8 = 3;
pub const REWARD_XP: u64 = 120;
pub const REWARD_GOLD: u32 = 10;
// New authored profile, separate from the immutable original training reward.
pub const SUPPLIES_QUEST: u32 = 0x4000ff02;
pub const SUPPLIES_XP: u64 = 80;
pub const SUPPLIES_GOLD: u32 = 6;
pub const POTION_QUEST: u32 = 0x4000ff03;
pub const JOURNEY_QUEST: u32 = 0x4000ff04;
pub fn rewards(command: &Command) -> Vec<crate::progression::Command> {
    if matches!(command, Command::Claim) {
        vec![
            crate::progression::Command::AwardXp(REWARD_XP),
            crate::progression::Command::AwardGold(REWARD_GOLD),
        ]
    } else if matches!(command, Command::ClaimSupplies) {
        vec![crate::progression::Command::AwardXp(SUPPLIES_XP), crate::progression::Command::AwardGold(SUPPLIES_GOLD)]
    } else if matches!(command, Command::ClaimPotion | Command::ClaimJourney) {
        vec![crate::progression::Command::AwardXp(80), crate::progression::Command::AwardGold(if matches!(command, Command::ClaimPotion) { 8 } else { 10 })]
    } else {
        Vec::new()
    }
}
const ICON: u32 = 0x4100034b;
const UNDERWAY: u32 = 0x10000000;
const FAILED: u32 = 0x20000000;
const COMPLETED: u32 = 0x30000000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub killed: u8,
    pub claimed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Book {
    pub recovered: crate::recovered_quests::Book,
    pub exploration: crate::exploration_quests::Book,
    pub osteth: crate::osteth::State,
    pub lost_wish: crate::lost_wish::State,
    pub hunting: crate::hunting_quests::Book,
    pub arwic: crate::arwic_mines::State,
    pub windmill: crate::windmill::State,
    pub missions: crate::warder_missions::Log,
    pub pump: crate::pumping_iron::State,
    pub esper: crate::esper_camp::State,
    pub warder: crate::warder_referrals::Book,
    pub notebook: crate::warder_notebook::State,
    pub nature: crate::nature_gathering::State,
    training: Option<Progress>,
    supplies: Option<bool>,
    potion: u8, // 0 absent, 1 accepted, 2 crafted, 3 rewarded
    journey: u8, // 0 absent, 1 accepted, 2 bound, 3 travelled, 4 rewarded
    pub(crate) quick_exit: u8, // 0 unread, 1 warning read, 2 skull confirmed
    pub(crate) advance_xp_paid: bool, // Older journals paid the second reward at the shard.
    pub sundering: crate::sundering::Step,
    // Captured three-hour introduction. Keep its first completion independent
    // of later repeats of the regional Obelisk Search.
    pub(crate) explorer_intro: Option<Introduction>,
    shelter: u8, // ordered Shelter phases; see shelter::guidance
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Accept,
    Kill(u32),
    Claim,
    AcceptSupplies,
    ClaimSupplies,
    AcceptPotion,
    CraftedPotion,
    ClaimPotion,
    AcceptJourney,
    BoundLifestone,
    Travelled,
    ClaimJourney,
    ReadExitWarning, ConfirmExitSkull, LeaveThroughQuickExit,
    Sundering(crate::sundering::Step),
    ShelterGuard,
    ShelterLieutenant,
    ShelterSentry,
    ShelterTool, ShelterGlyph, ShelterAdvance, ShelterComplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestError {
    InvalidRecord,
    AlreadyAccepted,
    AlreadyCompleted,
    NotAccepted,
    NotReady,
}
impl std::fmt::Display for QuestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message())
    }
}
impl std::error::Error for QuestError {}
impl QuestError {
    pub fn message(&self) -> &'static str {
        match self {
            Self::AlreadyAccepted => "You already accepted the training quest.",
            Self::AlreadyCompleted => "You already claimed this quest's reward.",
            Self::NotAccepted => "Accept the training quest first.",
            Self::NotReady => "Finish the current training objective before claiming its reward.",
            Self::InvalidRecord => "Invalid development quest state.",
        }
    }
}

impl Command {
    pub fn encode(&self) -> String {
        match self {
            Self::Sundering(step) => format!("sundering.{}", *step as u8),
            Self::ReadExitWarning => "shelter.warning".into(),
            Self::ConfirmExitSkull => "shelter.skull".into(),
            Self::LeaveThroughQuickExit => "shelter.exit".into(),
            Self::ShelterTool => "shelter.tool".into(),
            Self::ShelterGlyph => "shelter.glyph".into(),
            Self::ShelterAdvance => "shelter.advance".into(),
            Self::ShelterComplete => "shelter.complete".into(),
            Self::ShelterGuard => "shelter.guard".into(),
            Self::ShelterLieutenant => "shelter.lieutenant".into(),
            Self::ShelterSentry => "shelter.sentry".into(),
            Self::Accept => "a".into(),
            Self::Kill(entity) => format!("k,{entity:08x}"),
            Self::Claim => "c".into(),
            Self::AcceptSupplies => "s.a".into(),
            Self::ClaimSupplies => "s.c".into(),
            Self::AcceptPotion => "p.a".into(), Self::CraftedPotion => "p.f".into(), Self::ClaimPotion => "p.c".into(),
            Self::AcceptJourney => "j.a".into(), Self::BoundLifestone => "j.b".into(), Self::Travelled => "j.t".into(), Self::ClaimJourney => "j.c".into(),
        }
    }
    pub fn decode(text: &str) -> Result<Self, QuestError> {
        match text {
            s if s.starts_with("sundering.") => crate::sundering::Step::decode(&s[10..])
                .map(Self::Sundering).ok_or(QuestError::InvalidRecord),
            "shelter.warning" => Ok(Self::ReadExitWarning),
            "shelter.skull" => Ok(Self::ConfirmExitSkull),
            "shelter.exit" => Ok(Self::LeaveThroughQuickExit),
            "shelter.tool" => Ok(Self::ShelterTool),
            "shelter.glyph" => Ok(Self::ShelterGlyph),
            "shelter.advance" => Ok(Self::ShelterAdvance),
            "shelter.complete" => Ok(Self::ShelterComplete),
            "shelter.guard" => Ok(Self::ShelterGuard),
            "shelter.lieutenant" => Ok(Self::ShelterLieutenant),
            "shelter.sentry" => Ok(Self::ShelterSentry),
            "a" => Ok(Self::Accept),
            "c" => Ok(Self::Claim),
            "s.a" => Ok(Self::AcceptSupplies),
            "s.c" => Ok(Self::ClaimSupplies),
            "p.a" => Ok(Self::AcceptPotion), "p.f" => Ok(Self::CraftedPotion), "p.c" => Ok(Self::ClaimPotion),
            "j.a" => Ok(Self::AcceptJourney), "j.b" => Ok(Self::BoundLifestone), "j.t" => Ok(Self::Travelled), "j.c" => Ok(Self::ClaimJourney),
            _ => {
                let hex = text.strip_prefix("k,").ok_or(QuestError::InvalidRecord)?;
                if hex.len() != 8 || !hex.bytes().all(|value| value.is_ascii_hexdigit()) {
                    return Err(QuestError::InvalidRecord);
                }
                let entity = u32::from_str_radix(hex, 16).map_err(|_| QuestError::InvalidRecord)?;
                if entity >> 24 != 0x47 {
                    return Err(QuestError::InvalidRecord);
                }
                Ok(Self::Kill(entity))
            }
        }
    }
}

impl Book {
    pub fn shelter_phase(&self) -> u8 { self.shelter }
    pub fn get(&self) -> Option<&Progress> {
        self.training.as_ref()
    }
    /// Shared player guidance for mentor speech, quest commands and the journal.
    /// The quest state and immutable rewards remain the persisted authored profile.
    pub fn guidance(&self) -> String {
        if self.journey != 0 { return self.journey_guidance(); }
        if self.potion != 0 { return self.potion_guidance(); }
        if self.supplies.is_some() { return self.supplies_guidance(); }
        match self.training {
            None => "Speak to a training mentor to begin Training Grounds, or use @quest start.".into(),
            Some(progress) if progress.claimed => format!(
                "Training complete. You received {REWARD_XP} experience and {REWARD_GOLD} gold. Speak to a training mentor again for the Field Supplies lesson."
            ),
            Some(progress) if progress.killed == GOAL => format!(
                "Training creatures defeated: {GOAL}/{GOAL}. Leave combat and speak to a training mentor for {REWARD_XP} experience and {REWARD_GOLD} gold, or use @quest claim."
            ),
            Some(progress) => format!(
                "Training creatures defeated: {}/{GOAL}. Equip a starter weapon from your bag and defeat Idol Spawn. Return to a training mentor after {GOAL} kills.", progress.killed
            ),
        }
    }
    pub fn ready(&self) -> bool {
        self.training
            .is_some_and(|state| state.killed == GOAL && !state.claimed)
    }
    pub fn apply(&self, command: &Command) -> Result<Self, QuestError> {
        if self
            .training
            .is_some_and(|state| state.killed > GOAL || state.claimed && state.killed != GOAL)
        {
            return Err(QuestError::InvalidRecord);
        }
        let mut next = self.clone();
        match command {
            Command::Sundering(step) => {
                if !self.sundering.allows(*step) {return Err(QuestError::NotReady);}
                next.sundering=*step;
            }
            Command::ReadExitWarning if self.quick_exit == 0 => next.quick_exit = 1,
            Command::ConfirmExitSkull if self.quick_exit == 1 => next.quick_exit = 2,
            Command::LeaveThroughQuickExit if self.quick_exit == 2 && self.shelter < 7 => next.shelter = 7,
            Command::ReadExitWarning | Command::ConfirmExitSkull | Command::LeaveThroughQuickExit => return Err(QuestError::NotReady),
            Command::ShelterTool | Command::ShelterGlyph | Command::ShelterAdvance | Command::ShelterComplete => {
                let previous=match command {Command::ShelterTool=>3,Command::ShelterGlyph=>4,Command::ShelterAdvance=>5,_=>6};
                if self.shelter!=previous {return Err(QuestError::NotReady);}
                next.shelter=previous+1;
            }
            Command::ShelterGuard | Command::ShelterLieutenant | Command::ShelterSentry => {
                let previous = match command {Command::ShelterGuard=>0,Command::ShelterLieutenant=>1,_=>2};
                if self.shelter != previous {return Err(QuestError::NotReady);}
                next.shelter=previous+1;
            }
            Command::AcceptPotion => {
                if self.supplies != Some(true) { return Err(QuestError::NotReady); }
                if self.potion != 0 { return Err(QuestError::AlreadyAccepted); }
                next.potion = 1;
            }
            Command::CraftedPotion => {
                if self.potion != 1 { return Err(QuestError::NotReady); } next.potion = 2;
            }
            Command::ClaimPotion => {
                if self.potion != 2 { return Err(if self.potion == 3 { QuestError::AlreadyCompleted } else { QuestError::NotReady }); } next.potion = 3;
            }
            Command::AcceptJourney => {
                if self.potion != 3 { return Err(QuestError::NotReady); }
                if self.journey != 0 { return Err(QuestError::AlreadyAccepted); } next.journey = 1;
            }
            Command::BoundLifestone => {
                if self.journey != 1 { return Err(QuestError::NotReady); } next.journey = 2;
            }
            Command::Travelled => {
                if self.journey != 2 { return Err(QuestError::NotReady); } next.journey = 3;
            }
            Command::ClaimJourney => {
                if self.journey != 3 { return Err(if self.journey == 4 { QuestError::AlreadyCompleted } else { QuestError::NotReady }); } next.journey = 4;
            }
            Command::AcceptSupplies => {
                if !self.training.is_some_and(|state| state.claimed) { return Err(QuestError::NotReady); }
                if self.supplies.is_some() { return Err(QuestError::AlreadyAccepted); }
                next.supplies = Some(false);
            }
            Command::ClaimSupplies => {
                match self.supplies {
                    None => return Err(QuestError::NotAccepted),
                    Some(true) => return Err(QuestError::AlreadyCompleted),
                    Some(false) => next.supplies = Some(true),
                }
            }
            Command::Accept => {
                if let Some(state) = self.training {
                    return Err(if state.claimed {
                        QuestError::AlreadyCompleted
                    } else {
                        QuestError::AlreadyAccepted
                    });
                }
                next.training = Some(Progress {
                    killed: 0,
                    claimed: false,
                });
            }
            Command::Kill(entity) => {
                next = self.record_kill(*entity);
            }
            Command::Claim => {
                let state = next.training.as_mut().ok_or(QuestError::NotAccepted)?;
                if state.claimed {
                    return Err(QuestError::AlreadyCompleted);
                }
                if state.killed != GOAL {
                    return Err(QuestError::NotReady);
                }
                state.claimed = true;
            }
        }
        Ok(next)
    }
    /// A qualifying kill is credited once by the authoritative encounter owner.
    /// The caller commits this candidate in the same transaction as kill rewards.
    pub fn record_kill(&self, entity: u32) -> Self {
        let mut next = self.clone();
        if entity == TARGET_ENTITY {
            if let Some(state) = &mut next.training {
                if !state.claimed && state.killed < GOAL {
                    state.killed += 1;
                }
            }
        }
        next
    }
    /// One live journal change. Never call for an unaccepted quest.
    pub fn update(&self) -> Result<Vec<u8>, WorldError> {
        let state = self.training.ok_or(WorldError::InvalidValue)?;
        let mut arguments = script::integer(0);
        arguments.extend(native_graph(0xa0, &info_payload(state, true)?));
        arguments.extend(script::integer(status(state)));
        script::private_call(UPDATE, &arguments)
    }
    /// The gmQuestInfoList argument used by UI_Load for saved journal restoration.
    pub fn list_graph(&self) -> Result<Vec<u8>, WorldError> {self.list_with_inventory(None)}
    pub fn list_with_inventory(&self,inventory:Option<&crate::inventory::Inventory>) -> Result<Vec<u8>, WorldError> {
        let now = crate::recovered_quests::now();
        let mut payload = Vec::new();
        word(&mut payload, u32::from(self.training.is_some()) + u32::from(self.supplies.is_some()) + u32::from(self.potion != 0) + u32::from(self.journey != 0) + u32::from(self.shelter != 0) + u32::from(self.sundering != crate::sundering::Step::Start) + u32::from(self.explorer_intro.is_some()) + self.recovered.0.len() as u32 + self.exploration.0.len() as u32 + self.hunting.0.len() as u32 + u32::from(self.arwic.phase>0) + u32::from(self.pump.phase > 0) + self.windmill.entries().len() as u32 + self.esper.entries().len() as u32 + self.warder.0.len() as u32 + self.notebook.entries().len() as u32 + self.missions.entries.len() as u32 + u32::from(self.lost_wish.started != 0) + u32::from(self.osteth.brew.started != 0) + u32::from(self.osteth.mist.started != 0) + u32::from(self.osteth.incursion.started != 0) + self.osteth.lessons.0.len() as u32);
        if let Some(state) = self.training {
            payload.extend(info_payload(state, false)?);
        }
        if let Some(claimed) = self.supplies { payload.extend(supplies_payload(claimed, false)?); }
        if self.potion != 0 { payload.extend(self.lesson_payload(false, false)?); }
        if self.journey != 0 { payload.extend(self.lesson_payload(true, false)?); }
        if self.sundering != crate::sundering::Step::Start {
            payload.extend(self.tower_payload(false, inventory)?);
        }
        if self.shelter != 0 { payload.extend(self.shelter_payload(false,inventory)?); }
        self.visit_native_entries(now, |entry| {
            payload.extend(entry.payload(now, false)?);
            Ok(())
        })?;
        Ok(native_graph(0xa1, &payload))
    }

    fn visit_native_entries(&self, now: u64, mut visit: impl FnMut(JournalEntry<'_>) -> Result<(), WorldError>) -> Result<(), WorldError> {
        if let Some(times) = self.explorer_intro { visit(explorer_intro_entry(times))?; }
        for (&id, state) in &self.recovered.0 { visit(recovered_entry(id, state)?)?; }
        for (&id, state) in &self.exploration.0 { visit(exploration_entry(id, state)?)?; }
        for (&id, state) in &self.hunting.0 { visit(hunting_entry(id, state)?)?; }
        for (&id, run) in &self.osteth.lessons.0 { visit(lesson_entry(id,run))?; }
        if self.osteth.brew.started != 0 { visit(brew_entry(&self.osteth.brew))?; }
        if self.osteth.incursion.started != 0 { visit(spymaster_entry(&self.osteth.incursion))?; }
        if self.osteth.mist.started != 0 { visit(mist_entry(&self.osteth.mist))?; }
        if self.lost_wish.started != 0 { visit(lost_wish_entry(&self.lost_wish))?; }
        for &id in self.missions.entries.keys() {visit(mission_entry(&self.missions,id,now))?;}
        if self.pump.phase > 0 { visit(pump_entry(&self.pump))?; }
        if self.arwic.phase > 0 { visit(arwic_entry(&self.arwic))?; }
        for entry in self.windmill.entries().into_iter().chain(self.esper.entries()).chain(self.notebook.entries()) {
            visit(windmill_entry(&entry))?;
        }
        for (&id, state) in &self.warder.0 { visit(warder_entry(id, state, now)?)?; }
        Ok(())
    }

    /// A native taking rule requires the exact objective and its current journal status.
    pub(crate) fn permits_quest_item(&self, requirement: Option<(u32, u32)>, now: u64) -> Result<bool, WorldError> {
        let Some((id, status)) = requirement else { return Ok(true) };
        let mut permitted = false;
        self.visit_native_entries(now, |entry| {
            if entry.id == id { permitted = entry.status(now) == status; }
            Ok(())
        })?;
        Ok(permitted)
    }
}

pub fn validate_assets(portal: &mut Dat) -> io::Result<()> {
    let icon = portal.read(ICON)?;
    if icon.get(..4) != Some(ICON.to_le_bytes().as_slice()) {
        return Err(io::Error::other(
            "quest icon has an incompatible DAT identity",
        ));
    }
    Ok(())
}

fn status(state: Progress) -> u32 {
    if state.claimed { COMPLETED } else { UNDERWAY }
}
fn word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}
fn native_graph(kind: u16, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [5, 1, 1, 0x44000100, 0, 0xffff0000 | u32::from(kind)] {
        word(&mut bytes, value);
    }
    bytes.extend(payload);
    word(&mut bytes, 0); // Native object has no interpreted heap fields.
    bytes
}
fn info_payload(state: Progress, play_fx: bool) -> Result<Vec<u8>, WorldError> {
    if state.killed > GOAL || state.claimed && state.killed != GOAL {
        return Err(WorldError::InvalidValue);
    }
    let mut bytes = Vec::new();
    word(&mut bytes, TRAINING_QUEST);
    bytes.extend(world::literal_name("Training Grounds")?);
    bytes.extend(world::literal_name(&format!(
        "Defeat three Idol Spawn training creatures, then speak to a training mentor for {REWARD_XP} experience and {REWARD_GOLD} gold. You may also use @quest claim."
    ))?);
    word(&mut bytes, ICON);
    word(&mut bytes, status(state));
    word(&mut bytes, if state.claimed { 0 } else { 1 });
    let entry = Book { training: Some(state), ..Book::default() }.guidance();
    bytes.extend(world::literal_name(&entry)?);
    word(&mut bytes, 1); // Authored challenge level.
    bytes.extend((-1.0f64).to_le_bytes()); // Unset bestowal timestamp, native Clear sentinel.
    bytes.extend((-1.0f64).to_le_bytes()); // Unset completion timestamp.
    word(&mut bytes, 0); // No expiration.
    bytes.extend(0f64.to_le_bytes());
    bytes.extend(0f64.to_le_bytes());
    word(&mut bytes, u32::from(play_fx));
    Ok(bytes)
}

impl Book {
    pub fn supplies(&self) -> Option<bool> { self.supplies }
    pub fn supplies_guidance(&self) -> String {
        if self.supplies == Some(true) {
            "Field Supplies complete. You received a health potion, 80 experience and 6 gold. Use the crafting panel to combine a Mucor Mushroom and 100 Tallow into a health or vigor potion. Speak to a mentor again to begin Potion Practice.".into()
        } else {
            "Field Supplies: bring one Mucor Mushroom and one full 100-unit Tallow bundle to a training mentor. Buy them from the quartermaster for 2 gold each and keep them in your bag. Your reward is a health potion, 80 experience and 6 gold.".into()
        }
    }
    pub fn updates(&self) -> Result<Vec<Vec<u8>>, WorldError> {
        self.updates_since(&Self::default())
    }
    /// Native UpdateQuestInfo replaces one entry. Resending completed entries
    /// on every kill grows traffic with journal history and can fill the GUN
    /// reliable queue. Login still sends the complete list_graph snapshot.
    pub fn updates_since(&self, previous:&Self) -> Result<Vec<Vec<u8>>, WorldError> {
        self.updates_with_inventory(previous,None)
    }
    pub fn updates_with_inventory(&self,previous:&Self,inventory:Option<&crate::inventory::Inventory>) -> Result<Vec<Vec<u8>>, WorldError> {
        let now = crate::recovered_quests::now();
        let mut events = Vec::new();
        if self.arwic.phase>0 && self.arwic!=previous.arwic {
            events.push(arwic_entry(&self.arwic).update(now)?);
        }
        if self.pump.phase > 0 && (self.pump.phase,self.pump.started)!=(previous.pump.phase,previous.pump.started) {
            events.push(pump_entry(&self.pump).update(now)?);
        }
        for entry in self.windmill.entries().into_iter().chain(self.esper.entries()) {
            if previous.windmill.entries().contains(&entry)||previous.esper.entries().contains(&entry){continue;}
            events.push(windmill_entry(&entry).update(now)?);
        }
        // The Corporal completes D1 before offering CC, regardless of numeric ID.
        for complete in [true, false] {
            for (id,state) in &self.warder.0 {
                if (state.completed > 0)==complete && previous.warder.0.get(id)!=Some(state) {
                    events.push(warder_entry(*id,state,now)?.update(now)?);
                }
            }
        }
        // A reward can start and finish in one item transaction. Emit the
        // native start before the parent completion and retain only the
        // durable final state. A later claim never emits a second start.
        for (&id,state) in &self.missions.entries {
            if crate::warder_missions::is_reward(id) &&
                previous.missions.entries.get(&id).is_none_or(|old|old.started!=state.started) {
                let mut open=self.missions.clone();
                open.offer_reward(id,state.started,false);
                events.push(mission_entry(&open,id,now).update(now)?);
            }
        }
        let notebook=self.notebook.entries();
        let old_notebook=previous.notebook.entries();
        let mut referral=None;
        for entry in &notebook {
            if !old_notebook.contains(entry) {
                let update=windmill_entry(entry).update(now)?;
                if entry.0==crate::warder_notebook::REFERRAL && entry.5==0 {
                    referral=Some(update);
                } else {events.push(update);}
            }
        }
        // A hand-in can finish one task and start another in the same packet batch.
        for completed in [true,false] {
            for (&id,state) in &self.missions.entries {
                if !completed && crate::warder_missions::is_reward(id){continue;}
                if (state.done>0)==completed && previous.missions.entries.get(&id)!=Some(state) {
                    events.push(mission_entry(&self.missions,id,now).update(now)?);
                }
            }
        }
        events.extend(referral);
        // Dantry starts the referral after the book return. Meeting the
        // Counselor advances that referral before the head hunt is offered.
        for (id,state) in self.recovered.0.iter().filter(|(k,_)| **k==crate::slavetaker::SEEK)
            .chain(self.recovered.0.iter().filter(|(k,_)| **k!=crate::slavetaker::SEEK)) {
            if previous.recovered.0.get(id)!=Some(state) {
                events.push(recovered_entry(*id,state)?.update(now)?);
            }
        }
        if self.explorer_intro != previous.explorer_intro {
            if let Some(times) = self.explorer_intro {
                events.push(explorer_intro_entry(times).update(now)?);
            }
        }
        for (id,state) in &self.exploration.0 {
            if previous.exploration.0.get(id)!=Some(state) {
                events.push(exploration_entry(*id,state)?.update(now)?);
            }
        }
        // Issuing a pending hide changes inventory and the recipe registry,
        // not the journal phase. A full bag must not repeat the phase-two FX.
        for (&id,run) in &self.osteth.lessons.0 {
            let before=previous.osteth.lessons.0.get(&id);
            if before==Some(run) { continue; }
            let entry=lesson_entry(id,run);
            let reason=if run.phase==0 {0x40000000}
                else if run.ended!=0 { COMPLETED }
                else if let Some(old)=before.filter(|old|old.started==run.started) {
                    if old.phase!=run.phase {0x20000000|run.phase} else {0x20000000}
                } else {UNDERWAY};
            events.push(entry.update_with_reason(now,reason)?);
        }
        if self.osteth.brew.started != 0 && self.osteth.brew != previous.osteth.brew {
            let entry = brew_entry(&self.osteth.brew);
            let reason = if entry.phase == 1 && entry.started == previous.osteth.brew.started {
                0x20000000
            } else { entry.update_reason(now) };
            events.push(entry.update_with_reason(now, reason)?);
        }
        if self.osteth.incursion.started != 0 && self.osteth.incursion != previous.osteth.incursion {
            let entry = spymaster_entry(&self.osteth.incursion);
            let reason = if entry.phase == 1 && entry.started == previous.osteth.incursion.started {
                0x20000000
            } else { entry.update_reason(now) };
            events.push(entry.update_with_reason(now, reason)?);
        }
        if self.osteth.mist.started != 0 && self.osteth.mist != previous.osteth.mist {
            events.push(mist_entry(&self.osteth.mist).update(now)?);
        }
        if self.lost_wish.started != 0 && (self.lost_wish.started != previous.lost_wish.started
            || self.lost_wish.count != previous.lost_wish.count || self.lost_wish.phase() != previous.lost_wish.phase()) {
            let entry = lost_wish_entry(&self.lost_wish);
            // Subgoal updates keep phase one. The separate zero-status records
            // in 2017 are never replacements for this active parent quest.
            let reason = if self.lost_wish.phase() == 1 && self.lost_wish.started == previous.lost_wish.started {
                0x20000000
            } else { entry.update_reason(now) };
            events.push(entry.update_with_reason(now, reason)?);
        }
        for (id,state) in &self.hunting.0 {
            if previous.hunting.0.get(id)!=Some(state) {
                events.push(hunting_entry(*id,state)?.update(now)?);
            }
        }
        if self.sundering != previous.sundering {
            events.push(self.tower_update(inventory)?);
        }
        if self.shelter != 0 && self.shelter!=previous.shelter {
            events.push(self.shelter_update(inventory)?);
        }
        if self.training.is_some() && self.training!=previous.training { events.push(self.update()?); }
        if let Some(claimed) = self.supplies.filter(|_|self.supplies!=previous.supplies) {
            let mut args = script::integer(0);
            args.extend(native_graph(0xa0, &supplies_payload(claimed, true)?));
            args.extend(script::integer(if claimed { COMPLETED } else { UNDERWAY }));
            events.push(script::private_call(UPDATE, &args)?);
        }
        for journey in [false, true] {
            if if journey {self.journey==previous.journey} else {self.potion==previous.potion} {continue;}
            if if journey { self.journey != 0 } else { self.potion != 0 } {
                let mut args = script::integer(0);
                args.extend(native_graph(0xa0, &self.lesson_payload(journey, true)?));
                let claimed = if journey { self.journey == 4 } else { self.potion == 3 };
                args.extend(script::integer(if claimed { COMPLETED } else { UNDERWAY }));
                events.push(script::private_call(UPDATE, &args)?);
            }
        }
        Ok(events)
    }
}
fn supplies_payload(claimed: bool, play_fx: bool) -> Result<Vec<u8>, WorldError> {
    let mut bytes = Vec::new();
    word(&mut bytes, SUPPLIES_QUEST);
    bytes.extend(world::literal_name("Field Supplies")?);
    bytes.extend(world::literal_name("Bring a Mucor Mushroom and a full 100-unit Tallow bundle to a training mentor. The mentor keeps these supplies and gives you one health potion, 80 experience and 6 gold.")?);
    word(&mut bytes, ICON);
    word(&mut bytes, if claimed { COMPLETED } else { UNDERWAY });
    word(&mut bytes, u32::from(!claimed));
    bytes.extend(world::literal_name(&Book { supplies: Some(claimed), ..Book::default() }.supplies_guidance())?);
    word(&mut bytes, 1);
    bytes.extend((-1.0f64).to_le_bytes()); bytes.extend((-1.0f64).to_le_bytes());
    word(&mut bytes, 0); bytes.extend(0f64.to_le_bytes()); bytes.extend(0f64.to_le_bytes());
    word(&mut bytes, u32::from(play_fx));
    Ok(bytes)
}
/// Canonical once-only supply exchange. Only owned bag items with the exact
/// supported profiles qualify; bought or otherwise acquired supplies are accepted.
pub fn supplies_items(bag: &crate::inventory::Inventory, first: u64) -> io::Result<Vec<crate::inventory::Command>> {
    use crate::inventory::{Command as ItemCommand, Location};
    let mushroom = bag.items().find(|item| matches!(item.location, Location::Bag(_)) && item.quantity == 1 && item.definition == crate::crafting::MUCOR && item.visual == crate::merchants::MUCOR_VISUAL)
        .ok_or_else(|| io::Error::other("Bring one Mucor Mushroom in your bag."))?;
    let tallow = bag.items().find(|item| matches!(item.location, Location::Bag(_)) && item.quantity == crate::crafting::TALLOW_QUANTITY && item.definition == crate::crafting::TALLOW)
        .ok_or_else(|| io::Error::other("Bring a full 100-unit Tallow bundle in your bag."))?;
    let mut commands = vec![ItemCommand::ConsumeDense { item: mushroom.id }, ItemCommand::ConsumeStackDense { item: tallow.id, quantity: crate::crafting::TALLOW_QUANTITY }];
    let mut candidate = bag.clone();
    for command in &commands { candidate = candidate.apply(command).map_err(io::Error::other)?; }
    let slot = candidate.free_slot().ok_or_else(|| io::Error::other("Make room for the reward potion."))?;
    commands.push(ItemCommand::Grant(crate::item_services::potion(first, slot)));
    Ok(commands)
}
/// Used both before writing and on journal replay. An arbitrary inventory
/// transaction cannot claim the objective or inject a different payout.
pub fn validate_supplies_exchange(book: &Book, bag: &crate::inventory::Inventory, items: &[crate::inventory::Command], changes: &[crate::progression::Command], first: u64) -> io::Result<Book> {
    let next = book.apply(&Command::ClaimSupplies).map_err(io::Error::other)?;
    if crate::player_transaction::encode_items(items) != crate::player_transaction::encode_items(&supplies_items(bag, first)?)
        || crate::player_transaction::encode_changes(changes) != crate::player_transaction::encode_changes(&rewards(&Command::ClaimSupplies)) {
        return Err(io::Error::other("Invalid Field Supplies exchange."));
    }
    Ok(next)
}

impl Book {
    pub(crate) fn introduce(&mut self, region: Region, started: u64) -> io::Result<()> {
        if started == 0 {
            return Err(io::Error::other("Missing Explorer arrival time"));
        }
        if self.explorer_intro.is_none() && !self.exploration.0.contains_key(&region.search()) {
            self.explorer_intro = Some(Introduction { region, started, completed: 0 });
        }
        Ok(())
    }

    pub(crate) fn set_exploration(&mut self, next: crate::exploration_quests::Book) {
        if let Some(intro) = &mut self.explorer_intro {
            let id = intro.region.search();
            if let Some(search) = next.0.get(&id) {
                if intro.completed == 0 && !self.exploration.0.contains_key(&id)
                    && search.started >= intro.started && search.started - intro.started < EXPLORER_LIMIT {
                    intro.completed = search.started;
                }
            }
        }
        self.exploration = next;
    }
    fn tower_status(&self) -> u32 {
        match self.sundering {
            crate::sundering::Step::Complete => COMPLETED,
            crate::sundering::Step::Skipped => FAILED,
            _ => UNDERWAY,
        }
    }
    fn tower_payload(&self, play_fx: bool, bag: Option<&crate::inventory::Inventory>) -> Result<Vec<u8>, WorldError> {
        let status = self.tower_status();
        Self::starter_payload(
            crate::sundering::JOURNAL, "Return From The Sundered Lands",
            "Follow the Servitors through the tower and recover the memories of the Empyreans.",
            status, self.sundering.objective(bag),
            self.sundering.guidance(bag), play_fx,
        )
    }
    fn tower_update(&self, bag: Option<&crate::inventory::Inventory>) -> Result<Vec<u8>, WorldError> {
        let status = self.tower_status();
        let mut args = script::integer(0);
        args.extend(native_graph(0xa0, &self.tower_payload(status != FAILED, bag)?));
        args.extend(script::integer(status));
        script::private_call(UPDATE, &args)
    }
    // The journal distinguishes carrying the tool/glyph from hunting for it.
    // Derive these two steps from durable inventory so older saves also resume correctly.
    fn shelter_objective(&self,bag:Option<&crate::inventory::Inventory>)->(u32,&'static str) {
        use crate::shelter::{owned,guidance,TOOL,GLYPH};
        match self.shelter {
            3 if bag.and_then(|b|owned(b,TOOL)).is_some() => (4,"Give the Imbued Digging Tool to the Shelter Scout. Leave room for three potions."),
            4 if bag.and_then(|b|owned(b,GLYPH)).is_some() => (6,"Select the Menhir Portal and use the Menhir Glyph from your backpack."),
            1..=3 => (u32::from(self.shelter),guidance(self.shelter)),
            4 => (5,guidance(4)), 5 => (7,guidance(5)), 6 => (8,guidance(6)),
            _ => (0,guidance(self.shelter)),
        }
    }
    pub fn shelter_inventory_update(&self,before:&crate::inventory::Inventory,after:&crate::inventory::Inventory)
        -> Result<Option<Vec<u8>>,WorldError> {
        if self.sundering.guidance(Some(before)) != self.sundering.guidance(Some(after)) {
            return self.tower_update(Some(after)).map(Some);
        }
        if self.shelter_objective(Some(before))==self.shelter_objective(Some(after)) {return Ok(None);}
        self.shelter_update(Some(after)).map(Some)
    }
    fn shelter_update(&self,bag:Option<&crate::inventory::Inventory>)->Result<Vec<u8>,WorldError> {
        let mut args=script::integer(0);
        args.extend(native_graph(0xa0,&self.shelter_payload(true,bag)?));
        args.extend(script::integer(UNDERWAY));
        script::private_call(UPDATE,&args)
    }
    fn shelter_payload(&self, play_fx: bool,bag:Option<&crate::inventory::Inventory>) -> Result<Vec<u8>, WorldError> {
        let (phase,objective)=self.shelter_objective(bag);
        Self::starter_payload(
            crate::shelter::JOURNAL, "Rescue the Shelter Hold", crate::shelter::guidance(self.shelter),
            if self.shelter == 7 { COMPLETED } else { UNDERWAY }, phase, objective, play_fx,
        )
    }
    // These untimed starters have no recorded start or completion timestamps.
    fn starter_payload(id: u32, title: &str, description: &str, status: u32, phase: u32,
                       objective: &str, play_fx: bool) -> Result<Vec<u8>, WorldError> {
        let mut bytes = Vec::new();
        word(&mut bytes, id);
        bytes.extend(world::literal_name(title)?);
        bytes.extend(world::literal_name(description)?);
        word(&mut bytes, ICON);
        word(&mut bytes, status);
        word(&mut bytes, phase);
        bytes.extend(world::literal_name(objective)?);
        word(&mut bytes,1); bytes.extend((-1.0f64).to_le_bytes()); bytes.extend((-1.0f64).to_le_bytes());
        word(&mut bytes,0); bytes.extend(0f64.to_le_bytes()); bytes.extend(0f64.to_le_bytes());
        word(&mut bytes,u32::from(play_fx)); Ok(bytes)
    }
    pub fn potion_phase(&self) -> u8 { self.potion }
    pub fn journey_phase(&self) -> u8 { self.journey }
    pub fn potion_guidance(&self) -> String {
        match self.potion {
            2 => "Potion Practice: you crafted a potion. Return to a training mentor for 80 experience and 8 gold. You keep your potion.".into(),
            3 => "Potion Practice complete. You received 80 experience and 8 gold. Speak to a mentor again to begin A Safe Journey.".into(),
            _ => "Potion Practice: buy a Mucor Mushroom and a 100-unit Tallow bundle, then use the crafting panel to create a health or vigor potion. Bought potions do not count. Return to a mentor after crafting for 80 experience and 8 gold.".into(),
        }
    }
    pub fn journey_guidance(&self) -> String {
        match self.journey {
            2 => "A Safe Journey: your lifestone is bound. Leave combat and use a training portal, then speak to a training mentor at your destination.".into(),
            3 => "A Safe Journey: you bound a lifestone and used a training portal. Speak to a training mentor for 80 experience and 10 gold.".into(),
            4 => "Training complete! You finished combat, supplies, potion crafting and safe travel. You received the final 80 experience and 10 gold. The outdoor hub connects all three racial starts; its mentors and quartermasters remain available.".into(),
            _ => "A Safe Journey: use a lifestone to bind it, then use a training portal. Leave combat before both actions. Speak to a mentor at your destination for 80 experience and 10 gold. Rebind now even if you bound a lifestone before accepting this lesson.".into(),
        }
    }
    fn lesson_payload(&self, journey: bool, play_fx: bool) -> Result<Vec<u8>, WorldError> {
        let (id, name, text, claimed) = if journey {
            (JOURNEY_QUEST, "A Safe Journey", self.journey_guidance(), self.journey == 4)
        } else { (POTION_QUEST, "Potion Practice", self.potion_guidance(), self.potion == 3) };
        let mut bytes = Vec::new(); word(&mut bytes, id);
        bytes.extend(world::literal_name(name)?); bytes.extend(world::literal_name(&text)?);
        word(&mut bytes, ICON); word(&mut bytes, if claimed { COMPLETED } else { UNDERWAY });
        word(&mut bytes, u32::from(!claimed)); bytes.extend(world::literal_name(&text)?); word(&mut bytes, 1);
        bytes.extend((-1.0f64).to_le_bytes()); bytes.extend((-1.0f64).to_le_bytes()); word(&mut bytes, 0);
        bytes.extend(0f64.to_le_bytes()); bytes.extend(0f64.to_le_bytes()); word(&mut bytes, u32::from(play_fx));
        Ok(bytes)
    }
}
pub fn is_training_portal(id: u64) -> bool {
    matches!(id, 0x8140000000030002 | 0x8140000000030004 | 0x8140000000030005 | 0x8140000000030022 | 0x8140000000030025 | 0x8140000000030030 | 0x8140000000030031)
}
/// The a3 revision credits only a genuine canonical crafting exchange. Shop
/// purchases, potion grants and reward exchanges cannot advance this lesson.
pub fn validate_practice_craft(book: &Book, bag: &crate::inventory::Inventory, items: &[crate::inventory::Command], changes: &[crate::progression::Command], first: u64) -> io::Result<Book> {
    use crate::inventory::Command as ItemCommand;
    let bad = || io::Error::other("Invalid Potion Practice craft transaction.");
    let [ItemCommand::ConsumeDense { item: mushroom }, ItemCommand::ConsumeStackDense { item: tallow, .. }, .., ItemCommand::Grant(output)] = items else {
        return Err(bad());
    };
    if !changes.is_empty() { return Err(bad()); }
    let recipe = match output.definition {
        crate::crafting::HEALTH_OUTPUT => crate::crafting::HEALTH_RECIPE,
        crate::crafting::VIGOR_OUTPUT => crate::crafting::VIGOR_RECIPE,
        _ => return Err(bad()),
    };
    let request = crate::crafting::ExecuteRequest {
        primary: *mushroom,
        ingredients: std::collections::BTreeMap::from([(1, *mushroom), (2, *tallow)]),
        spinner: 0,
        recipe,
    };
    let expected = request.potion_plan(bag, first)?;
    if !expected.iter().map(ItemCommand::encode).eq(items.iter().map(ItemCommand::encode)) {
        return Err(bad());
    }
    book.apply(&Command::CraftedPotion).map_err(io::Error::other)
}

// gmQuestInfo sends the persisted timestamps and two *remaining durations*.
// Both the login snapshot and a single-phase update use the same clock reading.
fn mission_entry(log:&crate::warder_missions::Log,id:u32,now:u64)->JournalEntry<'static>{
    let s=&log.entries[&id];
    let q=crate::warder_missions::info(id);
    let guidance=if s.done==0 && log.phase(id,now)==0 {"Time expired. Return to the quest giver.".into()} else {log.instructions(id,now)};
    JournalEntry{id,title:q.title,description:q.steps[0],guidance:guidance.into(),level:q.level,
        phase:s.phase,started:s.started,completed:s.done,limit:q.limit,repeat:if crate::warder_missions::is_reward(id){0}else{crate::warder_missions::REPEAT}}
}
struct JournalEntry<'a> {
    id: u32,
    title: &'a str,
    description: &'a str,
    guidance: std::borrow::Cow<'a, str>,
    level: u32,
    phase: u32,
    started: u64,
    completed: u64,
    limit: u64,
    repeat: u64,
}

impl JournalEntry<'_> {
    fn expires(&self) -> bool {
        self.completed == 0 && self.limit > 0
    }

    fn status(&self, now: u64) -> u32 {
        if self.phase == 0 && (self.id == crate::osteth::MIST || crate::lessons::JOBS.iter().any(|j| j.id==self.id)) {
            FAILED
        } else if self.completed > 0 {
            COMPLETED
        } else if self.expires() && now >= self.started.saturating_add(self.limit) {
            FAILED
        } else {
            UNDERWAY
        }
    }

    fn payload(&self, now: u64, fx: bool) -> Result<Vec<u8>, WorldError> {
        let mut bytes = Vec::new();
        word(&mut bytes, self.id);
        bytes.extend(world::literal_name(self.title)?);
        bytes.extend(world::literal_name(self.description)?);
        word(&mut bytes, ICON);
        word(&mut bytes, self.status(now));
        word(&mut bytes, if self.completed > 0 { 0 } else { self.phase });
        if let Some(points) = crate::quest_points::amount(self.id).filter(|_| self.status(now) == COMPLETED) {
            bytes.extend(world::literal_name(&format!("{}\nQuest points earned: {points}.", self.guidance))?);
        } else {
            bytes.extend(world::literal_name(&self.guidance)?);
        }
        word(&mut bytes, self.level);
        bytes.extend((self.started as f64).to_le_bytes());
        bytes.extend((if self.completed > 0 { self.completed as f64 } else { -1.0 }).to_le_bytes());
        word(&mut bytes, u32::from(self.expires()));
        let remaining = if self.expires() { self.started.saturating_add(self.limit).saturating_sub(now) } else { 0 };
        let retry = if self.completed > 0 && self.repeat > 0 { self.completed.saturating_add(self.repeat).saturating_sub(now) } else { 0 };
        let untimed = !self.expires() && crate::lessons::JOBS.iter().any(|j| j.id==self.id) || !self.expires() && matches!(self.id, crate::osteth::INCURSION | crate::osteth::BROTH | crate::osteth::MIST | crate::lost_wish::QUEST | 0x40000009 | 0x4000000a | 0x4000008f | 0x4000009d | 0x400000e6 | 0x400000eb | 0x800000b2..=0x800000b5 | crate::warder_missions::GLYPH_REWARD..=crate::warder_missions::SIGIL_REWARD | crate::slavetaker::SEEK | crate::slavetaker::HEAD_QUEST | crate::warder_missions::CRAG | crate::warder_missions::FORT | crate::warder_missions::RAID | crate::warder_missions::SEEK | crate::warder_missions::BOOK | crate::warder_missions::VAULT | crate::warder_notebook::QUEST | crate::warder_notebook::REFERRAL | crate::pumping_iron::QUEST | crate::arwic_mines::QUEST | crate::windmill::FIND_MILLER |
            crate::windmill::QUEST | crate::windmill::FIND_WARDER | crate::esper_camp::QUEST |
            crate::warder_referrals::CRAGSTONE | crate::warder_referrals::CORPORAL | crate::warder_referrals::SCOUT);
        bytes.extend((if untimed { -1.0 } else { remaining as f64 }).to_le_bytes());
        bytes.extend((retry as f64).to_le_bytes());
        word(&mut bytes, u32::from(fx));
        Ok(bytes)
    }

    // The 0x82130024 reason is distinct from gmQuestInfo._questStatus.
    // Ruby through Emerald send 20000002..04 while the status stays underway.
    fn update_reason(&self, now: u64) -> u32 {
        match (self.id, self.status(now), self.phase) {
            (0x40000016..=0x40000018 | crate::arwic_mines::QUEST | crate::windmill::QUEST | crate::esper_camp::QUEST, UNDERWAY, 2..=4) => 0x20000000 | self.phase,
            (0x40000009 | 0x4000000a | 0x4000008f | 0x4000009d, UNDERWAY, 2..=10) => 0x20000000 | self.phase,
            (crate::osteth::MIST, FAILED, _) => 0x40000000,
            (crate::osteth::BROTH | crate::osteth::MIST | crate::lost_wish::QUEST | crate::warder_notebook::QUEST, UNDERWAY, 2..=3) => 0x20000000 | self.phase,
            (crate::slavetaker::SEEK | crate::slavetaker::HEAD_QUEST | crate::warder_missions::CRAG | crate::warder_missions::FORT | crate::warder_missions::RAID | crate::warder_missions::BOOK, UNDERWAY, 2..=5) => 0x20000000 | self.phase,
            (0x800000b2..=0x800000b5 | crate::pumping_iron::QUEST, UNDERWAY, 2..=6) => 0x20000000 | self.phase,
            (_, status, _) => status,
        }
    }

    fn update(&self, now: u64) -> Result<Vec<u8>, WorldError> {
        self.update_with_reason(now, self.update_reason(now))
    }
    fn update_with_reason(&self, now: u64, reason: u32) -> Result<Vec<u8>, WorldError> {
        let mut args = script::integer(0);
        args.extend(native_graph(0xa0, &self.payload(now, true)?));
        args.extend(script::integer(reason));
        script::private_call(UPDATE, &args)
    }
}

fn windmill_entry<'a>(e: &'a (u32,&str,String,u32,u64,u64,u64)) -> JournalEntry<'a> {
    let (id, title, text, phase, started, completed, limit) = e;
    let repeat = match *id {
        crate::windmill::FIND_WARDER => 0,
        crate::esper_camp::QUEST => crate::esper_camp::REPEAT,
        crate::warder_notebook::QUEST | crate::warder_notebook::REFERRAL => crate::warder_notebook::REPEAT,
        _ => crate::windmill::REPEAT,
    };
    JournalEntry {
        id: *id, title, description: text, guidance: text.as_str().into(),
        level: match *id {
            crate::windmill::FIND_MILLER | crate::windmill::FIND_WARDER => (-999i32) as u32,
            crate::windmill::QUEST => u32::from(crate::windmill::CHALLENGE),
            crate::esper_camp::QUEST => u32::from(crate::esper_camp::CHALLENGE),
            crate::warder_notebook::QUEST => 12,
            crate::warder_notebook::REFERRAL => 15,
            _ => 1,
        },
        phase: *phase, started: *started, completed: *completed, limit: *limit, repeat,
    }
}

fn pump_entry(s: &crate::pumping_iron::State) -> JournalEntry<'static> {
    JournalEntry {
        id: crate::pumping_iron::QUEST, title: "Pumping Iron", description: "Restore the well at the Olvidan farm.",
        guidance: s.guidance().into(), level: 45, phase: s.phase, started: s.started,
        completed: s.completed, limit: 0, repeat: crate::pumping_iron::REPEAT,
    }
}

fn warder_entry(id: u32, s: &crate::warder_referrals::State, now: u64) -> Result<JournalEntry<'static>, WorldError> {
    let q = crate::warder_referrals::profiles().iter().find(|q| q.id == id).ok_or(WorldError::InvalidValue)?;
    Ok(JournalEntry {
        id, title: &q.title, description: &q.direction, guidance: s.guidance(q, now).into(),
        level: if matches!(id, crate::warder_referrals::CRAGSTONE | crate::warder_referrals::CORPORAL | crate::warder_referrals::SCOUT) {
            (-999i32) as u32
        } else { q.level.into() },
        phase: 1, started: s.started, completed: s.completed, limit: s.limit(q), repeat: q.repeat,
    })
}

// human.porting.from.shardroom.to.lost.wish.elog, message 105.
const EXPLORER_LIMIT: u64 = 10_800;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Region { Arwic, Esper, LostWish }

impl Region {
    // The introduction IDs and the searches have different region orders.
    fn search(self) -> u32 {
        match self {
            Self::Arwic => 0x40000016,
            Self::Esper => 0x40000018,
            Self::LostWish => 0x40000017,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Introduction {
    pub region: Region,
    pub started: u64,
    pub completed: u64,
}

fn explorer_intro_entry(Introduction { region, started, completed }: Introduction) -> JournalEntry<'static> {
    // Coordinates use FAC2MapData::Coordinates on the prepared AC2E NPCs.
    // The patched 2017 starter towns moved relative to these earlier placements.
    let (id, title, description, location) = match region {
        Region::Arwic => (0x40000085, "Find the Arwic Explorer",
            "Seek out the Explorer in Arwic to learn about the Ringway.", "Arwic Explorer at 45.7 N, 7.8 W"),
        Region::Esper => (0x40000086, "Find the Esper Explorer",
            "The Esper Explorer can teach you how to travel the Ringway.", crate::data_profile::table(
                "Esper Explorer at 45.5 N, 14.6 W", "Esper Explorer at 37.9 N, 19.8 W")),
        Region::LostWish => (0x40000087, "Find the Lost Wish Explorer",
            "The Lost Wish Explorer will teach you more about the Ringway portals of your new land.", "Lost Wish Explorer at 44.0 N, 11.3 E"),
    };
    JournalEntry {
        id, title, description,
        guidance: if completed != 0 { "You found the Explorer.".into() }
            else { format!("Speak to the {location}.").into() },
        level: (-999i32) as u32, phase: 1, started, completed, limit: EXPLORER_LIMIT, repeat: 0,
    }
}

fn arwic_entry(s: &crate::arwic_mines::State) -> JournalEntry<'static> {
    let q = crate::arwic_mines::content();
    JournalEntry {
        id: crate::arwic_mines::QUEST, title: &q.title, description: &q.summary, guidance: s.guidance().into(),
        level: 5, phase: s.phase, started: s.started, completed: s.completed, limit: 0, repeat: crate::arwic_mines::REPEAT,
    }
}

fn exploration_entry(id: u32, s: &crate::exploration_quests::State) -> Result<JournalEntry<'static>, WorldError> {
    let q = crate::exploration_quests::profile(id).ok_or(WorldError::InvalidValue)?;
    Ok(JournalEntry {
        id, title: &q.title, description: if q.objectives.is_empty() {
            "The Explorer has a friend in Arwic who needs help with the Drudges."
        } else { &q.text }, guidance: crate::exploration_quests::Book::guidance(q, s).into(),
        // The captured challenge level is independent of admission at level one.
        level: if q.objectives.is_empty() { (-999i32) as u32 } else { 4 },
        phase: s.phase as u32, started: s.started, completed: s.completed,
        limit: q.limit_seconds, repeat: q.repeat_seconds,
    })
}

// 1484095101 #131547 advances immediately before XP and completion.
// Emit the intermediate update without persisting a second reward opportunity.
pub(crate) fn recluse_advance(run:&crate::lessons::Run)->Result<Vec<u8>,WorldError>{
    let mut visiting=run.clone();
    visiting.ended=0;
    lesson_entry(crate::lessons::STEALTH,&visiting).update_with_reason(run.ended,0x20000002)
}

fn lesson_entry(id:u32,r:&crate::lessons::Run)->JournalEntry<'static>{
    let j=crate::lessons::job(id);
    JournalEntry{id,title:j.title,description:if crate::lessons::islands::target(j.npc) {j.title} else if j.npc==crate::lessons::KANTEN{"Help Kanten in Cavendo."}else{"Study Drudge crafting in Shoushi."},
        guidance:j.guidance(r).into(),level:j.level(),phase:if r.ended!=0 && r.phase!=0{1}else{r.phase},
        started:r.started,completed:r.ended,limit:j.limit,repeat:j.retry()}
}

fn spymaster_entry(s:&crate::osteth::Incursion) -> JournalEntry<'static> {
    JournalEntry {
        id: crate::osteth::INCURSION, title: "Incursion",
        description: "Defeat five Cobalt Drudge Prowlers and five Cobalt Drudge Slinkers.",
        guidance: s.guidance().into(), level: 13, phase: u32::from(s.completed==0),
        started:s.started, completed:s.completed,
        limit:crate::osteth::RAID_TIME, repeat:crate::osteth::REPEAT,
    }
}
fn brew_entry(s: &crate::osteth::Brew) -> JournalEntry<'static> {
    JournalEntry {
        id: crate::osteth::BROTH, title: "Broth of Tanacha",
        description: "Gather five ingredients for the Cauldron of Tanacha.",
        guidance: s.guidance().into(), level: 10, phase: s.phase(),
        started: s.started, completed: s.completed,
        limit: crate::osteth::BREW_TIME, repeat: crate::osteth::REPEAT,
    }
}
fn mist_entry(s: &crate::osteth::Mist) -> JournalEntry<'static> {
    JournalEntry {
        id: crate::osteth::MIST, title: "Mist Opal",
        description: "Restore the cracked opal and return it to the Mist Shrine.",
        guidance: s.guidance().into(), level: 12, phase: s.phase,
        started: s.started, completed: s.ended,
        limit: crate::osteth::MIST_TIME, repeat: crate::osteth::REPEAT,
    }
}

fn lost_wish_entry(state: &crate::lost_wish::State) -> JournalEntry<'static> {
    JournalEntry {
        id: crate::lost_wish::QUEST, title: "Lost Wish Curse of the Undead",
        description: "Defeat the undead near the Southeast Lost Wish Outpost and recover the Ley Ataur saddle recipes.",
        guidance: state.guidance().into(), level: 8, phase: state.phase(),
        started: state.started, completed: state.completed,
        limit: if state.phase() == 1 { crate::lost_wish::LIMIT } else { 0 },
        repeat: crate::lost_wish::REPEAT,
    }
}

fn hunting_entry(id: u32, s: &crate::hunting_quests::State) -> Result<JournalEntry<'static>, WorldError> {
    let q = crate::hunting_quests::profile(id).ok_or(WorldError::InvalidValue)?;
    let q = s.policy(q);
    let guidance = match crate::hunting_quests::arwic_index(id) {
        Some(_) if s.completed == 0 && s.count == q.goal => format!("Report to {}.", q.npc_name),
        Some(n) if s.completed == 0 => {
            let remaining = q.goal - s.count;
            let noun = ["Sandy Armoredillo", "Tanglefoot Vermin", "Green Phyntos Wasp", "Carrion Shreth"][n];
            let plural = if remaining > 1 && matches!(n, 0 | 2) { "s" } else { "" };
            format!("{remaining} {noun}{plural}")
        }
        _ => crate::hunting_quests::Book::guidance(q, s),
    };
    Ok(JournalEntry {
        id: crate::hunting_quests::journal_id(id), title: &q.title, description: &q.text, guidance: guidance.into(),
        level: q.intended_level.unwrap_or(q.level).into(), phase: u32::from(s.count) + 1, started: s.started, completed: s.completed,
        limit: q.limit_seconds, repeat: q.repeat_seconds,
    })
}

fn recovered_entry(id: u32, s: &crate::recovered_quests::State) -> Result<JournalEntry<'static>, WorldError> {
    let q = crate::recovered_quests::state_profile(id, s).ok_or(WorldError::InvalidValue)?;
    Ok(JournalEntry {
        id, title: &q.title, description: &q.text, guidance: crate::recovered_quests::Book::guidance(q, s).into(),
        // The Beetle Slayer use gate is level two. All three captured
        // completions and both recorded elixir starts display challenge three.
        level: if id == 0x40000009 { 3 } else { q.intended_level.unwrap_or(q.level).into() },
        phase: if matches!(id, 0x40000009 | 0x4000000a | 0x4000008f | 0x4000009d | crate::slavetaker::HEAD_QUEST | crate::slavetaker::SEEK) {u32::from((s.count + 1).min(q.goal))} else {1},
        started: s.started, completed: s.completed,
        limit: q.limit_seconds, repeat: q.repeat_seconds,
    })
}

#[cfg(test)]
mod journal_timer_tests {
    use super::*;
    use ac2_net::protocol::{GmQuestInfo, NativeObject, PackedEntry, PackValue, unpack_values};

    #[test]
    fn quest_item_taking_requires_the_exact_live_objective() {
        let q = crate::exploration_quests::catalog().quests.iter().find(|q| q.title == "Lost Wish Obelisk Search").unwrap();
        let mut book = Book::default();
        assert!(book.permits_quest_item(None, 100).unwrap());
        assert!(!book.permits_quest_item(Some((q.id, UNDERWAY)), 100).unwrap());
        book.exploration.0.insert(q.id, crate::exploration_quests::State { started: 100, completed: 0, phase: 1 });
        assert!(book.permits_quest_item(Some((q.id, UNDERWAY)), 100).unwrap());
        assert!(!book.permits_quest_item(Some((q.id, UNDERWAY)), 100 + q.limit_seconds).unwrap());
        assert!(!book.permits_quest_item(Some((0x80000115, UNDERWAY)), 100).unwrap());
        book.exploration.0.get_mut(&q.id).unwrap().completed = 110;
        assert!(!book.permits_quest_item(Some((q.id, UNDERWAY)), 111).unwrap());
    }

    #[test]
    fn regional_shards_issue_one_matching_explorer_handoff() {
        for (shard, intro_id, search_id) in [
            (0x814000000003100b, 0x40000085, 0x40000016),
            (0x814000000003200b, 0x40000087, 0x40000017),
            (0x814000000003300b, 0x40000086, 0x40000018),
        ] {
            let before = Book { shelter: 6, advance_xp_paid: true, ..Book::default() };
            let stats = crate::progression::Progression::default();
            let (mut arrived, after) = crate::shelter::arrive(&before, &stats, shard, 100).unwrap();
            assert_eq!(after, stats);
            let pending = arrived.explorer_intro.unwrap();
            let intro = decoded_update(&explorer_intro_entry(pending), 100);
            assert_eq!((intro.id, intro.phase, intro.seconds_remaining), (intro_id, 1, 10800.));
            assert_eq!(intro.challenge_level, -999);
            assert_eq!(pending.region.search(), search_id);
            let mut expired = arrived.clone();
            let quest = crate::exploration_quests::profile(search_id).unwrap();
            let other = crate::exploration_quests::catalog().quests.iter().find(|q| q.id != search_id).unwrap();
            arrived.set_exploration(arrived.exploration.converse(other.npc, 1, 105).unwrap().book);
            assert_eq!(arrived.explorer_intro, Some(pending));
            arrived.set_exploration(arrived.exploration.converse(quest.npc, 1, 106).unwrap().book);
            assert_eq!(arrived.explorer_intro.unwrap().completed, 106);
            let (again, _) = crate::shelter::arrive(&arrived, &stats, shard, 200).unwrap();
            assert_eq!(again, arrived);
            expired.set_exploration(expired.exploration.converse(quest.npc, 1, 10900).unwrap().book);
            assert_eq!(explorer_intro_entry(expired.explorer_intro.unwrap()).status(10900), FAILED);
            for phase in 1..=4 {
                let entry = exploration_entry(search_id, &crate::exploration_quests::State {
                    phase, started: 106, completed: 0,
                }).unwrap();
                let info = decoded_update(&entry, 108);
                assert_eq!((info.status, info.challenge_level), (UNDERWAY, 4));
                assert_eq!(entry.update_reason(108), [0, UNDERWAY, 0x20000002, 0x20000003, 0x20000004][phase]);
            }
        }
    }

    #[test]
    fn arwic_handoff_expires_once_and_cannot_be_restarted_by_an_obelisk_repeat() {
        let mut initial = Book::default();
        initial.sundering = crate::sundering::Step::Exodus;
        let state = crate::progression::Progression::default();
        let (mut active, _) = crate::sundering::arrive(&initial, &state, 100).unwrap();
        let (old, _) = crate::sundering::exit(&initial, &state, false).unwrap();
        assert_eq!(old.explorer_intro, None);
        let mut late = active.clone();
        let search = |start| {
            let mut next = crate::exploration_quests::Book::default();
            next.0.insert(0x40000016, crate::exploration_quests::State { started: start, phase: 1, completed: 0 });
            next
        };
        active.set_exploration(search(105));
        active.set_exploration(search(20100));
        assert_eq!(active.explorer_intro, Some(Introduction { region: Region::Arwic, started: 100, completed: 105 }));
        let (again, _) = crate::sundering::arrive(&active, &state, 20101).unwrap();
        assert_eq!(again.explorer_intro, active.explorer_intro);
        late.set_exploration(search(10900));
        let expired = explorer_intro_entry(late.explorer_intro.unwrap());
        assert_eq!(expired.status(10899), UNDERWAY);
        assert_eq!(expired.status(10900), FAILED);
    }

    fn decoded_update(entry: &JournalEntry, now: u64) -> GmQuestInfo {
        let packet = entry.update(now).unwrap();
        let args = unpack_values(&packet[12..]).unwrap();
        let [PackValue::Int(0), PackValue::Reference(graph), PackValue::Int(reason)] = &args[..] else {
            panic!("invalid quest update arguments");
        };
        let PackedEntry::Heap { object, .. } = &graph.entries[0] else { panic!("missing quest object") };
        let Some(NativeObject::GmQuestInfo(info)) = &object.native else { panic!("wrong quest object") };
        assert_eq!(*reason, entry.update_reason(now));
        info.as_ref().clone()
    }

    #[test]
    fn starter_hunt_wasp_bane_displays_its_intended_level_when_accepted_at_three() {
        let q = crate::recovered_quests::use_profile(0x47000f43).unwrap();
        let book = crate::recovered_quests::Book::default().accept(q.id, 3, 100).unwrap();
        let entry = recovered_entry(q.id, &book.0[&q.id]).unwrap();
        assert_eq!(entry.level, 6);
        let info = decoded_update(&entry, 120);
        assert_eq!(info.seconds_remaining, 10780.);
    }

    #[test]
    fn timed_quest_uses_original_deadline_and_completed_retry() {
        let q = crate::exploration_quests::catalog().quests.iter().find(|q| q.title == "Lost Wish Obelisk Search").unwrap();
        let mut state = crate::exploration_quests::State { started: 100, completed: 0, phase: 1 };
        let info = decoded_update(&exploration_entry(q.id, &state).unwrap(), 100);
        assert!(info.expires);
        assert_eq!((info.status, info.seconds_remaining, info.seconds_until_retry), (UNDERWAY, 86400., 0.));
        state.phase = 2;
        for (clock, status, remaining) in [(86499, UNDERWAY, 1.), (86500, FAILED, 0.), (90000, FAILED, 0.)] {
            let info = decoded_update(&exploration_entry(q.id, &state).unwrap(), clock);
            assert_eq!((info.bestowal, info.status, info.seconds_remaining), (100., status, remaining));
        }
        state.completed = 110;
        let info = decoded_update(&exploration_entry(q.id, &state).unwrap(), 115);
        assert!(!info.expires);
        assert_eq!((info.status, info.done, info.seconds_remaining, info.seconds_until_retry), (COMPLETED, 110., 0., 71995.));
    }

    #[test]
    fn slimelord_journal_preserves_the_limit_in_force_at_bestowal() {
        use crate::recovered_quests::{Book as Hunts, HuntRules};
        let id = 0x40000106;
        let guardian = 0x47001688;
        let hunts = Hunts::default();
        let (previous, _) = hunts.kill_version(guardian, 36, 10, HuntRules::PublishedRewards);
        let (current, _) = hunts.kill(guardian, 38, 10);
        for (book, level, duration) in [(previous, 36, 3600_u64), (current, 38, 7200_u64)] {
            let entry = recovered_entry(id, &book.0[&id]).unwrap();
            assert_eq!(entry.level, level);
            let info = decoded_update(&entry, 20);
            assert_eq!((info.status, info.seconds_remaining), (UNDERWAY, (duration - 10) as f64));
            let deadline = decoded_update(&entry, 10 + duration);
            assert_eq!((deadline.status, deadline.seconds_remaining), (FAILED, 0.));
        }
    }

    #[test]
    fn every_hunting_and_recovered_profile_uses_its_gameplay_limit() {
        let h = crate::hunting_quests::State { started: 10, ..Default::default() };
        for q in crate::hunting_quests::profiles() {
            let info = decoded_update(&hunting_entry(q.id, &h).unwrap(), 20);
            assert_eq!((info.expires, info.seconds_remaining), (q.limit_seconds > 0, if crate::hunting_quests::arwic_index(q.id).is_some() { -1.0 } else { q.limit_seconds.saturating_sub(10) as f64 }), "{}", q.title);
            assert_eq!(info.status, UNDERWAY);
        }
        let r = crate::recovered_quests::State { started: 10, ..Default::default() };
        for q in crate::recovered_quests::profiles() {
            let info = decoded_update(&recovered_entry(q.id, &r).unwrap(), 20);
            assert_eq!(info.expires, q.limit_seconds > 0);
            assert_eq!(info.seconds_remaining, q.limit_seconds.saturating_sub(10) as f64, "{}", q.title);
        }
    }
}
