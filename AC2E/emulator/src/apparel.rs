//! Additional DAT armor profiles. Race/sex selectors are native entity properties;
//! deterministic training drops are AC2E policy, not recovered retail loot tables.
use crate::{inventory::{Inventory,Item,Location}, inventory_request::Metadata};
struct Profile {definition:u32,visual:u32,physical:u32,appearance:u32,race:u32,slot:u16,male:u32,female:u32,armor:Option<u32>,hash:u64,entity_hash:u64}
include!("apparel_data.rs");
include!("recovered_apparel_data.rs");
const OPAL_BOOTS:&[Profile]=&[
    Profile{definition:0x47001198,visual:0x1f0001cf,physical:0x4700026a,appearance:0x20000057,race:1,slot:16,male:0x20000057,female:0x20000058,armor:None,hash:0x963be6ba596346c2,entity_hash:0x03409a3cf328304f},
    Profile{definition:0x47001199,visual:0x1f00059a,physical:0x470005d1,appearance:0x2000002e,race:2,slot:16,male:0x2000002e,female:0x2000002e,armor:None,hash:0xec3091e9e1a95860,entity_hash:0x9bb2ef1a59876ccb},
    Profile{definition:0x4700119a,visual:0x1f0001cf,physical:0x4700026a,appearance:0x200000e9,race:4,slot:16,male:0x200000e9,female:0x200000e9,armor:None,hash:0x85af79e3f7c88e39,entity_hash:0x7898b9637fce63bf},
    Profile{definition:0x47003822,visual:0x1f0019d4,physical:0x47003840,appearance:0x20000425,race:16,slot:16,male:0x20000425,female:0x2000043e,armor:Some(4),hash:0xd803980665ce7a93,entity_hash:0x17360fa3738a874f},
    Profile{definition:0x470046e3,visual:0x1f000f1c,physical:0x47000261,appearance:0x2000054a,race:8,slot:16,male:0x2000054a,female:0x2000054a,armor:Some(4),hash:0x0d18a091e1a52c23,entity_hash:0x640329e86943ffb0},
];
const DRUDGE_TREASURE:&[Profile]=&[
    Profile{definition:0x47003dfe,visual:0x1f001be7,physical:0x47004076,appearance:0x2000048a,race:8,slot:1,male:0x2000048a,female:0x2000048a,armor:None,hash:0x3963624c20759e21,entity_hash:0x55e8430ea0b6168f},
    Profile{definition:0x47003dff,visual:0x1f001be7,physical:0x47004076,appearance:0x2000048a,race:8,slot:1,male:0x2000048a,female:0x2000048a,armor:None,hash:0x7f766a763284bad9,entity_hash:0x7ee831bd6dcae4a2},
    Profile{definition:0x47003e01,visual:0x1f001be7,physical:0x47004076,appearance:0x2000048a,race:8,slot:1,male:0x2000048a,female:0x2000048a,armor:None,hash:0x6c642c1b10db9aa8,entity_hash:0x2b5bccc097a99e79},
    Profile{definition:0x47003e02,visual:0x1f001be7,physical:0x47004076,appearance:0x2000048a,race:8,slot:1,male:0x2000048a,female:0x2000048a,armor:None,hash:0xde0d917e798ec848,entity_hash:0x324b6a81d7762a12},
    Profile{definition:0x47003e06,visual:0x1f0001cf,physical:0x4700026a,appearance:0x20000021,race:8,slot:2,male:0x20000021,female:0x20000021,armor:None,hash:0xe31773528fbfeb6d,entity_hash:0x88de6fa4be03adcf},
    Profile{definition:0x47003e07,visual:0x1f0001cf,physical:0x4700026a,appearance:0x20000021,race:8,slot:2,male:0x20000021,female:0x20000021,armor:None,hash:0xddedff270ded5563,entity_hash:0x67649b4d83982e26},
    Profile{definition:0x47003e08,visual:0x1f0001cf,physical:0x4700026a,appearance:0x20000021,race:8,slot:2,male:0x20000021,female:0x20000021,armor:None,hash:0x142fe801a5d12ca1,entity_hash:0x55bc4e574998906d},
    Profile{definition:0x47003e09,visual:0x1f0001cf,physical:0x4700026a,appearance:0x20000021,race:8,slot:2,male:0x20000021,female:0x20000021,armor:None,hash:0x866c246bde4fef1b,entity_hash:0x606313fa20ee9744},
];
const DRUDGE_CAPS:&[Profile]=&[
    Profile{definition:0x4700458b,visual:0x1f000f1c,physical:0x47000261,appearance:0x2000048a,race:8,slot:1,male:0x20000520,female:0x20000520,armor:Some(10),hash:0xc36a7619bedcafc8,entity_hash:0x4fba058164920b04},
    Profile{definition:0x4700458d,visual:0x1f001be8,physical:0x47004077,appearance:0x2000048b,race:8,slot:1,male:0x2000048b,female:0x2000048b,armor:Some(10),hash:0x12914b5011955355,entity_hash:0x30a664fcddf00af6},
    Profile{definition:0x47004594,visual:0x1f001be7,physical:0x47004076,appearance:0x2000048a,race:8,slot:1,male:0x2000048a,female:0x2000048a,armor:Some(10),hash:0xd24010174c9f41d4,entity_hash:0xce8c37f66c6c9293},
    Profile{definition:0x4700458c,visual:0x1f000f1c,physical:0x47000261,appearance:0x20000520,race:8,slot:1,male:0x20000520,female:0x20000520,armor:Some(10),hash:0xb59b7ec878efdfcf,entity_hash:0xed9aadc00a597b45},
];
fn profiles()->impl Iterator<Item=&'static Profile>{PROFILES.iter().chain(RECOVERED_PROFILES.iter()).chain(OPAL_BOOTS.iter()).chain(DRUDGE_CAPS.iter()).chain(DRUDGE_TREASURE.iter())}
pub fn validate(dat:&mut crate::dat::Dat)->std::io::Result<std::collections::BTreeMap<u32,Metadata>> {
    validate_profiles(dat, PROFILES.iter().chain(RECOVERED_PROFILES.iter()).chain(DRUDGE_CAPS.iter().filter(|_|crate::data_profile::unconverted_7230())))
}
pub(crate) fn stock_treasure(dat:&mut crate::dat::Dat,ids:&std::collections::BTreeSet<u32>)->std::io::Result<std::collections::BTreeMap<u32,Metadata>> {
    validate_profiles(dat, RECOVERED_PROFILES.iter().chain(DRUDGE_TREASURE.iter()).filter(|p|ids.contains(&p.definition)))
}
pub(crate) fn drudge_treasure(dat:&mut crate::dat::Dat)->std::io::Result<Vec<(Item,Metadata)>> {
    let profiles=validate_profiles(dat,DRUDGE_TREASURE.iter())?;
    Ok(DRUDGE_TREASURE.iter().map(|p|(Item{
        definition:p.definition,visual:p.visual,equipment_mask:p.slot,
        id:crate::inventory::ITEM_NAMESPACE+1,quantity:1,stack_limit:1,
        location:Location::Bag(0),roll:None,
    },profiles[&p.definition])).collect())
}
pub fn opal_metadata(dat:&mut crate::dat::Dat)->std::io::Result<std::collections::BTreeMap<u32,Metadata>> {
    validate_profiles(dat, OPAL_BOOTS.iter().filter(|p| p.race!=8 || crate::data_profile::unconverted_7230()))
}
fn validate_profiles(dat:&mut crate::dat::Dat, entries: impl Iterator<Item=&'static Profile>)->std::io::Result<std::collections::BTreeMap<u32,Metadata>> {
    let mut result=std::collections::BTreeMap::new();
    let hash=|b:&[u8]|b.iter().fold(0xcbf29ce484222325u64,|h,b|(h^u64::from(*b)).wrapping_mul(0x100000001b3));
    for p in entries {
        if hash(&dat.read(p.definition)?)!=p.entity_hash || hash(&dat.read(0x81000000|(p.definition&0xffffff))?)!=p.hash {
            return Err(std::io::Error::other("Armor DAT profile changed"));
        }
        for id in [p.male,p.female,p.appearance,p.visual] {dat.read(id)?;}
        let mut words=vec![0xbu32,p.physical,0x40000001,p.visual];
        // These pieces use the extended pile physics record with two native properties.
        if matches!(p.physical,0x4700026a|0x47003840|0x47003841|0x47004076|0x47004077) {
            words[0]=0x8b;
            words.extend([1,0x40000003,2,0x4100002d,1,0x4100027a,1]);
        }
        let expected:Vec<u8>=words.into_iter().flat_map(u32::to_le_bytes).collect();
        if dat.read(p.physical)?!=expected {return Err(std::io::Error::other("Armor physics profile changed"));}
        result.insert(p.definition,Metadata{implement:None,icon:p.appearance,physical:p.physical,equipment:Some(crate::inventory_request::Equipment{valid:u32::from(p.slot),preferred:u32::from(p.slot),primary:0,secondary:0})});
    }
    Ok(result)
}
fn profile(item:&Item,race:u32)->Option<&'static Profile> {
    profiles().find(|p|p.race==race && p.definition==item.definition && p.visual==item.visual
        && p.slot==item.equipment_mask && item.quantity==1 && item.stack_limit==1)
}
pub fn required_race(definition:u32)->Option<u32>{profiles().find(|p|p.definition==definition).map(|p|p.race)}
pub fn recovered_slot(definition:u32,visual:u32)->Option<u16>{profiles().find(|p|p.definition==definition && p.visual==visual).map(|p|p.slot)}
pub fn slot(item:&Item,race:u32)->Option<u16> {
    if matches!((item.definition, item.visual, item.equipment_mask), (crate::lessons::islands::AMULET | crate::lessons::islands::SHINY | crate::lessons::islands::LASHER_COLLAR, 0x1f000f1c, 1024)) {
        return Some(1024);
    }
    profile(item,race).map(|p|p.slot).or_else(||crate::slavetaker::earring_slot(item)).or_else(||crate::order_cache::talisman_slot(item))
}
pub fn tradable(item:&Item)->bool {
    (PROFILES.iter().chain(DRUDGE_TREASURE).any(|p|p.definition==item.definition)||RECOVERED_TRADABLE.contains(&item.definition))
        && [1,2,4,8,16].iter().any(|race|profile(item,*race).is_some())
}
pub fn aspects(inventory:&Inventory,race:u32,sex:u32)->Vec<(u32,u32,f32)> {
    inventory.items().filter_map(|i|profile(i,race).filter(|p|i.location==Location::Equipped(p.slot)).map(|p|(i,p)))
        .flat_map(|(i,p)|[(if sex==0x1000 {p.male}else{p.female},0x10,1.0),(if sex==0x1000 {p.male}else{p.female},2,i.roll.map_or(0.,|r|f32::from(r.tint)/1000.))]).collect()
}
pub fn armor(inventory:&Inventory,race:u32)->u32 {
    inventory.items().filter_map(|i|profile(i,race).filter(|p|i.location==Location::Equipped(p.slot)).map(|p|i.roll.map_or(p.armor.unwrap_or(0),|r|u32::from(r.armor)+r.magic.bonus()) + crate::order_cache::instance(i).map_or(0,|s|s.armor_bonus()))).sum()
}
pub fn item_armor(definition:u32)->Option<u32>{profiles().find(|p|p.definition==definition).and_then(|p|p.armor)}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn dye_eligibility_does_not_make_quest_armor_saleable() {
        let p=RECOVERED_PROFILES.iter().find(|p|!RECOVERED_TRADABLE.contains(&p.definition)&&!PROFILES.iter().any(|o|o.definition==p.definition)).unwrap();
        let item=Item{roll:None,id:crate::inventory::ITEM_NAMESPACE+1,definition:p.definition,visual:p.visual,quantity:1,stack_limit:1,equipment_mask:p.slot,location:Location::Bag(0)};
        assert!(slot(&item,p.race).is_some());
        assert!(!tradable(&item));
        assert!(crate::merchants::sale_value(&item).is_none());
    }
    #[test] fn recovered_profiles_match_installed_dat() {
        let Ok(path)=std::env::var("AC2_TEST_GAME_DATA") else{return};
        let mut dat=crate::dat::Dat::open(std::path::Path::new(&path).join("portal.dat")).unwrap();
        let profiles=validate(&mut dat).unwrap();
        assert_eq!(profiles[&0x47000fdc].equipment.unwrap().valid,16);
        assert_eq!(required_race(0x47001009),Some(4));
        assert_eq!(item_armor(0x47000fdc),None,"Appearance alone cannot recover rolled armor");
    }
    #[test] fn historical_loot_metadata_repair_is_durable_and_bounded() {
        use crate::inventory::{Command,ITEM_NAMESPACE};
        let item=Item{roll: None, id:ITEM_NAMESPACE+1,definition:0x47000fdc,visual:0x1f00058c,quantity:1,stack_limit:1,equipment_mask:0,location:Location::Bag(0)};
        let old=Inventory::default().apply(&Command::Grant(item.clone())).unwrap();
        let repair=Command::RepairEquipment{item:item.id,definition:item.definition,mask:16};
        let restored=old.apply(&Command::decode(&repair.encode()).unwrap()).unwrap();
        assert_eq!(old.items().next().unwrap().equipment_mask,0);
        assert_eq!(restored.items().next().unwrap().equipment_mask,16);
        assert_eq!(slot(restored.items().next().unwrap(),1),Some(16));
        assert!(restored.apply(&repair).is_err(),"Do not overwrite an existing mask");
        assert!(old.apply(&Command::RepairEquipment{item:item.id,definition:0x47001009,mask:16}).is_err());
        assert!(old.apply(&Command::RepairEquipment{item:item.id,definition:item.definition,mask:64}).is_err());
        let worn=restored.apply(&Command::Wear{item:item.id,slot:16}).unwrap();
        assert_eq!(worn.items().next().unwrap().location,Location::Equipped(16));
        assert_eq!(worn.apply(&Command::Unequip{item:item.id}).unwrap().items().next().unwrap().location,Location::Bag(0));
    }
    #[test] fn profiles_use_sex_specific_aspects_and_enforce_race() {
        for p in profiles() {
            let i=Item{roll: None, id:crate::inventory::ITEM_NAMESPACE+1,definition:p.definition,visual:p.visual,quantity:1,stack_limit:1,equipment_mask:p.slot,location:Location::Bag(0)};
            assert!(slot(&i,if p.race==1 {2}else{1}).is_none());
            let bag=Inventory::default().apply(&crate::inventory::Command::Grant(i.clone())).unwrap()
                .apply(&crate::inventory::Command::Wear{item:i.id,slot:i.equipment_mask}).unwrap();
            for (sex,table) in [(0x1000,p.male),(0x2000,p.female)] {
                assert_eq!(aspects(&bag,p.race,sex),vec![(table,0x10,1.0),(table,2,0.0)]);
            }
            assert_eq!(armor(&bag,p.race),p.armor.unwrap_or(0));
            // Every accepted apparel profile must also be serializable through
            // the equipment reply, including recovered gloves and headwear.
            let metadata=crate::inventory_request::Equipment{valid:u32::from(p.slot),preferred:u32::from(p.slot),primary:0,secondary:0};
            for equipped in [true,false] {
                assert!(crate::ui::hand_equipment_at(7,i.id,p.slot,0x40,metadata,equipped,3).is_ok(),
                    "Equipment reply rejected {:08x}, slot {:x}, equipped {equipped}",p.definition,p.slot);
            }
        }
    }
}
