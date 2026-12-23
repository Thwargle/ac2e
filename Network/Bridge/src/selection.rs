// SPDX-License-Identifier: AGPL-3.0-only
//! Icefire's patched CPlayer::Select updates general and combat selection independently.
use ac2_net::protocol::*;
use super::ScriptProfile;

#[derive(Default)]
pub(crate) struct Selection {
    last: Option<u64>,
}
impl Selection {
    pub fn reset(&mut self) { self.last=None; }
    pub fn combat_target(&self) -> u64 { self.last.unwrap_or(0) }
    pub fn requests(&mut self, profile: ScriptProfile, id: u64) -> Vec<ClientEvent> {
        // CPlayer::Select returns without notifying the server for the same
        // selection. Do not repeatedly reset native targeting on double-click.
        if self.last==Some(id) { return vec![]; }
        self.last=Some(id);
        let mut events=vec![ScriptRequest::SetTarget(id).to_event()];
        if profile == ScriptProfile::Icefire {
            // CPlayer::Select -> CCombatSystem -> WM_Combat::18 (sender).
            // It sends event 0x82040001, distinct from WM_Player's 0x82120016.
            // Neither event is StartAttacking; selecting an NPC stays peaceful.
            events.push(ClientEvent::Interp { function:0x82040001,
                arguments:pack_values(&[PackValue::LongInt(id)]),encrypted:false });
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_and_clear_update_both_native_targets_without_attacking() {
        let mut state=Selection::default();
        let profile=ScriptProfile::Icefire;
        for id in [0x8000000000000123,0] {
            let calls=state.requests(profile,id);
            assert_eq!(calls.len(),2);
            for (call,wanted) in calls.iter().zip([0x82120016,0x82040001]) {
                let ClientEvent::Interp {function,arguments,encrypted}=call else {panic!("Script call")};
                assert_eq!(*function,wanted);assert!(!encrypted);
                assert_eq!(unpack_values(arguments).unwrap(),vec![PackValue::LongInt(id)]);
            }
            assert!(state.requests(profile,id).is_empty());
        }
        state.reset();
        assert_eq!(state.combat_target(),0);
        assert_eq!(state.requests(profile,0).len(),2);
    }
    #[test]
    fn legions_selects_once_and_passes_the_selected_id_when_entering_combat() {
        let mut state=Selection::default();
        let profile=ScriptProfile::Legions;
        assert_eq!(state.requests(profile,42),vec![ScriptRequest::SetTarget(42).to_event()]);
        assert!(state.requests(profile,42).is_empty());
        assert_eq!(state.combat_target(),42);
        assert_eq!(state.requests(profile,0),vec![ScriptRequest::SetTarget(0).to_event()]);
        assert_eq!(state.combat_target(),0);
        state.reset();
        assert_eq!(state.requests(profile,42).len(),1);
    }
}
