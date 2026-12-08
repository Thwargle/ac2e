use pyrealium::inventory::{Command, Item, Location};
use pyrealium::store::Store;

#[test]
fn moving_among_four_packs_persists_identity_and_only_compacts_the_source_pack() {
    let path=std::env::temp_dir().join(format!("ac2-pack-segments-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let mut store=Store::open(&path).unwrap();
    store.create("local","Pack tester").unwrap();
    let mut ids=Vec::new();
    for slot in 0..4 {
        let id=store.next_item_id().unwrap();
        store.inventory_command("local",1,Command::Grant(Item{id,definition:0x47000001,visual:1,quantity:1,
            stack_limit:1,equipment_mask:1,roll:None,location:Location::Bag(slot)})).unwrap();
        ids.push(id);
    }
    for (i,to) in [66,54,42].into_iter().enumerate() {
        store.inventory_command("local",1,Command::Reorder{item:ids[3-i],source:(3-i) as u16,destination:to}).unwrap();
    }
    store.inventory_command("local",1,Command::Wear{item:ids[1],slot:1}).unwrap();
    store.inventory_command("local",1,Command::UnequipAt{item:ids[1],slot:1,destination:67}).unwrap();
    drop(store);
    let mut store=Store::open(&path).unwrap();
    for (id,slot) in ids.iter().zip([0,67,54,66]) {
        assert!(store.characters[&1].inventory.items().any(|i|i.id==*id && i.location==Location::Bag(slot)));
    }
    store.inventory_command("local",1,Command::Reorder{item:ids[3],source:66,destination:42}).unwrap();
    assert!(store.characters[&1].inventory.items().any(|i|i.id==ids[1] && i.location==Location::Bag(66)));
    drop(store);
    std::fs::remove_dir_all(path).unwrap();
}
