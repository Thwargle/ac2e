//! Bounded native PackBuffer dialect and explicit gameplay message routing.
//! Function IDs are allowlisted; no client-supplied code is executed.
use crate::world::{self, WorldError};

pub const MAX_ARGUMENT_BYTES: usize = 64 * 1024;
pub const COMBAT_START: u32 = 0x82040008;
pub const COMBAT_STOP: u32 = 0x82040010;
pub const STOP_ATTACKING: u32 = 0x82040025;
pub const COMBAT_STATE: u32 = 0x8204001b;
pub const SAY: u32 = 0x82050006;
pub const TELL: u32 = 0x82050002;
pub const CHAT_STRING: u32 = 0x82050011;
pub const TARGET: u32 = 0x82120016;
/// gmCWInterface::SetSelection (0044faa0 / 00462700), also emitted in combat.
pub const COMBAT_SELECTION: u32 = 0x82040001;
pub const RESURRECT: u32 = 0x8207000e;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Loot(crate::loot::Request),
    Allegiance(crate::allegiance::Query),
    AllegianceAction(crate::allegiance::membership::Action),
    Group(crate::groups::Request),
    MerchantSell(crate::merchants::SellRequest),
    MerchantBuy(crate::merchants::BuyRequest),
    MerchantClose(u64),
    MerchantRefresh(u64),
    MerchantConsignment(u64),
    ExamineClear,
    StoryScenesDone,
    CraftValidate(crate::crafting::ValidateRequest),
    CraftExecute(crate::crafting::ExecuteRequest),
    CraftRaise(u32),
    Resurrect,
    Emote(u32),
    InventoryMove(crate::inventory_request::MoveRequest),
    ChestMove(crate::inventory_request::ChestRequest),
    InventoryDrop(crate::inventory_request::DropRequest),
    InventoryGive(crate::inventory_request::GiveRequest),
    UseObject(crate::equipment::UseRequest),
    Equip(crate::equipment::EquipRequest),
    UnEquip(crate::equipment::UnEquipRequest),
    Examine(u64),
    UseSkill {
        request_id: u32,
        skill: u32,
        target: u64,
    },
    Combat(bool),
    Attack(Option<u64>),
    StopAttack(u64),
    UiSettings(crate::preferences::UiSettings),
    GameplayOptions(crate::preferences::GameplayOptions),
    Hotbar(crate::preferences::HotbarUpdate),
    Skill {
        action: crate::skills::Action,
        skill: u32,
    },
    Target(Option<u64>),
    Say(String),
    EmoteText(String),
    Tell {
        recipient: String,
        text: String,
    },
}

struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl Reader<'_> {
    fn u32(&mut self) -> Result<u32, WorldError> {
        let bytes = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or(WorldError::Truncated)?;
        self.pos += 4;
        Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
    }
    fn expect(&mut self, value: u32) -> Result<(), WorldError> {
        if self.u32()? != value {
            return Err(WorldError::InvalidValue);
        }
        Ok(())
    }
    fn int(&mut self) -> Result<u32, WorldError> {
        self.expect(1)?;
        self.u32()
    }
    fn iid(&mut self) -> Result<u64, WorldError> {
        self.expect(2)?;
        Ok(u64::from(self.u32()?) | (u64::from(self.u32()?) << 32))
    }
    fn text(&mut self) -> Result<String, WorldError> {
        // One reference to a standalone native StringInfo heap object. Reject
        // general graphs, code packages, substitutions and reserved references.
        self.expect(5)?;
        self.expect(1)?;
        if self.u32()? == u32::MAX {
            return Err(WorldError::InvalidValue);
        }
        self.expect(0x44000100)?;
        self.expect(0)?;
        self.expect(0xffff006a)?;
        let (text, size) = world::read_literal_name(&self.bytes[self.pos..])?;
        self.pos += size;
        self.expect(0)?; // HeapObject has no interpreted fields.
        if text.is_empty() || text.chars().count() > 512 || text.chars().any(char::is_control) {
            return Err(WorldError::InvalidValue);
        }
        Ok(text)
    }
}

pub fn decode(function: u32, bytes: &[u8]) -> Result<Request, WorldError> {
    decode_with_story(function, bytes, None)
}

pub fn decode_with_story(function: u32, bytes: &[u8], expansion: Option<&[u8]>) -> Result<Request, WorldError> {
    if let Some(action)=crate::allegiance::membership::decode(function,bytes){return action.map(Request::AllegianceAction);}
    if crate::loot::handles(function){return crate::loot::decode(function,bytes).map(Request::Loot);}
    if bytes.len() > MAX_ARGUMENT_BYTES {
        return Err(WorldError::LimitExceeded);
    }
    let mut r = Reader { bytes, pos: 0 };
    let request = match function {
        0x82130013 => {
            // PlayScenesDone echoes the issued A4 graph with a client-local reference ID.
            let matches = |expected: &[u8]| bytes.len() >= 12 && bytes.len() == expected.len()
                && bytes[..8] == expected[..8] && bytes[12..] == expected[12..];
            if !expansion.is_some_and(matches) && !matches(&crate::ui::menhir_story()) {
                return Err(WorldError::InvalidValue);
            }
            r.pos = bytes.len();
            Request::StoryScenesDone
        }
        crate::inventory_request::DROP if bytes.get(76..80)==Some(&36u32.to_le_bytes()) => {
            let request=crate::inventory_request::GiveRequest::arguments(bytes)?;
            r.pos=bytes.len();Request::InventoryGive(request)
        }
        crate::inventory_request::DROP if matches!(bytes.get(76), Some(20 | 34)) => {
            let request=crate::inventory_request::ChestRequest::arguments(bytes,u32::from(bytes[76]))?;
            r.pos=bytes.len(); Request::ChestMove(request)
        }
        crate::inventory_request::DROP => {
            let request=crate::inventory_request::DropRequest::arguments(bytes)?;
            r.pos=bytes.len();Request::InventoryDrop(request)
        }
        crate::allegiance::QUERY => {
            let query = crate::allegiance::Query::decode(bytes)?;
            r.pos = bytes.len();
            Request::Allegiance(query)
        }
        crate::equipment::EQUIP => {
            let request = crate::equipment::EquipRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::Equip(request)
        }
        function if crate::groups::handles(function) => {
            let request = crate::groups::decode(function, bytes)?;
            r.pos = bytes.len();
            Request::Group(request)
        }
        crate::preferences::GAMEPLAY_UPDATE => {
            let options = crate::preferences::GameplayOptions::decode(bytes)?;
            r.pos = bytes.len();
            Request::GameplayOptions(options)
        }
        crate::merchants::SELL => {
            let request = crate::merchants::SellRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::MerchantSell(request)
        }
        crate::merchants::LEAVE | 0xb83a0066 => {
            let merchant = r.iid()?;
            if [0, u64::MAX].contains(&merchant) {
                return Err(WorldError::InvalidValue);
            }
            if function == 0xb83a0066 {
                Request::MerchantRefresh(merchant)
            } else {
                Request::MerchantClose(merchant)
            }
        }
        crate::merchants::BUY => {
            let request = crate::merchants::BuyRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::MerchantBuy(request)
        }
        0xb83a0046 => {
            let merchant = r.iid()?;
            if [0, u64::MAX].contains(&merchant) {
                return Err(WorldError::InvalidValue);
            }
            Request::MerchantConsignment(merchant)
        }
        0xb83a0043 => {
            // This is a paid consignment listing, not fixed-price buyback.
            // Validate its native shape, then let the server explain the
            // unsupported feature without moving items or charging a fee.
            r.int()?;
            r.int()?;
            let quantity = r.int()?;
            let item = r.iid()?;
            let merchant = r.iid()?;
            if quantity == 0
                || quantity > crate::inventory::MAX_STACK
                || [0, u64::MAX].contains(&item)
                || [0, u64::MAX, item].contains(&merchant)
            {
                return Err(WorldError::InvalidValue);
            }
            Request::MerchantConsignment(merchant)
        }
        crate::crafting::VALIDATE => {
            let request = crate::crafting::ValidateRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::CraftValidate(request)
        }
        crate::crafting::EXECUTE => {
            let request = crate::crafting::ExecuteRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::CraftExecute(request)
        }
        crate::professions::RAISE => Request::CraftRaise(r.int()?),
        crate::emotes::REQUEST => {
            let token = crate::emotes::decode(bytes)?;
            r.pos = bytes.len();
            Request::Emote(token)
        }
        RESURRECT => Request::Resurrect,
        crate::skills::USE => {
            // Native 1aa400d7 increments player field 2a; this is an opaque
            // uint32 action counter, not a constant flag or skill category.
            let request_id = r.int()?;
            let skill = r.int()?;
            if skill == 0 || skill > 65535 {
                return Err(WorldError::InvalidValue);
            }
            let target = r.iid()?;
            Request::UseSkill {
                request_id,
                skill,
                target,
            }
        }
        crate::examination::REQUEST => {
            let target = crate::examination::decode_request(bytes)?;
            r.pos = bytes.len();
            match target {
                crate::examination::Request::Object(target) => Request::Examine(target),
                crate::examination::Request::Clear => Request::ExamineClear,
            }
        }
        crate::equipment::USE => {
            let request = crate::equipment::UseRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::UseObject(request)
        }
        crate::equipment::UNEQUIP => {
            let request = crate::equipment::UnEquipRequest::decode(bytes)?;
            r.pos = bytes.len();
            Request::UnEquip(request)
        }
        crate::inventory_request::MOVE => {
            let request = crate::inventory_request::MoveRequest::arguments(bytes)?;
            r.pos = bytes.len();
            Request::InventoryMove(request)
        }
        crate::skills::CANCEL_UNTRAIN=>Request::Skill{action:crate::skills::Action::CancelUntrain,skill:0},
        crate::skills::TRAIN | crate::skills::UNTRAIN | crate::skills::RAISE => {
            let skill = r.int()?;
            if skill == 0 || skill > 65535 {
                return Err(WorldError::InvalidValue);
            }
            let action = match function {
                crate::skills::TRAIN => crate::skills::Action::Train,
                crate::skills::UNTRAIN => crate::skills::Action::Untrain,
                _ => crate::skills::Action::Raise,
            };
            Request::Skill { action, skill }
        }
        crate::preferences::HOTBAR_UPDATE => {
            let update = crate::preferences::HotbarUpdate::decode(bytes)?;
            r.pos = bytes.len();
            Request::Hotbar(update)
        }
        crate::preferences::WINDOW_UPDATE => {
            let settings = crate::preferences::UiSettings::decode(bytes)?;
            r.pos = bytes.len();
            Request::UiSettings(settings)
        }
        STOP_ATTACKING => {
            let target = r.iid()?;
            if [0, u64::MAX].contains(&target) {
                return Err(WorldError::InvalidValue);
            }
            Request::StopAttack(target)
        }
        COMBAT_START | COMBAT_STOP => {
            if function == COMBAT_START && bytes.len() == 12 {
                let target = r.iid()?;
                Request::Attack((target != 0 && target != u64::MAX).then_some(target))
            } else {
                // Local supported profile: no arguments, or a reserved zero int.
                if !bytes.is_empty() && r.int()? != 0 {
                    return Err(WorldError::InvalidValue);
                }
                Request::Combat(function == COMBAT_START)
            }
        }
        TARGET | COMBAT_SELECTION => {
            let id = r.iid()?;
            Request::Target((id != 0 && id != u64::MAX).then_some(id))
        }
        SAY => {
            r.expect(1)?;
            r.expect(0)?;
            Request::Say(r.text()?)
        }
        ac2_net::protocol::script_function::EMOTE_TEXT => {
            use ac2_net::protocol::ScriptRequest;
            let Some(Ok(ScriptRequest::EmoteText(text))) = ScriptRequest::decode(function, bytes) else {
                return Err(WorldError::InvalidValue);
            };
            if text.trim().is_empty() || text.chars().count() > 512 || text.chars().any(char::is_control) {
                return Err(WorldError::InvalidValue);
            }
            r.pos = bytes.len();
            Request::EmoteText(text)
        }
        TELL => {
            r.expect(1)?;
            r.expect(0)?;
            let text = r.text()?;
            let recipient = r.text()?;
            if recipient.len() > 32 {
                return Err(WorldError::InvalidValue);
            }
            Request::Tell { recipient, text }
        }
        _ => return Err(WorldError::UnsupportedOpcode(function)),
    };
    if r.pos != bytes.len() {
        return Err(WorldError::TrailingBytes);
    }
    Ok(request)
}

fn envelope(opcode: u32, function: u32, arguments: &[u8]) -> Result<Vec<u8>, WorldError> {
    if arguments.len() > MAX_ARGUMENT_BYTES {
        return Err(WorldError::LimitExceeded);
    }
    let mut bytes = Vec::with_capacity(12 + arguments.len());
    bytes.extend(opcode.to_le_bytes());
    bytes.extend(function.to_le_bytes());
    bytes.extend((arguments.len() as u32).to_le_bytes());
    bytes.extend(arguments);
    Ok(bytes)
}
pub fn client_call(function: u32, arguments: &[u8]) -> Result<Vec<u8>, WorldError> {
    envelope(world::CLIENT_SCRIPT_EVENT, function, arguments)
}
pub fn private_call(function: u32, arguments: &[u8]) -> Result<Vec<u8>, WorldError> {
    envelope(0x10066, function, arguments)
}
pub fn integer(value: u32) -> Vec<u8> {
    [1u32.to_le_bytes(), value.to_le_bytes()].concat()
}
pub fn identity(value: u64) -> Vec<u8> {
    let mut bytes = 2u32.to_le_bytes().to_vec();
    bytes.extend(value.to_le_bytes());
    bytes
}
pub fn literal(text: &str) -> Result<Vec<u8>, WorldError> {
    let mut bytes = Vec::new();
    for word in [5u32, 1, 1, 0x44000100, 0, 0xffff006a] {
        bytes.extend(word.to_le_bytes());
    }
    bytes.extend(world::literal_name(text)?);
    bytes.extend(0u32.to_le_bytes());
    Ok(bytes)
}
pub fn chat(text: &str, kind: u32) -> Result<Vec<u8>, WorldError> {
    let mut arguments = literal(text)?;
    arguments.extend(integer(kind));
    private_call(CHAT_STRING, &arguments)
}
pub enum HeardChat { Tell, Emote }

/// Both WLibs' HearEmote and HearTell carry text, name and speaker IID.
pub fn heard_chat(kind: HeardChat, speaker: u64, name: &str, text: &str) -> Result<Vec<u8>, WorldError> {
    let (function, mut args) = match kind {
        HeardChat::Tell => (ac2_net::protocol::script_function::HEAR_TELL, integer(0)),
        HeardChat::Emote => (0x82050013, Vec::new()),
    };
    args.extend(literal(text)?);
    args.extend(literal(name)?);
    args.extend(identity(speaker));
    private_call(function, &args)
}

/// The three sender receipts in ac2_tell.elog use this template with two nested literals.
pub fn tell_receipt(recipient: &str, text: &str) -> Vec<u8> {
    use ac2_net::protocol::{ScriptMessage, StringInfo, StringVariable};
    let variable = |key, value: &str| (key, StringVariable::Nested(Box::new(StringInfo {
        literal: Some(value.to_owned()), ..Default::default()
    })));
    ScriptMessage::DisplayStringInfo {
        function: CHAT_STRING, kind: 0x20,
        text: StringInfo {
            table_id: 0x25000002, string_id: 0x47b869af,
            variables: vec![variable(0x1c069478, recipient), variable(0x9b4e3800, text)],
            ..Default::default()
        },
    }.to_broadcast()
}

/// quest.completed.2.elog, message 14. Amount precedes the nested quest title.
/// The two variable IDs are stable in the 7148 and 7230 English tables.
pub fn quest_xp(table: u32, amount: u64) -> Vec<u8> {
    quest_xp_title(table, 0xa8607cec, amount)
}

pub fn quest_xp_title(table: u32, key: u32, amount: u64) -> Vec<u8> {
    use ac2_net::protocol::{ScriptMessage, StringInfo, StringVariable};
    let title = StringInfo { table_id: table, string_id: key, ..Default::default() };
    ScriptMessage::DisplayStringInfo {
        function: CHAT_STRING,
        kind: 8,
        text: StringInfo {
            table_id: 0x250007fa,
            string_id: 0xdaa117f4,
            variables: vec![
                (0xb1400000, StringVariable::Long { kind: 12, value: amount }),
                (0x23562d3a, StringVariable::Nested(Box::new(title))),
            ],
            ..Default::default()
        },
    }.to_broadcast()
}

/// Native StringInfo reference. The client resolves localized text from its DAT.
pub fn localized(table: u32, key: u32) -> Result<Vec<u8>, WorldError> {
    if table >> 24 != 0x25 || key == 0 { return Err(WorldError::InvalidValue); }
    Ok([5u32,1,1,0x44000100,0,0xffff006a,key,table,0,0]
        .into_iter().flat_map(u32::to_le_bytes).collect())
}

/// Native craft-result notice. Captured 82050011 uses channel 8 and a
/// StringInfo reference with no substitutions (one, all, or failed).
pub fn extraction_notice(major: bool, success: bool) -> Result<Vec<u8>, WorldError> {
    let key = match (success, major) {
        (false, _) => 0x8a19b545,
        (true, false) => 0x8f4550fb,
        (true, true) => 0x8f4554ff,
    };
    let mut args = localized(0x25007a56, key)?;
    args.extend(integer(8));
    private_call(CHAT_STRING, &args)
}

/// 82040019 -> 1aa400b2 -> 9aac000f -> native EndSpecialAttack.
/// Echo only the action counter, never a skill ID or an error code.
pub fn skill_finished(request_id: u32) -> Result<Vec<u8>, WorldError> {
    private_call(0x82040019, &integer(request_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menhir_story_matches_the_three_native_shard_captures_and_accepts_local_handles() {
        let mut bytes = crate::ui::menhir_story();
        assert_eq!(bytes.len(), 980);
        // FNV-1a of each recorded A4 argument with reference handle normalized to one.
        bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
        let hash = bytes.iter().fold(0xcbf29ce484222325u64, |hash, &byte|
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3));
        assert_eq!(hash, 0x1ab963c7198f9b59);
        bytes[8..12].copy_from_slice(&0x351du32.to_le_bytes());
        assert_eq!(decode(0x82130013, &bytes), Ok(Request::StoryScenesDone));
        bytes[140] ^= 1;
        assert!(decode(0x82130013, &bytes).is_err());
    }
    #[test]
    fn quest_xp_matches_recorded_completion_with_normalized_reference() {
        let mut event = quest_xp(0x25001300, 1_000_000);
        assert_eq!(event.len(), 96);
        event[20..24].copy_from_slice(&1u32.to_le_bytes());
        let hash = event[12..].iter().fold(0xcbf29ce484222325u64, |hash, &byte|
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3));
        assert_eq!(hash, 0xa199494b3a407a4d);
    }
    #[test]
    fn sundering_graph_matches_installed_edition_and_checks_the_complete_receipt() {
        assert!(crate::ui::sundering_story(&[]).is_err());
        for key in ["AC2_TEST_LEGIONS_PORTAL", "AC2_TEST_7230_PORTAL", "AC2_TEST_ICEFIRE_PORTAL"] {
            let Some(path) = std::env::var_os(key) else { continue };
            let mut dat = crate::dat::Dat::open(std::path::PathBuf::from(path)).unwrap();
            let master = dat.read(0x70001a87).unwrap();
            let blessing = crate::ui::drudge_story(&master).unwrap();
            assert_eq!(blessing.len(), 1268);
            let mut reply = blessing.clone();
            reply[8..12].copy_from_slice(&0x3456u32.to_le_bytes());
            assert_eq!(decode_with_story(0x82130013, &reply, Some(&blessing)), Ok(Request::StoryScenesDone));
            reply[1200] ^= 1;
            assert!(decode_with_story(0x82130013, &reply, Some(&blessing)).is_err());
            assert!(crate::ui::drudge_story(&master[..3600]).is_err());
            let story = crate::ui::sundering_story(&master).unwrap();
            assert_eq!(story.len(), 1652);
            let mut receipt = story.clone();
            receipt[8..12].copy_from_slice(&0x351du32.to_le_bytes());
            assert_eq!(decode_with_story(0x82130013, &receipt, Some(&story)), Ok(Request::StoryScenesDone));
            assert!(decode(0x82130013, &receipt).is_err());
            receipt[1624] ^= 1;
            assert!(decode_with_story(0x82130013, &receipt, Some(&story)).is_err());
            assert!(crate::ui::sundering_story(&master[..2500]).is_err());
        }
    }
    #[test]
    fn requests_have_exact_types_lengths_and_bounded_text() {
        let mut say = integer(0);
        say.extend(literal("Hello, κόσμε").unwrap());
        assert_eq!(decode(SAY, &say), Ok(Request::Say("Hello, κόσμε".into())));
        for length in 0..say.len() {
            assert!(decode(SAY, &say[..length]).is_err());
        }
        let mut trailing = say.clone();
        trailing.push(0);
        assert_eq!(decode(SAY, &trailing), Err(WorldError::TrailingBytes));
        let mut tell = integer(0);
        tell.extend(literal("hello").unwrap());
        tell.extend(literal("Explorer").unwrap());
        assert_eq!(
            decode(TELL, &tell),
            Ok(Request::Tell {
                recipient: "Explorer".into(),
                text: "hello".into()
            })
        );
        assert_eq!(decode(TARGET, &identity(9)), Ok(Request::Target(Some(9))));
        assert_eq!(
            decode(TARGET, &identity(u64::MAX)),
            Ok(Request::Target(None))
        );
        assert!(decode(TARGET, &integer(9)).is_err());
        assert_eq!(decode(COMBAT_START, &[]), Ok(Request::Combat(true)));
        assert_eq!(decode(COMBAT_STOP, &integer(0)), Ok(Request::Combat(false)));
        assert!(decode(COMBAT_START, &integer(7)).is_err());
        let mut control = integer(0);
        control.extend(literal("a\nb").unwrap());
        assert!(decode(SAY, &control).is_err());
        let mut long = integer(0);
        long.extend(literal(&"x".repeat(513)).unwrap());
        assert!(decode(SAY, &long).is_err());
    }
    #[test]
    fn retired_friend_selectors_are_unknown_to_world_dispatch() {
        for function in [0x7eac2001,0x7eac2002] {
            assert_eq!(decode(function,&[]),Err(WorldError::UnsupportedOpcode(function)));
        }
    }
    #[test]
    fn native_combat_start_preserves_target_and_requires_exact_lint_encoding() {
        for id in [0, u64::MAX, 7, 0x8120000012345678] {
            let args = identity(id);
            assert_eq!(
                decode(COMBAT_START, &args),
                Ok(Request::Attack((id != 0 && id != u64::MAX).then_some(id)))
            );
            for length in 1..args.len() {
                assert!(decode(COMBAT_START, &args[..length]).is_err());
            }
            let mut extra = args;
            extra.push(0);
            assert!(decode(COMBAT_START, &extra).is_err());
        }
        let mut wrong = identity(7);
        wrong[..4].copy_from_slice(&1u32.to_le_bytes());
        assert!(decode(COMBAT_START, &wrong).is_err());
        assert!(decode(COMBAT_STOP, &identity(7)).is_err());
    }
    #[test]
    fn script_envelope_is_bounded_and_exact() {
        let packet = client_call(TARGET, &identity(9)).unwrap();
        assert_eq!(packet.len(), 24);
        assert!(matches!(
            world::decode_client_event(&packet),
            Ok(world::ClientEvent::ScriptCall {
                function_id: TARGET,
                ..
            })
        ));
        for length in 0..packet.len() {
            assert!(world::decode_client_event(&packet[..length]).is_err());
        }
        let mut extra = packet.clone();
        extra.push(0);
        assert_eq!(
            world::decode_client_event(&extra),
            Err(WorldError::TrailingBytes)
        );
        let mut huge = packet;
        huge[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            world::decode_client_event(&huge),
            Err(WorldError::LimitExceeded)
        );
    }
}
