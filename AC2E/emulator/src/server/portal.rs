//! Four retail object-portal captures show the same two avatar effects and the
//! portal's Activate effect, a roughly 1.5 s departure, then StopFX(Enter_World)
//! when the owner acknowledges that the destination is rendered.
use super::*;
use crate::combat_visual::ENTER_WORLD_FX;
use crate::scene::{Delivery, Scene};

const PORTAL_USE: u32 = 0x410004fa;
const ACTIVATE: u32 = 0x41000044;
const TRANSIT_FLAG: u32 = 0x8212001f;
const ENTER_SPACE: u32 = 0x82120020;
const MOVEMENT_LOCK: u32 = 0x82120021;
const EXIT_SPACE: u32 = 0x8212001b;

fn flag(function: u32, active: bool) -> io::Result<Vec<u8>> {
    script::private_call(function, &script::integer(u32::from(active))).map_err(other)
}

fn space(function: u32) -> io::Result<Vec<u8>> {
    // Tag 4 is PackLFloat. All four recorded portals pass a double of zero.
    let mut arguments = 4u32.to_le_bytes().to_vec();
    arguments.extend(0f64.to_le_bytes());
    script::private_call(function, &arguments).map_err(other)
}

pub(super) fn exit_space() -> io::Result<Vec<Vec<u8>>> {
    Ok(vec![space(EXIT_SPACE)?, flag(TRANSIT_FLAG, false)?])
}

pub(super) enum Passage {
    Route { route: crate::portals::Route, distance: f32 },
    Glyph { item: u64, completion: Vec<u8> },
}

pub(super) enum Transit {
    ActivatingShard { character: u64, instance: u16, target: u64, passage: Passage, due: u64 },
    Departing { character: u64, instance: u16, target: u64, passage: Passage, due: u64 },
    AwaitingScene { character: u64, instance: u16 },
}

pub(super) fn begin(
    peer: &mut Peer, character: u64, instance: u16, target: u64, passage: Passage,
    scene: &mut Scene, now: u64,
) -> io::Result<Vec<Delivery>> {
    if peer.portal.is_some() || peer.recall.is_some() || peer.pending_skill.is_some() || peer.item_motion.is_some() {
        return Err(invalid("Wait for your current action to finish before using a portal."));
    }
    // Prepare the independent portal visual first; if the target disappeared,
    // publishing nothing leaves the avatar and its visual stamp untouched.
    let activation = scene.content_effect(target, ACTIVATE)?;
    if crate::starters::shard_route(target).is_some() || matches!(target,crate::sundering::SHARD | crate::warder_missions::SHARD) {
        // Recorded shards play Activate for ten seconds before Act starts.
        peer.portal = Some(Transit::ActivatingShard { character, instance, target, passage, due: now.saturating_add(10_000) });
        return Ok(activation);
    }
    let mut events = depart(peer, character, instance, target, passage, scene, now, false)?;
    events.extend(activation);
    Ok(events)
}

// January 16 #15846–15881. The Miller returns the map inside portal
// space. There is no Activate on the NPC, no shard cutscene and no
// change of durable ownership. Only the character position changes.
pub(super) fn miller_survey(
    peer: &mut Peer, gift: &crate::inventory_request::GiveRequest,
    metadata: crate::inventory_request::Metadata, store: &mut Store, scene: &mut Scene,
    encounters: &mut Option<crate::encounters::Encounters>,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>, now: u64,
) -> io::Result<Vec<Delivery>> {
    if peer.portal.is_some() || peer.recall.is_some() || peer.pending_skill.is_some() || peer.item_motion.is_some() {
        return Err(invalid("Finish your current action before using the Miller's portal."));
    }
    let character = gift.owner;
    let saved = &store.characters[&character];
    let instance = saved.instance;
    let destination = Placement {
        cell: 0x8fb40015, coordinates: [40.4, 81., 108.54505], heading: 0x86,
    };
    let geometry = bootstrap.as_mut().and_then(|b| b.geometry.as_mut())
        .ok_or_else(|| invalid("The survey route needs world geometry."))?;
    if !geometry.dry_ground(destination) || !geometry.body_fits(destination, 0.3, 1.8) {
        return Err(invalid("The survey landing is blocked. Use the map to travel on foot."));
    }
    let prepared = prepare_forced_move(peer, character, destination, scene, bootstrap)?;
    let line = if crate::data_profile::unconverted_7230() && saved.creation.is_some() {
        crate::exploration_quests::tell(saved, gift.recipient, 0x250016aa, 0xe3800d93)?
    } else {
        crate::interaction::speech(gift.recipient, "Miller of Kehan", "I'll send you toward the quarry. Keep your map.").map_err(other)?
    };
    let (next, stamp) = peer.emotes.next_visual(instance).map_err(other)?;
    let mut events = vec![
        gift.completion(crate::windmill::MAP, metadata).map_err(other)?, line,
        flag(TRANSIT_FLAG, true)?, flag(MOVEMENT_LOCK, true)?, space(ENTER_SPACE)?,
        crate::combat_visual::effect(character, instance, stamp, ENTER_WORLD_FX).map_err(other)?,
        gift.returned_map(metadata).map_err(other)?,
    ];
    events.extend(exit_space()?);
    events.push(prepared.wire);
    peer.validate_scene_batch(&events)?;
    store.relocate(&peer.session.account, character, destination)?;
    if let Some(runtime) = encounters { runtime.stop(character); }
    scene.save_visual_stamp(character, stamp).map_err(other)?;
    peer.emotes = next;
    let updates = scene.update(character, prepared.motion.position_stamp, &prepared.update).map_err(other)?;
    peer.motion = Some(prepared.motion);
    peer.target = None;
    peer.last_world_use_ms = Some(now);
    peer.entering_world_fx = false;
    peer.portal = Some(Transit::AwaitingScene { character, instance });
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}

pub(super) fn award_scene(id: u32) -> io::Result<Vec<u8>> {
    let mut act = script::integer(0);
    act.extend(script::integer(1));
    act.extend(script::integer(id));
    script::private_call(0x82130023, &act).map_err(other)
}

fn depart(peer: &mut Peer, character: u64, instance: u16, target: u64, passage: Passage,
          scene: &mut Scene, now: u64, shard: bool) -> io::Result<Vec<Delivery>> {
    let mut notices = Vec::new();
    if shard {
        let menhir;
        let (scene_id, story) = if target == crate::sundering::SHARD {
            (crate::sundering::SCENE, peer.sundering_story.as_deref().ok_or_else(|| other("missing Sundering scene"))?)
        } else if target == crate::warder_missions::SHARD {
            (crate::warder_missions::SCENE, peer.esper_story.as_deref().ok_or_else(|| other("missing Esper scene"))?)
        } else {
            menhir = crate::ui::menhir_story();
            (0x40000021, menhir.as_slice())
        };
        notices.push(award_scene(scene_id)?);
        notices.push(flag(MOVEMENT_LOCK, true)?);
        notices.push(flag(TRANSIT_FLAG, true)?);
        notices.push(script::private_call(0x82130021, story).map_err(other)?);
    }
    if shard || matches!(target, crate::sundering::SECURITY | crate::sundering::RETURN) {
        let mut args = script::localized(0x25000014, 0xade9426f).map_err(other)?;
        args.extend(script::integer(8));
        notices.push(script::private_call(script::CHAT_STRING, &args).map_err(other)?);
    }
    notices.extend([flag(TRANSIT_FLAG, true)?, flag(MOVEMENT_LOCK, true)?, space(ENTER_SPACE)?]);
    peer.queue_ordered_batch(notices)?;
    let mut events = Vec::new();
    if shard {
        events.extend(player_fx(peer, scene, character, instance, 0x4100000f));
        events.extend(player_fx(peer, scene, character, instance, 0x8100028e));
    }
    events.extend(player_fx(peer, scene, character, instance, PORTAL_USE));
    events.extend(player_fx(peer, scene, character, instance, ENTER_WORLD_FX));
    peer.entering_world_fx = false;
    peer.portal = Some(Transit::Departing { character, instance, target, passage, due: now.saturating_add(1500) });
    Ok(events)
}

pub(super) fn tick(
    peer: &mut Peer, store: &mut Store, scene: &mut Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    encounters: &mut Option<crate::encounters::Encounters>, bootstrap: &mut Option<crate::bootstrap::Bootstrap>,
    now: u64,
) -> io::Result<Vec<Delivery>> {
    if !matches!(peer.portal.as_ref(), Some(Transit::ActivatingShard { due, .. } | Transit::Departing { due, .. }) if now >= *due) {
        return Ok(Vec::new());
    }
    let (activating, character, instance, target, passage) = match peer.portal.take() {
        Some(Transit::ActivatingShard { character, instance, target, passage, .. }) => (true, character, instance, target, passage),
        Some(Transit::Departing { character, instance, target, passage, .. }) => (false, character, instance, target, passage),
        _ => unreachable!(),
    };
    if peer.session.phase != (Phase::InWorld { character })
        || !store.characters.get(&character).is_some_and(|s| s.instance == instance) {
        return Ok(Vec::new());
    }
    if activating {
        let radius = crate::starters::use_radius(target);
        if peer.combat || !store.characters[&character].progression.alive()
            || !scene.combat_distance(character, target).is_some_and(|d| d <= radius) {
            peer.queue_ordered_batch(vec![script::chat("Menhir Shard activation interrupted.", 1).map_err(other)?])?;
            return Ok(Vec::new());
        }
        return depart(peer, character, instance, target, passage, scene, now, true);
    }
    let result = if peer.combat || !store.characters[&character].progression.alive() {
        Err(invalid("Portal travel interrupted."))
    } else {
        match passage {
            Passage::Route { route, distance } =>
                finish_portal(peer, character, target, route, distance, store, scene, encounters, bootstrap, now),
            Passage::Glyph { item, completion } =>
                finish_shelter_glyph(peer, character, item, target, completion, store, scene, metadata, encounters, bootstrap, now),
        }
    };
    match result {
        Ok(events) => {
            peer.portal = Some(Transit::AwaitingScene { character, instance });
            Ok(events)
        }
        Err(error) => {
            let mut messages = exit_space()?;
            messages.push(flag(MOVEMENT_LOCK, false)?);
            messages.push(script::chat(&error.to_string(), 1).map_err(other)?);
            peer.queue_ordered_batch(messages)?;
            Ok(player_fx_action(peer, scene, character, instance, ENTER_WORLD_FX, true))
        }
    }
}

pub(super) fn scene_ready(peer: &mut Peer, owner: u64, scene: &mut Scene) -> io::Result<Vec<Delivery>> {
    match peer.portal {
        Some(Transit::AwaitingScene { character, instance }) if character == owner => {
            peer.queue_ordered_batch(vec![flag(MOVEMENT_LOCK, false)?])?;
            peer.portal = None;
            Ok(player_fx_action(peer, scene, character, instance, ENTER_WORLD_FX, true))
        }
        _ => Ok(Vec::new()),
    }
}
