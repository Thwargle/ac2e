//! Optional independent DAT oracle, rather than a codec round trip alone.
use super::*;

fn oracle(variable: &str) -> Value {
    let path=std::env::var_os(variable).unwrap_or_else(||panic!("Set {variable} to the generated JSON file"));
    let bytes=std::fs::read(path).expect("Read independent DAT oracle");
    serde_json::from_slice(bytes.strip_prefix(&[0xef,0xbb,0xbf]).unwrap_or(&bytes)).expect("Parse DAT oracle")
}

fn assert_reference(mut actual: PackedReference, native: PackedReference) {
    // Reference indices are allocated by each VM process, not wire identities.
    assert_eq!(actual.ids.len(),native.ids.len());
    for entry in &mut actual.entries {
        if let PackedEntry::Heap{object,..}=entry {
            for (slot,tag) in object.slots.iter_mut().zip(&object.tags) {
                if *tag==1 && *slot!=u32::MAX {
                    let index=actual.ids.iter().position(|id|id==slot).expect("Local reference");
                    *slot=native.ids[index];
                }
            }
        }
    }
    actual.ids=native.ids.clone();
    assert_eq!(actual,native,"Outbound reference must match native DAT execution");
}

fn assert_call(actual: ClientEvent, native: &Value) {
    let ClientEvent::Interp{function,arguments,encrypted}=actual else {panic!("Script event")};
    assert_eq!(function,native["function"].as_u64().unwrap() as u32);
    assert_eq!(encrypted,native["encrypted"].as_bool().unwrap());
    let bytes:Vec<u8>=serde_json::from_value(native["arguments"].clone()).unwrap();
    let actual=unpack_values(&arguments).unwrap();
    let native=unpack_values(&bytes).unwrap();
    assert_eq!(actual.len(),native.len());
    for (a,n) in actual.into_iter().zip(native) {
        match (a,n) {
            (PackValue::Reference(a),PackValue::Reference(n))=>assert_reference(a,n),
            (a,n)=>assert_eq!(a,n),
        }
    }
}

fn check_world_move(variable: &str,command: &str) {
    let oracle=oracle(variable);
    let bytes:Vec<u8>=serde_json::from_value(oracle["reference"].clone()).unwrap();
    let mut request=json!({"command":command,"id":oracle["item"],"target":oracle["target"],
        "from":oracle["from_slot"],"quantity":oracle["quantity"]});
    if let Some(kind)=oracle.get("recipient_type") { request["recipient_type"]=kind.clone(); }
    let ClientEvent::Interp{function,arguments,encrypted}=world_item_request(&request,id(&oracle,"from").unwrap()).unwrap()
        else{panic!("MoveItem event")};
    assert_eq!(function,0x820e0036);assert!(!encrypted);
    let PackValue::Reference(actual)=unpack_values(&arguments).unwrap().remove(0) else{panic!("Move descriptor")};
    assert_reference(actual,PackedReference::from_bytes(&bytes).unwrap());
}

#[test]
#[ignore = "Requires AC2_DROP_ORACLE from RetailProbe --move-desc drop"]
fn native_ground_drop_matches_dat_constructor_and_direction() {check_world_move("AC2_DROP_ORACLE","drop_item");}

#[test]
#[ignore = "Requires AC2_GIVE_ORACLE from RetailProbe --move-desc give"]
fn native_give_matches_dat_constructor_and_direction() {check_world_move("AC2_GIVE_ORACLE","give_item");}

#[test]
#[ignore = "Requires AC2_DEPOSIT_ORACLE from RetailProbe --move-desc deposit"]
fn partial_chest_request_matches_dat_constructor_and_captured_target_type() {
    let oracle = oracle("AC2_DEPOSIT_ORACLE");
    let bytes: Vec<u8> = serde_json::from_value(oracle["reference"].clone()).unwrap();
    for kind in [0x103, 0x20103] {
        let command = json!({"command":"deposit_item", "id":oracle["item"], "target":oracle["target"],
            "from":oracle["from_slot"], "to":oracle["target_slot"], "quantity":70001, "recipient_type":kind});
        let ClientEvent::Interp{function,arguments,encrypted} =
            world_item_request(&command,id(&oracle,"from").unwrap()).unwrap() else {panic!("Missing move")};
        assert_eq!(function,0x820e0036);
        assert!(!encrypted);
        let PackValue::Reference(actual)=unpack_values(&arguments).unwrap().remove(0) else {panic!("Missing descriptor")};
        let mut expected=PackedReference::from_bytes(&bytes).unwrap();
        let PackedEntry::Heap{object,..}=&mut expected.entries[0] else {panic!("Missing root")};
        // The constructor has no live chest. Insert only the observed recipient
        // type and tag. All other fields, including both counts, come from the DAT.
        object.slots[15]=kind;
        object.tags[15]=4;
        assert_reference(actual,expected);
    }
}

#[test]
#[ignore = "Requires AC2_WITHDRAW_ORACLE from RetailProbe --move-desc withdraw"]
fn chest_withdraw_matches_dat_constructor() {
    let oracle = oracle("AC2_WITHDRAW_ORACLE");
    let command = json!({"id":oracle["item"], "container":oracle["from"], "from":oracle["from_slot"],
        "to":oracle["target_slot"], "quantity":oracle["quantity"], "recipient_type":0x1f});
    let ClientEvent::Interp{function,arguments,encrypted} = chest_withdraw_request(&command,id(&oracle,"target").unwrap()).unwrap()
        else {panic!("Missing withdrawal")};
    assert_eq!((function,encrypted),(0x820e0036,false));
    let PackValue::Reference(actual)=unpack_values(&arguments).unwrap().remove(0) else {panic!("Missing descriptor")};
    let bytes: Vec<u8> = serde_json::from_value(oracle["reference"].clone()).unwrap();
    let mut expected=PackedReference::from_bytes(&bytes).unwrap();
    let PackedEntry::Heap{object,..}=&mut expected.entries[0] else {panic!("Missing root")};
    object.slots[15]=0x1f;
    object.tags[15]=4;
    assert_reference(actual,expected);
}
#[test]
fn world_transfers_use_retail_direction_and_reject_invalid_gifts() {
    let player=0x2000000000000456u64;
    let item=0x8000000000000123u64;
    let mut request=json!({"command":"drop_item","id":item.to_string(),"from":7,"quantity":3,"landblock":0x12340000});
    let ClientEvent::Interp{function,arguments,..}=world_item_request(&request,player).unwrap() else{panic!()};
    assert_eq!(function,0x820e0036);
    let values = unpack_values(&arguments).unwrap();
    let [PackValue::Reference(reference)] = values.as_slice() else {panic!("drop descriptor")};
    let drop = InvMoveDesc::from_reference(reference).unwrap();
    assert_eq!((drop.move_type(), drop.target(), drop.target_slot(), drop.quantity()), (33, 0, 0, 3));
    request["command"]=json!("give_item");
    for target in [0,player,item,u64::MAX] {
        request["target"]=json!(target.to_string());assert!(world_item_request(&request,player).is_err());
    }
    request["target"]=json!("9223372036854777737");
    assert!(world_item_request(&request,player).is_ok());
    for quantity in [0,u32::MAX] {request["quantity"]=json!(quantity);assert!(world_item_request(&request,player).is_err());}
    request["quantity"]=json!(1);request["from"]=json!(u32::MAX);assert!(world_item_request(&request,player).is_err());
}

#[test]
#[ignore = "Requires AC2_BULK_ORACLE from RetailProbe --bulk-desc and AC2_BULK_DAT directory"]
fn native_bulk_requests_match_selected_dat_constructors() {
    let oracle=oracle("AC2_BULK_ORACLE");
    let profile=inventory_bulk::Profile::load(&std::env::var("AC2_BULK_DAT").unwrap()).unwrap();
    for (i,transmute) in [false,true].into_iter().enumerate() {
        let bytes:Vec<u8>=serde_json::from_value(oracle["cases"][i]["reference"].clone()).unwrap();
        let native=PackedReference::from_bytes(&bytes).unwrap();
        let ClientEvent::Interp{function,arguments,encrypted}=profile.request(id(&oracle,"container").unwrap(),id(&oracle,"player").unwrap(),transmute) else{panic!()};
        let expected = match oracle["cases"][i]["pid"].as_u64().unwrap() {
            0x20ef | 0x1b58 => 0x820e0068,
            0x234b => 0x820e006c,
            0x1b59 => 0x820e0065,
            pid => panic!("Unexpected native descriptor {pid:x}"),
        };
        assert_eq!(function,expected);assert!(!encrypted);
        let PackValue::Reference(actual)=unpack_values(&arguments).unwrap().remove(0) else{panic!()};
        assert_reference(actual,native);
    }
}

#[test]
#[ignore = "Requires AC2_COMBAT_ORACLE from RetailProbe --use-selection DID --combat --selected"]
fn native_stance_uses_the_current_selection() {
    let oracle=oracle("AC2_COMBAT_ORACLE");
    let mut selection=selection::Selection::default();
    selection.requests(selection_profile(),0x8000000000000123);
    for (i,enabled) in [true,false].into_iter().enumerate() {
        assert_call(combat_stance(enabled,selection.combat_target()),&oracle[i]["calls"][0]);
    }
}

// Keep older standalone Icefire fixtures usable. For paired runs, derive the
// expected branch from the actual WLib, never from the observed call count.
fn selection_profile() -> ScriptProfile {
    std::env::var("AC2_DAT_DIR").or_else(|_|std::env::var("AC2_BULK_DAT"))
        .map(|dir|ScriptProfile::load(&dir).unwrap()).unwrap_or(ScriptProfile::Icefire)
}

#[test]
#[ignore = "Requires AC2_SELECTION_ORACLE from RetailProbe --use-selection"]
fn selection_and_use_match_installed_dat_path() {
    let oracle=oracle("AC2_SELECTION_ORACLE");
    assert_eq!(oracle["completed"],true);
    assert!(oracle["dropped"].as_array().unwrap().is_empty());
    let item=id(&oracle,"item").unwrap();
    let user=id(&oracle,"user").unwrap();
    let profile=selection_profile();
    let mut state=selection::Selection::default();
    for (key,id) in [("select_calls",item),("clear_calls",0)] {
        let expected=oracle[key].as_array().unwrap();
        let icefire=profile==ScriptProfile::Icefire;
        assert_eq!(expected.len(),if icefire {3} else {1});
        let calls=state.requests(profile,id);
        assert_eq!(calls.len(),if icefire {2} else {1});
        for (call,native) in calls.into_iter().zip(expected) {assert_call(call,native);}
        // Icefire Select also previews the object's summary tab. The
        // explicit Examine panel requests all four groups (gmExaminationUI).
        if icefire && id != 0 {
            let mut summary = ExaminationRequest::object(id);
            summary.extra[2] = 0x203;
            assert_call(ScriptRequest::Examine(summary).to_event(), &expected[2]);
            let ClientEvent::Interp { arguments, .. } = examination::request(id, Build::Legions7160)
                else { panic!("explicit examine event") };
            let ScriptRequest::Examine(full) = ScriptRequest::decode(0x820a0007, &arguments).unwrap().unwrap()
                else { panic!("explicit examine descriptor") };
            assert_eq!(full.iid, id);
            assert_eq!(full.extra[2], 0x203 | 0x18c | 0x10 | 0x60);
        }
        assert!(state.requests(profile,id).is_empty());
        assert_eq!(state.combat_target(),id);
    }
    assert!(oracle["repeat_calls"].as_array().unwrap().is_empty());
    let expected=oracle["use_calls"].as_array().unwrap();
    assert_eq!(expected.len(),1);
    assert_call(use_item(user,item,0),&expected[0]);
}

#[test]
#[ignore = "Requires AC2_USAGE_ORACLE from RetailProbe --usage (see Tools/RetailProbe/README.md)"]
fn native_use_matches_installed_dat_constructor() {
    let oracle=oracle("AC2_USAGE_ORACLE");
    let bytes:Vec<u8>=serde_json::from_value(oracle["reference"].clone()).expect("Packed DAT reference");
    let native=PackedReference::from_bytes(&bytes).expect("Decode DAT constructor output");
    let ClientEvent::Interp{function,arguments,encrypted}=use_item(
        id(&oracle,"user").unwrap(),id(&oracle,"item").unwrap(),id(&oracle,"target").unwrap()
    ) else {panic!("Native use request")};
    assert_eq!(function,0x82160016);assert!(!encrypted);
    let arguments=unpack_values(&arguments).unwrap();
    assert_eq!(arguments.len(),1);
    let PackValue::Reference(actual)=&arguments[0] else {panic!("Usage reference")};
    assert_reference(actual.clone(),native);
}

#[test]
#[ignore = "Requires AC2_BULK_DAT with Icefire's Shelter Scout and Imbued Digging Tool"]
fn scout_hand_in_matches_icefire_inventory_direction() {
    use ac2_core::DataId;
    use ac2_script::{data::DatScriptData, host::ScriptHost, vm::{tag, Context, FunctionId, InitState, InterpStatus, Program}};
    use std::sync::Arc;

    let directory = std::env::var("AC2_BULK_DAT").unwrap();
    let dataset = ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(directory)).unwrap();
    let store = ac2_db::ResourceStore::new(dataset.clone());
    let lib = ac2_script::load_wlib(&store, DataId::new(ac2_script::LEGIONS_WLIB_DID)).unwrap().unwrap();
    let scout_did = 0x47002e03;
    let tool_did = 0x47001af1;
    let package = |did| ac2_script::wstate::load_wstate(&store, DataId::new(0x71000000 | (did & 0xffffff)))
        .unwrap().unwrap().pid.unwrap();
    let (scout_class, tool_class) = (package(scout_did), package(tool_did));
    assert_eq!((scout_class, tool_class), (5028, 10280));
    let mut host = ScriptHost::new(Arc::new(Program::from_stream(&lib.stream)), Box::new(DatScriptData::new(dataset, store)));
    let (player, scout, tool) = (0x2000000000000456, 0x8000000000000123, 0x8000000000000456);
    assert!(host.create_weenie(player, 0x1aa4, 0));
    assert!(host.create_weenie(scout, scout_class, scout_did));
    assert!(host.create_weenie(tool, tool_class, tool_did));
    host.set_player(player);
    for (id, kind) in [(player, 0x1f), (scout, 0x2004f)] {
        host.set_qualities(id, Default::default());
        host.qualities_mut(id).unwrap().set(20, &QualityValue::Int(kind));
    }
    let owner = host.instance(player).unwrap();
    let vm = host.vm_mut();
    let inventory = vm.allocate_package(0x1ab4, InitState::UseWState, false).unwrap();
    let mut args = Context::new(1, Some(owner));
    args.push(0, tag::INT).unwrap();
    args.push64(scout, 0x84).unwrap();
    args.push64(player, 0x84).unwrap();
    args.push(owner, tag::REF).unwrap();
    args.push(inventory, tag::REF).unwrap();
    assert_eq!(vm.call_ifun(&mut args, 0x1ab4, FunctionId(0x1ab40004)), InterpStatus::Terminated);
    let mut kind = Context::new(2, Some(owner));
    let scout_ref = host.instance(scout).unwrap();
    kind.push(0, tag::INT).unwrap();
    kind.push(scout_ref, tag::REF).unwrap();
    assert_eq!(host.vm_mut().call_ifun(&mut kind, scout_class, FunctionId(0x1a920063)), InterpStatus::Terminated);
    let input = json!({"command":"give_item","id":tool.to_string(),"target":scout.to_string(),"from":2,"quantity":1,"recipient_type":kind.data[0]});
    let ClientEvent::Interp { arguments, .. } = world_item_request(&input, player).unwrap() else { panic!("move event") };
    let PackValue::Reference(wire) = unpack_values(&arguments).unwrap().remove(0) else { panic!("move descriptor") };
    let d = InvMoveDesc::from_reference(&wire).unwrap();
    assert_eq!(kind.data[0], 0x2004f);
    let PackedEntry::Heap {object,..}=&wire.entries[0] else { panic!("move heap") };
    assert_eq!((object.slots[15],object.tags[15]),(kind.data[0],4));
    assert_eq!(d.move_type(), args.data[0], "realm script's player-to-Scout direction");
    assert_eq!((d.item(), d.from(), d.from_slot(), d.target(), d.target_slot(), d.quantity()), (tool, player, 2, scout, 0, 1));
}

#[test]
#[ignore = "Requires AC2_BULK_DAT with a reviewed native client DAT set"]
fn single_corpse_pickup_uses_item_and_server_classifies_the_move() {
    use ac2_script::{data::DatScriptData, host::ScriptHost, vm::{Context,FunctionId,InitState,InterpStatus,Program,tag}};
    use std::sync::Arc;
    let directory = std::env::var("AC2_BULK_DAT").unwrap();
    let dataset = ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(&directory)).unwrap();
    let store = ac2_db::ResourceStore::new(dataset.clone());
    let library = ac2_script::load_wlib(&store, ac2_core::DataId::new(ac2_script::LEGIONS_WLIB_DID)).unwrap().unwrap();
    let mut host = ScriptHost::new(Arc::new(Program::from_stream(&library.stream)), Box::new(DatScriptData::new(dataset, store)));
    let player = 0x2000000000000456;
    let corpse = 0x8000000000000123;
    let chest = corpse + 100;
    for (id, package, kind) in [(player, 0x1aa4, 0x1f), (corpse, 0x182, legions_server_double::CORPSE_WEENIE_TYPE),
        (chest, 3723, 0x103), (chest+1, 3723, 0x20103)] {
        assert!(host.create_weenie(id, package, 0));
        host.set_qualities(id, Default::default());
        host.qualities_mut(id).unwrap().set(0x14, &QualityValue::Int(kind));
    }
    host.set_player(player);
    // DirectiveMoveItem asks CInventorySystem to classify both objects before setting the descriptor direction.
    let owner = host.instance(player).unwrap();
    let vm = host.vm_mut();
    let inventory = vm.allocate_package(0x1ab4,InitState::UseWState,false).unwrap();
    for source in [corpse,chest,chest+1] {
        let mut ctx = Context::new(1,Some(owner));
        ctx.push(0,tag::INT).unwrap();
        ctx.push64(player,0x84).unwrap();
        ctx.push64(source,0x84).unwrap();
        ctx.push(owner,tag::REF).unwrap();
        ctx.push(inventory,tag::REF).unwrap();
        let status = vm.call_ifun(&mut ctx, 0x1ab4, FunctionId(0x1ab40004));
        assert_eq!(status, InterpStatus::Terminated, "{:?}", vm.last_fault);
        assert_eq!(ctx.data[0],20,"DAT container-to-player direction for {source:x}");
    }

    let item = corpse + 1;
    let request = use_item(player, item, 0);
    let ClientEvent::Interp { function, arguments, .. } = request else { panic!("Use item event") };
    assert_eq!(function, 0x82160016);
    let PackValue::Reference(reference) = unpack_values(&arguments).unwrap().remove(0)
        else { panic!("Usage descriptor") };
    assert_eq!(UsageDesc::from_reference(&reference).unwrap(), UsageDesc::new(player,item,0));
}

#[test]
#[ignore = "Requires AC2_BULK_DAT with a reviewed native client DAT set"]
fn native_target_stop_and_corpse_commands_match_player_interface() {
    use ac2_script::{data::DatScriptData, host::{IFunArg, ScriptHost}, vm::{InterpStatus, Program}};
    use std::sync::Arc;

    let directory = std::env::var("AC2_BULK_DAT").unwrap();
    let profile = ScriptProfile::load(&directory).unwrap();
    // Exported client UI methods, ordered as StopAttacking, TakeAll, TransmuteAll.
    let methods = match profile {
        ScriptProfile::Legions => [0x00b40104, 0x00b400e8, 0x00b400ea],
        ScriptProfile::Icefire => [0x00b400cf, 0x00b400eb, 0x00b400ec],
    };
    let dataset = ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(directory)).unwrap();
    let store = ac2_db::ResourceStore::new(dataset.clone());
    let library = ac2_script::load_wlib(&store, ac2_core::DataId::new(ac2_script::LEGIONS_WLIB_DID))
        .unwrap().unwrap();
    let mut host = ScriptHost::new(Arc::new(Program::from_stream(&library.stream)),
        Box::new(DatScriptData::new(dataset, store)));
    let player = 0x2000000000000456;
    let target = 0x8000000000000123;
    assert!(host.create_weenie(player, 0x1aa4, 0));
    host.set_player(player);
    assert!(host.create_weenie(target, 0x182, 0)); // Retail Corpse
    host.set_qualities(player, Default::default());
    host.set_qualities(target, Default::default());
    host.qualities_mut(target).unwrap().set(0x14, &QualityValue::Int(legions_server_double::CORPSE_WEENIE_TYPE));
    // Container::2B counts the two IID lists in the opened corpse. Set up the
    // inventory the server would have supplied before the user presses a button.
    let corpse = host.instance(target).unwrap();
    for (slot, items) in [(15, vec![target + 1]), (19, vec![])] {
        let vm = host.vm_mut();
        let list = vm.refs.create_native(ac2_script::native::ntype::L_LIST,
            ac2_script::native::NativeObject::List(ac2_script::native::ScriptList {wide:true, items}));
        let object = vm.refs.heap_mut(corpse).unwrap();
        object.slots[slot] = list;
        object.tags[slot] = ac2_script::vm::tag::REF;
    }
    // gmCWInterface::UseSelection on a world corpse first sends the ordinary item Use.
    let selected = host.call_ifun(player, 0x1aa4006a, &[IFunArg::Long(target)]).unwrap();
    assert_eq!(selected.outcome.status, InterpStatus::Terminated);
    host.take_server_calls(); // Selection and examination occur before double-click/use.
    let used = host.call_ifun(player, 0x00b40006, &[]).unwrap();
    assert_eq!(used.outcome.status, InterpStatus::Terminated, "{:?}", used.outcome);
    let calls = host.take_server_calls();
    assert_eq!(calls.len(), 1, "UseSelection on a corpse");
    assert_call(use_item(player, target, 0), &json!({"function":calls[0].function,
        "arguments":pack_values(&calls[0].args), "encrypted":calls[0].encrypt}));

    // gmExternalContainerUI closes via gmCWInterface::UpdateOpen(player, false).
    // Exercise both branches on an external container in the installed DAT's VM.
    let container = target + 2;
    assert!(host.create_weenie(container, 0x1aa6, 0)); // CContainer
    for (open, request) in [(true, ScriptRequest::OpenContainer(container)),
                            (false, ScriptRequest::CloseContainer(container))] {
        let args = [IFunArg::Long(player), IFunArg::Int(u32::from(open))];
        let result = host.call_ifun(container, 0x00b4006c, &args).unwrap();
        assert_eq!(result.outcome.status, InterpStatus::Terminated, "{:?}", result.outcome);
        assert!(result.outcome.fault.is_none(), "{:?}", result.outcome);
        let calls = host.take_server_calls();
        assert_eq!(calls.len(), 1, "UpdateOpen({open})");
        let native = &calls[0];
        assert_call(request.to_event(), &json!({"function":native.function,
            "arguments":pack_values(&native.args), "encrypted":native.encrypt}));
    }

    let requests = [profile.stop_target(target), profile.request(target, player, false),
        profile.request(target, player, true)];
    for (method, request) in methods.into_iter().zip(requests) {
        let result = host.call_ifun(player, method, &[IFunArg::Long(target)]).unwrap();
        assert_eq!(result.outcome.status, InterpStatus::Terminated, "method {method:x}: {:?}", result.outcome);
        assert!(result.outcome.fault.is_none(), "method {method:x}: {:?}", result.outcome);
        let calls = host.take_server_calls();
        assert_eq!(calls.len(), 1, "method {method:x}: expected one outbound message, retval {}, notices {:?}, dropped {:?}", result.retval,host.take_notices(),host.take_dropped());
        let native = &calls[0];
        assert_call(request, &json!({"function":native.function, "encrypted":native.encrypt,
            "arguments":pack_values(&native.args)}));
    }
}

#[test]
#[ignore = "Set AC2_HUMAN_INTRO_REPLAY using Network/prepare_human_intro_replay.py"]
fn recorded_human_intro_matches_pickup_gift_glyph_and_exit() {
    let fixture = oracle("AC2_HUMAN_INTRO_REPLAY");
    let wire = |key: &str| -> Vec<u8> { serde_json::from_value(fixture[key].clone()).unwrap() };
    let server = |key: &str| ServerEvent::decode(&wire(key), Build::Legions7160).unwrap();
    let event = |key: &str, kind: &str| {
        events::SelectionReturn::default().convert(server(key)).into_iter()
            .find(|v| v["event"] == kind).unwrap_or_else(|| panic!("{key}: expected {kind}"))
    };
    let object = |key: &str, template: u32| {
        let v = event(key, "object");
        assert_eq!(v["entity"], template, "{key}");
        id(&v, "id").unwrap()
    };
    let request = |key: &str, actual: ClientEvent| {
        let b = wire(key);
        assert_eq!(&b[..4], &0x10053u32.to_le_bytes(), "{key}: client call");
        assert_eq!(u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize, b.len()-12);
        assert_call(actual, &json!({"function":u32::from_le_bytes(b[4..8].try_into().unwrap()),
            "arguments":&b[12..], "encrypted":false}));
    };
    let phase = |key: &str, expected: u32, status: u32| {
        let v = event(key, "quests");
        let q = &v["items"][0];
        assert_eq!(q["id"], 0x40000088, "{key}");
        assert_eq!(q["phase"], expected, "{key}");
        assert_eq!(q["status"], status, "{key}");
    };
    for (key, credits) in [("scout_skill_credit", 1), ("advance_skill_credit", 2)] {
        let update = event(key, "skills");
        assert_eq!(update["credits"], credits);
        assert_eq!(update["replace"], false);
        assert_eq!(update["items"], json!([]));
    }
    let underway = 0x10000000;
    let digger = object("digger", 0x470023b3);
    let scout = object("scout", 0x47002e03);
    let tool = object("tool", 0x47001af1);
    let glyph = object("glyph", 0x47001aed);
    let portal = object("portal", 0x47001ce8);
    let shard = object("shard", 0x47001bff);
    let player = id(&event("vault_landing", "position"), "id").unwrap();

    let transfer = |key: &str, item: u64, from: u64, to: u64| {
        let v = event(key, "inventory_acquired");
        assert_eq!(v["status"], 0, "{key}");
        assert_eq!(v["id"], item.to_string(), "{key}");
        assert_eq!(v["source_item"], item.to_string(), "{key}");
        assert_eq!(v["from"], from.to_string(), "{key}");
        assert_eq!(v["owner"], to.to_string(), "{key}");
        v["slot"].as_i64().unwrap()
    };
    let pickup = |corpse_key, open, contents, take, result, item: u64| {
        let corpse = object(corpse_key, 0x47000539);
        request(open, use_item(player, corpse, 0));
        let list = event(contents, "container_state");
        assert_eq!(list["open"], true);
        assert_eq!(list["status"], 0);
        assert_eq!(list["id"], corpse.to_string());
        let item_id = item.to_string();
        let _slot = list["items"].as_array().unwrap().iter()
            .position(|v| v.as_str() == Some(item_id.as_str())).expect("Contained quest item");
        request(take, use_item(player, item, 0));
        transfer(result, item, corpse, player)
    };

    phase("hunt", 3, underway);
    let corpse = event("corpse", "object");
    assert_ne!(corpse["id"], digger.to_string());
    assert_eq!(corpse["placement"]["cell"], 0x0298010b);
    assert_eq!(corpse["name"]["variables"][0]["text"]["table"], 0x25002501);
    assert_eq!(event("remove_digger", "remove")["id"], digger.to_string());
    let close_window = |id: u64, send: &str, reply: &str| {
        let (queue, message) = ScriptRequest::CloseContainer(id).to_event().encode();
        assert_eq!(queue, 3);
        assert_eq!(message, wire(send), "{send}: full close request");
        let state = event(reply, "container_state");
        assert_eq!(state["id"], id.to_string(), "{reply}");
        assert_eq!(state["open"], false);
        assert_eq!(state["status"], 0);
    };
    if fixture.get("older_open").is_some() {
        let older_player = id(&event("older_player", "position"), "id").unwrap();
        let contents = event("older_contents", "container_state");
        assert_eq!(contents["open"], true);
        assert_eq!(contents["status"], 0);
        let older_corpse = id(&contents, "id").unwrap();
        request("older_open", use_item(older_player, older_corpse, 0));
        close_window(older_corpse, "older_close", "older_closed");
    }
    let bag_slot = pickup("corpse", "open", "contents", "take", "pickup_result", tool);
    close_window(id(&corpse, "id").unwrap(), "close", "closed");
    phase("hand_in_objective", 4, underway);
    let gift = json!({"command":"give_item", "id":tool.to_string(), "target":scout.to_string(),
        "from":bag_slot, "quantity":1, "recipient_type":0x2004f});
    request("give", world_item_request(&gift, player).unwrap());
    transfer("gift_result", tool, player, scout);
    let reply = event("scout_reply", "chat");
    assert_eq!(reply["format"], "tell");
    assert_eq!(reply["speaker_id"],scout.to_string());
    assert_eq!(reply["text"]["table"], 0x25002884);
    assert_eq!(reply["text"]["key"], 0x11ded2d4);
    let mut rewards = std::collections::HashSet::new();
    for key in ["reward_one", "reward_two", "reward_three"] {
        let reward = id(&event(key, "inventory_acquired"), "id").unwrap();
        transfer(key, reward, scout, player);
        assert!(rewards.insert(reward));
    }
    phase("sentinel_objective", 5, underway);
    pickup("sentinel_corpse", "open_sentinel", "sentinel_contents", "take_glyph", "glyph_acquired", glyph);
    close_window(object("sentinel_corpse", 0x47000539), "close_sentinel", "sentinel_closed");
    phase("portal_objective", 6, underway);
    request("use_glyph", use_item(player, glyph, portal));
    assert_eq!(event("vault_landing", "position")["cell"], 0x0298014d);
    assert_eq!(event("remove_glyph", "inventory_remove")["id"], glyph.to_string());
    phase("advance_scout_objective", 7, underway);
    let advance = object("advance_scout", 0x47002e01);
    request("talk_to_advance_scout", use_item(player, advance, 0));
    phase("shard_objective", 8, underway);
    request("use_shard", use_item(player, shard, 0));
    for (key, item, target) in [("glyph_result", glyph, portal), ("shard_result", shard, 0)] {
        let ServerEvent::Interp { function, arguments, .. } = server(key) else { panic!("{key}") };
        let Some(Ok(ScriptMessage::UsageDone(result))) = ScriptMessage::decode(function, &arguments)
            else { panic!("{key}: missing use result") };
        assert_eq!((result.user, result.item, result.target, result.error), (player, item, target, 0));
    }
    let mut scenes = story_scenes::StoryScenes::default();
    let story = scenes.receive(&server("story")).unwrap();
    assert_eq!(story["scenes"][0]["id"], 0x40000021);
    request("story_done", scenes.finished(0x40000021).unwrap());
    let arrival = event("outdoor_landing", "position");
    assert_eq!(arrival["id"], player.to_string());
    assert_eq!(arrival["cell"], 0x75b90031);
    phase("completed", 0, 0x30000000);
}

#[test]
#[ignore = "Set AC2_INVENTORY_REPLAY to the output of Network/prepare_inventory_replay.py"]
fn recorded_inventory_requests_and_bulk_results() {
    let recording = oracle("AC2_INVENTORY_REPLAY");
    let mut checked = 0;
    for case in recording["cases"].as_array().unwrap() {
        let b: Vec<u8> = serde_json::from_value(case["wire"].clone()).unwrap();
        let word = |i:usize| u32::from_le_bytes(b[i..i+4].try_into().unwrap());
        let function = word(4);
        if function == 0x820e000c {
            let id=u64::from_le_bytes(b[16..24].try_into().unwrap());
            let (_,actual)=ScriptRequest::CloseContainer(id).to_event().encode();
            assert_eq!(actual,b,"{}:{}",case["capture"],case["ordinal"]);
            checked+=1;
            continue;
        }
        let values = unpack_values(&b[12..]).unwrap();
        let [PackValue::Reference(r)] = values.as_slice() else {panic!("expected inventory descriptor")};
        let PackedEntry::Heap{object,..} = &r.entries[0] else {panic!("descriptor root")};
        let iid = |i:usize| u64::from(object.slots[i]) | (u64::from(object.slots[i+1]) << 32);
        let actual = if function == 0x820e0049 {
            reorganize_item(InvMoveDesc::new(iid(44),iid(16),object.slots[39] as i32,
                iid(2),object.slots[11] as i32,object.slots[26] as i32))
        } else if function == 0x820e0036 && object.slots[12] == 20 {
            let cmd = json!({"id":iid(44).to_string(), "container":iid(16).to_string(),
                "from":object.slots[39], "quantity":object.slots[26], "to":object.slots[11],
                "recipient_type":object.slots[15]});
            chest_withdraw_request(&cmd,iid(2)).unwrap()
        } else if function == 0x820e0036 {
            let mut cmd = json!({"command":match object.slots[12] {33=>"drop_item",34=>"deposit_item",36=>"give_item",_=>panic!("unrecognized direction")},
                "id":iid(44).to_string(),"from":object.slots[39],"quantity":object.slots[26],
                "target":iid(2).to_string(),"to":object.slots[11]});
            if object.tags[15]==4 {cmd["recipient_type"]=json!(object.slots[15]);}
            world_item_request(&cmd,iid(16)).unwrap()
        } else {
            let (profile,transmute) = match object.pkg_id {
                0x20ef=>(ScriptProfile::Legions,false), 0x234b=>(ScriptProfile::Legions,true),
                0x1b58=>(ScriptProfile::Icefire,false), 0x1b59=>(ScriptProfile::Icefire,true),
                other=>panic!("Unreviewed bulk package {other:x}"),
            };
            let (container,player) = if transmute {(iid(8),iid(13))} else {(iid(6),iid(12))};
            if word(0)==0x10066 {
                let event=profile.decode(function,&b[12..]).expect("captured completion selector");
                assert_eq!(event["event"],"inventory_bulk","{}:{}",case["capture"],case["ordinal"]);
                assert_eq!(event["detail"],object.slots[0]);
                assert_eq!(event["owner"],player.to_string());
                assert_eq!(event["id"],container.to_string());
                assert_eq!(event["status"],object.slots[if transmute {7} else {5}]);
                assert_eq!(event.get("gold").and_then(|v|v.as_u64()),transmute.then_some(u64::from(object.slots[4])));
                for (key,slot) in [("items",if transmute {2} else {11}),("remaining",if transmute {10} else {8})] {
                    let handle=object.slots[slot];
                    let mut ids=Vec::new();
                    if handle!=u32::MAX {
                        let index=r.ids.iter().position(|id|*id==handle).expect("captured list handle");
                        let PackedEntry::Heap{object,..}=&r.entries[index] else {panic!("expected heap list")};
                        let Some(NativeObject::List(list))=&object.native else {panic!("expected native list")};
                        ids.extend(list.items.iter().map(u64::to_string));
                    }
                    assert_eq!(event[key],json!(ids),"{}:{} {key}",case["capture"],case["ordinal"]);
                }
                checked+=1;
                continue;
            }
            profile.request(container,player,transmute)
        };
        assert_call(actual,&json!({"function":function,"encrypted":false,"arguments":&b[12..]}));
        checked+=1;
    }
    assert!(checked>0);
    println!("Compared {checked} captured inventory requests and replies");
}

#[test]
#[ignore = "Set AC2_PACK_REPLAY to captured player-load messages with expected per-pack counts"]
fn captured_player_pack_layouts() {
    for case in oracle("AC2_PACK_REPLAY").as_array().unwrap() {
        let arguments=serde_json::from_value(case["arguments"].clone()).unwrap();
        let events=crate::events::SelectionReturn::default().convert(ServerEvent::Interp{function:0x82120027,arguments,object:None});
        let bag=events.iter().find(|e|e["event"]=="inventory").expect("client decoded player inventory");
        assert_eq!(bag["segments"],case["segments"]);
        let used:usize=case["segments"].as_array().unwrap().iter().map(|s|s[1].as_u64().unwrap() as usize).sum();
        assert_eq!(bag["items"].as_array().unwrap().len(),used);
    }
}
