//! Recovered Shelter tutorial introduction. Text and NPC identities are native;
//! the three introduction transitions are a reconstructed, versioned server rule.
//! Later inventory exchanges use atomic, versioned journal records. Locations and balance
//! are explicit AC2E reconstruction where original server scripts are unavailable.
use crate::{quests::{Book, Command}, script, world::WorldError};

pub const GUARD: u32 = 0x4700157d;
pub const LIEUTENANT: u32 = 0x4700157e;
pub const SENTRY: u32 = 0x47001581;
pub const SCOUT: u32 = 0x47001580;
pub const ADVANCE: u32 = 0x4700157f;
pub const SHARD: u32 = 0x4700079a;
pub const TOOL: u32 = 0x47001587;
pub const GLYPH: u32 = 0x47001582;
pub const DIGGER: u32 = 0x4700158b;
pub const SENTINEL: u32 = 0x4700158c;
pub const EXIT_WARNING: u32 = 0x470015af;
pub const WARNING_SKULL: u32 = 0x47001586;
const HUMAN_EXIT_WARNING: u64 = 0x8140000000031070;
const HUMAN_WARNING_SKULL: u64 = 0x8140000000031071;
pub const HUMAN_QUICK_EXIT: u64 = 0x8140000000031072;
pub const EMPYREAN_QUICK_EXIT: u64 = 0x8140000000034072;
const ALEAX: u32 = 0x47003e45;
pub const EMPYREAN_GUIDES: [(u64, u32); 5] = [
    (0x814091739695d88b, EXIT_WARNING),
    (0x8140b8ca1030d936, WARNING_SKULL),
    (0x8140000000034001, ALEAX),
    (0x8140c6cee87d12ed, 0x47001573),
    (0x814091cd222f1341, 0x47001574),
];
pub fn empyrean_guide(entity: u32, instance: u64) -> bool {
    EMPYREAN_GUIDES.contains(&(instance, entity))
        || crate::sundering::servitor(instance,entity)
        || matches!((instance,entity),
            (0x8140000000034022,0x47001575) | (0x8140000000034023,0x47001576)
            | (0x8140000000034024,0x47001577) | (0x8140000000034025,0x47001578))
}
pub fn check_quick_exit(book: &Book) -> std::io::Result<()> {
    if book.quick_exit < 2 { return Err(std::io::Error::other(QUICK_EXIT_REQUIREMENT)); }
    Ok(())
}
pub const QUICK_EXIT_REQUIREMENT: &str = "Read the Exit Warning Stone, then use the Warning Skull before entering this portal.";
pub const PORTAL: u64 = 0x8140000000030047;
// Clear arrival beside the scout, outside the authored seven-meter Menhir Shard.
// Verified against the native room, shard collision, and the largest avatar capsule.
pub const VAULT: crate::movement::Placement = crate::movement::Placement {
    cell:0x03f40154, coordinates:[176.,62.,15.32], heading:0 };
pub fn recover_vault_arrival(point:crate::movement::Placement) -> crate::movement::Placement {
    let [x,y,z]=point.coordinates;
    if point.cell==VAULT.cell && (178.3..180.5).contains(&x) && (62.2..63.7).contains(&y) && (14.5..17.).contains(&z) {
        VAULT
    } else {point}
}
pub const JOURNAL: u32 = 0x4000ff05; // AC2E identity; original quest ID not recovered.
pub fn supported(entity: u32, instance: u64) -> bool {
    empyrean_guide(entity, instance) || match entity {
        EXIT_WARNING => instance == HUMAN_EXIT_WARNING,
        WARNING_SKULL => instance == HUMAN_WARNING_SKULL,
        _ => matches!(entity, GUARD | LIEUTENANT | SENTRY | SCOUT | ADVANCE | 0x47001573..=0x4700157c),
    }
}
pub fn guidance(phase: u8) -> &'static str {
    match phase {
        1 => "Rescue the Shelter Hold: read the training stones, then speak to the Shelter Lieutenant.",
        2 => "Rescue the Shelter Hold: continue through the training stones to the Shelter Sentry.",
        3 => "Defeat a Drudge Digger, loot its Imbued Digging Tool and give it to the Shelter Scout. Leave room in your bag for three potions.",
        4 => "Defeat a Drudge Sentinel for its Menhir Glyph. Target the Menhir Portal and use the glyph from your backpack.",
        5 => "Speak to the Advance Shelter Scout inside the Vault.",
        6 => "Use the Menhir Shard to complete Rescue the Shelter Hold.",
        7 => "Rescue the Shelter Hold complete. The Menhir Shard leads to Dereth.",
        _ => "Speak to the Shelter Guard to begin Rescue the Shelter Hold.",
    }
}
/// Return the exact StringInfo table/key and optional once-only state change.
pub fn introduction(book: &Book, entity: u32) -> Option<(u32, u32, Option<Command>)> {
    let phase = book.shelter_phase();
    Some(match entity {
        ALEAX => (0x250084cf, 0x29d5cc4e, None),
        EXIT_WARNING => (0x2500169e, 0x6c459364, (book.quick_exit == 0).then_some(Command::ReadExitWarning)),
        WARNING_SKULL if book.quick_exit == 0 => (0x2500164f, 0x63691d8f, None),
        WARNING_SKULL => (0x2500164f, 0x2824fd4c, (book.quick_exit == 1).then_some(Command::ConfirmExitSkull)),
        GUARD => (0x25001648, if phase == 0 {0x2824fd4c} else {0x63691d8f},
            (phase == 0).then_some(Command::ShelterGuard)),
        LIEUTENANT if phase == 0 => (0x25001649, 0x8b6b186d, None),
        LIEUTENANT => (0x25001649, if phase == 1 {0x8b6b186f} else {0x63691d8f},
            (phase == 1).then_some(Command::ShelterLieutenant)),
        SENTRY => (0x2500164c, match phase {0=>0x8b6b186d,1=>0x8b6b186f,2=>0x8b6b1869,_=>0x8b6b186b},
            (phase == 2).then_some(Command::ShelterSentry)),
        SCOUT => (0x2500164b, if phase < 4 {0x8b6b1865} else {0x8b6b1867}, None),
        ADVANCE => (0x2500164a, if phase == 5 {0x8b6b1863} else {0x63691d8f},
            (phase == 5).then_some(Command::ShelterAdvance)),
        0x47001573..=0x4700157c => (0x2500163e + entity - 0x47001573, 0x6c459364, None),
        _ => return None,
    })
}

/// The walkthrough confirms XP on the bypass. Match the normal route's total,
/// crediting only the unpaid portion if the Scout already rewarded the player.
pub fn quick_exit(book: &Book, progression: &crate::progression::Progression)
    -> std::io::Result<(Book, crate::progression::Progression)> {
    check_quick_exit(book)?;
    if book.shelter_phase() == 7 { return Ok((book.clone(), progression.clone())); }
    let xp = if book.shelter_phase() < 4 { 105 } else if book.advance_xp_paid { 0 } else { 65 };
    let next = book.apply(&Command::LeaveThroughQuickExit).map_err(std::io::Error::other)?;
    let rewarded = if xp == 0 { progression.clone() } else {
        progression.apply(&crate::progression::Command::AwardXp(xp)).map_err(std::io::Error::other)?
    };
    Ok((next, rewarded))
}

/// Complete the full tutorial and relocate in a single store transaction.
/// The three captured Menhir exits bestow a regional introduction. The
/// two quick exits and pre-existing sx2 records keep their old semantics.
pub fn arrive(book: &Book, progression: &crate::progression::Progression, shard: u64, time: u64)
    -> std::io::Result<(Book, crate::progression::Progression)> {
    let region = match crate::starters::shard_race(shard) {
        Some(1) => crate::quests::Region::Arwic,
        Some(2) => crate::quests::Region::Esper,
        Some(4) => crate::quests::Region::LostWish,
        _ => return Err(std::io::Error::other("Unknown Shelter shard")),
    };
    let (mut next, state) = shard_exit(book, progression)?;
    if book.shelter_phase() == 6 {
        next.introduce(region, time)?;
    }
    Ok((next, state))
}

pub fn shard_exit(book: &Book, progression: &crate::progression::Progression)
    -> std::io::Result<(Book, crate::progression::Progression)> {
    if book.shelter_phase() == 7 { return Ok((book.clone(), progression.clone())); }
    if book.shelter_phase() != 6 {
        return Err(std::io::Error::other("Speak to the Advance Shelter Scout before using the Menhir Shard."));
    }
    let next = book.apply(&Command::ShelterComplete).map_err(std::io::Error::other)?;
    let rewarded = if book.advance_xp_paid { progression.clone() } else {
        progression.apply(&crate::progression::Command::AwardXp(65)).map_err(std::io::Error::other)?
    };
    Ok((next, rewarded))
}

struct ItemProfile { definition:u32, visual:u32, physical:u32, appearance:u32, hash:u64 }
const ITEMS: &[ItemProfile] = &[
    ItemProfile{definition:crate::sundering::HEART,visual:0x1f000f1c,physical:0x47000261,appearance:0x20000021,hash:0xda19e4b538360fcd},
    ItemProfile{definition:crate::sundering::EYE,visual:0x1f000f1c,physical:0x47000261,appearance:0x20000021,hash:0xb54d3a406ab2f2fb},
    ItemProfile{definition:crate::sundering::GLYPH,visual:0x1f0001cf,physical:0x4700026a,appearance:0,hash:0x57dc9e21f8c221d5},
    ItemProfile{definition:TOOL,visual:0x1f000771,physical:0x47000779,appearance:0x20000021,hash:0xb158fe7e464bd1aa},
    ItemProfile{definition:GLYPH,visual:0x1f0001cf,physical:0x4700026a,appearance:0,hash:0x5a95a5ca45673770},
    ItemProfile{definition:0x47001583,visual:0x1f0018de,physical:0x470034fe,appearance:0x20000268,hash:0xc5d340d20e895fbd},
    ItemProfile{definition:0x47001584,visual:0x1f0018df,physical:0x470034ff,appearance:0x20000268,hash:0x3957ba01e0a605fe},
    ItemProfile{definition:0x47001585,visual:0x1f0018e0,physical:0x47003500,appearance:0x20000268,hash:0xcfe0c57a8c55276b},
];
pub fn validate(dat:&mut crate::dat::Dat)->std::io::Result<std::collections::BTreeMap<u32,crate::inventory_request::Metadata>> {
    let mut result=std::collections::BTreeMap::new();
    for p in ITEMS {
        let b=dat.read(0x81000000|(p.definition&0xffffff))?;
        let hash=b.iter().fold(0xcbf29ce484222325u64,|h,b|(h^u64::from(*b)).wrapping_mul(0x100000001b3));
        if hash!=p.hash {return Err(std::io::Error::other("Shelter item DAT profile changed"));}
        dat.read(p.definition)?;dat.read(p.visual)?;dat.read(p.physical)?;
        if p.appearance!=0 {dat.read(p.appearance)?;}
        result.insert(p.definition,crate::inventory_request::Metadata{implement:None,icon:p.appearance,physical:p.physical,equipment:None});
    }
    Ok(result)
}
pub fn item(definition:u32,id:u64,slot:u16)->Option<crate::inventory::Item> {
    let p=ITEMS.iter().find(|p|p.definition==definition)?;
    Some(crate::inventory::Item{roll:None,id,definition,visual:p.visual,quantity:1,stack_limit:1,equipment_mask:0,location:crate::inventory::Location::Bag(slot)})
}
pub fn owned(inventory:&crate::inventory::Inventory,definition:u32)->Option<u64> {
    inventory.items().find(|i|matches!(i.location,crate::inventory::Location::Bag(s) if item(definition,i.id,s).as_ref()==Some(i))).map(|i|i.id)
}
pub fn drop(book:&Book,inventory:&crate::inventory::Inventory,entity:u32)->Option<u32> {
    let definition=match (book.shelter_phase(),entity) {(3,DIGGER)=>TOOL,(4,SENTINEL)=>GLYPH,_=>return None};
    owned(inventory,definition).is_none().then_some(definition)
}
/// Guidance for a quest creature when there is no active corpse container.
pub fn creature_guidance(book:&Book,inventory:&crate::inventory::Inventory,entity:u32,dead:bool)->Option<String> {
    let (definition,name,destination)=match entity {
        DIGGER=>(TOOL,"Imbued Digging Tool","Give it to the Shelter Scout."),
        SENTINEL=>(GLYPH,"Menhir Glyph","Target the Menhir Vault Portal and use the glyph from your backpack."),
        _=>return None,
    };
    if owned(inventory,definition).is_some() {
        return Some(format!("Your {name} is already in your backpack. {destination}"));
    }
    if drop(book,inventory,entity).is_some() {
        return Some(if dead {
            format!("This corpse is empty. Defeat another Drudge and loot its {name}.")
        } else {
            format!("Defeat this Drudge, open its corpse, and take the {name}.")
        });
    }
    Some(guidance(book.shelter_phase()).to_owned())
}
pub fn exchange(command:Command)->bool {
    matches!(command,Command::Sundering(_)|Command::ShelterTool|Command::ShelterGlyph|Command::ShelterAdvance|Command::ShelterComplete)
}
/// Canonical exchange shared by request handling, durable writes and replay.
pub fn plan(book:&Book,inventory:&crate::inventory::Inventory,command:Command,first:u64)
    ->std::io::Result<(Vec<crate::inventory::Command>,Vec<crate::progression::Command>,Book)> {
    use crate::inventory::Command as I;
    if let Command::Sundering(step) = command {
        return crate::sundering::plan(book, inventory, step, first);
    }
    if !exchange(command) {return Err(std::io::Error::other("Unknown Shelter exchange"));}
    let mut next=book.apply(&command).map_err(std::io::Error::other)?;
    let mut bag=inventory.clone();let mut items=Vec::new();let mut rewards=Vec::new();
    if matches!(command,Command::ShelterTool|Command::ShelterGlyph) {
        let id=owned(&bag,if command==Command::ShelterTool {TOOL}else{GLYPH})
            .ok_or_else(||std::io::Error::other("You do not have the required Shelter quest item."))?;
        let consume=I::ConsumeDense{item:id};bag=bag.apply(&consume).map_err(std::io::Error::other)?;items.push(consume);
    }
    if command==Command::ShelterTool {
        for (n,definition) in [0x47001583,0x47001584,0x47001585].into_iter().enumerate() {
            let slot=bag.free_slot().ok_or_else(||std::io::Error::other("Make room for three Scout potions."))?;
            let grant=I::Grant(item(definition,first.checked_add(n as u64).ok_or_else(||std::io::Error::other("Item identity exhausted"))?,slot).unwrap());
            bag=bag.apply(&grant).map_err(std::io::Error::other)?;items.push(grant);
        }
        rewards.push(crate::progression::Command::AwardXp(40));
    }
    // January 22, 2017 capture: total XP rises from 40 to 105 at the Advance Scout.
    if command == Command::ShelterAdvance {
        next.advance_xp_paid = true;
        rewards.push(crate::progression::Command::AwardXp(65));
    } else if command == Command::ShelterComplete && !book.advance_xp_paid {
        rewards.push(crate::progression::Command::AwardXp(65));
    }
    Ok((items,rewards,next))
}
pub fn text(table: u32, key: u32, player: &crate::store::Character) -> Result<Vec<u8>, WorldError> {
    if matches!((table,key), (0x250084cf,0x29d5cc4e) | (0x250084d0..=0x250084d1,0x98a44633)
        | (0x250084d2,0xd37b968a | 0x86a0560a | 0x01a0a3d3 | 0xbd799d64)
        | (0x250084d2,0x1e699d43 | 0x468d3f04)
        | (0x250084cf..=0x250084d1 | 0x250084d3,0x42e60a37)
        | (0x250084d3,0x466b19fd)) {
        // Servitors address the player by name or title. StringInfo::ApplyMetasToPlayerName
        // (00650900) supplies gender and vowel tags for the localized choice.
        use ac2_net::protocol::{ScriptMessage, StringInfo, StringVariable};
        let creation = player.creation.as_ref().ok_or(WorldError::InvalidValue)?;
        let name = ac2_db::apply_meta_tags_to_name(
            &player.name.encode_utf16().collect::<Vec<_>>(),
            creation.sex == crate::appearance::MALE,
        );
        let variable = StringVariable::Nested(Box::new(StringInfo {
            literal: Some(String::from_utf16(&name).map_err(|_| WorldError::InvalidValue)?),
            ..Default::default()
        }));
        return Ok(ScriptMessage::DisplayStringInfo {
            function: script::CHAT_STRING,
            kind: 1,
            text: StringInfo {
                table_id: table,
                string_id: key,
                variables: vec![(0x15b20d98, variable)],
                ..Default::default()
            },
        }.to_broadcast());
    }
    let mut args = script::localized(table, key)?;
    args.extend(script::integer(1));
    script::private_call(script::CHAT_STRING, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_exit_actions_only_belong_to_the_wired_instances() {
        let empty = Book::default();
        for (instance, entity) in EMPYREAN_GUIDES {
            assert!(supported(entity, instance));
            assert!(introduction(&empty, entity).is_some());
            assert!(!supported(EXIT_WARNING, instance) || entity == EXIT_WARNING);
            assert!(!supported(WARNING_SKULL, instance) || entity == WARNING_SKULL);
        }
        assert!(!supported(ALEAX, HUMAN_EXIT_WARNING));
        assert!(supported(EXIT_WARNING, HUMAN_EXIT_WARNING));
        assert!(supported(WARNING_SKULL, HUMAN_WARNING_SKULL));
        assert!(!supported(EXIT_WARNING, HUMAN_WARNING_SKULL));
        assert!(!supported(WARNING_SKULL, HUMAN_EXIT_WARNING));
        assert!(!supported(EXIT_WARNING, 0x8140e1a2e99c7422)); // 0298011e
        assert!(!supported(WARNING_SKULL, 0x8140f1e50c2cb596)); // 028d011e
    }
    #[test]
    fn quest_creatures_explain_corpse_pickup_and_hand_in() {
        use crate::inventory::{Inventory,Command as I,ITEM_NAMESPACE};
        let mut book=Book::default();let bag=Inventory::default();
        assert!(creature_guidance(&book,&bag,DIGGER,true).unwrap().contains("Shelter Guard"));
        for command in [Command::ShelterGuard,Command::ShelterLieutenant,Command::ShelterSentry] {
            book=book.apply(&command).unwrap();
        }
        assert_eq!(drop(&book,&bag,DIGGER),Some(TOOL));
        assert!(creature_guidance(&book,&bag,DIGGER,false).unwrap().contains("open its corpse"));
        let bag=bag.apply(&I::Grant(item(TOOL,ITEM_NAMESPACE+1,0).unwrap())).unwrap();
        for dead in [false,true] {
            let text=creature_guidance(&book,&bag,DIGGER,dead).unwrap();
            assert!(text.contains("already in your backpack") && text.contains("Shelter Scout"));
        }
        assert_eq!(drop(&book,&bag,DIGGER),None);
        assert!(creature_guidance(&book,&bag,0x47000000,true).is_none());
    }
    #[test]
    fn vault_recovery_only_moves_the_old_obstructed_arrival() {
        let mut p=VAULT;p.coordinates=[178.730484,62.94236,15.121846];
        assert_eq!(recover_vault_arrival(p),VAULT);
        assert_eq!(recover_vault_arrival(VAULT),VAULT);
        p.coordinates=[178.,64.,15.25];assert_eq!(recover_vault_arrival(p),p);
        p.cell=0x02990109;p.coordinates=[178.730484,62.94236,15.121846];assert_eq!(recover_vault_arrival(p),p);
    }
    #[test]
    fn introductions_are_ordered_repeatable_and_keep_native_strings() {
        let mut book = Book::default();
        assert_eq!(introduction(&book,LIEUTENANT),Some((0x25001649,0x8b6b186d,None)));
        assert!(book.apply(&Command::ShelterSentry).is_err());
        for (npc,command,phase) in [(GUARD,Command::ShelterGuard,1),(LIEUTENANT,Command::ShelterLieutenant,2),(SENTRY,Command::ShelterSentry,3)] {
            assert_eq!(introduction(&book,npc).unwrap().2,Some(command));
            book=book.apply(&command).unwrap();
            assert_eq!(book.shelter_phase(),phase);
            assert_eq!(introduction(&book,npc).unwrap().2,None);
            assert!(book.apply(&command).is_err());
            assert_eq!(Command::decode(&command.encode()).unwrap(),command);
        }
        assert!(introduction(&book,0x47001587).is_none());
        assert_eq!(introduction(&book,0x4700157c),Some((0x25001647,0x6c459364,None)));
        assert!(!crate::quests::rewards(&Command::ShelterSentry).iter().next().is_some());
        assert!(book.list_graph().unwrap().windows(4).any(|v|v==JOURNAL.to_le_bytes()));
    }
}
