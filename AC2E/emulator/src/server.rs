//! Single-owner UDP runtime: every session mutation is serialized through one loop.
use crate::{
    movement::{Motion, Placement},
    script,
    state::{Phase, Session},
    store::Store,
    transport::Transport,
    wire::{self, Header},
    world,
};
use crate::lessons::islands;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    net::{SocketAddr, UdpSocket},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

pub struct Config {
    pub bind: SocketAddr,
    pub account: String,
    pub data: PathBuf,
    pub run_seconds: Option<u64>,
    pub visual_did: Option<u32>,
    pub game_data: Option<PathBuf>,
    pub initialize_ui: bool,
    pub lifestones: bool,
    pub portals: bool,
    pub map_travel: bool,
    pub content: Option<PathBuf>,
    pub encounters: Option<PathBuf>,
    /// Operator world-builder placements added on top of `content`.
    pub content_overlay: Option<PathBuf>,
    /// Operator creature stats, behaviour, loot, patrol and spawn-group rules.
    pub world_rules: Option<PathBuf>,
    /// Loopback address for live world editing (needs `content_overlay`).
    pub admin_bind: Option<SocketAddr>,
}
mod item_motion;
mod cast_stance;
mod recall;
mod portal;
mod logout;
mod specialties;
#[cfg(test)]
mod attack_tests;
struct Peer {
    client_version: String,
    session: Session,
    transport: Transport,
    connect_packet: Vec<u8>,
    login_proof: String,
    id: u16,
    iteration: u16,
    blob: u32,
    selection_pending: Option<Vec<u8>>,
    logout_pending: Option<logout::Pending>,
    ordered_stamp: u16,
    motion: Option<Motion>,
    entering_world_fx: bool,
    esper_story: Option<Arc<[u8]>>,
    sundering_story: Option<Arc<[u8]>>,
    drudge_intro: Option<(u64, Arc<[u8]>)>,
    portal: Option<portal::Transit>,
    target: Option<u64>,
    combat: bool,
    pending_skill: Option<(u32,u32)>, // Native request counter and maneuver.
    recall: Option<recall::Pending>,
    emotes: crate::emotes::State,
    last_chat_ms: Option<u64>,
    area_healing: bool,
    offensive_area: bool,
    binding_target: Option<u64>,
    last_inventory_ms: Option<u64>,
    warder_credit: Vec<(u64,crate::warder_missions::Credit)>,
    book_view: Option<(u64,u64)>,
    potion_view: Option<(u64,u64)>,
    mill_bearing: Option<crate::windmill::Bearing>,
    item_motion: Option<item_motion::Pending>,
    last_examine_ms: Option<u64>,
    last_world_use_ms: Option<u64>,
    last_npc_dialogue_ms: Option<u64>,
    guide_page: usize,
    npc_dialogue: crate::npc_dialogue::Cursor,
    merchant_open_ms: Option<u64>,
    last_shop_refresh_ms: Option<u64>,
    native_shop: Option<crate::merchants::Shop>,
    unhandled_scripts: BTreeSet<u32>,
    scene_outbox: VecDeque<(Arc<[u8]>, bool)>,
    scene_bytes: usize,
    effects: crate::effects::Strip,
    obelisk_speed: bool,
    last_time_sync_ms: u64,
}
#[derive(Default)]
struct Counters {
    received: u64,
    rejected: u64,
    logins: u64,
    connected: u64,
    events: u64,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}
fn other(e: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{e:?}"))
}

impl Peer {
    fn expansion_story(&self, args: &[u8]) -> Option<&[u8]> {
        if args.get(28..32) == Some(&crate::warder_missions::SCENE.to_le_bytes()) {
            return self.esper_story.as_deref();
        }
        self.drudge_intro.as_ref().map(|(_, story)| story.as_ref()).or(self.sundering_story.as_deref())
    }

    // Only called after checking the whole A4 receipt. A skip can race
    // logout because the native scene graph spans several datagrams.
    fn finish_story(&mut self, store: &mut Store, character: u64, arguments: &[u8]) -> io::Result<()> {
        if self.drudge_intro.is_some() && arguments.get(28..32) == Some(&crate::drudge::SCENE.to_le_bytes()) {
            store.finish_drudge_intro(&self.session.account, character)?;
            self.drudge_intro = None;
        }
        Ok(())
    }

    /// Admit the completion before forgetting its request counter. A full
    /// outbox must not strand the client with an unfinishable pending skill.
    fn cancel_attack(&mut self, character: u64, encounters: &mut Option<crate::encounters::Encounters>) -> io::Result<()> {
        if let Some((request, _)) = self.pending_skill {
            self.queue_ordered_batch(vec![script::skill_finished(request).map_err(other)?])?;
            self.pending_skill = None;
        }
        if let Some(runtime) = encounters { runtime.stop(character); }
        Ok(())
    }
    fn admit_npc_dialogue(&mut self, now: u64) -> io::Result<()> {
        if self.last_npc_dialogue_ms.is_some_and(|last| now.saturating_sub(last) < 1000) {
            return Err(invalid("Wait briefly before speaking again."));
        }
        self.last_npc_dialogue_ms = Some(now);
        Ok(())
    }

    fn clear_scene_outbox(&mut self) {
        self.scene_outbox.clear();
        self.scene_bytes = 0;
        self.effects = Default::default();
        self.obelisk_speed = false;
    }
    fn queue_scene(&mut self, data: Arc<[u8]>) -> io::Result<()> {
        let ordered = Self::scene_ordered(&data);
        self.queue_scene_as(data, ordered)
    }
    fn scene_ordered(data: &[u8]) -> bool {
        data.get(..4).is_some_and(|opcode| {
            matches!(
                u32::from_le_bytes(opcode.try_into().unwrap()),
                0x10058 | 0x100c2 | 0x10069
                    ..=0x10076 | 0x100d4 | 0x100d5 | 0x10066 | 0x100a8 | 0x10082 | 0x100b5 | crate::emotes::EVENT
            )
        })
    }
    fn queue_scene_as(&mut self, data: Arc<[u8]>, ordered: bool) -> io::Result<()> {
        if data.len() < 4
            || data.len() > 65536
            || self.scene_outbox.len() >= 1024
            || self.scene_bytes.saturating_add(data.len()) > 1024 * 1024
        {
            return Err(invalid("scene outbox limit"));
        }
        self.scene_bytes += data.len();
        self.scene_outbox.push_back((data, ordered));
        Ok(())
    }
    fn flush_scene(
        &mut self,
        socket: &UdpSocket,
        addr: &SocketAddr,
        now: Instant,
    ) -> io::Result<()> {
        if !matches!(
            self.session.phase,
            Phase::Entering { .. } | Phase::InWorld { .. }
        ) {
            self.clear_scene_outbox();
            return Ok(());
        }
        for _ in 0..32 {
            let Some((data, ordered)) = self.scene_outbox.front().cloned() else {
                break;
            };
            if !self.transport.send_available(data.len()).map_err(other)? {
                break;
            }
            let packets = self.send_world_event(&data, ordered, now)?;
            self.scene_outbox.pop_front();
            self.scene_bytes -= data.len();
            for packet in packets {
                socket.send_to(&packet, addr)?;
            }
        }
        Ok(())
    }
    /// Admit a dependent group completely before changing the outgoing queue.
    /// Fragment-window pressure is handled by flush_scene, without cloning
    /// transport/ISAAC history or requiring every event to fit in one send window.
    fn validate_scene_batch(&self, events: &[Vec<u8>]) -> io::Result<usize> {
        if events.iter().any(|event| !(4..=65536).contains(&event.len())) {
            return Err(invalid("scene batch message limit"));
        }
        self.validate_scene_space(events.len(), events.iter().map(Vec::len).sum())
    }
    fn validate_scene_space(&self, count: usize, bytes: usize) -> io::Result<usize> {
        // A full chest can produce four messages per sale plus two closing
        // messages. Only an empty queue may admit a batch larger than 1024.
        let limit = 1024.max(count.min(4 * crate::store::CHEST_ITEM_LIMIT + 2));
        if self.scene_outbox.len().saturating_add(count) > limit {
            return Err(invalid("scene batch event limit"));
        }
        self.scene_bytes.checked_add(bytes)
            .filter(|size| *size <= 1024 * 1024)
            .ok_or_else(|| invalid("scene batch byte limit"))
    }
    fn queue_event_batch(&mut self, events: Vec<Vec<u8>>) -> io::Result<()> {
        let total = self.validate_scene_batch(&events)?;
        self.scene_outbox.extend(events.into_iter().map(|data| {
            let ordered = Self::scene_ordered(&data);
            (Arc::from(data), ordered)
        }));
        self.scene_bytes = total;
        Ok(())
    }
    fn queue_ordered_batch(&mut self, events: Vec<Vec<u8>>) -> io::Result<()> {
        let count = events.len();
        self.queue_event_batch(events)?;
        for (_, ordered) in self.scene_outbox.iter_mut().rev().take(count) {
            *ordered = true;
        }
        Ok(())
    }
    fn send_world_event(
        &mut self,
        bytes: &[u8],
        ordered: bool,
        now: Instant,
    ) -> io::Result<Vec<Vec<u8>>> {
        if bytes.starts_with(&crate::room_chat::EVENT.to_le_bytes()) {
            return self.send_to_queue(4, bytes, now);
        }
        let blob = self
            .blob
            .checked_add(1)
            .ok_or_else(|| invalid("blob sequence exhausted"))?;
        let ordered_stamp = if ordered {
            self.ordered_stamp.wrapping_add(1)
        } else {
            self.ordered_stamp
        };
        let (namespace, stamp) = if ordered {
            (0x0100_0000u32, u32::from(ordered_stamp))
        } else {
            (0x0300_0000u32, blob & 0xffff)
        };
        let id = (u64::from(namespace | stamp) << 32) | u64::from(blob);
        let packets = self.transport.send(id, 1, bytes, now).map_err(other)?;
        self.blob = blob;
        self.ordered_stamp = ordered_stamp;
        Ok(packets)
    }
    fn send_event(&mut self, bytes: &[u8], now: Instant) -> io::Result<Vec<Vec<u8>>> {
        if matches!(
            self.session.phase,
            Phase::Entering { .. } | Phase::InWorld { .. }
        ) {
            self.send_world_event(bytes, true, now)
        } else {
            self.send_to_queue(1, bytes, now)
        }
    }
    fn send_to_queue(
        &mut self,
        queue: u16,
        bytes: &[u8],
        now: Instant,
    ) -> io::Result<Vec<Vec<u8>>> {
        let blob = self
            .blob
            .checked_add(1)
            .ok_or_else(|| invalid("blob sequence exhausted"))?;
        // 00494890 drops ordinary world events while NOT_IN_WORLD. Pre-world
        // messages need bit61 and unordered type3, with no player CBookKeep.
        let preworld = !matches!(
            self.session.phase,
            Phase::InWorld { .. } | Phase::Entering { .. }
        );
        // Chat has its own unordered queue; it must not consume or create a
        // hole in the ordered world CBookKeep sequence.
        let namespace = if preworld || queue == 4 { 0x2300_0000 } else { 0x0100_0000 };
        // Native client's CEventQueue is receive queue1; queue4 is its logon
        // chat queue and discards CharacterSet (0071fb10).
        // The upper ordering stamp is only 16 bits; the blob identifier is 32.
        // Long world sessions must still be able to return to selection.
        let id = (u64::from(namespace | (blob & 0xffff)) << 32) | u64::from(blob);
        let packets = self.transport.send(id, queue, bytes, now).map_err(other)?;
        self.blob = blob;
        Ok(packets)
    }
    fn control(&self, flag: u32, body: &[u8]) -> io::Result<Vec<u8>> {
        wire::encode_control_packet(
            Header {
                flags: flag,
                recipient: self.id,
                iteration: self.iteration,
                ..Default::default()
            },
            body,
            None,
        )
        .map_err(other)
    }
}

struct ForcedMove {
    motion: Motion,
    update: crate::movement::ClientPosition,
    wire: Vec<u8>,
}
fn prepare_forced_move(
    peer: &Peer,
    character: u64,
    destination: Placement,
    scene: &mut crate::scene::Scene,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>,
) -> io::Result<ForcedMove> {
    if scene.player_placement(character).is_none()
        || !bootstrap
            .as_mut()
            .is_some_and(|profile| profile.contains_cell(destination.cell))
    {
        return Err(invalid("Saved destination is not available in this world."));
    }
    scene.prepare_cell(destination.cell)?;
    let (motion, update) = peer
        .motion
        .as_ref()
        .ok_or_else(|| invalid("Missing player motion state."))?
        .teleported(destination)
        .map_err(other)?;
    let wire = crate::movement::server_position(
        character,
        motion.instance,
        motion.position_stamp,
        &update,
    )
    .map_err(other)?;
    Ok(ForcedMove {
        motion,
        update,
        wire,
    })
}
fn use_portal(
    peer: &mut Peer,
    character: u64,
    target: u64,
    route: crate::portals::Route,
    store: &Store,
    scene: &mut crate::scene::Scene,
    now_ms: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    if peer.combat || !saved.progression.alive() {
        return Err(invalid("Use a portal while alive and out of combat."));
    }
    if saved.progression.level().number < route.level {
        return Err(io::Error::other(format!(
            "This portal requires level {}.",
            route.level
        )));
    }
    let player = scene
        .player_placement(character)
        .ok_or_else(|| invalid("Player is not ready."))?;
    let portal = scene
        .examination_content(character, target)
        .ok_or_else(|| invalid("Portal is not visible."))?;
    // Outdoor subcell edges can run through the Ringway activation radius.
    // Preserve the same-room check for interiors and compare world distances.
    let same_room = player.cell == portal.placement.cell ||
        (player.cell & 0xffff <= 64 && portal.placement.cell & 0xffff <= 64);
    let radius = crate::starters::use_radius(target);
    let distance = player.distance(portal.placement).unwrap_or(f32::INFINITY);
    if !same_room || distance > radius {
        return Err(invalid(if radius == 5.0 { "Move within five meters of the Menhir Shard." }
            else { "Move within four meters of the portal." }));
    }
    saved.quests.missions.gate(target,&saved.inventory,crate::recovered_quests::now())?;
    if target == crate::sundering::PORTAL {
        return Err(invalid("Use the Sundering Glyph on this portal."));
    }
    if target == crate::sundering::SHARD {
        crate::sundering::exit(&saved.quests,&saved.progression,false)?;
    } else if matches!(target, crate::shelter::HUMAN_QUICK_EXIT | crate::shelter::EMPYREAN_QUICK_EXIT) {
        crate::shelter::check_quick_exit(&saved.quests)?;
    } else if crate::starters::shard_route(target).is_some() {
        crate::shelter::shard_exit(&saved.quests, &saved.progression)?;
    }
    if peer
        .last_world_use_ms
        .is_some_and(|last| now_ms.saturating_sub(last) < 5000)
    {
        return Err(invalid("Wait a few seconds before using a portal."));
    }
    portal::begin(peer, character, saved.instance, target,
        portal::Passage::Route { route, distance }, scene, now_ms)
}

fn finish_portal(
    peer: &mut Peer, character: u64, target: u64, route: crate::portals::Route, distance: f32,
    store: &mut Store, scene: &mut crate::scene::Scene,
    encounters: &mut Option<crate::encounters::Encounters>,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>, now_ms: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    let prepared = prepare_forced_move(peer, character, route.destination, scene, bootstrap)?;
    let mut events = portal::exit_space()?;
    events.extend([
        crate::ui::portal_used(character, target, route.destination, distance)
            .map_err(other)?,
        prepared.wire,
        script::private_call(script::COMBAT_STATE, &script::integer(0)).map_err(other)?,
    ]);
    let mut updates = Vec::new();
    let mut exit_stats = None;
    let mut retired = None;
    if target == crate::shelter::EMPYREAN_QUICK_EXIT {
        if let Some((item, _)) = crate::sundering::abandoned_item(&saved.quests, &saved.inventory)? {
            let instance = scene.inventory_instance(character, item).map_err(other)?;
            events.push(crate::item_services::removed(item).map_err(other)?);
            events.push(world::destroy_inventory_item(item, instance));
            retired = Some(item);
        }
    }
    let arrival_time = crate::recovered_quests::now();
    let reward = if target == crate::sundering::SHARD {
        Some(crate::sundering::arrive(&saved.quests, &saved.progression, arrival_time)?)
    } else if target == crate::shelter::EMPYREAN_QUICK_EXIT {
        Some(crate::sundering::exit(&saved.quests, &saved.progression, true)?)
    } else if target == crate::shelter::HUMAN_QUICK_EXIT {
        Some(crate::shelter::quick_exit(&saved.quests, &saved.progression)?)
    } else if crate::starters::shard_route(target).is_some() {
        Some(crate::shelter::arrive(&saved.quests, &saved.progression, target, arrival_time)?)
    } else { None };
    if let Some((quests, stats)) = reward {
        events.extend(quests.updates_since(&saved.quests).map_err(other)?);
        events.extend(stats.private_changes(&saved.progression));
        if saved.skills.available_credits(&stats) != saved.skills.available_credits(&saved.progression) {
            events.push(crate::ui::skill_counters(&saved.skills, &stats).map_err(other)?);
        }
        exit_stats = Some(stats);
    }
    if saved.quests.journey_phase() == 2 && crate::quests::is_training_portal(target) {
        events.extend(saved.quests.apply(&crate::quests::Command::Travelled).map_err(other)?.updates_since(&saved.quests).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.relocate_training_portal_at(&peer.session.account, character, route.destination, target, arrival_time)?;
    if let Some(item) = retired { scene.inventory_removed(character, item).map_err(other)?; }
    if let Some(stats) = exit_stats { updates.extend(scene.player_stats(character, &stats)); }
    if let Some(runtime) = encounters {
        runtime.stop(character);
    }
    updates.extend(scene.update(character, prepared.motion.position_stamp, &prepared.update).map_err(other)?);
    peer.motion = Some(prepared.motion);
    peer.target = None;
    peer.last_world_use_ms = Some(now_ms);
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}
fn map_travel_character(
    peer: &mut Peer, character: u64, destination: Placement, store: &mut Store,
    scene: &mut crate::scene::Scene, encounters: &mut Option<crate::encounters::Encounters>,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>, now_ms: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive() {
        return Err(invalid("Leave combat before map travel; the character must be alive."));
    }
    if peer.last_world_use_ms.is_some_and(|last| now_ms.saturating_sub(last) < 5000) {
        return Err(invalid("Wait a few seconds before traveling again."));
    }
    let prepared = prepare_forced_move(peer, character, destination, scene, bootstrap)?;
    let events = vec![prepared.wire, script::chat("Map travel accepted.", 1).map_err(other)?];
    peer.validate_scene_batch(&events)?;
    store.relocate(&peer.session.account, character, destination)?;
    if let Some(runtime) = encounters { runtime.stop(character); }
    let updates = scene.update(character, prepared.motion.position_stamp, &prepared.update).map_err(other)?;
    peer.motion = Some(prepared.motion);
    peer.target = None;
    peer.last_world_use_ms = Some(now_ms);
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}
fn finish_recall(
    peer: &mut Peer,
    character: u64,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    encounters: &mut Option<crate::encounters::Encounters>,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>,
    now_ms: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    if peer.combat || !saved.progression.alive() {
        return Err(invalid("Recall while alive and out of combat."));
    }
    let destination = saved
        .binding
        .ok_or_else(|| invalid("Bind to a lifestone before recalling."))?;
    let prepared = prepare_forced_move(peer, character, destination, scene, bootstrap)?;
    let mut events = vec![prepared.wire];
    if let Some(entry) = saved.skills.get(crate::skills::LIFESTONE_RECALL) {
        events
            .push(crate::ui::skill_update(crate::skills::LIFESTONE_RECALL, entry).map_err(other)?);
    }
    events.push(script::private_call(script::COMBAT_STATE, &script::integer(0)).map_err(other)?);
    peer.validate_scene_batch(&events)?;
    store.return_to_binding(&peer.session.account, character, false)?;
    if let Some(runtime) = encounters {
        runtime.stop(character);
    }
    let updates = scene
        .update(character, prepared.motion.position_stamp, &prepared.update)
        .map_err(other)?;
    peer.motion = Some(prepared.motion);
    peer.target = None;
    peer.last_world_use_ms = Some(now_ms);
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}
fn resurrect_character(
    peer: &mut Peer,
    character: u64,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    encounters: &mut Option<crate::encounters::Encounters>,
    lifestones: bool,
    bootstrap: &mut Option<crate::bootstrap::Bootstrap>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = store
        .characters
        .get(&character)
        .filter(|c| !c.deleted && c.account == peer.session.account)
        .ok_or_else(|| invalid("Character unavailable."))?;
    if saved.progression.alive() {
        return Err(invalid("You are already alive."));
    }
    let next = saved
        .progression
        .apply(&crate::progression::Command::Resurrect)
        .map_err(other)?;
    let forced = if lifestones {
        saved
            .binding
            .map(|destination| prepare_forced_move(peer, character, destination, scene, bootstrap))
            .transpose()?
    } else {
        None
    };
    let mut owner_events = next.private_updates();
    if let Some(prepared) = &forced {
        owner_events.push(prepared.wire.clone());
    }
    owner_events.push(crate::ui::lock_player(false).map_err(other)?);
    owner_events
        .push(script::private_call(script::COMBAT_STATE, &script::integer(0)).map_err(other)?);
    if let Some((request_id,_)) = peer.pending_skill {
        owner_events.push(script::skill_finished(request_id).map_err(other)?);
    }
    peer.validate_scene_batch(&owner_events)?;
    if forced.is_some() {
        store.return_to_binding(&peer.session.account, character, true)?;
    } else {
        store.progression_command(
            &peer.session.account,
            character,
            crate::progression::Command::Resurrect,
        )?;
    }
    if let Some(runtime) = encounters {
        runtime.stop(character);
    }
    peer.combat = false;
    peer.target = None;
    peer.pending_skill = None;
    let state = &store.characters[&character].progression;
    let mut updates = scene.player_stats(character, state);
    if let Some(prepared) = forced {
        updates.extend(
            scene
                .update(character, prepared.motion.position_stamp, &prepared.update)
                .map_err(other)?,
        );
        peer.motion = Some(prepared.motion);
    }
    peer.queue_ordered_batch(owner_events)?;
    Ok(updates)
}

fn inventory_spawn(
    item: &crate::inventory::Item,
    owner: u64,
    instance: u16,
    parent_instance: u16,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
) -> io::Result<Vec<u8>> {
    if let crate::inventory::Location::Equipped(slot) = item.location {
        if let Some(hand) = metadata
            .get(&item.definition)
            .and_then(|entry| *entry)
            .and_then(|entry| entry.equipment)
        {
            if let Some(socket) = hand.socket(item, slot) {
                return world::create_hand_item(
                    item,
                    owner,
                    instance,
                    parent_instance,
                    socket,
                )
                .map_err(other);
            }
        }
    }
    world::create_inventory_item(item, owner, instance).map_err(other)
}

fn examine_target(
    character: u64,
    target: u64,
    store: &Store,
    scene: &crate::scene::Scene,
    names: &crate::examination::Names,
    encounters: Option<&crate::encounters::Encounters>,
    loot: &crate::loot::Loot,
    now: u64,
) -> io::Result<Vec<u8>> {
    use crate::{
        examination::{self, Name},
        inventory::Location,
    };
    if let Some(player) = store
        .characters
        .get(&target)
        .filter(|player| !player.deleted && scene.can_observe(character, player.id))
    {
        let state = &player.progression;
        let mut lines = vec![
            format!("Level {}", state.level().number),
            format!("Health: {} / {}", state.health, state.max_health()),
            format!("Quest points: {}", state.quest_points),
        ];
        if let Some(creation)=&player.creation {
            lines.insert(0,match creation.race {1=>"Human",2=>"Lugian",4=>"Tumerok",8=>"Drudge",16=>"Empyrean",_=>"Player"}.into());
        }
        if !state.alive() {
            lines.push("Dead".to_owned());
        }
        if character == target {
            lines.extend([
                format!("Vigor: {} / {}", state.vigor, state.max_vigor()),
                format!("Experience: {}", state.xp),
                format!("Available experience: {}", state.available_xp),
                format!("Gold: {}", state.gold),
            ]);
            let protection=crate::order_cache::magic_defense(&player.inventory);
            if protection>0 {lines.push(format!("Preservation: +{protection} magic defense."));}
            if player.binding.is_some() {
                lines.push("Bound to a lifestone.".to_owned());
            }
            lines.push(format!("Available skill credits: {}",player.skills.available_credits(state)));
        }
        return examination::response(target, Name::Literal(player.name.clone()), &lines)
            .map_err(other);
    }
    if let Some(item) = store.characters[&character]
        .inventory
        .items()
        .find(|item| item.id == target)
    {
        let location = match item.location {
            Location::Equipped(0x40) => "Equipped in main hand.",
            Location::Equipped(0x80) => "Equipped in off hand.",
            Location::Equipped(_) => "Equipped.",
            Location::Bag(_) => "In your inventory.",
        };
        let mut lines=names.item_lines(item,location);
        let saved = &store.characters[&character];
        crate::armor_magic::describe_stacking(
            &saved.inventory, saved.creation.as_ref().map_or(1, |c| c.race), item, &mut lines,
        );
        if item.equipment_mask != 0 || crate::apparel::recovered_slot(item.definition,item.visual).is_some() {
            lines.push(match item.location {
                Location::Equipped(_) => "Double-click to remove.",
                Location::Bag(_) => "Double-click to equip.",
            }.into());
        }
        let profession=&store.characters[&character].professions;
        if let Some(job)=profession.1.jobs.get(&item.id){lines.push(job.guidance());}
        if let Some(tool)=crate::harvesting::tool(item.definition){lines.push(format!("Tool durability: {} / {}. Select a resource or corpse and double-click the tool.",tool.durability.saturating_sub(crate::harvesting::wear(profession,item)),tool.durability));}
        return names.instance_response(item, &lines).map_err(other);
    }
    let stored=scene.viewed_chest(character).and_then(|chest|store.chests.get(&chest))
        .and_then(|items|items.iter().find(|item|item.id==target));
    if let Some(item)=stored.or_else(||loot.inspect_item(target,character,now,|container|scene.can_observe(character,container)&&scene.combat_distance(character,container).is_some_and(|d|d<=4.))) {
        let mut lines=names.item_lines(item,"In the loot container.");
        lines.push("Double-click to pick up.".into());
        return names.instance_response(item,&lines).map_err(other);
    }
    if let Some(drop)=store.drops.get(&target).filter(|_|scene.can_observe(character,target)) {
        return names.instance_response(&drop.item,&names.item_lines(&drop.item,"On the ground. Double-click nearby to pick up.")).map_err(other);
    }
    if let Some(item) = scene.visible_hand_owner(character, target)
        .and_then(|owner| store.characters.get(&owner))
        .and_then(|owner| owner.inventory.items().find(|item| item.id == target))
    {
        let lines = names.item_lines(item, "Equipped.");
        return names.instance_response(item, &lines).map_err(other);
    }
    if let Some(object) = scene.examination_content(character, target) {
        let mut lines = Vec::new();
        let dead=object.stat(0x102)==Some(0) && object.stat(0x107).is_some();
        if dead {lines.push("Defeated creature. Double-click to examine its remaining loot.".into());}
        else if let Some(level)=object.stat(0x12e) {lines.push(format!("Level {level}"));}
        if let Some(service)=object.service {
            use crate::services::Service;
            lines.push(match service {
                Service::Vendor=>"Vendor. Double-click nearby to trade.",
                Service::Door{locked:true}=>"Locked door.",Service::Door{locked:false}=>"Door. Double-click nearby to open or close.",
                Service::Chest{locked:true,..}=>"Locked chest.",Service::Chest{locked:false,..}=>"Chest. Double-click nearby to open.",
                Service::Sign=>"Sign. Double-click to read.",
            }.into());
        }
        if let Some((health, maximum)) = object.stat(0x102).zip(object.stat(0x107)) {
            lines.push(format!("Health: {health} / {maximum}"));
        }
        if let Some((vigor, maximum)) = object.stat(0x103).zip(object.stat(0x108)) {
            lines.push(format!("Vigor: {vigor} / {maximum}"));
        }
        if let Some(chance) = encounters.and_then(|runtime| runtime.examine_hit_chance(&store.characters[&character], target)) {
            lines.push(format!("Chance to hit: {:.0}%", chance * 100.0));
        }
        lines.extend(names.description_lines(object.entity));
        if object.entity == TRAINING_MENTOR_ENTITY {
            lines.push("Use to accept training lessons, check progress or deliver supplies.".into());
        } else if object.entity == crate::merchants::MERCHANT_ENTITY {
            lines.push("Use to trade. Mucor Mushrooms and Tallow bundles each cost 2 gold.".into());
        }
        if let Some(name) = crate::training_dialogue::portal_name(target) {
            lines.push("Use while alive and out of combat, within four metres.".into());
            return examination::response(target, Name::Literal(name.into()), &lines).map_err(other);
        }
        let mut name=object.name.clone().map(Name::Literal).unwrap_or_else(||names.get(object.entity, "Object"));
        if dead {name=Name::Corpse(Box::new(name));}
        return examination::response(target, name, &lines)
            .map_err(other);
    }
    Err(invalid("That object is not available to examine."))
}

fn selection_list(
    store: &Store,
    account: &str,
    profile: Option<&crate::bootstrap::Bootstrap>,
    visual: Option<u32>,
) -> io::Result<Vec<u8>> {
    selection_list_excluding(store, account, profile, visual, None)
}
fn selection_list_excluding(
    store: &Store,
    account: &str,
    profile: Option<&crate::bootstrap::Bootstrap>,
    visual: Option<u32>,
    excluded: Option<u64>,
) -> io::Result<Vec<u8>> {
    if profile.is_none() && visual.is_none() {
        return world::empty_character_set(account.as_bytes(), 5).map_err(other);
    }
    let selection: Vec<_> = store
        .characters
        .values()
        .filter(|c| c.account == account && !c.deleted && Some(c.id) != excluded)
        .filter_map(|c| {
            if let Some(profile) = profile {
                c.creation
                    .as_ref()
                    .filter(|r| profile.supports(r))
                    .map(|r| {let mut selection=profile.selection(c.id,r);selection.appearance=crate::starter_gear::appearance(c).ok();selection})
            } else {
                Some(world::SelectionCharacter {
                    id: c.id,
                    name: c.name.clone(),
                    seconds_greyed_out: 0,
                    parent_visual_did: visual.unwrap(),
                    appearance: None,
                })
            }
        })
        .collect();
    world::character_set(account.as_bytes(), 5, &selection).map_err(other)
}

fn deliver_scene(
    deliveries: Vec<crate::scene::Delivery>,
    active: &BTreeMap<u64, SocketAddr>,
    peers: &mut BTreeMap<SocketAddr, Peer>,
    encounters: Option<&crate::encounters::Encounters>,
    now_ms: u64,
    failed: &mut BTreeSet<SocketAddr>,
) -> io::Result<()> {
    for delivery in deliveries {
        let Some(addr) = active.get(&delivery.recipient) else {
            continue;
        };
        if failed.contains(addr) {
            continue;
        }
        let mut data = delivery.data;
        if data.len() >= 12 && data[..4] == world::CREATE_OBJECT.to_le_bytes() {
            let owner = u64::from_le_bytes(data[4..12].try_into().unwrap());
            let mut effects = encounters.map_or_else(Vec::new, |runtime| runtime.visible_status_fx(owner, now_ms));
            let caster = active.get(&owner).and_then(|addr| peers.get(addr));
            let charging = caster.is_some_and(recall::charging);
            if caster.is_some_and(|p| p.portal.is_some() || recall::glowing(p)) {
                effects.push(crate::combat_visual::ENTER_WORLD_FX);
            }
            if charging || !effects.is_empty() {
                data = world::with_visible_physics(&data, &effects, charging).map_err(other)?.into();
            }
        }
        let Some(peer) = peers.get_mut(addr) else {
            continue;
        };
        if peer.queue_scene(data).is_err() {
            failed.insert(*addr);
        }
    }
    Ok(())
}

fn select_target(
    peer: &mut Peer,
    character: u64,
    target: Option<u64>,
    scene: &crate::scene::Scene,
    store: &Store,
    encounters: &mut Option<crate::encounters::Encounters>,
    now: u64,
) -> io::Result<()> {
    if target.is_some_and(|target| !scene.can_observe(character, target)) {
        return Err(invalid("target is not visible"));
    }
    let packet = match target {
        Some(target) => selection_status(character, target, scene, store)?,
        None => crate::ui::selection(u64::MAX, None).map_err(other)?,
    };
    let changed = peer.target != target;
    let mut events = vec![packet];
    if changed {
        if let Some((request, _)) = peer.pending_skill {
            events.push(script::skill_finished(request).map_err(other)?);
        }
    }
    peer.queue_ordered_batch(events)?;
    // Repeated selection refreshes the panel; it must not convert a queued
    // special attack into a repeating basic attack or cancel its request.
    if !changed { return Ok(()); }
    let repeating = peer.pending_skill.is_none() && encounters.as_ref()
        .is_some_and(|runtime| runtime.auto_attacking_target(character).is_some());
    peer.target = target;
    peer.pending_skill = None;
    if let Some(runtime) = encounters {
        // Stop the previous target even if the new target is out of range.
        runtime.stop(character);
        if let Some(target) = target.filter(|target| repeating && peer.combat && runtime.is_creature(*target)) {
            if let Err(error) = runtime.start(character, target, now, scene, store) {
                peer.queue_ordered_batch(vec![script::chat(&error.to_string(), 1).map_err(other)?])?;
            }
        }
    }
    Ok(())
}

fn training_combat_visual(
    peer: &mut Peer,
    character: u64,
    store: &Store,
    scene: &mut crate::scene::Scene,
    fighting: bool,
    swing: bool,
    skill: bool,
) -> io::Result<Vec<crate::scene::Delivery>> {
    combat_presentation(peer,character,store,scene,fighting,swing,skill,None)
}

fn combat_presentation(
    peer: &mut Peer,
    character: u64,
    store: &Store,
    scene: &mut crate::scene::Scene,
    fighting: bool,
    swing: bool,
    skill: bool,
    auto: Option<(u32,u32,f32)>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    let mode = if fighting { crate::starter_gear::combat_mode(&saved.inventory) }
        else { crate::combat_visual::PEACE };
    let (mut next, stamp) = peer.emotes.next_visual(saved.instance).map_err(other)?;
    let mut last_stamp = stamp;
    let mut events = vec![
        crate::combat_visual::mode_id(character, saved.instance, stamp, mode).map_err(other)?,
    ];
    if swing {
        let (after, stamp) = next.next_visual(saved.instance).map_err(other)?;
        next = after;
        last_stamp = stamp;
        let pending = peer.pending_skill.filter(|_| skill);
        let attack=if let Some((id, behavior, rate)) = auto {
            crate::combat_visual::basic_story(character,saved.instance,stamp,behavior,Some((id,rate)))
        } else if let Some((request, maneuver)) = pending {
            let behavior = crate::combat_timing::starter_behavior(maneuver)
                .unwrap_or_else(|| crate::combat_visual::auto_behavior(mode));
            crate::combat_visual::skill_attack(character,saved.instance,stamp,behavior,request,maneuver)
        } else if skill && mode==crate::combat_visual::MAGIC {
            crate::combat_visual::attack_behavior(character,saved.instance,stamp,if saved.creation.as_ref().is_some_and(|r|r.race==4){0x410000bc}else{0x410000b9})
        } else {crate::combat_visual::weapon_attack(character,saved.instance,stamp,mode)};
        events.push(attack.map_err(other)?);
        let cast_fx = match pending {
            Some((_, maneuver @ (0x621 | 0x5e9))) => crate::skill_presentation::profile(maneuver).cast_fx,
            _ if mode == crate::combat_visual::MAGIC => saved.creation.as_ref()
                .and_then(|r| crate::combat_visual::magic_effects(r.race)).map_or(0, |(fx, _)| fx),
            _ => 0,
        };
        if cast_fx != 0 {
            let (after,stamp)=next.next_visual(saved.instance).map_err(other)?;next=after;last_stamp=stamp;
            events.push(crate::combat_visual::effect(character,saved.instance,stamp,cast_fx).map_err(other)?);
        }
    }
    peer.validate_scene_batch(&events)?;
    let mut deliveries = Vec::new();
    for event in events {
        deliveries.extend(scene.broadcast(character, event).map_err(other)?);
    }
    scene
        .save_combat_mode(character, mode, last_stamp)
        .map_err(other)?;
    peer.emotes = next;
    Ok(deliveries)
}

fn publish_health_story(
    peer: &mut Peer,
    scene: &mut crate::scene::Scene,
    owner: u64,
    instance: u16,
    attacker: u64,
    health_change: i32,
    skill: Option<u32>,
) -> Vec<crate::scene::Delivery> {
    let Ok((next, stamp)) = peer.emotes.next_visual(instance) else {
        return Vec::new();
    };
    let Ok(wire) =
        crate::combat_visual::damage_story_for_skill(owner, instance, stamp, attacker, health_change, skill)
    else {
        return Vec::new();
    };
    match scene.broadcast(owner, wire) {
        Ok(deliveries) => {
            if scene.save_visual_stamp(owner, stamp).is_err() {
                return Vec::new();
            }
            peer.emotes = next;
            deliveries
        }
        Err(_) => Vec::new(),
    }
}

fn use_npc_bounty(peer: &mut Peer, character: u64, target: u64, bounty: crate::recovered_quests::NpcBounty,
    store: &mut Store, scene: &crate::scene::Scene, now_ms: u64, time: u64) -> io::Result<()> {
    let c = &store.characters[&character];
    if peer.combat || !c.progression.alive() { return Err(invalid("Speak to the quest NPC while alive and out of combat.")); }
    let completion = npc_use_completion(character, target, scene)?;
    peer.admit_npc_dialogue(now_ms)?;
    let account = c.account.clone();
    let mut quests = c.quests.clone();
    quests.recovered = quests.recovered.accept(bounty.quest.id, c.progression.level().number, time)?;
    // DAT journal paragraphs use newlines; NPC speech and dialogue take a single line.
    let speech = bounty.quest.text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut events = vec![completion,
        crate::interaction::speech(target, bounty.speaker, &speech).map_err(other)?,
        crate::interaction::dialogue(bounty.speaker, &speech).map_err(other)?];
    events.extend(quests.updates_since(&c.quests).map_err(other)?);
    peer.validate_scene_batch(&events)?;
    store.accept_npc_bounty(&account, character, bounty.npc, time)?;
    peer.queue_ordered_batch(events)
}

fn use_recovered_elixir(peer:&mut Peer,character:u64,item:u64,store:&mut Store,scene:&mut crate::scene::Scene)->io::Result<()> {
    if !scene.can_observe(character,character)||peer.combat{return Err(invalid("Leave combat before drinking a quest elixir."));}
    let c=&store.characters[&character];let account=c.account.clone();
    let owned=c.inventory.items().find(|i|i.id==item).ok_or_else(||invalid("Elixir not owned"))?;
    let q=crate::recovered_quests::use_profile(owned.definition).ok_or_else(||invalid("Unsupported quest elixir"))?;
    let instance=scene.inventory_instance(character,item).map_err(other)?;
    let mut quests=c.quests.clone();
    quests.recovered=quests.recovered.accept(q.id,c.progression.level().number,crate::recovered_quests::now())?;
    let mut events=vec![crate::item_services::removed(item).map_err(other)?,world::destroy_inventory_item(item,instance)];
    events.extend(quests.updates_since(&c.quests).map_err(other)?);
    events.push(script::chat(&format!("{} accepted. Defeat {} targets before the time limit.",q.title,q.goal),1).map_err(other)?);
    peer.validate_scene_batch(&events)?;
    store.recovered_elixir(&account,character,item)?;
    scene.inventory_removed(character,item).map_err(other)?;peer.queue_ordered_batch(events)?;Ok(())
}

fn arwic_exchange(peer:&mut Peer,character:u64,speaker:Option<u64>,action:crate::arwic_mines::Action,events:Vec<Vec<u8>>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];let time=crate::recovered_quests::now();
    let plan=crate::arwic_mines::current_plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
    item_service_transaction_profile(peer,character,&plan.items,&plan.rewards,events,store,scene,metadata,false,false,None,None,Some((action,time,speaker)),None,None,None,None)
}

fn use_exploration_npc(peer:&mut Peer,character:u64,target:u64,store:&mut Store,scene:&mut crate::scene::Scene,now:u64)
    ->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive() {
        return Err(invalid("Speak to the quest NPC while alive and out of combat."));
    }
    let completion=npc_use_completion(character,target,scene)?;
    let entity=scene.examination_content(character,target).ok_or_else(||invalid("Quest object is not visible."))?.entity;
    peer.admit_npc_dialogue(now)?;
    let saved=&store.characters[&character];let account=saved.account.clone();
    let time=crate::recovered_quests::now();
    let conversation=saved.quests.exploration.converse(entity,saved.progression.level().number,time)?;
    let state=conversation.settle(&saved.progression)?;
    let mut quests=saved.quests.clone();quests.set_exploration(conversation.book);
    use crate::exploration_quests::{catalog, tables, tell};
    let mut events = vec![completion];
    let mut journal = quests.updates_since(&saved.quests).map_err(other)?.into_iter();
    // In quest.completed.and.restart.elog (11, 19, 20) the introduction
    // finishes before the Explorer speaks and bestows the actual search.
    if quests.explorer_intro != saved.quests.explorer_intro {
        events.push(journal.next().ok_or_else(|| invalid("Missing Explorer introduction"))?);
    }
    let changed = quests.exploration != saved.quests.exploration;
    let referral = catalog().referral.id;
    let mut referral_tell = None;
    if let Some((speaker, title)) = tables(entity).filter(|_| changed && saved.creation.is_some()) {
        let line = if conversation.completed_quest.is_some() { 0xa3033c8e }
            else if catalog().quests.iter().any(|q| q.npc == entity) { 0x2ae6122c }
            else { 0x9aa212db };
        events.push(tell(saved, target, speaker, line)?);
        if conversation.completed_quest.is_some() {
            events.extend(state.private_changes(&saved.progression));
            events.push(script::quest_xp(title, conversation.xp));
            if quests.exploration.0.get(&referral) != saved.quests.exploration.0.get(&referral) {
                referral_tell = Some(tell(saved, target, speaker, 0xa3030c8e)?);
            }
        }
    } else {
        let speaker = crate::exploration_quests::speaker(entity);
        events.push(crate::interaction::speech(target, speaker, &conversation.text).map_err(other)?);
        events.extend(state.private_changes(&saved.progression));
    }
    // The search precedes the optional Overseer referral in the ordered journal.
    if let Some(update) = journal.next() { events.push(update); }
    events.extend(referral_tell);
    events.extend(journal);
    if saved.skills.available_credits(&state)!=saved.skills.available_credits(&saved.progression) {
        events.push(crate::ui::skill_counters(&saved.skills,&state).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.exploration_conversation(&account,character,entity,time)?;
    let updates=scene.player_stats(character,&state);peer.queue_ordered_batch(events)?;Ok(updates)
}

fn use_warder_npc(peer:&mut Peer,character:u64,target:u64,store:&mut Store,scene:&mut crate::scene::Scene,now:u64)
    ->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive() {
        return Err(invalid("Speak to the quest NPC while alive and out of combat."));
    }
    let completion=npc_use_completion(character,target,scene)?;
    let npc=scene.examination_content(character,target).ok_or_else(||invalid("Quest object is not visible."))?;
    let entity=crate::warder_referrals::speaker_entity(npc.id,npc.entity,npc.name.as_deref()).ok_or_else(||invalid("Unknown referral NPC."))?;
    peer.admit_npc_dialogue(now)?;
    let saved=&store.characters[&character];let account=saved.account.clone();
    let time=crate::recovered_quests::now();
    let conversation=saved.quests.warder.converse(entity,saved.progression.level().number,saved.quests.esper.completed>0,time)?;
    let mut quests=saved.quests.clone();quests.warder=conversation.book;
    let state=crate::quest_points::apply(&saved.progression, &conversation.rewards)?;
    let speaker=crate::warder_referrals::speaker(entity);
    let mut events=vec![completion,crate::interaction::speech(target,speaker,&conversation.text).map_err(other)?,
        crate::interaction::dialogue(speaker,&conversation.text).map_err(other)?];
    events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    events.extend(state.private_changes(&saved.progression));
    if saved.skills.available_credits(&state)!=saved.skills.available_credits(&saved.progression) {
        events.push(crate::ui::skill_counters(&saved.skills,&state).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.warder_conversation(&account,character,entity,time)?;
    let updates=scene.player_stats(character,&state);peer.queue_ordered_batch(events)?;Ok(updates)
}

fn use_hunting_npc(peer:&mut Peer,character:u64,target:u64,store:&mut Store,scene:&mut crate::scene::Scene,now:u64,
    metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)
    ->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive() {
        return Err(invalid("Speak to the quest NPC while alive and out of combat."));
    }
    let completion=npc_use_completion(character,target,scene)?;
    let entity=scene.examination_content(character,target).ok_or_else(||invalid("Quest object is not visible."))?.entity;
    peer.admit_npc_dialogue(now)?;
    let saved=&store.characters[&character];let account=saved.account.clone();
    let time=crate::recovered_quests::now();
    let conversation=saved.quests.hunting.converse(entity,&saved.progression,time)?;
    let (bag,state,key)=conversation.settle(&saved.inventory,&saved.progression,store.next_item_id()?)?;
    let mut quests=saved.quests.clone();quests.hunting=conversation.book;
    let speaker=crate::hunting_quests::speaker(entity);
    let mut events=vec![completion,crate::interaction::speech(target,speaker,&conversation.text).map_err(other)?,
        crate::interaction::dialogue(speaker,&conversation.text).map_err(other)?];
    let grant=if let Some(item)=key {
        let info=metadata.get(&item.definition).and_then(|i|*i).ok_or_else(||invalid("Quest key metadata unavailable."))?;
        let instance=scene.admit_inventory_grant(character,item.id).map_err(other)?;
        events.push(world::create_inventory_item(&item,character,instance).map_err(other)?);
        events.push(crate::item_services::acquired(character,&item,info).map_err(other)?);
        Some((item.id,instance))
    } else {None};
    if let Some(n) = crate::hunting_quests::arwic_index(conversation.quest).filter(|_| conversation.xp > 0) {
        let key = [0xd4ffffdb, 0xe5f2d01a, 0x3c76afd9, 0x0569009e][n];
        events.push(script::quest_xp_title(0x250015d0 + n as u32, key, conversation.xp));
    }
    events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    events.extend(state.private_changes(&saved.progression));
    if saved.skills.available_credits(&state)!=saved.skills.available_credits(&saved.progression) {
        events.push(crate::ui::skill_counters(&saved.skills,&state).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.hunting_conversation(&account,character,entity,time)?;
    debug_assert_eq!(store.characters[&character].inventory,bag);
    if let Some((id,instance))=grant {scene.inventory_granted(character,id,instance).map_err(other)?;}
    let updates=scene.player_stats(character,&state);peer.queue_ordered_batch(events)?;Ok(updates)
}

fn use_recovered_delivery(peer:&mut Peer,character:u64,target:u64,offered:Option<u64>,store:&mut Store,scene:&mut crate::scene::Scene,
    metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat||!store.characters[&character].progression.alive(){return Err(invalid("Speak to the quest NPC while alive and out of combat."));}
    let npc=scene.examination_content(character,target).ok_or_else(||invalid("Quest NPC is not visible."))?.entity;
    let completion=npc_use_completion(character,target,scene)?;
    recovered_item_exchange(peer,character,npc,offered,vec![completion],store,scene,metadata)
}
fn recovered_item_exchange(peer:&mut Peer,character:u64,npc:u32,offered:Option<u64>,mut events:Vec<Vec<u8>>,
    store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)
    ->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];let account=saved.account.clone();let time=crate::recovered_quests::now();
    let first=store.next_item_id()?;
    let collection = matches!(npc, crate::omishan_collection::LUPE | crate::omishan_collection::GALLUS);
    let level = saved.progression.level().number;
    let slavetaker = crate::slavetaker::operation(npc);
    let (items,changes,book) = if slavetaker {
        crate::slavetaker::plan(&saved.quests.recovered, &saved.inventory, npc, offered, level, time, first)?
    } else if collection {
        crate::omishan_collection::plan(&saved.quests.recovered, &saved.inventory, npc, offered, level, time, first)?
    } else { saved.quests.recovered.delivery(&saved.quests.hunting,&saved.inventory,npc,level,time,first)? };
    let (bag,state)=if items.is_empty()&&changes.is_empty(){(saved.inventory.clone(),saved.progression.clone())}else{
        crate::player_transaction::candidate(&saved.inventory,&saved.progression,&items,&changes,Some(first))?};
    let mut quests=saved.quests.clone();quests.recovered=book;
    let mut granted=Vec::new();let mut removed=Vec::new();
    for command in &items {match command {
        crate::inventory::Command::Grant(item)=>{
            let info=metadata.get(&item.definition).and_then(|i|*i).ok_or_else(||invalid("Quest bag metadata unavailable"))?;
            let instance=scene.admit_inventory_grant(character,item.id).map_err(other)?;
            events.push(world::create_inventory_item(item,character,instance).map_err(other)?);
            events.push(crate::item_services::acquired(character,item,info).map_err(other)?);granted.push((item.id,instance));
        },
        crate::inventory::Command::ConsumeDense{item} | crate::inventory::Command::ConsumeStackDense{item,..}=>{
            let instance=scene.inventory_instance(character,*item).map_err(other)?;
            events.push(crate::item_services::removed(*item).map_err(other)?);events.push(world::destroy_inventory_item(*item,instance));removed.push(*item);
        },_=>return Err(invalid("Unsupported delivery inventory transition"))
    }}
    events.extend(state.private_changes(&saved.progression));
    if slavetaker && state.xp>saved.progression.xp {
        events.push(script::quest_xp(if npc==crate::slavetaker::DANTRY {0x250016e2} else {0x25000f8e},state.xp-saved.progression.xp));
    }
    events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    let reply = if slavetaker {
        let quest = if npc == crate::slavetaker::DANTRY {crate::slavetaker::SEEK} else {crate::slavetaker::HEAD_QUEST};
        crate::slavetaker::guidance(quest,quests.recovered.0[&quest].count).to_owned()
    } else if collection {crate::omishan_collection::guidance(quests.recovered.0[&crate::omishan_collection::QUEST].count).to_owned()}
        else {crate::recovered_quests::delivery_reply(npc,state.xp-saved.progression.xp)};
    events.push(script::chat(&reply,1).map_err(other)?);
    if saved.skills.available_credits(&state)!=saved.skills.available_credits(&saved.progression){events.push(crate::ui::skill_counters(&saved.skills,&state).map_err(other)?);}
    peer.validate_scene_batch(&events)?;
    if collection || slavetaker {store.collection_delivery(&account,character,npc,offered,time)?;}
    else {store.recovered_delivery(&account,character,npc,time)?;}
    debug_assert_eq!(store.characters[&character].inventory,bag);
    for item in removed {scene.inventory_removed(character,item).map_err(other)?;}
    for (item,instance) in granted {scene.inventory_granted(character,item,instance).map_err(other)?;}
    let updates=scene.player_stats(character,&state);peer.queue_ordered_batch(events)?;Ok(updates)
}

fn skill_visual(
    peer: &mut Peer,
    scene: &mut crate::scene::Scene,
    owner: u64,
    instance: u16,
    behavior: u32,
    skill: u32,
    request: u32,
) -> Vec<crate::scene::Delivery> {
    // Failed presentation still releases the request. Successful stories send
    // their native context and let StoryManager finish when the animation does.
    let finished=||script::skill_finished(request).ok().map(|data|crate::scene::Delivery{recipient:owner,data:data.into()}).into_iter().collect();
    let Ok((next, stamp)) = peer.emotes.next_visual(instance) else {
        return finished();
    };
    let Ok(wire) = crate::combat_visual::skill_attack(owner, instance, stamp, behavior, request, skill) else {
        return finished();
    };
    match scene.broadcast(owner, wire) {
        Ok(deliveries) if scene.save_visual_stamp(owner, stamp).is_ok() => {
            peer.emotes = next;
            let mut deliveries=deliveries;
            let fx=crate::skill_presentation::profile(skill).cast_fx;
            if fx!=0 { deliveries.extend(player_fx(peer,scene,owner,instance,fx)); }
            deliveries
        }
        _ => finished(),
    }
}


fn player_fx(
    peer: &mut Peer,
    scene: &mut crate::scene::Scene,
    owner: u64,
    instance: u16,
    fx: u32,
) -> Vec<crate::scene::Delivery> {
    player_fx_action(peer,scene,owner,instance,fx,false)
}
fn player_fx_action(peer:&mut Peer,scene:&mut crate::scene::Scene,owner:u64,instance:u16,fx:u32,stop:bool)->Vec<crate::scene::Delivery> {
    let Ok((next, stamp)) = peer.emotes.next_visual(instance) else {
        return Vec::new();
    };
    let Ok(wire) = (if stop {crate::combat_visual::stop_effect}else{crate::combat_visual::effect})(owner, instance, stamp, fx) else {
        return Vec::new();
    };
    match scene.broadcast(owner, wire) {
        Ok(deliveries) if scene.save_visual_stamp(owner, stamp).is_ok() => {
            peer.emotes = next;
            deliveries
        }
        _ => Vec::new(),
    }
}


fn rating_sentence(cast: &crate::abilities::PreparedCast<'_>) -> String {
    let mut lines = Vec::new();
    for effect in cast.caster_ratings() {
        lines.push(crate::combat::describe(&effect.ratings, effect.duration_ms));
    }
    if let Some((who, effects)) = cast.other_ratings() {
        if who != cast.player() {
            for effect in effects {
                lines.push(format!("On your target, {}", crate::combat::describe(&effect.ratings, effect.duration_ms)));
            }
        }
    }
    lines.join(" ")
}
fn store_ratings(
    runtime: &mut Option<crate::encounters::Encounters>,
    cast: &crate::abilities::PreparedCast<'_>,
    now: u64,
) -> io::Result<()> {
    if cast.caster_ratings().is_empty() && cast.other_ratings().is_none() {
        return Ok(());
    }
    let runtime = runtime.as_mut().ok_or_else(|| invalid("Lasting skill effects require combat rules on this server."))?;
    runtime.add_ratings(cast.player(), cast.skill(), cast.caster_ratings(), now)?;
    if let Some((who, effects)) = cast.other_ratings().filter(|_|!matches!(cast.outcome(),crate::abilities::Outcome::Strike{..})) {
        runtime.add_ratings_from(cast.player(), who, cast.skill(), effects, now)?;
    }
    Ok(())
}

fn use_cache_potion(
    peer:&mut Peer, character:u64, item:u64, potion:crate::order_cache::Potion, store:&mut Store,
    scene:&mut crate::scene::Scene, encounters:Option<&mut crate::encounters::Encounters>, now:u64
)->io::Result<()> {
    let saved=&store.characters[&character];
    let runtime=encounters.ok_or_else(||invalid("Potion effects are unavailable."))?;
    if !saved.progression.alive() || !scene.can_observe(character,character) {
        return Err(invalid("Potion use requires a ready living character."));
    }
    if peer.last_world_use_ms.is_some_and(|last| now.saturating_sub(last)<crate::item_services::POTION_COOLDOWN_MS) {
        return Err(invalid("Wait five seconds before using another potion."));
    }
    let instance=scene.inventory_instance(character,item).map_err(other)?;
    let events=vec![crate::item_services::removed(item).map_err(other)?,world::destroy_inventory_item(item,instance)];
    peer.validate_scene_batch(&events)?;
    potion.check(runtime)?;
    store.inventory_command(&peer.session.account,character,crate::inventory::Command::ConsumeDense{item})?;
    potion.apply(runtime,character,now)?;
    peer.effects.drank(character,item,potion);
    scene.inventory_removed(character,item).map_err(other)?;
    peer.last_world_use_ms=Some(now);
    peer.queue_ordered_batch(events)
}

fn use_training_potion(
    peer: &mut Peer,
    character: u64,
    item: u64,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    now: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    if !scene.can_observe(character, character) || !saved.progression.alive() {
        return Err(invalid("Potion use requires a ready living character."));
    }
    if peer
        .last_world_use_ms
        .is_some_and(|last| now.saturating_sub(last) < crate::item_services::POTION_COOLDOWN_MS)
    {
        return Err(invalid("Wait five seconds before using another potion."));
    }
    let owned = saved
        .inventory
        .items()
        .find(|owned| owned.id == item)
        .filter(|owned| {
            (owned.definition == crate::item_services::POTION_DEFINITION
                && owned.visual == crate::item_services::POTION_VISUAL
                || owned.definition == crate::crafting::VIGOR_OUTPUT && owned.visual == 0x1f000e40
                || owned.definition == islands::HONEY && owned.visual == 0x1f00002c && crate::data_profile::unconverted_7230())
                && owned.quantity == 1
                && owned.stack_limit == 1
                && owned.equipment_mask == 0
        })
        .ok_or_else(|| {
            invalid("This training potion is not owned or has unsupported properties.")
        })?;
    let vigor = owned.definition == crate::crafting::VIGOR_OUTPUT;
    if !matches!(owned.location, crate::inventory::Location::Bag(_))
        || if vigor {
            saved.progression.vigor == saved.progression.max_vigor()
        } else {
            saved.progression.health == saved.progression.max_health()
        }
    {
        return Err(invalid(
            "The potion must be in your bag and its vital must be below the maximum.",
        ));
    }
    let instance = scene.inventory_instance(character, item).map_err(other)?;
    let command = crate::inventory::Command::ConsumeDense { item };
    let changes = [if vigor {
        crate::progression::Command::RecoverVigor(25)
    } else {
        crate::progression::Command::Heal(if owned.definition==islands::HONEY {islands::HONEY_HEALTH} else {crate::item_services::POTION_HEALTH})
    }];
    let next = saved
        .progression
        .apply(&changes[0])
        .map_err(io::Error::other)?;
    let physics = saved.instance;
    let recovered_health = if vigor {
        0
    } else {
        next.health.saturating_sub(saved.progression.health)
    };
    let mut events = vec![
        crate::item_services::removed(item).map_err(other)?,
        world::destroy_inventory_item(item, instance),
    ];
    events.extend(next.private_changes(&saved.progression));
    events.push(
        script::chat(
            &format!(
                "You recover {} {}.",
                if vigor {
                    next.vigor - saved.progression.vigor
                } else {
                    next.health - saved.progression.health
                },
                if vigor { "vigor" } else { "health" }
            ),
            1,
        )
        .map_err(other)?,
    );
    peer.validate_scene_batch(&events)?;
    store.player_transaction(&peer.session.account, character, &[command], &changes)?;
    scene.inventory_removed(character, item).map_err(other)?;
    peer.last_world_use_ms = Some(now);
    let mut updates = scene.player_stats(character, &next);
    if let Ok(recovered) = i32::try_from(recovered_health) {
        if recovered > 0 {
            updates.extend(publish_health_story(
                peer, scene, character, physics, character, recovered, None,
            ));
        }
    }
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}

fn quest_action(
    peer: &mut Peer,
    character: u64,
    action: &str,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    speaker: Option<u64>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    if !scene.can_observe(character, character) {
        return Err(invalid("Player is not ready."));
    }
    let saved = &store.characters[&character];
    if action.trim().eq_ignore_ascii_case("shelter") && saved.is_drudge() {
        peer.queue_ordered_batch(vec![crate::drudge::welcome().map_err(other)?])?;
        return Ok(Vec::new());
    }
    if action.trim().eq_ignore_ascii_case("shelter") && saved.creation.as_ref().is_some_and(|r| r.race==crate::appearance::EMPYREAN)
        && scene.player_placement(character).is_some_and(|p| p.cell>>16==0x03d8) {
        peer.queue_ordered_batch(vec![script::chat(saved.quests.sundering.guidance(Some(&saved.inventory)),1).map_err(other)?])?;
        return Ok(Vec::new());
    }
    if action.trim().eq_ignore_ascii_case("shelter") {
        peer.queue_ordered_batch(vec![script::chat(crate::shelter::guidance(saved.quests.shelter_phase()),1).map_err(other)?])?;
        return Ok(Vec::new());
    }
    let command = match action.trim().to_ascii_lowercase().as_str() {
        "" | "status" => None,
        "start" => Some(crate::quests::Command::Accept),
        "supplies" => Some(crate::quests::Command::AcceptSupplies),
        "potion" => Some(crate::quests::Command::AcceptPotion),
        "potion claim" => Some(crate::quests::Command::ClaimPotion),
        "journey" => Some(crate::quests::Command::AcceptJourney),
        "journey claim" => Some(crate::quests::Command::ClaimJourney),
        "claim" => Some(crate::quests::Command::Claim),
        _ => return Err(invalid("Use @quest for status; start, claim, supplies, potion, potion claim, journey or journey claim for lessons.")),
    };
    if command.is_some() && (!saved.progression.alive() || peer.combat) {
        return Err(invalid(
            "Quest acceptance and rewards require a living player out of combat.",
        ));
    }
    let quests = match command.as_ref() {
        Some(command) => saved.quests.apply(command).map_err(io::Error::other)?,
        None => saved.quests.clone(),
    };
    let mut state = saved.progression.clone();
    if let Some(command) = &command {
        for reward in crate::quests::rewards(command) {
            state = state.apply(&reward).map_err(io::Error::other)?;
        }
    }
    let starter_complete = std::env::var("PYREALIUM_UNREAL_LEGIONS_DATA").as_deref() == Ok("1")
        && quests.get().is_some_and(|q|q.claimed) && quests.supplies().is_none();
    let text = if starter_complete { "Training combat complete. Your reward is saved. Speak to the mentor again for Field Supplies and Potion Practice, or bind the lifestone and use the gateway to leave the dungeon.".into() } else { quests.guidance() };
    let mut events = match speaker {
        Some(speaker) => {
            let race = saved.creation.as_ref().map_or(1, |request| request.race);
            mentor_interaction_events(character, speaker, scene, &if starter_complete {text.clone()} else {crate::training_dialogue::greeting(race, &quests)})?
        }
        None => vec![script::chat(&text, 1).map_err(other)?],
    };
    if quests.get().is_some() {
        events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    }
    events.extend(state.private_changes(&saved.progression));
    if saved.skills.available_credits(&state) != saved.skills.available_credits(&saved.progression)
    {
        events
            .push(crate::ui::skill_counters(&saved.skills, &state).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    if let Some(command) = command {
        store.quest_command(&peer.session.account, character, command)?;
    }
    let updates = scene.player_stats(character, &state);
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}

enum HandChange {
    Toggle,
    Equip { slot: u16, source: u16 },
    Unequip { slot: u16, destination: u16 },
}
fn change_hand_item(
    peer: &mut Peer,
    character: u64,
    request: &crate::equipment::UseRequest,
    action: HandChange,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    now: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    if request.owner != character {
        return Err(invalid("Item owner does not match this character."));
    }
    if peer
        .last_inventory_ms
        .is_some_and(|last| now.saturating_sub(last) < 100)
    {
        return Err(invalid("Wait briefly before changing equipment again."));
    }
    let saved = &store.characters[&character];
    if !saved.progression.alive() {
        return Err(invalid("You cannot change equipment while dead. Recall to safety first."));
    }
    if peer.combat {
        return Err(invalid("Return to peace with Z or the Stop Combat button, then change equipment."));
    }
    if !saved.inventory.dense_bags() {
        return Err(invalid("This equipment profile requires a dense bag list."));
    }
    let repair=saved.inventory.items().find(|i|i.id==request.item && i.equipment_mask==0 && i.quantity==1 && i.stack_limit==1)
        .and_then(|i|crate::apparel::recovered_slot(i.definition,i.visual).map(|mask|crate::inventory::Command::RepairEquipment{item:i.id,definition:i.definition,mask}));
    if let Some(command)=repair {store.inventory_command(&peer.session.account,character,command)?;}
    let saved=&store.characters[&character];
    let item = saved
        .inventory
        .items()
        .find(|item| item.id == request.item)
        .ok_or_else(|| invalid("Item is not owned."))?;
    if let Some(race)=crate::apparel::required_race(item.definition) {
        if !saved.creation.as_ref().is_some_and(|r|r.race==race) {
            return Err(invalid(match race {1=>"This equipment requires a Human.",2=>"This equipment requires a Lugian.",4=>"This equipment requires a Tumerok.",_=>"This equipment requires another race."}));
        }
    }
    let apparel = saved.creation.as_ref().and_then(|r| crate::starter_gear::apparel_slot(item,r.race).or_else(||crate::apparel::slot(item,r.race)));
    let hand = metadata
        .get(&item.definition)
        .and_then(|entry| *entry)
        .and_then(|entry| entry.equipment.or_else(|| apparel.map(|slot|crate::inventory_request::Equipment {
            valid:u32::from(slot), preferred:u32::from(slot), primary:0, secondary:0 })))
        .ok_or_else(|| invalid("This item-use profile is not available."))?;
    let slot = apparel.or_else(|| match action {
        HandChange::Equip { slot, .. } => hand.socket(item, slot).map(|_| slot),
        _ => hand.hand_slot(item),
    })
        .ok_or_else(|| invalid("This item's equipment appearance is not supported."))?;
    if hand.primary == 3 && !saved.creation.as_ref().is_some_and(|request| request.race == 4) {
        return Err(invalid("This instrument requires a Tumerok holding location."));
    }
    let equipped = !matches!(action, HandChange::Unequip { .. })
        && matches!(item.location, crate::inventory::Location::Bag(_));
    if let HandChange::Equip {
        slot: requested,
        source,
    } = action
    {
        if requested != slot || item.location != crate::inventory::Location::Bag(source) {
            return Err(invalid(
                "The equip source or supported hand slot has changed.",
            ));
        }
    }
    if equipped {
        if islands::lasher_collar(item) && !saved.skills.usable(0xe6) {
            return Err(invalid("The Lasher Collar requires Ranger's Adept."));
        }
        if islands::tachi(item) && (saved.progression.level().number<35 ||
            !islands::earned_tachi(&saved.quests.osteth.lessons)) {
            return Err(invalid("The Tachi requires level 35 and completion of The Ruins of Tou-Tou."));
        }
        if islands::claw(item) && (saved.progression.level().number<28 ||
            !islands::earned_claws(&saved.quests.osteth.lessons)) {
            return Err(invalid("Shenua's claws require level 28 and completion of Shenua the Cunning."));
        }
        if islands::sting(item) {
            if saved.progression.level().number < 24 {
                return Err(invalid("The Exultant Sting requires level 24."));
            }
            if saved.inventory.items().any(|i| i.location == crate::inventory::Location::Equipped(0x80)) {
                return Err(invalid("The Exultant Sting requires both hands."));
            }
        } else if slot == 0x80 && islands::wielded(&saved.inventory) {
            return Err(invalid("The Exultant Sting requires both hands."));
        }
        crate::treasure_weapons::check_level(item,saved.progression.level().number)?;
        crate::esper_camp::check_equip(item,saved.creation.as_ref().map_or(1,|c|c.race),saved.progression.level().number)?;
        if crate::professions::creation_tool(item.definition).is_some()&&!crate::professions::creation_tool_usable(&saved.professions,item) {
            return Err(invalid("This tool is exhausted or requires crafting rank at least ten times its level in a matching profession."));
        }
        let previous=saved.inventory.items().find(|other|other.id!=item.id && other.location==crate::inventory::Location::Equipped(slot)).map(|i|i.id);
        if let Some(previous)=previous {
            return replace_equipment(peer,character,item.id,previous,slot,store,scene,metadata,now);
        }
    }
    let command = if let HandChange::Unequip {
        slot: expected_slot,
        destination: requested,
    } = action
    {
        if item.location != crate::inventory::Location::Equipped(expected_slot)
            || slot != expected_slot
        {
            return Err(invalid("The item is no longer equipped in that slot."));
        }
        if requested >= crate::inventory::BAG_SLOTS {
            return Err(invalid("That backpack position is unavailable."));
        }
        crate::inventory::Command::UnequipAt {
            item: item.id,
            slot,
            destination: requested,
        }
    } else if equipped {
        crate::inventory::Command::Wear {
            item: item.id,
            slot,
        }
    } else {
        crate::inventory::Command::Unequip { item: item.id }
    };
    let candidate = saved.inventory.apply(&command).map_err(other)?;
    let changed = candidate
        .items()
        .find(|item| item.id == request.item)
        .unwrap();
    let bag_slot = match changed.location {
        crate::inventory::Location::Bag(index) => index,
        _ => 0,
    };
    let other_hands = saved
        .inventory
        .items()
        .filter(|other| other.id != item.id)
        .fold(0, |mask, other| match other.location {
            crate::inventory::Location::Equipped(slot) => mask | (slot & 0xc0),
            _ => mask,
        });
    let acknowledgment = crate::ui::hand_equipment_at(
        character,
        item.id,
        slot,
        other_hands,
        hand,
        equipped,
        bag_slot,
    )
    .map_err(other)?;
    let instance = scene
        .next_item_instance(character, item.id)
        .map_err(other)?;
    let parent_instance = peer
        .motion
        .as_ref()
        .ok_or_else(|| invalid("Equipment has no avatar lifetime."))?
        .instance;
    let spawn = inventory_spawn(changed, character, instance, parent_instance, metadata)?;
    if apparel.is_some() {
        let creation=saved.creation.as_ref().unwrap();
        let visual=crate::appearance::body(creation.race,creation.sex).unwrap()
            .visual_desc_equipped(&creation.physical_values,crate::starter_gear::worn_mask(&candidate,creation.race),&crate::apparel::aspects(&candidate,creation.race,creation.sex)).map_err(other)?;
        let (next,stamp)=peer.emotes.next_visual(saved.instance).map_err(other)?;
        let appearance=crate::combat_visual::appearance(character,saved.instance,stamp,&visual).map_err(other)?;
        let old_instance=scene.inventory_instance(character,item.id).map_err(other)?;
        let events=vec![world::destroy_inventory_item(item.id,old_instance),spawn,acknowledgment,appearance.clone()];
        peer.validate_scene_batch(&events)?;
        let updates=scene.broadcast(character,appearance).map_err(other)?;
        store.inventory_command(&peer.session.account,character,command)?;
        scene.apparel_changed(character,request.item,instance).map_err(other)?;
        scene.replace_appearance(character,&visual,stamp).map_err(other)?;
        peer.emotes=next;peer.last_inventory_ms=Some(now);peer.queue_ordered_batch(events)?;
        return Ok(updates.into_iter().filter(|d|d.recipient!=character).collect());
    }
    scene
        .validate_hand_change(character, item.id, &spawn, equipped)
        .map_err(other)?;
    let old_instance = scene
        .inventory_instance(character, item.id)
        .map_err(other)?;
    let events = vec![
        world::destroy_inventory_item(item.id, old_instance),
        spawn.clone(),
        acknowledgment,
    ];
    peer.validate_scene_batch(&events)?;
    store.inventory_command(&peer.session.account, character, command)?;
    let updates = scene
        .hand_change(character, request.item, spawn, equipped)
        .map_err(other)?;
    peer.last_inventory_ms = Some(now);
    peer.queue_ordered_batch(events)?;
    Ok(updates
        .into_iter()
        .filter(|delivery| delivery.recipient != character)
        .collect())
}

/// Swap an occupied slot in one durable inventory command, even with a full
/// backpack. Admit both native item lifetimes before committing either change.
fn replace_equipment(
    peer:&mut Peer, character:u64, incoming:u64, outgoing:u64, slot:u16,
    store:&mut Store, scene:&mut crate::scene::Scene,
    metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>, now:u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    use crate::inventory::{Command,Location};
    let saved=&store.characters[&character];
    let command=Command::Equip{item:incoming,slot};
    let candidate=saved.inventory.apply(&command).map_err(other)?;
    let creation=saved.creation.as_ref().ok_or_else(||invalid("Character appearance is unavailable."))?;
    let parent_instance=peer.motion.as_ref().ok_or_else(||invalid("Equipment has no avatar lifetime."))?.instance;
    let other_hands=candidate.items().filter(|i|i.id!=incoming).fold(0,|mask,i|match i.location{Location::Equipped(s)=>mask|(s&0xc0),_=>mask});
    let mut events=Vec::new();let mut lifetimes=Vec::new();let mut apparel_changed=false;
    // Equipping removes the source from the dense bag. Returning the displaced
    // item to that same ordinal inserts it again, preserving all other slots.
    for id in [incoming,outgoing] {
        let item=candidate.items().find(|i|i.id==id).ok_or_else(||invalid("Equipment changed."))?;
        let apparel=crate::starter_gear::apparel_slot(item,creation.race).or_else(||crate::apparel::slot(item,creation.race));
        let hand=metadata.get(&item.definition).and_then(|m|*m).and_then(|m|m.equipment)
            .or_else(||apparel.map(|s|crate::inventory_request::Equipment{valid:u32::from(s),preferred:u32::from(s),primary:0,secondary:0}))
            .ok_or_else(||invalid("Replacement equipment profile is unavailable."))?;
        let instance=scene.next_item_instance(character,id).map_err(other)?;
        let spawn=inventory_spawn(item,character,instance,parent_instance,metadata)?;
        let equipped=id==incoming;
        if apparel.is_none(){scene.validate_hand_change(character,id,&spawn,equipped).map_err(other)?;}
        let old=scene.inventory_instance(character,id).map_err(other)?;
        events.push(world::destroy_inventory_item(id,old));events.push(spawn.clone());
        let destination=match item.location{Location::Bag(index)=>index,_=>0};
        events.push(crate::ui::hand_equipment_at(character,id,slot,other_hands,hand,equipped,destination).map_err(other)?);
        apparel_changed|=apparel.is_some();lifetimes.push((id,instance,spawn,equipped,apparel.is_some()));
    }
    let appearance=if apparel_changed {
        let visual=crate::appearance::body(creation.race,creation.sex).ok_or_else(||invalid("Unsupported appearance."))?
            .visual_desc_equipped(&creation.physical_values,crate::starter_gear::worn_mask(&candidate,creation.race),&crate::apparel::aspects(&candidate,creation.race,creation.sex)).map_err(other)?;
        let (next,stamp)=peer.emotes.next_visual(saved.instance).map_err(other)?;
        let event=crate::combat_visual::appearance(character,saved.instance,stamp,&visual).map_err(other)?;
        events.push(event.clone());Some((visual,next,stamp,event))
    } else {None};
    peer.validate_scene_batch(&events)?;
    store.inventory_command(&peer.session.account,character,command)?;
    let mut updates=Vec::new();
    for(id,instance,spawn,equipped,apparel)in lifetimes {
        if apparel {scene.apparel_changed(character,id,instance).map_err(other)?;}
        else {updates.extend(scene.hand_change(character,id,spawn,equipped).map_err(other)?);}
    }
    if let Some((visual,next,stamp,event))=appearance {
        updates.extend(scene.broadcast(character,event).map_err(other)?);
        scene.replace_appearance(character,&visual,stamp).map_err(other)?;peer.emotes=next;
    }
    peer.last_inventory_ms=Some(now);peer.queue_ordered_batch(events)?;
    Ok(updates.into_iter().filter(|d|d.recipient!=character).collect())
}

fn selection_status(
    observer: u64,
    target: u64,
    scene: &crate::scene::Scene,
    store: &Store,
) -> io::Result<Vec<u8>> {
    let vitals = store
        .characters
        .get(&target)
        .filter(|character| !character.deleted)
        .map(|character| {
            let state = &character.progression;
            [
                state.health,
                state.max_health(),
                state.vigor,
                state.max_vigor(),
            ]
        })
        .or_else(|| {
            let object = scene.examination_content(observer, target)?;
            Some([object.stat(0x102)?, object.stat(0x107)?, object.stat(0x103).unwrap_or(0), object.stat(0x108).unwrap_or(0)])
        });
    crate::ui::selection(target, vitals).map_err(other)
}

/// Admit the complete native item/vital update before committing a service's
/// ownership and currency changes. Only the server's bounded grant/removal
/// plans are supported here; no client object description enters this path.
fn item_service_transaction(
    peer: &mut Peer,
    character: u64,
    items: &[crate::inventory::Command],
    changes: &[crate::progression::Command],
    completion: Vec<Vec<u8>>,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    item_service_transaction_quest(peer, character, items, changes, completion, store, scene, metadata, false, false)
}
fn item_service_transaction_quest(peer:&mut Peer,character:u64,items:&[crate::inventory::Command],changes:&[crate::progression::Command],completion:Vec<Vec<u8>>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,supplies:bool,practice:bool)->io::Result<Vec<crate::scene::Delivery>> {
    item_service_transaction_profile(peer,character,items,changes,completion,store,scene,metadata,supplies,practice,None,None,None,None,None,None,None)
}
struct ServiceCompletion {
    osteth: Option<(crate::osteth::Action, u64, crate::osteth::State, Option<u64>)>,
    lost_wish: Option<(crate::lost_wish::Action, u64, crate::lost_wish::State)>,
    mission: Option<(crate::warder_missions::Action,u64)>,
    pump: Option<(crate::pumping_iron::Action,u64)>,
    events:Vec<Vec<u8>>,
    corpse:Option<crate::item_services::CorpseSource>,
    bulk:bool,
}
impl From<Vec<Vec<u8>>> for ServiceCompletion {
    fn from(events:Vec<Vec<u8>>)->Self {Self{events,corpse:None,bulk:false,osteth:None,lost_wish:None,mission:None,pump:None}}
}
fn item_service_transaction_profile(
    peer: &mut Peer, character: u64,
    items: &[crate::inventory::Command], changes: &[crate::progression::Command],
    completion: impl Into<ServiceCompletion>, store: &mut Store, scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>, supplies: bool, practice: bool, shelter:Option<crate::quests::Command>, profession:Option<&crate::professions::Change>, arwic:Option<(crate::arwic_mines::Action,u64,Option<u64>)>, nature:Option<(crate::nature_gathering::Action,u64)>,
    windmill:Option<(crate::windmill::Action,u64,Option<u64>)>,
    esper:Option<(crate::esper_camp::Action,u64,Option<u64>)>,
    notebook:Option<(crate::warder_notebook::Action,u64)>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let ServiceCompletion {events:mut completion,corpse,bulk,pump,mission,lost_wish,osteth} = completion.into();
    let saved = &store.characters[&character];
    let shared=matches!(mission,Some((crate::warder_missions::Action::Assist(_),_)));
    // The automatic kill award arrives before the attack stance ends.
    // Manual container pickups and NPC exchanges still require peace.
    let orders_award = corpse.is_none() && matches!(&osteth,
        Some((crate::osteth::Action::Lesson(crate::lessons::Action::IslandTake(islands::NOTE)), _, _, None)));
    if !scene.can_observe(character, character) || !saved.progression.alive() ||
        (peer.combat && !shared && !orders_award && !matches!(lost_wish, Some((crate::lost_wish::Action::GrantHide, _, _)))) {
        return Err(invalid(
            "Item services require a ready living player out of combat.",
        ));
    }
    if items
        .iter()
        .filter(|item| matches!(item, crate::inventory::Command::Grant(_)))
        .count()
        // A material exchange can return a partial input stack plus its reward.
        > if profession.is_some() {17} else if nature.is_some() {8} else if shelter.is_some() || arwic.is_some() || windmill.is_some() || esper.is_some() || notebook.is_some() || mission.is_some() {3} else {2}
    {
        return Err(invalid("Item service output limit exceeded."));
    }
    let first = items
        .iter()
        .any(|item| item.allocated_id().is_some())
        .then(|| store.next_item_id())
        .transpose()?;
    let (bag, state) = if items.is_empty() && changes.is_empty() {(saved.inventory.clone(),saved.progression.clone())} else {crate::player_transaction::candidate(
        &saved.inventory,
        &saved.progression,
        items,
        changes,
        first,
    )?};
    // The recorded Scout acknowledgement precedes her potion grants.
    let mut events = if notebook.is_some_and(|(a,_)| matches!(a,crate::warder_notebook::Action::Return(_))) ||
        osteth.is_some() || mission.is_some() || pump.is_some() || esper.is_some_and(|(_,_,npc)| npc.is_some()) || windmill.is_some_and(|(_,_,npc)| npc.is_some()) || arwic.is_some_and(|(_, _, npc)| npc.is_some()) ||
        matches!(shelter, Some(crate::quests::Command::ShelterTool |
        crate::quests::Command::Sundering(crate::sundering::Step::Heart | crate::sundering::Step::Eye))) {
        std::mem::take(&mut completion)
    } else { Vec::new() };
    let mut removed = Vec::new();
    let mut granted = Vec::new();
    // The cauldron and shrine send their journal update before the item CREATE and NPC grant.
    let mut deferred_grants = Vec::new();
    let mut given_split = None;
    for command in items {
        match command {
            crate::inventory::Command::Split { item, new_id, .. } if windmill.is_some() || pump.is_some() || mission.is_some() || osteth.is_some() => {
                let stack = bag.items().find(|i| i.id == *item).ok_or_else(|| invalid("Missing remainder stack"))?;
                let instance = scene.inventory_instance(character, *item).map_err(other)?;
                events.push(world::visual_int(*item, instance, 0x106, stack.quantity));
                given_split = Some(*new_id);
            }
            crate::inventory::Command::ConsumeDense { item }
            | crate::inventory::Command::ConsumeStackDense { item, .. } if given_split == Some(*item) => {}
            crate::inventory::Command::ToolWear {..} if profession.is_some() => {},
            crate::inventory::Command::ConsumeDense { item }
            | crate::inventory::Command::ConsumeStackDense { item, .. } => {
                let owned = saved
                    .inventory
                    .items()
                    .find(|owned| owned.id == *item)
                    .ok_or_else(|| invalid("Service item is not owned."))?;
                if !matches!(owned.location, crate::inventory::Location::Bag(_)) {
                    return Err(invalid("Service items must be in your bag."));
                }
                let instance = scene.inventory_instance(character, *item).map_err(other)?;
                events.push(crate::item_services::removed(*item).map_err(other)?);
                events.push(world::destroy_inventory_item(*item, instance));
                removed.push(*item);
            }
            crate::inventory::Command::Grant(item) => {
                let item = bag
                    .items()
                    .find(|owned| owned.id == item.id)
                    .ok_or_else(|| invalid("Service grant absent from final inventory."))?;
                let info = metadata
                    .get(&item.definition)
                    .and_then(|info| *info)
                    .ok_or_else(|| invalid("Service item metadata unavailable."))?;
                let instance = scene
                    .admit_inventory_grant(character, item.id)
                    .map_err(other)?;
                let create=world::create_inventory_item(item,character,instance).map_err(other)?;
                let grant_npc = windmill.and_then(|(_,_,speaker)| speaker)
                    .filter(|_| matches!(item.definition, crate::windmill::GEAR | crate::windmill::GLYPH))
                    .or_else(|| esper.and_then(|(_,_,npc)| npc).filter(|_| item.definition == crate::esper_camp::GLYPH))
                    .or_else(||osteth.as_ref().and_then(|(_,_,_,source)| *source));
                let receipt = match (corpse, arwic) {
                    (None, _) if grant_npc.is_some() => crate::item_services::npc_grant(character, grant_npc.unwrap(), item),
                    (None, Some((_, _, Some(npc)))) => crate::item_services::npc_grant(character, npc, item),
                    (Some(source), _) if bulk => crate::item_services::bulk_move(character,item,info,source,crate::item_services::BulkMove::Take),
                    (source, _) => crate::item_services::acquired_from(character,item,info,source),
                };
                let grant_events=[create,receipt.map_err(other)?];
                if osteth.is_some() && grant_npc.is_some() { deferred_grants.extend(grant_events); }
                else { events.extend(grant_events); }
                granted.push((item.id, instance));
            }
            _ => return Err(invalid("Unsupported item service transition.")),
        }
    }
    events.extend(state.private_changes(&saved.progression));
    if saved.skills.available_credits(&state) != saved.skills.available_credits(&saved.progression) {
        events.push(crate::ui::skill_counters(&saved.skills, &state).map_err(other)?);
    }
    events.append(&mut completion);
    if shelter.is_none() {
        events.extend(saved.quests.shelter_inventory_update(&saved.inventory,&bag).map_err(other)?);
    }
    if supplies {
        let next = crate::quests::validate_supplies_exchange(&saved.quests, &saved.inventory, items, changes, first.ok_or_else(|| invalid("Missing supply reward identity"))?)?;
        events.extend(next.updates_since(&saved.quests).map_err(other)?);
    }
    if practice {
        let next = crate::quests::validate_practice_craft(&saved.quests, &saved.inventory, items, changes, first.ok_or_else(|| invalid("Missing practice craft output identity"))?)?;
        events.extend(next.updates_since(&saved.quests).map_err(other)?);
        events.push(script::chat(&next.potion_guidance(), 1).map_err(other)?);
    }
    if let Some(command)=shelter {
        let (expected_items,expected_changes,next)=crate::shelter::plan(&saved.quests,&saved.inventory,command,store.next_item_id()?)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&expected_items) || crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&expected_changes) {return Err(invalid("Shelter exchange differs from canonical plan"));}
        events.extend(next.updates_with_inventory(&saved.quests,Some(&bag)).map_err(other)?);
        let guidance = if matches!(command,crate::quests::Command::Sundering(_)) {
            if state.xp > saved.progression.xp {
                events.push(script::quest_xp(0x250084f8, state.xp - saved.progression.xp));
            }
            next.sundering.guidance(Some(&bag))
        } else {crate::shelter::guidance(next.shelter_phase())};
        events.push(script::chat(guidance,1).map_err(other)?);
    }
    if let Some((action,time,speaker))=arwic {
        let plan=crate::arwic_mines::current_plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items) || crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards) {return Err(invalid("Lesson exchange differs from canonical plan"));}
        let before = saved.quests.arwic.phase;
        let after = plan.quests.arwic.phase;
        let mut journal = plan.quests.updates_since(&saved.quests).map_err(other)?;
        // The new Miller entry follows completion of the lesson in the same reply.
        let referral = if saved.quests.windmill != plan.quests.windmill { journal.pop() } else { None };
        if saved.quests.exploration != plan.quests.exploration {
            // #30021: close the Explorer referral before the acceptance tell.
            events.push(journal.pop().ok_or_else(|| invalid("Missing Overseer introduction"))?);
        }
        let teller = speaker.filter(|_| saved.creation.is_some() && before != after);
        let line = |npc, key| crate::exploration_quests::tell(saved, npc, 0x2500169c, key);
        if let Some(npc) = teller {
            events.push(line(npc, match after { 3 => 0x8cf4023e, 5 => 0xa3033c8e, _ => 0x2ae6122c })?);
        }
        if before == 4 && after == 5 {
            // January 16 #42104, the lesson recipe is withdrawn on hand-in.
            events.push(script::private_call(0x82060018, &script::integer(crate::arwic_mines::RECIPE)).map_err(other)?);
            events.push(script::quest_xp(0x25001698, state.xp - saved.progression.xp));
        }
        events.extend(journal);
        if plan.quests.arwic.learned && !saved.quests.arwic.learned {
            if let Some(npc) = teller { events.push(line(npc, 0x8cf40232)?); }
            events.push(crate::crafting::learned_recipe(crate::arwic_mines::RECIPE).map_err(other)?);
        }
        if before == 4 && after == 5 {
            if let Some(npc) = teller {
                events.push(line(npc, 0xa3030c8e)?);
                if referral.is_some() { events.push(line(npc, 0xa3031c8e)?); }
            }
        }
        events.extend(referral);
        if teller.is_none() {
            let guidance=plan.quests.arwic.guidance().split_whitespace().collect::<Vec<_>>().join(" ");
            events.push(crate::interaction::dialogue("Arwic Mines and Crafting Quest",&guidance).map_err(other)?);
        }
    }
    if let Some((action,time))=nature {
        let plan=crate::nature_gathering::plan(&saved.quests,&saved.inventory,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items) || crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards) {return Err(invalid("Nature exchange differs from canonical plan"));}
        if plan.quests.nature.learned && !saved.quests.nature.learned {events.push(crate::crafting::learned_recipe(crate::nature_gathering::RECIPE).map_err(other)?);}
        events.push(crate::interaction::dialogue("Black Mother Earth",action.receipt()).map_err(other)?);
    }
    if let Some((action,time,speaker))=windmill {
        let plan=crate::windmill::current_plan(&saved.quests,&saved.inventory,&saved.professions,saved.progression.level().number,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items)||crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards){return Err(invalid("Windmill exchange differs from canonical plan"));}
        use crate::windmill::{Action, MAP_RECIPE};
        let before = &saved.quests.windmill;
        let after = &plan.quests.windmill;
        let mut journal = plan.quests.updates_since(&saved.quests).map_err(other)?.into_iter();
        let teller = speaker.filter(|_| saved.creation.is_some());
        let miller = |npc, key| crate::exploration_quests::tell(saved, npc, 0x250016aa, key);
        if after.miller_completed > before.miller_completed {
            events.push(script::quest_xp(0x25001699, 30));
            events.extend(journal.next());
        }
        // Validate the owner's ordered delta before committing inventory.
        if let (Action::Gear(_), Some(id)) = (action, speaker) {
            events.push(scene.examination_content(character, id)
                .ok_or_else(|| invalid("Missing windmill"))?.next_mill_update(true)?);
        }
        if let Some(npc) = teller {
            match action {
                Action::Warder if plan.quests.esper != saved.quests.esper => {
                    events.extend(journal.next());
                    events.push(crate::exploration_quests::tell(saved,npc,0x250016b9,0xad7154ad)?);
                    events.extend(journal.next());
                    let race = saved.creation.as_ref().map_or(1, |r| r.race);
                    teach_cadre_recipes(&mut events,saved,npc,race)?;
                }
                Action::Stone(_) | Action::GiveStone { .. } => {
                    if before.map_recipe {
                        events.push(script::private_call(0x82060018, &script::integer(MAP_RECIPE)).map_err(other)?);
                    }
                    events.push(miller(npc,0x08e5983e)?);
                    events.push(miller(npc,0x2b6bfc7c)?);
                }
                Action::Talk | Action::TeachMap if after.phase == 1 && before.started != after.started => {
                    events.push(miller(npc,0x2ae6122c)?);
                    if after.map_recipe { events.push(crate::crafting::learned_recipe(MAP_RECIPE).map_err(other)?); }
                }
                Action::Talk | Action::TeachMap if after.completed > before.completed => {
                    events.push(miller(npc,0xa3033c8e)?);
                    events.push(script::quest_xp(0x250016ad, after.repair_xp));
                    events.extend(journal.next());
                    if after.warder_started != before.warder_started { events.push(miller(npc,0xa3030c8e)?); }
                }
                Action::Talk | Action::TeachMap if after.phase == 2 => events.push(miller(npc,0xf2b69daa)?),
                Action::Talk | Action::TeachMap if after.phase == 5 && after.warder_pending(time) =>
                    events.push(miller(npc,0x0cecb6e5)?),
                _ => {}
            }
        }
        events.extend(journal);
        if teller.is_none() || before.phase == after.phase || matches!(action,Action::Gear(_) | Action::Refer) {
            let warder = plan.quests.esper.guidance();
            let text=match action {
                Action::Refer=>"The Miller of Kehan at 42.6N, 11.2E needs help with her windmill. Speak to her within 48 hours.",
                Action::Warder=>warder.as_str(),
                _=>after.guidance(),
            };
            events.push(crate::interaction::dialogue("Warders of Osteth",text).map_err(other)?);
        }
    }
    if let Some((action,time,speaker))=esper {
        let plan=crate::esper_camp::current_plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items)||crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards){return Err(invalid("Esper exchange differs from canonical plan"));}
        let mut journal = plan.quests.updates_since(&saved.quests).map_err(other)?.into_iter();
        let race = saved.creation.as_ref().map_or(1, |r| r.race);
        let after = &plan.quests.esper;
        if let Some(npc) = speaker.filter(|_| saved.creation.is_some()) {
            let tell = |key| crate::exploration_quests::tell(saved,npc,0x250016b9,key);
            if after.completed > saved.quests.esper.completed {
                // 1485104940 #4175-4212 and 1484598119 #54675-54692.
                events.push(tell(0xa3033c8e)?);
                for recipe in (0x6f001f0f..=0x6f001f14).filter(|&id| crate::esper_camp::recipe_for_race(id,race)) {
                    events.push(script::private_call(0x82060018,&script::integer(recipe)).map_err(other)?);
                }
                events.push(script::quest_xp(0x250016b7,after.camp_xp));
                events.extend(journal.next());
                events.push(tell(0xa3030c8e)?);
                if plan.quests.warder != saved.quests.warder { events.push(tell(0xa3031c8e)?); }
            } else if after.started != saved.quests.esper.started {
                events.push(tell(0xad7154ad)?);
                events.extend(journal.next());
                teach_cadre_recipes(&mut events,saved,npc,race)?;
            } else {
                events.push(crate::interaction::dialogue("Esper Warder",&after.guidance()).map_err(other)?);
            }
        } else if speaker.is_some() {
            events.extend(crate::crafting::initialization_with_quests(true,&saved.professions,&plan.quests,race).map_err(other)?);
            events.push(crate::interaction::dialogue("Esper Warder",&after.guidance()).map_err(other)?);
        }
        events.extend(journal);
    }
    let mut returned_notebook=false;
    let mut met_dantry=false;
    if let Some((action,time))=notebook {
        let plan=crate::warder_notebook::plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items)||crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards){return Err(invalid("Notebook exchange differs from canonical plan"));}
        if plan.quests.notebook.completed > saved.quests.notebook.completed {
            // Talking to the Scout with the Notebook can also finish this quest.
            returned_notebook=true;
            events.push(script::quest_xp(0x250016a8,800));
        }
        if plan.quests.notebook.captain_completed > saved.quests.notebook.captain_completed {
            events.push(script::quest_xp(0x250016a6,2500));
        }
        events.extend(plan.quests.updates_since(&saved.quests).map_err(other)?);
        events.push(crate::interaction::dialogue(if matches!(action,crate::warder_notebook::Action::Captain){"Warder Captain"}else{"Warder Scout"},&plan.text).map_err(other)?);
    }
    if let Some((action,time))=mission {
        use crate::warder_missions as m;
        let plan=m::plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
        if crate::player_transaction::encode_items(items)!=crate::player_transaction::encode_items(&plan.items) ||
            crate::player_transaction::encode_changes(changes)!=crate::player_transaction::encode_changes(&plan.rewards){return Err(invalid("Warder exchange differs from canonical plan"));}
        if plan.quests.notebook.captain_completed>saved.quests.notebook.captain_completed {
            events.push(script::quest_xp(0x250016a6,2500));
        }
        if plan.quests.notebook.completed>saved.quests.notebook.completed {
            events.push(script::quest_xp(0x250016a8,800));
        }
        for (id,table) in [(m::CRAG,0x250016d0),(m::FORT,0x250016d1),(m::RAID,0x250016a4),(m::SEEK,0x250016a7),(m::BOOK,0x250016df)] {
            if plan.quests.missions.entries.get(&id).is_some_and(|s|s.done>0) && saved.quests.missions.entries.get(&id)!=plan.quests.missions.entries.get(&id) {
                events.push(script::quest_xp(table,m::info(id).xp));
            }
        }
        met_dantry=matches!(action,m::Action::Talk(m::DANTRY)) && plan.quests.missions.phase(m::BOOK,time)==1 &&
            plan.quests.missions.entries.get(&m::BOOK)!=saved.quests.missions.entries.get(&m::BOOK);
        let recipe=|book:&crate::quests::Book|book.missions.phase(m::CRAG,time)==2;
        if recipe(&plan.quests)!=recipe(&saved.quests){
            events.push(if recipe(&plan.quests){crate::crafting::learned_recipe(m::RECIPE).map_err(other)?}
                else{script::private_call(0x82060018,&script::integer(m::RECIPE)).map_err(other)?});
        }
        events.extend(plan.quests.updates_since(&saved.quests).map_err(other)?);
        if !plan.text.is_empty(){events.push(script::chat(&plan.text,1).map_err(other)?);}
    }
    if let Some((_, _, ref next, _)) = osteth {
        let mut quests = saved.quests.clone();
        quests.osteth = next.clone();
        if next.lessons!=saved.quests.osteth.lessons {
            let old=&saved.quests.osteth.lessons;
            let known=old.recipes();
            // 1484860325 #11015 and #12208 both announce Armor Practice.
            // Notify for each tutor, while keeping only one registry entry.
            let armor_lesson = [crate::lessons::HELM, crate::lessons::SPELL].iter()
                .any(|id| next.lessons.0.contains_key(id) && !old.0.contains_key(id));
            if islands::assembling(old) && !islands::assembling(&next.lessons) {
                events.push(script::private_call(0x82060018,&script::integer(islands::ASSEMBLE)).map_err(other)?);
            }
            for recipe in next.lessons.recipes() {
                if !known.contains(&recipe) || (armor_lesson && recipe == crate::lessons::ARMOR) {events.push(crate::crafting::learned_recipe(recipe).map_err(other)?);}
            }
            for (&id,run) in &next.lessons.0 {
                if old.0.get(&id)==Some(run){continue;}
                let job=crate::lessons::job(id);
                if run.ended>0 && run.phase!=0 {
                    if id==crate::lessons::STEALTH {events.push(crate::quests::recluse_advance(run).map_err(other)?);}
                    events.push(script::quest_xp_title(job.table(),job.key,job.xp));
                } else if run.ended==0 {
                    events.push(script::chat(&job.guidance(run),1).map_err(other)?);
                }
            }
        }
        if next.brew.completed != 0 && saved.quests.osteth.brew.completed == 0 {
            events.push(script::quest_xp(0x2500144e, crate::osteth::BROTH_XP));
        }
        if next.mist.phase == 3 && saved.quests.osteth.mist.phase != 3 {
            events.push(script::quest_xp(0x250016c8, crate::osteth::MIST_XP));
        }
        events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    }
    events.extend(deferred_grants);
    if let Some((action, _, ref next)) = lost_wish {
        let mut quests = saved.quests.clone();
        quests.lost_wish = next.clone();
        let before = saved.quests.lost_wish.recipes();
        let after = next.recipes();
        for &recipe in &after {
            if !before.contains(&recipe) { events.push(crate::crafting::learned_recipe(recipe).map_err(other)?); }
        }
        for recipe in before {
            if !after.contains(&recipe) {
                events.push(script::private_call(0x82060018, &script::integer(recipe)).map_err(other)?);
            }
        }
        if matches!(action, crate::lost_wish::Action::Learn(_)) {
            events.push(script::quest_xp(0x2500141f, crate::lost_wish::XP));
        }
        events.extend(quests.updates_since(&saved.quests).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    if let Some((action,time,_,_)) = osteth {
        store.osteth_transaction(&peer.session.account,character,action,time)?;
    } else if let Some((action,time,_)) = lost_wish {
        store.lost_wish_transaction(&peer.session.account,character,action,time)?;
    }
    else if let Some((action,time))=mission {store.mission_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time))=pump {store.pump_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time))=notebook {store.notebook_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time,_))=esper {store.esper_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time,_))=windmill {store.windmill_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time))=nature {store.nature_transaction(&peer.session.account,character,action,time)?;}
    else if let Some((action,time,_))=arwic {store.arwic_transaction(&peer.session.account,character,action,time)?;}
    else if let Some(command)=shelter {store.shelter_exchange(&peer.session.account,character,command)?;}
    else if let Some(change)=profession {store.profession_transaction(&peer.session.account,character,items,changes,change)?;}
    else {store.player_transaction_quest(&peer.session.account, character, items, changes, supplies, practice)?;}
    // Publish only committed actions, never requests, replays or downstream credits.
    use crate::warder_missions::{Action as WarderAction,Credit};
    let credit=match (mission,notebook) {
        _ if met_dantry=>Some(Credit::MeetDantry),
        (Some((WarderAction::Take(crate::warder_missions::MANUSCRIPT),_)),_)=>Some(Credit::ReadManuscript),
        (Some((WarderAction::Give(npc,_),_)),_)=>Some(Credit::HandIn(npc)),
        (Some((WarderAction::Unlock(crate::warder_missions::LIBRARY,_),_)),_)=>Some(Credit::Library),
        _ if returned_notebook=>Some(Credit::HandIn(crate::warder_notebook::SCOUT)),
        _=>None,
    };
    if let Some(credit)=credit {peer.warder_credit.push((character,credit));}
    for item in removed {
        scene.inventory_removed(character, item).map_err(other)?;
    }
    for (item, instance) in granted {
        scene
            .inventory_granted(character, item, instance)
            .map_err(other)?;
    }
    let mut updates = scene.player_stats(character, &state);
    if let Some((crate::windmill::Action::Gear(_), _, Some(id))) = windmill {
        updates.extend(scene.repair_mill(id, character, Instant::now())?);
    }
    peer.queue_ordered_batch(events)?;
    Ok(updates)
}

fn group_online(
    active: &BTreeMap<u64, SocketAddr>,
    store: &Store,
    scene: &crate::scene::Scene,
) -> BTreeMap<u64, crate::groups::Member> {
    active
        .keys()
        .filter_map(|id| {
            let saved = store.characters.get(id).filter(|saved| !saved.deleted)?;
            let point = scene.player_placement(*id)?;
            let level = saved.progression.level();
            Some((
                *id,
                crate::groups::Member {
                    id: *id,
                    name: saved.name.clone(),
                    level: u32::from(level.number),
                    health: saved.progression.health,
                    max_health: saved.progression.max_health(),
                    vigor: saved.progression.vigor,
                    max_vigor: saved.progression.max_vigor(),
                    cell: point.cell,
                },
            ))
        })
        .collect()
}

fn group_admit(
    deliveries: &[crate::groups::Delivery],
    active: &BTreeMap<u64, SocketAddr>,
    peers: &BTreeMap<SocketAddr, Peer>,
) -> io::Result<BTreeMap<SocketAddr, Vec<Vec<u8>>>> {
    let mut packets: BTreeMap<SocketAddr, Vec<Vec<u8>>> = BTreeMap::new();
    for delivery in deliveries {
        // A disconnect plan also clears the departed player's UI. There is no
        // transport to send that clear to, and reconnect starts with empty UI.
        if let Some(addr) = active.get(&delivery.recipient) {
            packets
                .entry(*addr)
                .or_default()
                .push(delivery.data.clone());
        }
    }
    for (addr, events) in &packets {
        peers
            .get(addr)
            .ok_or_else(|| invalid("Group recipient disconnected."))?
            .validate_scene_batch(events)?;
    }
    Ok(packets)
}

fn group_publish(
    packets: BTreeMap<SocketAddr, Vec<Vec<u8>>>,
    peers: &mut BTreeMap<SocketAddr, Peer>,
) -> io::Result<()> {
    for (addr, events) in packets {
        peers
            .get_mut(&addr)
            .ok_or_else(|| invalid("Group recipient disconnected."))?
            .queue_ordered_batch(events)?;
    }
    Ok(())
}

// Explicit development services assigned to these DAT-backed NPC types.
// Placements are discovered from the live scene, not a fixed list of IIDs.
const TRAINING_MENTOR_ENTITY: u32 = crate::training_dialogue::MENTOR_ENTITY;

fn use_shelter_guide(peer:&mut Peer,character:u64,target:u64,gift:Option<&crate::inventory_request::GiveRequest>,store:&mut Store,
    scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive() {return Err(invalid("Speak to the Shelter guides while alive and out of combat."));}
    let npc=scene.examination_content(character,target).ok_or_else(||invalid("Shelter guide is not visible."))?;
    let saved=&store.characters[&character];
    if saved.is_drudge() && !matches!(npc.entity, 0x47001573..=0x4700157c) {
        return Err(invalid("Drudges start outdoors and do not need Shelter training."));
    }
    let tower=crate::sundering::servitor(target,npc.entity);
    let mut offering=None;
    if let Some(request)=gift {
        if request.owner!=character {return Err(invalid("This gift does not belong to your character."));}
        let offered=saved.inventory.items().find(|i|i.id==request.item)
            .ok_or_else(||invalid("The offered item is no longer in your backpack."))?;
        if request.quantity != 1 || offered.location != crate::inventory::Location::Bag(request.slot) {
            return Err(invalid("That quest item is no longer in the selected backpack slot."));
        }
        if !tower {
            if offered.definition!=crate::shelter::TOOL {
                return Err(invalid("This recipient does not accept that item."));
            }
            if npc.entity!=crate::shelter::SCOUT {
                return Err(invalid("Give the Imbued Digging Tool to the Shelter Scout."));
            }
            if saved.quests.shelter_phase()!=3 {return Err(invalid(crate::shelter::guidance(saved.quests.shelter_phase())));}
        }
        offering=Some(offered.definition);
    }
    let (table,key,command)=if tower {
        crate::sundering::dialogue(target,npc.entity,&saved.quests,&saved.inventory,offering)?
    } else if npc.entity==crate::shelter::SCOUT && saved.quests.shelter_phase()==3 && crate::shelter::owned(&saved.inventory,crate::shelter::TOOL).is_some() {
        (0x2500164b,0x11ded2d4,Some(crate::quests::Command::ShelterTool))
    } else {crate::shelter::introduction(&saved.quests,npc.entity).ok_or_else(||invalid("Complete the previous Shelter objective first."))?};
    let mut events=Vec::new();
    let (player_placement,distance)=npc_use_reach(character,target,scene)?;
    if let (Some(request),Some(did))=(gift,offering) {
        // A refusal is dialogue only. A Give completion would move the item on the client.
        if tower && command.is_none() {
            peer.queue_ordered_batch(vec![crate::shelter::text(table,key,saved).map_err(other)?])?;
            return Ok(Vec::new());
        }
        if crate::shelter::owned(&saved.inventory,did)!=Some(request.item) {
            return Err(invalid("That quest item is no longer in the selected backpack slot."));
        }
        let profile=metadata.get(&did).copied().flatten().ok_or_else(||invalid("Missing quest item metadata."))?;
        events.push(request.completion(did,profile).map_err(other)?);
    } else {
        peer.admit_npc_dialogue(now)?;
        events.push(crate::interaction::success(character,target,player_placement,distance).map_err(other)?);
    }
    if command==Some(crate::quests::Command::Sundering(crate::sundering::Step::Eye)) {
        events.push(crate::shelter::text(table,0xd378968a,saved).map_err(other)?);
    }
    if npc.entity==crate::shelter::SCOUT {
        // HearTell carries the localized line, localized speaker name, and the actual NPC instance.
        let mut args=script::integer(0);
        args.extend(script::localized(table,key).map_err(other)?);
        args.extend(script::localized(table,0xa8607cec).map_err(other)?);
        args.extend(script::identity(target));
        events.push(script::private_call(crate::interaction::NPC_SPEECH,&args).map_err(other)?);
    } else {events.push(crate::shelter::text(table,key,saved).map_err(other)?);}
    if let Some(command)=command.filter(|c|crate::shelter::exchange(*c)) {
        let (items,rewards,_)=crate::shelter::plan(&saved.quests,&saved.inventory,command,store.next_item_id()?)?;
        return item_service_transaction_profile(peer,character,&items,&rewards,events,store,scene,metadata,false,false,Some(command),None,None,None,None,None,None);
    }
    if let Some(c)=command {
        let next=saved.quests.apply(&c).map_err(other)?;
        events.extend(next.updates_with_inventory(&saved.quests,Some(&saved.inventory)).map_err(other)?);
        if next.shelter_phase() != saved.quests.shelter_phase() {
            events.push(script::chat(crate::shelter::guidance(next.shelter_phase()),1).map_err(other)?);
        }
    }
    peer.validate_scene_batch(&events)?;
    if let Some(c)=command {store.quest_command(&peer.session.account,character,c)?;}
    peer.queue_ordered_batch(events)?;Ok(Vec::new())
}
fn glyph_destination(saved:&crate::store::Character,item:u64,target:u64)
    ->io::Result<(crate::movement::Placement,crate::quests::Command)> {
    if crate::shelter::owned(&saved.inventory,crate::sundering::GLYPH)==Some(item) {
        if target!=crate::sundering::PORTAL {return Err(invalid("Target the Vault of the Sundering portal."));}
        return Ok((crate::sundering::VAULT,crate::quests::Command::Sundering(crate::sundering::Step::Vault)));
    }
    if let Some(destination)=crate::starters::vault(target) {
        if crate::shelter::owned(&saved.inventory,crate::shelter::GLYPH)==Some(item) {
            return Ok((destination,crate::quests::Command::ShelterGlyph));
        }
    }
    Err(invalid("Target the Menhir Portal, then use your Menhir Glyph."))
}
fn use_shelter_glyph(peer:&mut Peer,character:u64,item:u64,target:u64,store:&Store,
    scene:&mut crate::scene::Scene,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    if peer.combat || !saved.progression.alive() { return Err(invalid("Use a portal while alive and out of combat.")); }
    let (_,command)=glyph_destination(saved,item,target)?;
    let completion = npc_use_completion(character,target,scene)?;
    crate::shelter::plan(&saved.quests,&saved.inventory,command,store.next_item_id()?)?;
    portal::begin(peer,character,saved.instance,target,portal::Passage::Glyph { item, completion },scene,now)
}

fn finish_shelter_glyph(peer:&mut Peer,character:u64,item:u64,target:u64,completion:Vec<u8>,store:&mut Store,
    scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,
    encounters:&mut Option<crate::encounters::Encounters>,bootstrap:&mut Option<crate::bootstrap::Bootstrap>,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];
    let (destination,command)=glyph_destination(saved,item,target)?;
    npc_use_reach(character,target,scene)?;
    let prepared=prepare_forced_move(peer,character,destination,scene,bootstrap)?;
    let (items,rewards,_)=crate::shelter::plan(&saved.quests,&saved.inventory,command,store.next_item_id()?)?;
    let mut events=portal::exit_space()?;
    events.extend([completion,prepared.wire,script::private_call(script::COMBAT_STATE,&script::integer(0)).map_err(other)?]);
    let mut updates=item_service_transaction_profile(peer,character,&items,&rewards,events,store,scene,metadata,false,false,Some(command),None,None,None,None,None,None)?;
    if let Some(runtime)=encounters {runtime.stop(character);}
    updates.extend(scene.update(character,prepared.motion.position_stamp,&prepared.update).map_err(other)?);
    peer.motion=Some(prepared.motion);peer.target=None;peer.last_world_use_ms=Some(now);Ok(updates)
}

fn npc_use_reach(owner:u64,target:u64,scene:&crate::scene::Scene)->io::Result<(Placement,f32)> {
    let player = scene
        .player_placement(owner)
        .ok_or_else(|| invalid("Player is not ready."))?;
    let npc = scene
        .examination_content(owner, target)
        .ok_or_else(|| invalid("NPC is not visible."))?;
    let mill = npc.entity == crate::windmill::WINDMILL;
    let reach = if mill { crate::windmill::MILL_REACH } else { 4.0 };
    let distance = player.distance(npc.placement).filter(|d| *d <= reach);
    let Some(distance) = distance else {
        return Err(invalid(if mill { "Move closer to the windmill." } else { "Move within four metres of the NPC." }));
    };
    Ok((player,distance))
}
fn npc_use_completion(owner:u64,target:u64,scene:&crate::scene::Scene)->io::Result<Vec<u8>> {
    let (player,distance)=npc_use_reach(owner,target,scene)?;
    crate::interaction::success(owner, target, player, distance).map_err(other)
}
fn npc_interaction_events(owner: u64, target: u64, scene: &crate::scene::Scene,
    name: &str, text: &str) -> io::Result<Vec<Vec<u8>>> {
    Ok(vec![npc_use_completion(owner,target,scene)?,
        crate::interaction::speech(target,name,text).map_err(other)?])
}

fn use_npc_dialogue(peer:&mut Peer, owner:u64,target:u64,store:&Store,scene:&crate::scene::Scene,now:u64)
    ->io::Result<()> {
    if peer.combat || !store.characters[&owner].progression.alive() {
        return Err(invalid("Speak to the NPC while alive and out of combat."));
    }
    let object=scene.examination_content(owner,target).ok_or_else(||invalid("NPC is not visible."))?;
    let profile=crate::npc_dialogue::profiles().get(&object.entity).ok_or_else(||invalid("Unknown NPC."))?;
    let completion=npc_use_completion(owner,target,scene)?;
    peer.admit_npc_dialogue(now)?;
    let text=profile.reply(peer.npc_dialogue.page(owner,target));
    peer.queue_ordered_batch(vec![completion,
        crate::interaction::speech(target,&profile.name,&text).map_err(other)?,
        crate::interaction::dialogue(&profile.name,&text).map_err(other)?])?;
    peer.npc_dialogue.advance(owner,target,profile.topics.len());
    Ok(())
}

// The quest credit range is distinct from combat XP. Quest credit
// does not depend on XP sharing or on who has permission to loot the corpse.
fn share_warder(player:u64,credit:crate::warder_missions::Credit,kill:Option<u64>,
    groups:&crate::groups::Runtime,active:&BTreeMap<u64,SocketAddr>,peers:&mut BTreeMap<SocketAddr,Peer>,
    store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,
    updates:&mut Vec<crate::scene::Delivery>) {
    use crate::warder_missions::Action;
    let now=crate::recovered_quests::now();
    let Some(origin)=scene.player_placement(player) else{return};
    for member in groups.members(player) {
        if member==player || !scene.can_observe(member,kill.unwrap_or(player)){continue;}
        if !scene.player_placement(member).is_some_and(|p|crate::warder_missions::in_credit_range(origin,p)) ||
            !store.characters.get(&member).is_some_and(|c|c.progression.alive() && credit.eligible(&c.quests,now)){continue;}
        let Some(peer)=active.get(&member).and_then(|addr|peers.get_mut(addr)) else {continue};
        if peer.portal.is_some(){continue;}
        match mission_service(peer,member,Action::Assist(credit),Vec::new().into(),store,scene,metadata) {
            Ok(events)=>updates.extend(events),
            Err(e)=>eprintln!("Warder fellowship credit {credit:?} failed for {member}: {e}"),
        }
    }
}
fn osteth_service(peer:&mut Peer, character:u64, action:crate::osteth::Action, source:Option<u64>, mut service:ServiceCompletion,
    store:&mut Store, scene:&mut crate::scene::Scene, metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)
    ->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];
    let time=crate::recovered_quests::now();
    let p=crate::osteth::plan(&saved.quests.osteth, &saved.inventory, saved.progression.level().number,
        saved.creation.as_ref().map_or(1, |r| r.race), action, store.next_item_id()?, time)?;
    service.osteth=Some((action,time,p.state,source));
    item_service_transaction_profile(peer,character,&p.items,&p.rewards,service,store,scene,metadata,false,false,None,None,None,None,None,None,None)
}

fn fail_mist(store:&mut Store, character:u64, now:u64, updates:&mut Vec<crate::scene::Delivery>) -> io::Result<()> {
    let saved=&store.characters[&character];
    if !saved.quests.osteth.mist.underway() { return Ok(()); }
    let before=saved.quests.clone();
    let account=saved.account.clone();
    store.osteth_transaction(&account,character,crate::osteth::Action::Fail,now)?;
    for data in store.characters[&character].quests.updates_since(&before).map_err(other)? {
        updates.push(crate::scene::Delivery{recipient:character,data:data.into()});
    }
    Ok(())
}

fn lost_wish_service(
    peer: &mut Peer, character: u64, action: crate::lost_wish::Action, events: Vec<Vec<u8>>,
    store: &mut Store, scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let saved = &store.characters[&character];
    let time = crate::recovered_quests::now();
    let plan = crate::lost_wish::plan(&saved.quests.lost_wish, &saved.inventory, action, store.next_item_id()?, time)?;
    let service = ServiceCompletion { lost_wish: Some((action, time, plan.state)), ..events.into() };
    item_service_transaction_profile(peer, character, &plan.items, &plan.rewards, service,
        store, scene, metadata, false, false, None, None, None, None, None, None, None)
}

fn mission_service(peer:&mut Peer, character:u64, action:crate::warder_missions::Action, mut service:ServiceCompletion,
    store:&mut Store, scene:&mut crate::scene::Scene, metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)
    ->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];
    let time=crate::recovered_quests::now();
    let p=crate::warder_missions::plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
    service.mission=Some((action,time));
    item_service_transaction_profile(peer,character,&p.items,&p.rewards,service,store,scene,metadata,false,false,None,None,None,None,None,None,None)
}
fn mission_interaction(peer:&mut Peer, character:u64, target:u64, offered:Option<u64>, gift:Option<&crate::inventory_request::GiveRequest>,
    store:&mut Store, scene:&mut crate::scene::Scene, metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>, now:u64)
    ->io::Result<Vec<crate::scene::Delivery>> {
    use crate::warder_missions::{self as m,Action};
    let saved=&store.characters[&character];
    let mut event=npc_use_completion(character,target,scene)?;
    let entity=scene.examination_content(character,target).ok_or_else(||invalid("Quest target unavailable."))?.entity;
    let action=if let Some(id)=offered {
        if let Some(g)=gift {
            let item=saved.inventory.items().find(|x|x.id==id && g.owner==character && g.quantity==1 && x.location==crate::inventory::Location::Bag(g.slot))
                .ok_or_else(||invalid("Give one quest item from its current backpack slot."))?;
            let info=metadata.get(&item.definition).copied().flatten().ok_or_else(||invalid("Missing quest item metadata."))?;
            event=g.completion(item.definition,info).map_err(other)?;
        }
        if matches!(target,m::LIBRARY|m::ESPER|m::CHEST_INSTANCE){Action::Unlock(target,id)}
        else {Action::Give(entity,id)}
    }else if let Some(def)=m::pickup(target).filter(|def|*def==entity){
        Action::Take(def)
    }else if target==m::CHEST_INSTANCE && entity==m::CHEST {Action::Open}
    else{Action::Talk(entity)};
    peer.admit_npc_dialogue(now)?;
    mission_service(peer,character,action,vec![event].into(),store,scene,metadata)
}
fn notebook_transaction(peer:&mut Peer,character:u64,action:crate::warder_notebook::Action,events:Vec<Vec<u8>>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];let time=crate::recovered_quests::now();
    let plan=crate::warder_notebook::plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
    item_service_transaction_profile(peer,character,&plan.items,&plan.rewards,events,store,scene,metadata,false,false,None,None,None,None,None,None,Some((action,time)))
}
fn use_notebook(peer:&mut Peer,character:u64,target:u64,item:Option<u64>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&character].progression.alive(){return Err(invalid("Speak and exchange quest items while alive and out of combat."));}
    let event=npc_use_completion(character,target,scene)?;
    peer.admit_npc_dialogue(now)?;
    let entity=scene.examination_content(character,target).ok_or_else(||invalid("Select the quest recipient."))?.entity;
    use crate::warder_notebook::{Action,SCOUT,CAPTAIN};
    if entity==SCOUT && item.is_none() && store.characters[&character].quests.missions.claim_for(SCOUT,crate::recovered_quests::now()).is_some() {
        return mission_service(peer,character,crate::warder_missions::Action::Talk(SCOUT),vec![event].into(),store,scene,metadata);
    }
    let action=match(entity,item){(SCOUT,None)=>Action::Talk,(SCOUT,Some(i))=>Action::Return(i),(CAPTAIN,None)=>Action::Captain,_=>return Err(invalid("This recipient does not accept that item."))};
    notebook_transaction(peer,character,action,vec![event],store,scene,metadata)
}
fn teach_cadre_recipes(events: &mut Vec<Vec<u8>>, saved: &crate::store::Character, npc: u64, race: u32) -> io::Result<()> {
    for recipe in (0x6f001f0f..=0x6f001f14).filter(|&id| crate::esper_camp::recipe_for_race(id,race)) {
        events.push(crate::crafting::learned_recipe(recipe).map_err(other)?);
    }
    events.push(crate::exploration_quests::tell(saved,npc,0x250016b9,0xad7154cd)?);
    if crate::data_profile::unconverted_7230() {
        events.push(crate::exploration_quests::tell(saved,npc,0x250016b9,0xad7154ed)?);
    }
    Ok(())
}

fn esper_transaction(peer:&mut Peer,character:u64,speaker:Option<u64>,action:crate::esper_camp::Action,events:impl Into<ServiceCompletion>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];let time=crate::recovered_quests::now();
    let plan=crate::esper_camp::current_plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,store.next_item_id()?,time)?;
    item_service_transaction_profile(peer,character,&plan.items,&plan.rewards,events,store,scene,metadata,false,false,None,None,None,None,None,Some((action,time,speaker)),None)
}
fn windmill_transaction(peer:&mut Peer,character:u64,speaker:Option<u64>,action:crate::windmill::Action,events:Vec<Vec<u8>>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    let saved=&store.characters[&character];let time=crate::recovered_quests::now();
    let plan=crate::windmill::current_plan(&saved.quests,&saved.inventory,&saved.professions,saved.progression.level().number,action,store.next_item_id()?,time)?;
    item_service_transaction_profile(peer,character,&plan.items,&plan.rewards,events,store,scene,metadata,false,false,None,None,None,None,Some((action,time,speaker)),None,None)
}
fn pump_exchange(peer: &mut Peer, owner: u64, target: u64, gift: Option<&crate::inventory_request::GiveRequest>,
    store: &mut Store, scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32,Option<crate::inventory_request::Metadata>>, now: u64) -> io::Result<Vec<crate::scene::Delivery>> {
    use crate::pumping_iron::{self as pump, Action};
    let saved = &store.characters[&owner];
    if !saved.progression.alive() || peer.combat { return Err(invalid("Leave combat before repairing the pump.")); }
    let completion = npc_use_completion(owner,target,scene)?;
    let recipient = scene.examination_content(owner,target).ok_or_else(||invalid("Pump target unavailable."))?.entity;
    let time = crate::recovered_quests::now();
    let first = store.next_item_id()?;
    let (action,receipt) = if let Some(gift) = gift {
        let i = saved.inventory.items().find(|i| gift.owner == owner && gift.quantity == 1 && i.id == gift.item &&
            i.location == crate::inventory::Location::Bag(gift.slot)).ok_or_else(||invalid("Offer one pump quest item from its current slot."))?;
        let info = metadata.get(&i.definition).copied().flatten().ok_or_else(||invalid("Missing pump gift metadata."))?;
        (Action::Give {recipient,item:i.id}, gift.give_receipt(i.definition,info,(i.quantity > 1).then_some(first)).map_err(other)?)
    } else {
        let action=match recipient {
            pump::JOMER => Action::Jomer,
            pump::WELL => Action::Well,
            pump::FERROUS if target==pump::SITE => Action::Gather,
            _ => return Err(invalid("Unknown pump quest target.")),
        };
        (action,completion)
    };
    let p=pump::plan(&saved.quests,&saved.inventory,saved.progression.level().number,action,first,time)?;
    peer.admit_npc_dialogue(now)?;
    let mut events=vec![receipt];
    let after=&p.quests.pump;
    if matches!(action,Action::Gather) {
        events.push(script::chat("You collect one Ferrous Pyreal. Return to the Miller of Kehan.",1).map_err(other)?);
    } else {
        let (table,key) = match after.phase {
            1 => (0x250079ea,0x6103e404),
            2 => (0x250079f0,0xc4ed468e),
            3 => (0x250016aa,0x19202c96),
            4 => (0x250016aa,0x658e310e),
            5 => (0x250016aa,0x8913db98),
            6 => (0x250079f0,0x60a44a29),
            7 => (0x250079ea,0x645bab5b),
            _ => return Err(invalid("Unknown pump quest phase.")),
        };
        if recipient == pump::WELL {
            use ac2_net::protocol::{ScriptMessage,StringInfo};
            events.push(ScriptMessage::DisplayStringInfo {
                function:script::CHAT_STRING,kind:1,
                text:StringInfo {table_id:table,string_id:key,..Default::default()}
            }.to_broadcast());
        } else if saved.creation.is_some() {
            events.push(crate::exploration_quests::tell(saved,target,table,key)?);
        } else {
            events.push(script::chat(&after.guidance(),1).map_err(other)?);
        }
        if after.phase==7 {events.push(script::quest_xp(0x250079e0,after.xp));}
        events.extend(p.quests.updates_since(&saved.quests).map_err(other)?);
    }
    item_service_transaction_profile(peer,owner,&p.items,&p.rewards,
        ServiceCompletion {events,corpse:None,bulk:false,osteth:None,lost_wish:None,mission:None,pump:Some((action,time))},
        store,scene,metadata,false,false,None,None,None,None,None,None,None)
}

fn give_windmill(peer:&mut Peer, owner:u64, gift:&crate::inventory_request::GiveRequest, store:&mut Store,
    scene:&mut crate::scene::Scene, metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,
    encounters:&mut Option<crate::encounters::Encounters>, bootstrap:&mut Option<crate::bootstrap::Bootstrap>,
    now:u64) -> io::Result<Vec<crate::scene::Delivery>> {
    use crate::windmill::{Action, MILLER, WINDMILL, STONE, GEAR};
    let saved = &store.characters[&owner];
    if gift.owner != owner || peer.combat || !saved.progression.alive() {
        return Err(invalid("Give quest items while alive and out of combat."));
    }
    npc_use_completion(owner,gift.recipient,scene)?;
    let target = scene.examination_content(owner,gift.recipient).ok_or_else(||invalid("Select the quest recipient."))?;
    let quantity = u32::try_from(gift.quantity).map_err(|_| invalid("Invalid gift quantity."))?;
    let item = saved.inventory.items().find(|i| i.id == gift.item && i.location == crate::inventory::Location::Bag(gift.slot)
        && quantity > 0 && quantity <= i.quantity).ok_or_else(||invalid("The gift is no longer in the selected backpack slot."))?;
    let data = metadata.get(&item.definition).copied().flatten().ok_or_else(||invalid("Missing windmill item metadata."))?;
    let action = match (target.entity,item.definition) {
        (MILLER,crate::windmill::MAP) if quantity == 1 => {
            if saved.quests.windmill.phase != 1 || !saved.quests.windmill.active(crate::recovered_quests::now()) ||
                !saved.professions.1.jobs.get(&item.id).is_some_and(|job| job.definition == crate::windmill::MAP && job.point.is_none()) {
                return Err(invalid("Bring the Miller an unused map for the current survey."));
            }
            peer.admit_npc_dialogue(now)?;
            return portal::miller_survey(peer, gift, data, store, scene, encounters, bootstrap, now);
        }
        (MILLER,STONE) => Action::GiveStone {item:item.id,quantity},
        (WINDMILL,GEAR) if quantity==1 => Action::Gear(item.id),
        _ => return Err(invalid("Give Stone to the Miller and the Massive Gear to the Windmill.")),
    };
    let split = if quantity < item.quantity { Some(store.next_item_id()?) } else { None };
    let receipt = gift.give_receipt(item.definition,data,split).map_err(other)?;
    peer.admit_npc_dialogue(now)?;
    windmill_transaction(peer,owner,Some(gift.recipient),action,vec![receipt],store,scene,metadata)
}

fn use_windmill(peer:&mut Peer,owner:u64,target:u64,item:Option<u64>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    use crate::windmill::{Action,MILLER,WARDER,WINDMILL};
    if peer.combat || !store.characters[&owner].progression.alive() {return Err(invalid("Speak and exchange quest items while alive and out of combat."));}
    let event=npc_use_completion(owner,target,scene)?;
    peer.admit_npc_dialogue(now)?;
    let npc=scene.examination_content(owner,target).ok_or_else(||invalid("Select the quest recipient."))?;
    let action=match(npc.entity,item){
        (MILLER,Some(id))=>Action::Stone(id),
        (MILLER,None) if crate::data_profile::unconverted_7230() => Action::TeachMap,
        (MILLER,None)=>Action::Talk,
        (WINDMILL,Some(id))=>Action::Gear(id),
        (WARDER,None)=>Action::Warder,
        (WINDMILL,None)=>{
            let quest = &store.characters[&owner].quests.windmill;
            let text = if quest.phase == 4 && quest.active(crate::recovered_quests::now()) {
                "The new gear is in place. Return to the Miller of Kehan."
            } else if quest.phase == 5 {
                "You repaired the windmill."
            } else {
                "The drive gear is missing. Give this Windmill the Massive Gear supplied by the Miller of Kehan."
            };
            peer.queue_ordered_batch(vec![event,crate::interaction::dialogue("Windmill",text).map_err(other)?])?;
            return Ok(vec![]);
        },
        _=>return Err(invalid("This recipient does not accept that item.")),
    };
    windmill_transaction(peer,owner,Some(target),action,vec![event],store,scene,metadata)
}

fn nature_material_transaction(peer:&mut Peer,character:u64,action:crate::nature_gathering::Action,events:Vec<Vec<u8>>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>)->io::Result<Vec<crate::scene::Delivery>> {
    let time=crate::recovered_quests::now();let saved=&store.characters[&character];
    let plan=crate::nature_gathering::plan(&saved.quests,&saved.inventory,action,store.next_item_id()?,time)?;
    item_service_transaction_profile(peer,character,&plan.items,&plan.rewards,events,store,scene,metadata,false,false,None,None,None,Some((action,time)),None,None,None)
}
fn use_nature_material(peer:&mut Peer,owner:u64,target:u64,item:Option<u64>,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)->io::Result<Vec<crate::scene::Delivery>> {
    use crate::nature_gathering::{Action,BUSH,SHRINE,BLOSSOM,GARLAND};
    if peer.combat || !store.characters[&owner].progression.alive() {return Err(invalid("Collect and offer blossoms while alive and out of combat."));}
    let entity=scene.examination_content(owner,target).ok_or_else(||invalid("Nature object is not visible."))?.entity;
    let event=npc_use_completion(owner,target,scene)?;
    peer.admit_npc_dialogue(now)?;
    let action=match (entity,item) {
        (BUSH,None)=>Action::Harvest(target),
        (SHRINE,None)=>{
            peer.queue_ordered_batch(vec![event,crate::interaction::dialogue("Shrine to Black Mother Earth",store.characters[&owner].quests.nature.guidance()).map_err(other)?])?;
            return Ok(Vec::new());
        },
        (SHRINE,Some(id))=>match store.characters[&owner].inventory.items().find(|i|i.id==id).map(|i|i.definition) {
            Some(BLOSSOM)=>Action::Learn(id),Some(GARLAND)=>Action::Offer(id),
            _=>return Err(invalid("Offer a Withered Blossom or Garland of Flowers from your backpack.")),
        },
        _=>return Err(invalid("Double-click the Flowering Bush to collect blossoms.")),
    };
    nature_material_transaction(peer,owner,action,vec![event],store,scene,metadata)
}

fn use_nature_exchange(peer: &mut Peer, owner: u64, target: u64, item: Option<u64>,
    store: &mut Store, scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>, now: u64)
    -> io::Result<Vec<crate::scene::Delivery>> {
    if peer.combat || !store.characters[&owner].progression.alive() {
        return Err(invalid("Speak to the NPC while alive and out of combat."));
    }
    let npc = scene.examination_content(owner, target).ok_or_else(|| invalid("NPC is not visible."))?;
    let rule = crate::nature_exchanges::rule(npc.entity).ok_or_else(|| invalid("Unknown exchange NPC."))?;
    let completion = npc_use_completion(owner, target, scene)?;
    peer.admit_npc_dialogue(now)?;
    let text = if item.is_some() { rule.receipt() } else { rule.guidance() };
    let events = vec![completion,
        crate::interaction::speech(target, &rule.npc.name, &text).map_err(other)?,
        crate::interaction::dialogue(&rule.npc.name, &text).map_err(other)?];
    if let Some(item) = item {
        let plan = crate::nature_exchanges::plan(npc.entity, item, &store.characters[&owner].inventory, store.next_item_id()?)?;
        item_service_transaction(peer, owner, &plan, &[], events, store, scene, metadata)
    } else {
        peer.queue_ordered_batch(events)?;
        Ok(Vec::new())
    }
}

fn mentor_interaction_events(owner: u64, target: u64, scene: &crate::scene::Scene, text: &str) -> io::Result<Vec<Vec<u8>>> {
    let mut events = npc_interaction_events(owner, target, scene, "Pectar, Training Master", text)?;
    events.push(crate::interaction::dialogue("Pectar, Training Master", text).map_err(other)?);
    Ok(events)
}

fn use_training_mentor(
    peer: &mut Peer,
    character: u64,
    target: u64,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    now: u64,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let player = scene
        .player_placement(character)
        .ok_or_else(|| invalid("Player is not ready."))?;
    let mentor = scene
        .examination_content(character, target)
        .filter(|object| object.entity == TRAINING_MENTOR_ENTITY)
        .ok_or_else(|| invalid("That training mentor is not visible."))?;
    if !player.distance(mentor.placement).is_some_and(|distance| distance <= 4.0) {
        return Err(invalid("Move within four metres of the training mentor."));
    }
    if peer.combat || !store.characters[&character].progression.alive() {
        return Err(invalid(
            "Speak to the training mentor while alive and out of combat.",
        ));
    }
    peer.admit_npc_dialogue(now)?;
    let book = &store.characters[&character].quests;
    if book.journey_phase() != 0 {
        return quest_action(peer, character, if book.journey_phase() == 3 { "journey claim" } else { "status" }, store, scene, Some(target));
    }
    if book.potion_phase() == 3 {
        return quest_action(peer, character, "journey", store, scene, Some(target));
    }
    if book.potion_phase() != 0 {
        return quest_action(peer, character, if book.potion_phase() == 2 { "potion claim" } else { "status" }, store, scene, Some(target));
    }
    if book.supplies() == Some(true) {
        return quest_action(peer, character, "potion", store, scene, Some(target));
    }
    if book.get().is_some_and(|state| state.claimed) {
        if book.supplies().is_none() {
            return quest_action(peer, character, "supplies", store, scene, Some(target));
        }
        if book.supplies() == Some(false) {
            if let Ok(items) = crate::quests::supplies_items(&store.characters[&character].inventory, store.next_item_id()?) {
                let changes = crate::quests::rewards(&crate::quests::Command::ClaimSupplies);
                let next = book.apply(&crate::quests::Command::ClaimSupplies).map_err(other)?;
                let events = mentor_interaction_events(character, target, scene, &next.guidance())?;
                return item_service_transaction_quest(peer, character, &items, &changes, events, store, scene, metadata, true, false);
            }
        }
    }
    let action = if book.get().is_none() {
        "start"
    } else if book.ready() {
        "claim"
    } else {
        "status"
    };
    quest_action(peer, character, action, store, scene, Some(target))
}

fn merchant_ready(character: u64, scene: &crate::scene::Scene, target: Option<u64>) -> io::Result<u64> {
    scene.nearby_vendor(character, target)
        .ok_or_else(|| invalid("Move within four metres of the vendor whose shop you opened."))
}

fn merchant_action(
    peer: &mut Peer,
    character: u64,
    action: crate::merchants::Action,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    catalog: &crate::merchants::Catalog,
    next_offer: &mut u64,
    now: u64,
    npc_target: Option<u64>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    let preferred = npc_target.or_else(|| {
        (action != crate::merchants::Action::List)
            .then(|| peer.native_shop.as_ref().map(|shop| shop.merchant())).flatten()
    });
    let merchant = merchant_ready(character, scene, preferred)?;
    let entity = scene.examination_content(character, merchant)
        .ok_or_else(|| invalid("The merchant is no longer in view."))?.entity;
    let (_, stock) = catalog.shelf(entity);
    let saved = &store.characters[&character];
    if !saved.progression.alive() || peer.combat {
        return Err(invalid("Trading requires a living player out of combat."));
    }
    if peer
        .last_inventory_ms
        .is_some_and(|last| now.saturating_sub(last) < 250)
    {
        return Err(invalid("Wait briefly before another inventory action."));
    }
    if action == crate::merchants::Action::List {
        let last_offer = next_offer
            .checked_add(stock.len() as u64)
            .filter(|id| id >> 48 == 0x8160)
            .ok_or_else(|| invalid("Shop offer identities exhausted; restart required."))?;
        let offers:Vec<_>=(*next_offer+1..=last_offer).collect();
        let shop = crate::merchants::Shop::for_vendor(merchant, offers, catalog, entity).map_err(other)?;
        let welcome = if matches!(stock.first(), Some(crate::merchants::Stock::Native(_))) {
            "Select a resource bundle or gathering tool and press Purchase.".to_owned()
        } else { crate::merchants::listing() };
        let mut events = if npc_target.is_some() {
            npc_interaction_events(
                character,
                merchant,
                scene,
                "Merchant",
                &welcome,
            )?
        } else {
            vec![script::chat(&welcome, 1).map_err(other)?]
        };
        events.push(shop.open(catalog).map_err(other)?);
        peer.queue_ordered_batch(events)?;
        *next_offer = last_offer;
        peer.native_shop = Some(shop);
        peer.merchant_open_ms = Some(now);
        peer.last_inventory_ms = Some(now);
        return Ok(Vec::new());
    }
    let plan = match action {
        crate::merchants::Action::Buy(requested) if !stock.contains(&requested) => {
            return Err(invalid("This merchant does not sell that item."));
        }
        crate::merchants::Action::Buy(stock) => crate::merchants::plan_buy(
            stock,
            &saved.inventory,
            &saved.progression,
            store.next_item_id()?,
        ),
        crate::merchants::Action::SellSlot(slot) => {
            crate::merchants::plan_sell(slot, &saved.inventory, &saved.progression)
        }
        crate::merchants::Action::List => unreachable!(),
    }
    .map_err(io::Error::other)?;
    let mut completion = plan.events;
    completion.push(script::chat(&plan.message, 1).map_err(other)?);
    let updates = item_service_transaction(
        peer,
        character,
        &plan.items,
        &plan.changes,
        completion,
        store,
        scene,
        metadata,
    )?;
    peer.merchant_open_ms = Some(now);
    peer.last_inventory_ms = Some(now);
    Ok(updates)
}

fn use_gathering(peer:&mut Peer,character:u64,item:u64,target:u64,store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,loot:&crate::loot::Loot,geometry:Option<&mut crate::geometry::Geometry>,now_ms:u64)->io::Result<Vec<crate::scene::Delivery>>{
    use crate::{harvesting as h,professions as p,inventory::{Command,Location}};
    if peer.last_inventory_ms.is_some_and(|last|now_ms.saturating_sub(last)<1500){return Err(invalid("Wait for your gathering action to finish."))}
    let saved=&store.characters[&character];let time=crate::recovered_quests::now();
    if !scene.can_observe(character,character)||!saved.progression.alive()||peer.combat{return Err(invalid("Gathering requires a ready living player in peace mode."))}
    let owned=saved.inventory.items().find(|i|i.id==item&&matches!(i.location,Location::Bag(_)));
    if let Some(map_item)=owned.filter(|i|h::map(i.definition).is_some()){
        let j=saved.professions.1.jobs.get(&item).ok_or_else(||invalid("This map has no active survey. Create a new map from the Surveying profession."))?;
        let mut point=scene.player_placement(character).ok_or_else(||invalid("Enter the world before surveying."))?;
        let radius=h::map(map_item.definition).unwrap().radius as f32;
        if map_item.definition == crate::windmill::MAP {
            if !saved.quests.windmill.active(time) || saved.quests.windmill.phase != 1 || j.point.is_some() {
                return Err(invalid("Return to the Miller for an active survey map."));
            }
            let distance = j.distance(point).ok_or_else(|| invalid("Use the Miller's Map outdoors."))?;
            if distance > radius {
                let bearing = crate::windmill::Bearing::new(item,point,distance);
                peer.queue_ordered_batch(bearing.messages(peer.mill_bearing))?;
                peer.mill_bearing = Some(bearing);
                peer.last_inventory_ms = Some(now_ms);
                return Ok(Vec::new());
            }
        } else if !j.distance(point).is_some_and(|d|d<=radius){return Err(invalid(&j.guidance()))}
        let geometry=geometry.ok_or_else(||invalid("Surveying requires native world geometry."))?;
        if !geometry.contact(point)||!geometry.dry_ground(point){return Err(invalid("Stand on dry, solid ground at the survey site."))}
        // Place beside the finder on reachable ground, never through the player.
        point=[[0.8,0.,0.],[-0.8,0.,0.],[0.,0.8,0.],[0.,-0.8,0.]].into_iter().find_map(|step|{
            let mut p=point;for _ in 0..3{p=geometry.walk_step(p,p.translated(step)?,0.3)?;}
            (geometry.dry_ground(p)&&j.distance(p).is_some_and(|d|d<=radius)).then_some(p)
        }).ok_or_else(||invalid("Move into a clear area near the survey site before using this map."))?;
        let m=h::mine(h::map(map_item.definition).unwrap().mine).ok_or_else(||invalid("Mine profile missing"))?;
        let object=crate::content::Object::resource(h::node_id(item),m.id,m.visual,point)?;
        scene.prepare_cell(point.cell)?;scene.check_content_live(&[],std::slice::from_ref(&object))?;
        let change=p::Change{skill:h::SURVEY,xp:0,time,raise:false,activity:Some(h::Activity::Locate{item,point:[point.cell,point.coordinates[0].to_bits(),point.coordinates[1].to_bits(),point.coordinates[2].to_bits()]})};
        let events=vec![script::chat("Deposit found. Select it and use the appropriate gathering tool. It can be harvested three times.",1).map_err(other)?];
        let mut updates=if map_item.definition==crate::windmill::MAP {
            windmill_transaction(peer,character,None,crate::windmill::Action::Locate{item,point:[point.cell,point.coordinates[0].to_bits(),point.coordinates[1].to_bits(),point.coordinates[2].to_bits()]},events,store,scene,metadata)?
        }else{item_service_transaction_profile(peer,character,&[Command::ConsumeDense{item}],&[],events,store,scene,metadata,false,false,None,Some(&change),None,None,None,None,None)?};
        updates.extend(scene.insert_content_live(object,true)?);peer.last_inventory_ms=Some(now_ms);return Ok(updates);
    }
    let node=if item>>48==0x8190{item}else{target};
    let mut entropy=[0;4];getrandom::getrandom(&mut entropy).map_err(other)?;
    let (tid,activity,material,base,variance)=if node>>48==0x8190{
        let mid=h::map_id(node);let j=saved.professions.1.jobs.get(&mid).filter(|j|j.expires>time&&j.remaining>0).ok_or_else(||invalid("That deposit has expired or belongs to another player."))?;
        let mine=h::mine(h::map(j.definition).unwrap().mine).unwrap();
        let skill=match mine.material{0x470010f2=>0x6f0025a8,0x470010f3=>0x6f002579,0x470010fe=>0x6f0025a6,0x470010f4=>0x6f0025a7,0x470010f5=>0x6f0025a9,_=>return Err(invalid("Unsupported mineral"))};
        let t=if item==node{saved.inventory.items().filter(|i|matches!(i.location,Location::Bag(_))&&h::tool(i.definition).is_some_and(|t|t.skill==skill)&&i.roll.is_none_or(|r|r.level<=1||saved.professions.get(skill).level>=u32::from(r.level)*3)).max_by_key(|i|i.roll.map_or(1,|r|r.level))}else{owned};
        let t=t.filter(|i|h::tool(i.definition).is_some_and(|t|t.skill==skill)).ok_or_else(||invalid("Carry the correct tool in your backpack: pickaxe for iron, mattock for silver, chisel for crystal, rock hammer for stone, or hatchet for wood."))?;
        (t.id,h::Activity::Mine{item:mid,tool:t.id,definition:t.definition,wear:None},mine.material,mine.quantity,mine.variance)
    }else{
        let t=owned.filter(|i|h::tool(i.definition).is_some_and(|t|t.skill==h::BUTCHERY)).ok_or_else(||invalid("Select your defeated creature and use a hunting knife from your backpack."))?;
        if loot.get(target,character,now_ms).is_none(){return Err(invalid("Butchery requires a recent corpse from your kill."))}
        let corpse=scene.examination_content(character,target).filter(|o|o.stat(0x102)==Some(0)&&o.stat(0x107).is_some()).ok_or_else(||invalid("Select a defeated creature."))?;
        let profile=p::catalog().butcher.iter().find(|b|b.id==corpse.entity).ok_or_else(||invalid("This creature cannot be butchered."))?;
        (t.id,h::Activity::Butcher{corpse:target,instance:corpse.instance_stamp(),tool:t.id,definition:t.definition,wear:None},profile.yield_material(u32::from_le_bytes(entropy)),5,0.15)
    };
    if !scene.combat_distance(character,node).is_some_and(|d|d<=4.){return Err(invalid("Move within four meters to gather."))}
    let plan=h::gather(&saved.professions,&saved.inventory,tid,activity,material,base,variance,store.next_item_id()?,u32::from_le_bytes(entropy),time)?;
    let next=saved.professions.apply(&plan.change)?;
    let tool_def=saved.inventory.items().find(|i|i.id==tid).unwrap().definition;
    let remaining=h::tool(tool_def).unwrap().durability-next.1.tool_uses.get(&tid).copied().unwrap_or(h::tool(tool_def).unwrap().durability);
    let events=vec![crate::crafting::skill_update(plan.change.skill,&next).map_err(other)?,script::chat(&format!("Gathered {}. Tool durability remaining: {remaining}.",plan.name),1).map_err(other)?];
    let depleted=node>>48==0x8190&&!next.1.jobs.contains_key(&h::map_id(node));
    let mut updates=item_service_transaction_profile(peer,character,&plan.items,&[],events,store,scene,metadata,false,false,None,Some(&plan.change),None,None,None,None,None)?;
    if depleted{updates.extend(scene.remove_content_live(node)?);}peer.last_inventory_ms=Some(now_ms);Ok(updates)
}

fn craft_item(
    peer: &mut Peer,
    character: u64,
    request: &crate::crafting::ExecuteRequest,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    now: u64,
    geometry: Option<&mut crate::geometry::Geometry>,
) -> io::Result<Vec<crate::scene::Delivery>> {
    if peer
        .last_inventory_ms
        .is_some_and(|last| now.saturating_sub(last) < crate::crafting::COOLDOWN_MS)
    {
        return Err(invalid("Wait one second before crafting again."));
    }
    let saved = &store.characters[&character];
    if !scene.can_observe(character,character)||!saved.progression.alive()||peer.combat{return Err(invalid("Crafting requires a ready living player in peace mode."))}
    if crate::lessons::requires_lesson(request.recipe) && !saved.quests.osteth.lessons.recipes().contains(&request.recipe) {
        return Err(invalid("Learn this recipe from a trainer in Shoushi."));
    }
    if matches!(request.recipe, crate::lost_wish::ANTIDOTE | crate::lost_wish::PATTERN)
        || crate::lost_wish::SADDLES.contains(&request.recipe) {
        let action = crate::lost_wish::Action::execute(request)?;
        let events = vec![crate::crafting::completed(request.recipe, true).map_err(other)?];
        let updates = lost_wish_service(peer, character, action, events, store, scene, metadata)?;
        peer.last_inventory_ms = Some(now);
        return Ok(updates);
    }
    if request.recipe == islands::ASSEMBLE {
        if !crate::data_profile::unconverted_7230() || request.spinner!=0
            || !request.ingredients.keys().copied().eq(1..=5) {
            return Err(invalid("Ben Ten's Tachi requires all five relics."));
        }
        let ids=std::array::from_fn(|i|request.ingredients[&(i as u32+1)]);
        let action=crate::osteth::Action::Lesson(crate::lessons::Action::AssembleTachi(ids));
        let events=vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates=osteth_service(peer,character,action,None,events.into(),store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);
        return Ok(updates);
    }
    if request.recipe == crate::warder_missions::RECIPE {
        if request.spinner!=0 || !request.ingredients.keys().copied().eq(1..=3) {return Err(invalid("Fuse exactly three different seal fragments."));}
        let ids=[request.ingredients[&1],request.ingredients[&2],request.ingredients[&3]];
        let events=vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates=mission_service(peer,character,crate::warder_missions::Action::Fuse(ids),events.into(),store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);return Ok(updates);
    }
    if request.recipe == crate::windmill::MAP_RECIPE {
        if request.primary != 0 || !request.ingredients.is_empty() || request.spinner != 0 {
            return Err(invalid("The Miller's Map requires an empty recipe."));
        }
        let events = vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates = windmill_transaction(peer,character,None,crate::windmill::Action::CraftMap,events,store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);
        return Ok(updates);
    }
    if request.recipe==crate::nature_gathering::RECIPE {
        let action=crate::nature_gathering::craft_action(request)?;
        let events=vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates=nature_material_transaction(peer,character,action,events,store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);return Ok(updates);
    }
    if crate::esper_camp::recipe(request.recipe) {
        if !crate::esper_camp::recipe_for_race(request.recipe, saved.creation.as_ref().map_or(1, |r| r.race)) {
            return Err(invalid("The Warder teaches only weapons for your race."));
        }
        if request.spinner!=0||request.ingredients.len()!=1||request.ingredients.get(&1)!=Some(&request.primary){return Err(invalid("Cadre Slayer crafting needs one Bone ingredient slot and no quality override."));}
        let action=crate::esper_camp::Action::Craft{recipe:request.recipe,primary:request.primary};
        let events=vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates=esper_transaction(peer,character,None,action,events,store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);return Ok(updates);
    }
    if request.recipe==crate::arwic_mines::RECIPE {
        let iron = request.ingredients.get(&1).copied()
            .filter(|_| request.spinner == 0 && request.ingredients.len() == 1)
            .ok_or_else(|| invalid("The Arwic Mines recipe needs one Iron ingredient slot and no quality override."))?;
        if request.primary != iron && crate::arwic_mines::owned(&saved.inventory, crate::arwic_mines::HAMMER) != Some(request.primary) {
            return Err(invalid("The crafting helper must be your Crude Flat Hammer or the selected Iron."));
        }
        let events=vec![crate::crafting::completed(request.recipe,true).map_err(other)?];
        let updates=arwic_exchange(peer,character,None,crate::arwic_mines::Action::Craft(iron),events,store,scene,metadata)?;
        peer.last_inventory_ms=Some(now);return Ok(updates);
    }
    if crate::crafting::recipe(request.recipe).is_none() {
        if request.ingredients.is_empty()&&request.primary!=character{return Err(invalid("Survey helper must be your character."))}
        crate::professions::require_workshop(scene,character,request.recipe)?;
        let mut entropy=[0u8;4];getrandom::getrandom(&mut entropy).map_err(|e|invalid(&format!("Craft randomness unavailable: {e}")))?;
        let mut plan=crate::professions::plan(&saved.professions,&saved.inventory,request,store.next_item_id()?,u32::from_le_bytes(entropy),crate::recovered_quests::now(),metadata)?;
        if matches!(plan.change.activity,Some(crate::harvesting::Activity::Survey{..})) {
            crate::harvesting::ground_survey(&saved.professions,&mut plan.change,geometry.ok_or_else(||invalid("Surveying requires native world geometry."))?)?;
        }
        let next=saved.professions.apply(&plan.change)?;
        let gained=next.get(plan.change.skill).available.saturating_sub(saved.professions.get(plan.change.skill).available);
        let mut events=vec![crate::crafting::completed(request.recipe,plan.success).map_err(other)?,crate::crafting::skill_update(plan.change.skill,&next).map_err(other)?,script::chat(&format!("{} {}. Gained {gained} crafting XP.",if plan.success{"Crafted"}else{"Failed to craft"},plan.name),1).map_err(other)?];
        if matches!(request.recipe, 0x6f005c64 | 0x6f005c65) {
            events.insert(0,script::extraction_notice(request.recipe==0x6f005c65,plan.success).map_err(other)?);
        }
        if let Some(crate::harvesting::Activity::Survey{item,..})=&plan.change.activity {events.push(script::chat(&next.1.jobs[item].guidance(),1).map_err(other)?);}
        let costs=if plan.gold==0{vec![]}else{vec![crate::progression::Command::SpendGold(plan.gold)]};
        let updates=item_service_transaction_profile(peer,character,&plan.items,&costs,events,store,scene,metadata,false,false,None,Some(&plan.change),None,None,None,None,None)?;
        peer.last_inventory_ms=Some(now);return Ok(updates);
    }
    let items = request.potion_plan(&saved.inventory, store.next_item_id()?)?;
    let name = if request.recipe == crate::crafting::HEALTH_RECIPE {
        "health"
    } else {
        "vigor"
    };
    let events = vec![
        crate::crafting::completed(request.recipe, true).map_err(other)?,
        script::chat(&format!("Crafted one {name} potion."), 1).map_err(other)?,
    ];
    let practice = saved.quests.potion_phase() == 1;
    let updates = item_service_transaction_quest(peer, character, &items, &[], events, store, scene, metadata, false, practice)?;
    peer.last_inventory_ms = Some(now);
    Ok(updates)
}

fn check_key_take(book: &crate::quests::Book, catalog: &crate::loot::Catalog, definition: u32, quest_now: u64) -> io::Result<()> {
    if book.permits_quest_item(catalog.foundry_key_requirement(definition), quest_now).map_err(other)? {
        Ok(())
    } else {
        Err(invalid("This key requires its matching Aerfalle's Generals objective to be underway."))
    }
}

fn open_order_cache(peer:&mut Peer,character:u64,site:&crate::order_cache::Site,key:u64,loot:&mut crate::loot::Loot,
    store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)
    ->io::Result<Vec<crate::scene::Delivery>> {
    use crate::warder_missions::Action;
    let container=site.0;
    if !scene.examination_content(character,container).is_some_and(|o|o.entity==site.2) {
        return Err(invalid("Order Cache unavailable."));
    }
    let receipt=npc_use_completion(character,container,scene)?;
    // A wrong key must not consume RNG or reserve a cache.
    let saved=&store.characters[&character];
    crate::warder_missions::plan(&saved.quests,&saved.inventory,saved.progression.level().number,
        Action::Unlock(container,key),store.next_item_id()?,crate::recovered_quests::now())?;
    let items=loot.prepare_order_cache(site,character,now)?;
    let result=(|| {
        let ids=items.iter().map(|i|i.id).collect::<Vec<_>>();
        let mut events=vec![receipt,crate::loot::opened_items(container,&ids).map_err(other)?];
        for item in items {events.push(world::create_inventory_item(&item,container,1).map_err(other)?);}
        mission_service(peer,character,Action::Unlock(container,key),events.into(),store,scene,metadata)
    })();
    if result.is_err(){loot.remove(container);}
    result
}
fn corpse_action(peer:&mut Peer,character:u64,request:crate::loot::Request,loot:&mut crate::loot::Loot,
    store:&mut Store,scene:&mut crate::scene::Scene,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now:u64)
    ->io::Result<Vec<crate::scene::Delivery>> {
    use crate::loot::Request;
    let container=match request {Request::Open(id)|Request::Close(id)=>id,Request::Take{container,..}|Request::Transmute{container,..}=>container};
    if matches!(request,Request::Close(_)){
        if container==crate::warder_missions::CHEST_INSTANCE {peer.potion_view=None;}
        if container==islands::CHEST_INSTANCE {peer.book_view=None;}
        if crate::order_cache::site(container).is_some() && loot.get(container,character,now).is_some(){loot.remove(container);}
        peer.queue_ordered_batch(vec![crate::loot::closed(container).map_err(other)?])?;return scene.close_chest(character,Some(container));
    }
    if !store.characters[&character].progression.alive() || !scene.combat_distance(character,container).is_some_and(|d|d<=4.) {
        return Err(invalid("Move within four meters of the defeated creature to loot it."));
    }
    // The recorded chest has a separate unlock, Use and pickup. Each
    // opener has their own temporary child and cannot withdraw another's.
    if container == islands::CHEST_INSTANCE {
        let saved = &store.characters[&character];
        if !scene.examination_content(character,container).is_some_and(|o|o.entity==islands::CHEST)
            || !islands::unlocked(&saved.quests.osteth.lessons,crate::recovered_quests::now()) {
            return Err(invalid("Use the Battered Key on the Battered Chest first."));
        }
        match request {
            Request::Open(_) => {
                let id=peer.book_view.filter(|v|v.0==character).map_or_else(||loot.transient_id(),|v|v.1);
                let book=islands::item(islands::BOOK,id,0);
                peer.queue_ordered_batch(vec![crate::loot::opened_items(container,&[id]).map_err(other)?,
                    world::create_inventory_item(&book,container,1).map_err(other)?])?;
                peer.book_view=Some((character,id));
                return Ok(Vec::new());
            }
            Request::Take{player,item,profile,..} if player==character => {
                let (_,id)=peer.book_view.filter(|v|v.0==player && item.is_none_or(|i|i==v.1))
                    .ok_or_else(||invalid("Open the Battered Chest first."))?;
                let mut events=vec![world::destroy_inventory_item(id,1)];
                if item.is_none(){events.push(crate::loot::bulk_done(profile,container,player,&[id],&[],None,Default::default()).map_err(other)?);}
                events.push(crate::loot::closed(container).map_err(other)?);
                let service=ServiceCompletion{events,corpse:Some(crate::item_services::CorpseSource{container,item:id,slot:0}),bulk:item.is_none(),osteth:None,lost_wish:None,mission:None,pump:None};
                let action=crate::osteth::Action::Lesson(crate::lessons::Action::IslandTake(islands::BOOK));
                let updates=osteth_service(peer,character,action,None,service,store,scene,metadata)?;
                peer.book_view=None;
                return Ok(updates);
            }
            _ => return Err(invalid("The Mysterious Book cannot be transmuted.")),
        }
    }
    if container==crate::warder_missions::CHEST_INSTANCE {
        use crate::warder_missions as m;
        let saved=&store.characters[&character];
        let t=crate::recovered_quests::now();
        if !scene.examination_content(character,container).is_some_and(|o|o.entity==m::CHEST) ||
            saved.quests.missions.phase(m::RAID,t)!=3 || saved.quests.missions.unlocked_until<=t {
            return Err(invalid("Use the Drudge Potion Chest Key on this chest first."));
        }
        match request {
            Request::Open(_) => {
                let id=peer.potion_view.filter(|v|v.0==character).map_or_else(||loot.transient_id(),|v|v.1);
                let item=m::item(m::POTION,id,0);
                peer.queue_ordered_batch(vec![crate::loot::opened_items(container,&[id]).map_err(other)?,
                    world::create_inventory_item(&item,container,1).map_err(other)?])?;
                peer.potion_view=Some((character,id));
                return Ok(Vec::new());
            }
            Request::Take{player,item,profile,..} if player==character=>{
                let (_,id)=peer.potion_view.filter(|v|v.0==player && item.is_none_or(|i|i==v.1))
                    .ok_or_else(||invalid("Open the Drudge Potion Chest before taking the potion."))?;
                let mut events=vec![world::destroy_inventory_item(id,1)];
                if item.is_none(){events.push(crate::loot::bulk_done(profile,container,player,&[id],&[],None,Default::default()).map_err(other)?);}
                events.push(crate::loot::closed(container).map_err(other)?);
                let service=ServiceCompletion{events,corpse:Some(crate::item_services::CorpseSource{container,item:id,slot:0}),bulk:item.is_none(),osteth:None,lost_wish:None,mission:None,pump:None};
                let updates=mission_service(peer,character,m::Action::Open,service,store,scene,metadata)?;
                peer.potion_view=None;
                return Ok(updates);
            }
            _=>return Err(invalid("This chest contains a quest potion.")),
        }
    }
    if crate::order_cache::site(container).is_some() {
        if loot.get(container,character,now).is_none(){return Err(invalid("Use an Emblem of Order to open the Order Cache."));}
    } else if let Some(crate::services::Service::Chest{locked,..})=scene.examination_content(character,container).and_then(|o|o.service) {
        if locked{return Err(invalid("This chest requires a key or quest condition."));}
        if matches!(request,Request::Open(_)) {
            let contents=store.chests.get(&container).map_or(&[][..],Vec::as_slice);
            let mut events=vec![crate::loot::opened_items(container,&contents.iter().map(|i|i.id).collect::<Vec<_>>()).map_err(other)?];
            for item in contents {events.push(world::create_inventory_item(item,container,1).map_err(other)?);}
            peer.validate_scene_batch(&events)?;
            let updates=scene.open_chest(character,container)?;
            peer.queue_ordered_batch(events)?;return Ok(updates);
        }
        return placed_chest_bulk(peer, character, request, container, store, scene, metadata, &loot.catalog);
    }
    let reward=loot.get(container,character,now).ok_or_else(||invalid("No loot is available to your character."))?;
    let saved = &store.characters[&character];
    if let Some(required) = scene.examination_content(character, container).and_then(|o| loot.catalog.foundry_corpse_min_level(o.entity)) {
        if u32::from(saved.progression.level().number) < required {
            return Err(invalid(&format!("You must be level {required} to loot this corpse.")));
        }
    }
    let pending=reward.items;
    if matches!(request,Request::Open(_)){
        let mut events=vec![crate::loot::opened_items(container,&pending.iter().map(|i|i.id).collect::<Vec<_>>()).map_err(other)?];
        for item in &pending {events.push(world::create_inventory_item(item,container,1).map_err(other)?);}
        peer.queue_ordered_batch(events)?;
        return scene.close_chest(character,None);
    }
    if let Request::Transmute{player,profile,..}=request {
        if player!=character{return Err(invalid("Loot request does not match this container."));}
        if pending.is_empty() {return Err(invalid("No items in this container can be transmuted."));}
        let (sales,total,status)=loot.catalog.transmute_loot(&reward.prices,&pending)?;
        let taken:Vec<_>=sales.iter().map(|&(id,_)|id).collect();
        let remaining=pending.iter().filter(|i|!taken.contains(&i.id)).map(|i|i.id).collect::<Vec<_>>();
        let mut completion=transmute_events(character,container,&pending,&sales,&saved.progression,metadata)?;
        completion.push(crate::loot::bulk_done(profile, container,player,&taken,&remaining,Some(total),status).map_err(other)?);
        completion.push(crate::ui::backpack_contents(&saved.inventory).map_err(other)?);
        peer.validate_scene_batch(&completion)?;
        if total>0 {store.progression_command(&peer.session.account,character,crate::progression::Command::AwardGold(total))?;}
        for id in taken {loot.claimed(container,id);}
        peer.queue_ordered_batch(completion)?;
        return Ok(Vec::new());
    }
    let Request::Take{player,item,profile,..}=request else {unreachable!()};
    if player!=character || item.is_some_and(|id|!pending.iter().any(|i|i.id==id)){return Err(invalid("Loot request does not match this container."));}
    if pending.is_empty(){return Err(invalid("This container is empty."));}
    let quest_now = crate::recovered_quests::now();
    let mut take = Vec::new();
    let mut withheld = None;
    for candidate in pending.iter().filter(|i|item.is_none_or(|id|id==i.id)) {
        if matches!(candidate.definition,crate::sundering::HEART | crate::sundering::EYE) {
            let source=if candidate.definition==crate::sundering::HEART {crate::sundering::GRUB} else {crate::sundering::WORKER};
            if crate::sundering::drop(&saved.quests,&saved.inventory,source)!=Some(candidate.definition) {
                withheld=Some(invalid("You already hold that item or no longer need it."));
                continue;
            }
        }
        if matches!(candidate.definition,crate::shelter::TOOL|crate::shelter::GLYPH) {
            let entity = if candidate.definition==crate::shelter::TOOL {crate::shelter::DIGGER} else {crate::shelter::SENTINEL};
            if crate::shelter::drop(&saved.quests,&saved.inventory,entity)!=Some(candidate.definition) {
                withheld=Some(invalid("You already have this item or have passed its Shelter objective."));
                continue;
            }
        }
        if crate::lessons::trophy(candidate.definition) && reward.quest_run.is_some() &&
            (reward.owner!=character || reward.quest_run!=saved.quests.osteth.lessons.active_drop(candidate.definition,quest_now)) {
            withheld=Some(invalid("That trophy belongs to a different assignment."));continue;
        }
        if crate::osteth::ingredient(candidate.definition) && reward.quest_run.is_some() &&
            (reward.owner!=character || reward.quest_run!=Some(saved.quests.osteth.brew.started)
                || !saved.quests.osteth.brew.can_claim(candidate.definition,quest_now)) {
            withheld=Some(invalid("That ingredient is not needed for your current batch."));
            continue;
        }
        if candidate.definition == crate::esper_camp::BONE &&
            (reward.quest_run != Some(saved.quests.esper.started) || !saved.quests.esper.can_loot(&saved.inventory,quest_now)) {
            withheld = Some(invalid("This bone needs the active camp quest that produced it."));
            continue;
        }
        if candidate.definition == crate::slavetaker::HEAD && reward.quest_run.is_some()
            && crate::slavetaker::drop_run(&saved.quests.recovered,&saved.inventory,quest_now) != reward.quest_run {
            withheld = Some(invalid("This head belongs to a different Slavetaker hunt."));
            continue;
        }
        if candidate.definition==crate::warder_missions::KEY && (reward.quest_run.is_none() ||
            saved.quests.missions.key_run(quest_now)!=reward.quest_run || reward.owner!=character) {
            withheld=Some(invalid("This key belongs to another Potion Raid."));continue;
        }
        if candidate.definition == crate::omishan_collection::RAWHIDE {
            let run = crate::omishan_collection::drop_run(&saved.quests.recovered,&saved.inventory,quest_now);
            if run.is_none() || run != reward.quest_run {
                withheld = Some(invalid("This rawhide requires the hunt that produced it."));
                continue;
            }
        }
        if candidate.definition==islands::NEST && !islands::can_take_sting(&saved.quests.osteth.lessons,&saved.inventory,quest_now) {
            withheld=Some(invalid("Speak to Rekemeua. You can collect The Exultant Sting once during the quest."));
            continue;
        }
        if candidate.definition==islands::AMULET && saved.inventory.items().any(|i|i.definition==islands::AMULET) {
            withheld=Some(invalid("You already have the Ancient Temple Amulet."));
            continue;
        }
        match check_key_take(&saved.quests, &loot.catalog, candidate.definition, quest_now) {
            Ok(()) => take.push(candidate),
            Err(error) => withheld = Some(error),
        }
    }
    if take.is_empty() {
        return Err(withheld.unwrap_or_else(||invalid("No loot was collected.")));
    }
    let mut updates=Vec::new();
    let mut taken=Vec::new();
    let full = item.is_none() && take.len() > saved.inventory.available_slots();
    let rejected: Vec<_> = if full {
        take.split_off(saved.inventory.available_slots()).iter().map(|i|i.id).collect()
    } else { Vec::new() };
    let status = if full {crate::loot::BulkStatus::backpack_full(!take.is_empty())} else {Default::default()};
    if take.is_empty() && full {
        let left=pending.iter().map(|i|i.id).collect::<Vec<_>>();
        let mut receipts=full_backpack_moves(character,container,&pending,&rejected,metadata)?;
        receipts.push(crate::loot::bulk_done(profile, container,player,&[],&left,None,status).map_err(other)?);
        peer.queue_ordered_batch(receipts)?;
        return Ok(Vec::new());
    }
    let count=take.len();
    if count==0 {return Err(invalid("Your backpack is full. Remaining loot stays in the container."));}
    for pending in take {
        let current=loot.get(container,character,now).ok_or_else(||invalid("Loot is no longer available."))?;
        let source_slot=current.items.iter().position(|i|i.id==pending.id).ok_or_else(||invalid("This item is no longer in the corpse."))?;
        let Some(slot)=store.characters[&character].inventory.free_slot() else {
            peer.queue_ordered_batch(vec![script::chat("Your backpack is full. Remaining loot stays in the container.",1).map_err(other)?])?;break;
        };
        let mut owned=pending.clone();owned.id=store.next_item_id()?;owned.location=crate::inventory::Location::Bag(slot);
        let remaining=current.items.iter().filter(|i|i.id!=pending.id).map(|i|i.id).collect::<Vec<_>>();
        let mut completion=vec![world::destroy_inventory_item(pending.id,1)];
        taken.push(pending.id);
        if item.is_some() {
            let state=if remaining.is_empty(){crate::loot::closed(container)}else{crate::loot::opened_items(container,&remaining)};
            completion.push(state.map_err(other)?);
        } else if taken.len()==count {
            let left_items:Vec<_>=current.items.iter().filter(|i|i.id!=pending.id).cloned().collect();
            completion.extend(full_backpack_moves(character,container,&left_items,&rejected,metadata)?);
            completion.push(crate::loot::bulk_done(profile, container,player,&taken,&remaining,None,status).map_err(other)?);
        }
        // Each item is journaled before it leaves the corpse. A full bag or a
        // failed transaction retains every item that was not granted.
        if islands::trophy(pending.definition) || (pending.definition==islands::NOTE && loot.get(container,character,now).is_some_and(|r|r.quest_run.is_some())) {
            let corpse=crate::item_services::CorpseSource{container,item:pending.id,slot:source_slot as u32};
            let action=crate::osteth::Action::Lesson(crate::lessons::Action::IslandTake(pending.definition));
            updates.extend(osteth_service(peer,character,action,None,
                ServiceCompletion{events:completion,corpse:Some(corpse),bulk:item.is_none(),pump:None,osteth:None,lost_wish:None,mission:None},store,scene,metadata)?);
        } else if crate::osteth::ingredient(pending.definition) && loot.get(container,character,now).is_some_and(|r|r.quest_run.is_some()) {
            let corpse=crate::item_services::CorpseSource{container,item:pending.id,slot:source_slot as u32};
            updates.extend(osteth_service(peer,character,crate::osteth::Action::Take(pending.definition),None,
                ServiceCompletion{events:completion,corpse:Some(corpse),bulk:item.is_none(),pump:None,osteth:None,lost_wish:None,mission:None},store,scene,metadata)?);
        } else if pending.definition==crate::slavetaker::HEAD && loot.get(container,character,now).is_some_and(|r|r.quest_run.is_some()) {
            updates.extend(recovered_item_exchange(peer,character,crate::slavetaker::BURUN,None,completion,store,scene,metadata)?);
        } else if pending.definition==crate::arwic_mines::HAMMER {
            updates.extend(arwic_exchange(peer,character,None,crate::arwic_mines::Action::Hammer,completion,store,scene,metadata)?);
        } else if pending.definition==crate::warder_missions::KEY || crate::warder_missions::PARTS.contains(&pending.definition) {
            let corpse=crate::item_services::CorpseSource{container,item:pending.id,slot:source_slot as u32};
            updates.extend(mission_service(peer,character,crate::warder_missions::Action::Take(pending.definition),
                ServiceCompletion{events:completion,corpse:Some(corpse),bulk:item.is_none(),pump:None,osteth:None,lost_wish:None,mission:None},store,scene,metadata)?);
        } else if pending.definition==crate::warder_notebook::NOTEBOOK {
            if loot.get(container,character,now).and_then(|r|r.quest_run)!=Some(store.characters[&character].quests.notebook.started){return Err(invalid("This notebook belongs to an earlier quest attempt. Defeat another Bandit."));}
            updates.extend(notebook_transaction(peer,character,crate::warder_notebook::Action::Take,completion,store,scene,metadata)?);
        } else if pending.definition==crate::esper_camp::BONE {
            let corpse=crate::item_services::CorpseSource{container,item:pending.id,slot:source_slot as u32};
            updates.extend(esper_transaction(peer,character,None,crate::esper_camp::Action::Bone,
                ServiceCompletion{events:completion,corpse:Some(corpse),bulk:item.is_none(),osteth:None,lost_wish:None,mission:None,pump:None},store,scene,metadata)?);
        } else {
            let corpse=crate::item_services::CorpseSource{container,item:pending.id,slot:source_slot as u32};
            updates.extend(item_service_transaction_profile(peer,character,&[crate::inventory::Command::Grant(owned)],&[],
                ServiceCompletion{events:completion,corpse:Some(corpse),bulk:item.is_none(),osteth:None,lost_wish:None,mission:None,pump:None},store,scene,metadata,false,false,None,None,None,None,None,None,None)?);
        }
        loot.claimed(container,pending.id);
    }
    Ok(updates)
}
fn full_backpack_moves(
    owner: u64,
    container: u64,
    remaining: &[crate::inventory::Item],
    rejected: &[u64],
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
) -> io::Result<Vec<Vec<u8>>> {
    let mut events = Vec::new();
    for (slot, item) in remaining
        .iter()
        .enumerate()
        .filter(|(_, i)| rejected.contains(&i.id))
    {
        let info = metadata
            .get(&item.definition)
            .and_then(|m| *m)
            .ok_or_else(|| invalid("Missing item metadata."))?;
        let source = crate::item_services::CorpseSource {
            container,
            item: item.id,
            slot: slot as u32,
        };
        events.push(
            crate::item_services::bulk_move(
                owner,
                item,
                info,
                source,
                crate::item_services::BulkMove::Full,
            )
            .map_err(other)?,
        );
    }
    Ok(events)
}

/// Retail moves each sale to the money bag, updates gold and removes the
/// temporary item before completing the batch. No backpack slot is consumed.
fn transmute_events(
    owner: u64,
    container: u64,
    contents: &[crate::inventory::Item],
    sales: &[(u64, u32)],
    initial: &crate::progression::Progression,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
) -> io::Result<Vec<Vec<u8>>> {
    let mut events = Vec::new();
    let mut state = initial.clone();
    let mut sold = 0;
    for (index, item) in contents.iter().enumerate() {
        let Some(&(id, amount)) = sales.get(sold) else {
            break;
        };
        if item.id != id {
            continue;
        }
        let info = metadata
            .get(&item.definition)
            .and_then(|m| *m)
            .ok_or_else(|| invalid("Missing transmutation metadata."))?;
        let source = crate::item_services::CorpseSource {
            container,
            item: id,
            slot: (index - sold) as u32,
        };
        events.push(world::contain_chest_item(id));
        events.push(
            crate::item_services::bulk_move(
                owner,
                item,
                info,
                source,
                crate::item_services::BulkMove::Transmute,
            )
            .map_err(other)?,
        );
        let next = state
            .apply(&crate::progression::Command::AwardGold(amount))
            .map_err(other)?;
        events.extend(next.private_changes(&state));
        state = next;
        events.push(crate::item_services::removed(id).map_err(other)?);
        sold += 1;
    }
    Ok(events)
}

fn placed_chest_bulk(
    peer: &mut Peer,
    character: u64,
    request: crate::loot::Request,
    chest: u64,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    catalog: &crate::loot::Catalog,
) -> io::Result<Vec<crate::scene::Delivery>> {
    use crate::loot::{BulkStatus, Request};
    let (player, transmute, profile) = match request {
        Request::Take {
            player, item: None, profile, ..
        } => (player, false, profile),
        Request::Transmute { player, profile, .. } => (player, true, profile),
        _ => return Err(invalid("Unsupported chest action.")),
    };
    if player != character {
        return Err(invalid("Chest request belongs to a different player."));
    }
    let contents = store.chests.get(&chest).map_or(&[][..], Vec::as_slice);
    if scene.viewed_chest(character) != Some(chest) {
        let status = BulkStatus {
            detail: 1052,
            result: 1052,
        };
        let left = contents.iter().map(|item| item.id).collect::<Vec<_>>();
        peer.queue_ordered_batch(vec![
            crate::loot::bulk_done(profile, chest, character, &[], &left, transmute.then_some(0), status)
                .map_err(other)?,
        ])?;
        return Ok(Vec::new());
    }
    let saved = &store.characters[&character];
    let mut sales = Vec::new();
    let (ids, gold, mut status) = if transmute {
        let (quotes, total, status) = catalog.transmute_items(contents)?;
        sales = quotes;
        (
            sales.iter().map(|&(id, _)| id).collect(),
            Some(total),
            status,
        )
    } else {
        let mut ids = Vec::new();
        let now = crate::recovered_quests::now();
        for item in contents {
            if check_key_take(&saved.quests, catalog, item.definition, now).is_err() {
                continue;
            }
            ids.push(item.id);
        }
        (ids, None, BulkStatus::default())
    };
    let transfer =
        store.bulk_chest_candidate(&peer.session.account, character, chest, &ids, gold)?;
    let ids: Vec<_> = transfer.moved.iter().map(|(_, i)| i.id).collect();
    if !transfer.full.is_empty() {status = BulkStatus::backpack_full(!ids.is_empty());}
    let left: Vec<_> = transfer.contents.iter().map(|i| i.id).collect();
    let mut personal = Vec::new();
    let mut grants = Vec::new();
    let mut removed = Vec::new();
    for (slot, item) in &transfer.moved {
        let destroy = world::destroy_inventory_item(item.id, 1);
        if !transmute {
            let info = metadata
                .get(&item.definition)
                .and_then(|info| *info)
                .ok_or_else(|| invalid("Chest item metadata unavailable."))?;
            let source = crate::item_services::CorpseSource {
                container: chest,
                item: item.id,
                slot: u32::from(*slot),
            };
            personal.push(world::contain_chest_item(item.id));
            if let Some(&(target,total)) = transfer.absorbed.get(&item.id) {
                let instance = grants.iter().find(|&&(id,_)| id == target).map(|&(_,n)| n)
                    .map_or_else(|| scene.inventory_instance(character,target).map_err(other), Ok)?;
                let mut absorbed = item.clone();
                absorbed.location = crate::inventory::Location::Bag(0);
                personal.push(crate::item_services::bulk_move(character,&absorbed,info,source,
                    crate::item_services::BulkMove::Absorbed).map_err(other)?);
                personal.push(world::visual_int(target,instance,0x106,total));
                personal.push(destroy.clone());
                removed.push(destroy);
                continue;
            }
            let instance = scene.admit_inventory_grant(character,item.id).map_err(other)?;
            personal.push(
                crate::item_services::bulk_move(
                    character,
                    item,
                    info,
                    source,
                    crate::item_services::BulkMove::Take,
                )
                .map_err(other)?,
            );
            personal.push(world::inventory_item_owner(item.id, 1, 1, 0));
            personal.push(world::inventory_item_owner(item.id, 1, 2, character));
            // Across avatar lifetimes AC2E also has to introduce the new instance.
            if instance != 1 {
                personal
                    .push(world::create_inventory_item(item, character, instance).map_err(other)?);
            }
            grants.push((item.id, instance));
        }
        removed.push(destroy);
    }
    if transmute {
        personal.extend(transmute_events(
            character,
            chest,
            contents,
            &sales,
            &saved.progression,
            metadata,
        )?);
    } else {
        personal.extend(full_backpack_moves(
            character,
            chest,
            &transfer.contents,
            &transfer.full,
            metadata,
        )?);
    }
    personal.extend(
        saved
            .quests
            .shelter_inventory_update(&saved.inventory, &transfer.bag)
            .map_err(other)?,
    );
    personal
        .push(crate::loot::bulk_done(profile, chest, character, &ids, &left, gold, status).map_err(other)?);
    if transmute {
        personal.push(crate::ui::backpack_contents(&transfer.bag).map_err(other)?);
    }
    let mut updates = Vec::new();
    if !ids.is_empty() {
        removed.push(crate::loot::opened_items(chest, &left).map_err(other)?);
        for viewer in scene.other_chest_viewers(chest, character) {
            updates.extend(removed.iter().map(|wire| crate::scene::Delivery {
                recipient: viewer,
                data: wire.clone().into(),
            }));
        }
    }
    peer.validate_scene_batch(&personal)?;
    store.commit_bulk_chest(transfer)?;
    for (id, instance) in grants {
        scene
            .inventory_granted(character, id, instance)
            .map_err(other)?;
    }
    peer.queue_ordered_batch(personal)?;
    Ok(updates)
}

fn chest_item_transfer(
    peer: &mut Peer,
    character: u64,
    chest: u64,
    id: u64,
    drag: Option<&crate::inventory_request::ChestRequest>,
    store: &mut Store,
    scene: &mut crate::scene::Scene,
    metadata: &BTreeMap<u32, Option<crate::inventory_request::Metadata>>,
    catalog: &crate::loot::Catalog,
) -> io::Result<Vec<crate::scene::Delivery>> {
    if scene.viewed_chest(character) != Some(chest) {
        return Err(invalid("Open the chest within reach first."));
    }
    let capacity = scene.reachable_chest_capacity(character, chest)
        .ok_or_else(|| invalid("Chest is out of reach."))?;
    let saved = &store.characters[&character];
    let deposit = drag.filter(|r| r.direction == 34);
    let withdrawal = drag.filter(|r| r.direction == 20);
    let transfer = if let Some(request) = deposit {
        if request.moved.owner != character {
            return Err(invalid("Invalid backpack owner."));
        }
        store.chest_deposit(
            &peer.session.account,
            character,
            chest,
            id,
            request.moved.quantity as u32,
            request.moved.destination,
            capacity,
        )?
    } else {
        let stored = store
            .chests
            .get(&chest)
            .and_then(|items| items.iter().find(|i| i.id == id))
            .ok_or_else(|| invalid("The item is no longer in this chest."))?;
        check_key_take(
            &saved.quests,
            catalog,
            stored.definition,
            crate::recovered_quests::now(),
        )?;
        let index = store.chests[&chest].iter().position(|i| i.id == id).unwrap();
        let (quantity, slot) = if let Some(request) = withdrawal {
            if request.target != character || request.moved.owner != chest {
                return Err(invalid("Invalid chest pickup owner."));
            }
            (request.moved.quantity as u32, request.moved.destination)
        } else {
            (stored.quantity, saved.inventory.pickup_slot(stored).unwrap_or(crate::inventory::BAG_SLOTS))
        };
        match store.chest_withdraw(&peer.session.account, character, chest, id, quantity, slot) {
            Ok(transfer) => transfer,
            Err(error) if error.get_ref().and_then(|e| e.downcast_ref::<crate::inventory::InventoryError>())
                .is_some_and(|e| matches!(e, crate::inventory::InventoryError::NoSpace)) => {
                let info = metadata.get(&stored.definition).and_then(|m| *m).ok_or_else(|| invalid("Missing chest item metadata."))?;
                let source = crate::item_services::CorpseSource { container: chest, item: id, slot: index as u32 };
                let mut rejected = stored.clone();
                rejected.location = crate::inventory::Location::Bag(0);
                rejected.quantity = quantity;
                let wire = if let Some(request) = withdrawal {
                    request.rejected(index as u16, stored.definition, info, 1085)
                } else {
                    crate::item_services::pickup_receipt(character, &rejected, info, Some(source), crate::item_services::Pickup::Full)
                };
                peer.queue_ordered_batch(vec![wire.map_err(other)?])?;
                return Ok(Vec::new());
            }
            Err(error) => return Err(error),
        }
    };
    let item = &transfer.item;
    let info = metadata
        .get(&item.definition)
        .and_then(|m| *m)
        .ok_or_else(|| invalid("Chest item metadata unavailable."))?;
    let remaining = transfer
        .stack
        .as_ref()
        .map_or(0, |s| s.source_quantity - s.moved);
    let merged = transfer
        .stack
        .as_ref()
        .is_some_and(|s| s.previous_target > 0);
    let mut shared = Vec::new();
    let mut personal = Vec::new();
    let mut retired_source = None;
    let instance = if let Some(request) = deposit {
        let instance = scene.inventory_instance(character, id).map_err(other)?;
        let source = saved
            .inventory
            .items()
            .find(|i| i.id == id)
            .ok_or_else(|| invalid("Missing deposit source."))?;
        let crate::inventory::Location::Bag(slot) = source.location else {
            return Err(invalid("Unequip the item first."));
        };
        personal.push(
            request
                .completion(
                    slot,
                    transfer.chest_slot,
                    item.definition,
                    info,
                    (!merged).then_some(item.id),
                    remaining > 0,
                )
                .map_err(other)?,
        );
        if remaining > 0 {
            personal.push(world::visual_int(id, instance, 0x106, remaining));
        }
        if merged {
            shared.push(world::visual_int(item.id, 1, 0x106, item.quantity));
            if remaining == 0 {
                retired_source = Some(instance);
            }
        } else {
            shared.push(world::create_inventory_item(item, chest, 1).map_err(other)?);
        }
        None
    } else {
        let source = crate::item_services::CorpseSource {container: chest, item: id, slot: u32::from(transfer.chest_slot)};
        let crate::inventory::Location::Bag(slot) = item.location else { return Err(invalid("Missing backpack slot.")); };
        let receipt = if let Some(request) = withdrawal {
            request.completion(transfer.chest_slot, slot, item.definition, info, (!merged).then_some(item.id), remaining > 0)
        } else if merged {
            let mut absorbed = store.chests[&chest][usize::from(transfer.chest_slot)].clone();
            absorbed.location = crate::inventory::Location::Bag(0);
            crate::item_services::pickup_receipt(character, &absorbed, info, Some(source), crate::item_services::Pickup::Absorbed)
        } else {
            crate::item_services::acquired_from(character, item, info, Some(source))
        }.map_err(other)?;
        if remaining > 0 {
            shared.push(world::visual_int(id, 1, 0x106, remaining));
        }
        if merged {
            let instance = scene.inventory_instance(character, item.id).map_err(other)?;
            if remaining == 0 { personal.push(world::contain_chest_item(id)); }
            personal.push(receipt);
            personal.push(world::visual_int(item.id, instance, 0x106, item.quantity));
            if remaining == 0 {
                personal.push(world::destroy_inventory_item(id, 1));
            }
            None
        } else {
            let instance = scene.admit_inventory_grant(character, item.id).map_err(other)?;
            personal.push(world::create_inventory_item(item, character, instance).map_err(other)?);
            personal.push(receipt);
            Some(instance)
        }
    };
    shared.push(
        crate::loot::opened_items(
            chest,
            &transfer.contents.iter().map(|i| i.id).collect::<Vec<_>>(),
        )
        .map_err(other)?,
    );
    if matches!(
        item.definition,
        crate::shelter::TOOL | crate::shelter::GLYPH
    ) {
        personal.extend(
            saved
                .quests
                .shelter_inventory_update(&saved.inventory, &transfer.bag)
                .map_err(other)?,
        );
    }
    let mut updates = Vec::new();
    for viewer in scene.other_chest_viewers(chest, character) {
        if deposit.is_none() && remaining == 0 {
            updates.push(crate::scene::Delivery {
                recipient: viewer,
                data: world::destroy_inventory_item(id, 1).into(),
            });
        }
        for wire in &shared {
            updates.push(crate::scene::Delivery {
                recipient: viewer,
                data: wire.clone().into(),
            });
        }
    }
    personal.extend(shared);
    if let Some(instance) = retired_source {
        personal.push(world::inventory_item_owner(id, instance, 1, 0));
        personal.push(world::destroy_inventory_item(id, instance));
    }
    peer.validate_scene_batch(&personal)?;
    let destination_id = item.id;
    store.commit_chest(transfer)?;
    if let Some(instance) = instance {
        scene
            .inventory_granted(character, destination_id, instance)
            .map_err(other)?;
    } else if deposit.is_some() && remaining == 0 {
        scene.inventory_removed(character, id).map_err(other)?;
    }
    peer.queue_ordered_batch(personal)?;
    Ok(updates)
}

fn drop_ground_item(peer:&mut Peer, character:u64, request:&crate::inventory_request::DropRequest,
    store:&mut Store, scene:&mut crate::scene::Scene,
    metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now_ms:u64) -> io::Result<Vec<crate::scene::Delivery>> {
    if peer.last_inventory_ms.is_some_and(|last|now_ms.saturating_sub(last)<100) {return Err(invalid("Please wait before moving another item."));}
    let position=scene.player_placement(character).ok_or_else(||invalid("Wait until you arrive in the world."))?;
    let saved=&store.characters[&character];
    request.moved.checked_command(character,&saved.inventory).map_err(other)?;
    if saved.professions.1.jobs.get(&request.moved.item).is_some_and(|j|j.point.is_none()){
        return Err(invalid("Active survey maps belong to their surveyor and cannot be dropped or traded."));
    }
    let dropped=store.drop_candidate(&peer.session.account,character,request.moved.item,position)?;
    scene.validate_drop(&dropped)?;
    let info=metadata.get(&dropped.item.definition).and_then(|m|*m).ok_or_else(||invalid("This item's ground profile is unavailable."))?;
    // Validate the return-to-inventory profile before removing any ownership.
    crate::item_services::acquired(character,&dropped.item,info).map_err(other)?;
    let instance=scene.inventory_instance(character,dropped.item.id).map_err(other)?;
    let mut events=vec![request.completion(dropped.item.definition,info).map_err(other)?,
        world::destroy_inventory_item(dropped.item.id,instance)];
    if matches!(dropped.item.definition,crate::shelter::TOOL|crate::shelter::GLYPH) {
        let after=saved.inventory.apply(&crate::inventory::Command::ConsumeDense{item:dropped.item.id}).map_err(other)?;
        events.extend(saved.quests.shelter_inventory_update(&saved.inventory,&after).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.drop_item(&peer.session.account,character,dropped.item.id,position)?;
    scene.inventory_removed(character,dropped.item.id).map_err(other)?;
    let deliveries=scene.add_drop(&dropped)?;
    peer.last_inventory_ms=Some(now_ms);peer.queue_ordered_batch(events)?;Ok(deliveries)
}
fn pickup_ground_item(peer:&mut Peer,character:u64,id:u64,store:&mut Store,scene:&mut crate::scene::Scene,
    catalog:&crate::loot::Catalog,metadata:&BTreeMap<u32,Option<crate::inventory_request::Metadata>>,now_ms:u64) -> io::Result<Vec<crate::scene::Delivery>> {
    if peer.last_inventory_ms.is_some_and(|last|now_ms.saturating_sub(last)<100) {return Err(invalid("Please wait before moving another item."));}
    if !scene.combat_distance(character,id).is_some_and(|d|d<=4.) {return Err(invalid("Move within four meters to pick up the item."));}
    let item=store.pickup_candidate(&peer.session.account,character,id)?;
    check_key_take(&store.characters[&character].quests, catalog, item.definition, crate::recovered_quests::now())?;
    let info=metadata.get(&item.definition).and_then(|m|*m).ok_or_else(||invalid("Item metadata is unavailable."))?;
    let instance=scene.admit_inventory_grant(character,item.id).map_err(other)?;
    let mut events=vec![world::create_inventory_item(&item,character,instance).map_err(other)?,
        crate::item_services::acquired(character,&item,info).map_err(other)?];
    if matches!(item.definition,crate::shelter::TOOL|crate::shelter::GLYPH|crate::sundering::HEART|crate::sundering::EYE) {
        let saved=&store.characters[&character];
        let after=saved.inventory.apply(&crate::inventory::Command::Grant(item.clone())).map_err(other)?;
        events.extend(saved.quests.shelter_inventory_update(&saved.inventory,&after).map_err(other)?);
    }
    peer.validate_scene_batch(&events)?;
    store.pickup_item(&peer.session.account,character,id)?;
    let deliveries=scene.remove_drop(id)?;
    scene.inventory_granted(character,item.id,instance).map_err(other)?;
    peer.last_inventory_ms=Some(now_ms);peer.queue_ordered_batch(events)?;Ok(deliveries)
}
pub fn run(config: Config) -> io::Result<()> {
    run_with_auth(config, None)
}
pub fn run_with_auth(config: Config, auth_data: Option<PathBuf>) -> io::Result<()> {
    run_with_services(config, auth_data, false)
}
pub fn run_local_accounts(config: Config, auth_data: PathBuf) -> io::Result<()> {
    run_with_services(config, Some(auth_data), true)
}
pub fn run_with_services(config: Config, auth_data: Option<PathBuf>, local_accounts: bool) -> io::Result<()> {
    println!("{}", crate::licensing::notice());
    if !config.bind.is_ipv4() || ((auth_data.is_none() || local_accounts) && !config.bind.ip().is_loopback()) {
        return Err(invalid(
            "developer authentication requires an IPv4 loopback bind",
        ));
    }
    if let Some(root) = &auth_data {
        if !root.join("accounts.journal").is_file() || !root.join("tickets").is_dir() {
            return Err(invalid(
                "Initialize account storage before enabling public ticket authentication.",
            ));
        }
        if local_accounts {
            println!("Loopback accounts enabled; only the configured existing developer profile may use no-ticket login.");
        } else {
            println!("Public native-ticket authentication enabled; developer/no-ticket login is disabled.");
        }
    }
    if config.bind.port() == 0 || config.bind.port() == u16::MAX {
        return Err(invalid("choose a nonzero base port with a free port+1"));
    }
    if config.account.is_empty()
        || config.account.len() > 32
        || !config
            .account
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(invalid(
            "account must have 1-32 ASCII letters, digits or underscores",
        ));
    }
    if config.map_travel && (!config.bind.ip().is_loopback() || !config.initialize_ui || config.game_data.is_none()) {
        return Err(invalid("--test-map-travel requires a loopback server with DAT world/UI enabled."));
    }
    let mut map_landscape = if config.map_travel {
        println!("Local testing: double-click map travel enabled.");
        Some(crate::map_travel::Landscape::load(config.game_data.as_deref().unwrap())?)
    } else { None };
    let mut bootstrap = config
        .game_data
        .as_deref()
        .map(crate::bootstrap::Bootstrap::load)
        .transpose()?;
    // Replaying trained skills can initialize the process-wide skill catalog.
    // Select the native data profile before opening the character store.
    let mut store = Store::open(&config.data)?;
    let mut allegiances=crate::allegiance::membership::Memberships::open(&config.data.join("allegiances.journal"))?;
    allegiances.retain_characters(|id|store.characters.get(&id).is_some_and(|c|!c.deleted))?;
    // UI initialization sends the data's own UI state, so its client must read that data
    // release: converted build-7148 data, or the installed 7230 data for 7230 clients.
    if config.initialize_ui && bootstrap.is_none() {
        return Err(invalid(
            "UI initialization requires build-7148 or 7230 game data (--game-data)",
        ));
    }
    let mut esper_story: Option<Arc<[u8]>> = None;
    let mut sundering_story: Option<Arc<[u8]>> = None;
    let mut drudge = None;
    let mut inventory_metadata = BTreeMap::new();
    let mut merchant_catalog = None;
    if (config.lifestones || config.portals) && !config.initialize_ui {
        return Err(invalid(
            "world interactions require --initialize-ui true",
        ));
    }
    let unreal_gameplay = config.initialize_ui
        && std::env::var("PYREALIUM_UNREAL_LEGIONS_DATA").as_deref() == Ok("1");
    let starter_equipment = config.initialize_ui;
    let initial_ui = if config.initialize_ui {
        let unreal = std::env::var("PYREALIUM_UNREAL_LEGIONS_DATA").as_deref() == Ok("1");
        let directory = config.game_data.as_ref().unwrap();
        let mut portal = crate::dat::Dat::open(directory.join("portal.dat"))?;
        let wlib = portal.read(0x56000005)?;
        crate::ui::validate_wlib(&wlib).map_err(|e| other(format!("HUD WLIB: {e}")))?;
        crate::ui::validate_skills_wlib(&wlib).map_err(|e| other(format!("skills WLIB: {e}")))?;
        crate::skills::validate_assets(&mut portal)?;
        crate::abilities::validate_assets(&mut portal)?;
        crate::skill_presentation::validate_assets(&mut portal)?;
        crate::emotes::validate_assets(&mut portal)?;
        crate::quests::validate_assets(&mut portal)?;
        drudge = Some(crate::drudge::Intro::load(&mut portal)?);
        if config.portals {
            esper_story = Some(crate::ui::esper_story(&portal.read(0x70001a86)?)?.into());
            sundering_story = Some(crate::ui::sundering_story(&portal.read(0x70001a87)?)?.into());
        }
        if unreal {
            crate::ui::validate_inventory_wlib(&wlib).map_err(other)?;
            let potion = crate::item_services::validate_potion(&mut portal)?;
            inventory_metadata.insert(crate::item_services::POTION_DEFINITION, Some(potion));
        }
        crate::crafting::validate_wlib(&wlib).map_err(|e| other(format!("crafting WLIB: {e}")))?;
        // These packages are executed by the original client VM. AC2:Unreal
        // decodes the wire messages directly and does not run these WLIB classes.
        // Keep the original-client profile strict; this opt-in is Unreal-only.
        if !unreal {
            crate::ui::validate_layouts(&wlib, &crate::merchants::LAYOUTS).map_err(|e| other(format!("merchants WLIB: {e}")))?;
            crate::ui::validate_layouts(&wlib, &crate::groups::LAYOUTS).map_err(|e| other(format!("groups WLIB: {e}")))?;
            crate::ui::validate_layouts(&wlib, &crate::interaction::LAYOUTS).map_err(|e| other(format!("interaction WLIB: {e}")))?;
            crate::ui::validate_layouts(&wlib, &crate::allegiance::LAYOUTS).map_err(|e| other(format!("allegiance WLIB: {e}")))?;
        }
        if starter_equipment
            || config.lifestones
            || config.portals
            || store
                .characters
                .values()
                .any(|c| !c.deleted && c.inventory.items().next().is_some())
        {
            crate::ui::validate_inventory_wlib(&wlib).map_err(|e| other(format!("inventory WLIB: {e}")))?;
            if config.initialize_ui {
                // String tables live in the locale archive, not portal.dat.
                let mut locale = crate::dat::Dat::open(directory.join("local_English.dat"))?;
                locale.read(0x25000014)?;
            }
            if config.initialize_ui {
                for (definition,metadata) in crate::shelter::validate(&mut portal)?.into_iter()
                    .chain(crate::arwic_mines::validate(&mut portal)?)
                    .chain(crate::windmill::validate(&mut portal)?)
                    .chain(crate::esper_camp::validate(&mut portal)?)
                    .chain(crate::slavetaker::validate(&mut portal)?)
                    .chain(crate::warder_missions::validate(&mut portal)?)
                    .chain(crate::warder_notebook::validate(&mut portal)?)
                    .chain(crate::pumping_iron::validate(&mut portal)?)
                    .chain(crate::nature_exchanges::validate(&mut portal)?) {
                    inventory_metadata.insert(definition,Some(metadata));
                }
                for (definition, metadata) in crate::lessons::metadata(&mut portal)? {
                    inventory_metadata.entry(definition).or_default().get_or_insert(metadata);
                }
                for (definition, metadata) in crate::osteth::metadata(&mut portal)?.into_iter().chain(crate::apparel::opal_metadata(&mut portal)?) {
                    inventory_metadata.insert(definition,Some(metadata));
                }
                for (definition, visual) in crate::lost_wish::ITEMS {
                    portal.read(visual)?;
                    inventory_metadata.insert(definition, Some(crate::inventory_request::Metadata::load(&mut portal,definition)?));
                }
            }
            if unreal_gameplay {
                for (definition,metadata) in crate::apparel::validate(&mut portal)?.into_iter().chain(crate::omishan_collection::validate(&mut portal)?) {inventory_metadata.insert(definition,Some(metadata));}
                let report=crate::recovered_quests::report();
                inventory_metadata.insert(report,Some(crate::inventory_request::Metadata::load(&mut portal,report)?));
                inventory_metadata.insert(crate::recovered_quests::BAG,Some(crate::recovered_quests::delivery_metadata(&mut portal)?));
                for key in crate::hunting_quests::profiles().iter().filter_map(|q|q.key.as_ref()) {
                    portal.read(key.visual)?;
                    inventory_metadata.insert(key.item,Some(crate::inventory_request::Metadata::load(&mut portal,key.item)?));
                }
            }
            if starter_equipment {
                for (definition, metadata) in crate::starter_gear::validate(&mut portal)? {
                    inventory_metadata.insert(definition, Some(metadata));
                }
            }
            if config.initialize_ui {
                let catalog = if unreal_gameplay {crate::merchants::Catalog::validate_legions(&mut portal)?}else{crate::merchants::Catalog::validate(&mut portal)?};
                for (definition, metadata) in catalog.entries() {
                    inventory_metadata.insert(definition, Some(metadata));
                }
                merchant_catalog = Some(catalog);
                crate::crafting::validate_assets(&mut portal)?;
                crate::professions::validate_assets(&mut portal,&mut inventory_metadata)?;
                let vigor = crate::crafting::validate_vigor(&mut portal)?;
                inventory_metadata.insert(crate::crafting::VIGOR_OUTPUT, Some(vigor));
            }
            for item in store.characters.values().filter(|c|!c.deleted).flat_map(|c|c.inventory.items()).chain(store.drops.values().map(|d|&d.item)).chain(store.chests.values().flatten()) {
                    portal.read(item.definition)?;
                    portal.read(item.visual)?;
                    if !inventory_metadata.contains_key(&item.definition) {
                        if inventory_metadata.len() >= 4096 {
                            return Err(invalid("inventory metadata capacity exceeded"));
                        }
                        let metadata =
                            crate::inventory_request::Metadata::load(&mut portal, item.definition);
                        if let Err(error) = &metadata {
                            eprintln!(
                                "Bag sorting unavailable for definition {:#010x}: {error}",
                                item.definition
                            );
                        }
                        inventory_metadata.insert(item.definition, metadata.ok());
                    }
            }
        }
        println!(
            "Experimental HUD and owned-inventory initialization enabled; native acceptance pending."
        );
        Some(crate::ui::empty_player().map_err(other)?)
    } else {
        None
    };
    let content = match config.content.as_deref() {
        Some(path) if path == std::path::Path::new("none") => crate::content::Content::default(),
        Some(path) if path == std::path::Path::new("world") => {
            let directory = config
                .game_data
                .as_deref()
                .ok_or_else(|| invalid("--content world requires --game-data"))?;
            let content = crate::content::Content::world(directory)?;
            println!(
                "Loaded {} placed world objects.",
                content.len()
            );
            content
        }
        Some(path) if path == std::path::Path::new("observed") => {
            let directory = config
                .game_data
                .as_deref()
                .ok_or_else(|| invalid("--content observed requires --game-data"))?;
            let content = crate::content::Content::observed(directory)?;
            println!(
                "Loaded {} objects from the observed actor snapshot; stationary presentation only.",
                content.len()
            );
            content
        }
        Some(path) => {
            let directory = config
                .game_data
                .as_deref()
                .ok_or_else(|| invalid("--content requires --game-data"))?;
            let content = crate::content::Content::load(path, directory)?;
            println!(
                "Loaded {} stationary content objects; interactions and AI remain unfinished.",
                content.len()
            );
            content
        }
        None => match config.game_data.as_deref() {
            Some(directory) => {
                let content = crate::content::Content::bundled(directory)?;
                println!(
                    "Loaded {} bundled stationary content objects; interactions and AI remain unfinished.",
                    content.len()
                );
                content
            }
            None => crate::content::Content::default(),
        },
    };
    let mut content = content;
    if config.admin_bind.is_some() && config.content_overlay.is_none() {
        return Err(invalid("--admin-bind needs --content-overlay: live edits are saved there"));
    }
    if let Some(path) = config.content_overlay.as_deref().filter(|path| !path.exists() && config.admin_bind.is_some()) {
        println!("World-builder overlay {} does not exist yet; live edits will create it.", path.display());
    } else if let Some(path) = config.content_overlay.as_deref() {
        let directory = config.game_data.as_deref().ok_or_else(|| invalid("--content-overlay requires --game-data"))?;
        let added = content.extend(path, directory)?;
        println!("Loaded {added} world-builder overlay objects from {}.", path.display());
    }
    // An overlay's rules sit beside it as NAME.rules.tsv unless named explicitly.
    let sidecar = config.world_rules.clone().or_else(|| config.content_overlay.as_deref().map(|path| path.with_extension("rules.tsv")));
    let rules_path = sidecar.clone().filter(|path| path.is_file());
    let world_rules = match rules_path.as_deref() {
        Some(path) => {
            let rules = crate::world_rules::Rules::load(path)?;
            println!("Loaded world rules from {}: {} stats, {} behaviour, {} loot tables, {} patrols, {} spawn groups.",
                path.display(), rules.stats.len(), rules.behaviour.len(), rules.loot.len(), rules.patrols.len(), rules.groups.len());
            rules
        }
        None => crate::world_rules::Rules::default(),
    };
    let mut projectiles = crate::projectiles::Projectiles::default();
    let mut wards = specialties::Wards::default();
    let mut corpse_loot=crate::loot::Loot::default();
    if let Ok(value)=std::env::var("AC2_TEST_LOOT_SEED") {
        corpse_loot.seed_for_test(value.parse().map_err(|_|invalid("invalid test loot seed"))?)?;
        println!("Test-only reproducible loot seed enabled.");
    }
    if unreal_gameplay {
        let mut portal=crate::dat::Dat::open(config.game_data.as_ref().unwrap().join("portal.dat"))?;
        corpse_loot.catalog=crate::loot::Catalog::load_with_rules(&mut portal,&mut inventory_metadata,&world_rules)?;
        corpse_loot.catalog.load_transmutation(config.game_data.as_ref().unwrap(),inventory_metadata.keys().copied())?;
    } else if config.initialize_ui && crate::warder_missions::PARTS.iter().all(|id|inventory_metadata.get(id).is_some_and(Option::is_some)) {
        corpse_loot.catalog.trophies.quest_fragments()?;
        corpse_loot.catalog.load_cache(config.game_data.as_ref().unwrap(),&mut inventory_metadata)?;
    }
    let mut encounters = config
        .encounters
        .as_deref()
        .filter(|path| *path != std::path::Path::new("none"))
        .map(|path| crate::encounters::Encounters::load_with_rules(path, &content, &world_rules))
        .transpose()?;
    if let (Some(runtime),Some(directory))=(&mut encounters,config.game_data.as_deref()) {
        runtime.load_motion(&content,directory)?;
        println!("Creature locomotion loaded from native motion descriptors and placement scales.");
    }
    if config.initialize_ui {
        if let Some(runtime) = &mut encounters {
            // Corpse loot is normal gameplay, independent of optional starter content.
            runtime.enable_loot();
        }
    }
    let combat_count=content.objects().filter(|o|encounters.as_ref().is_some_and(|e|e.is_creature(o.id))).count();
    let outdoor_count=content.objects().filter(|o|(1..=64).contains(&(o.placement.cell&65535))
        && encounters.as_ref().is_some_and(|e|e.is_creature(o.id))).count();
    let vendor_count=content.objects().filter(|o|o.service==Some(crate::services::Service::Vendor)).count();
    println!("Population: {combat_count} combat actors ({outdoor_count} outdoors), {vendor_count} native vendors. Captured and separately documented inferred placements; AC2E combat/loot rules.");
    let portal_routes = if config.portals {
        let routes = crate::portals::Routes::for_content(
            &content,
            config.game_data.as_deref().unwrap(),
            config.content.as_deref(),
        )?;
        println!(
            "Loaded {} development portal routes for the selected content pack.",
            routes.len()
        );
        routes
    } else {
        crate::portals::Routes::default()
    };
    let examination_names = if config.initialize_ui {
        let mut names = crate::examination::Names::load(
            config.game_data.as_deref().unwrap(),
            content.objects().map(|object| object.entity).chain(
                store
                    .characters
                    .values()
                    .filter(|character| !character.deleted)
                    .flat_map(|character| character.inventory.items().map(|item| item.definition))
                    .chain(inventory_metadata.keys().copied()),
            ),
        )?;
        names.load_weapon_stats(config.game_data.as_deref().unwrap(), inventory_metadata.iter().filter_map(|(id, info)| {
            info.as_ref()?.equipment.filter(|e| e.valid & 0xc0 != 0).map(|_| *id)
        }))?;
        names
    } else {
        crate::examination::Names::default()
    };
    let primary = UdpSocket::bind(config.bind)?;
    let mut secondary_addr = config.bind;
    secondary_addr.set_port(config.bind.port() + 1);
    let secondary = UdpSocket::bind(secondary_addr)?;
    primary.set_nonblocking(true)?;
    secondary.set_nonblocking(true)?;
    println!(
        "Listening on {} and {}; {} (7148 / experimental 7230).",
        config.bind,
        secondary_addr,
        if auth_data.is_some() {
            "authenticated native-ticket accounts"
        } else {
            "local developer account configured"
        }
    );
    if bootstrap.is_some() {
        println!(
            "Local human default-body world bootstrap enabled. Custom appearance and gameplay simulation are unfinished."
        );
    } else {
        println!(
            "Character selection enabled. Supply --game-data to test the local human world bootstrap."
        );
    }
    let start = Instant::now();
    let effects_epoch_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default().as_millis() as u64;
    let world_clock = crate::clock::WorldClock::open(&config.data)?;
    println!("Native world clock: {:.3} seconds; persistent origin; time sync every 5 seconds.", world_clock.seconds());
    let mut peers: BTreeMap<SocketAddr, Peer> = BTreeMap::new();
    let mut active_characters = BTreeMap::new();
    let empyrean_ready = config.initialize_ui && crate::starters::empyrean_ready(&content, &portal_routes);
    let tower_enabled = empyrean_ready && crate::starters::tower_ready(&content,&portal_routes)
        && encounters.as_ref().is_some_and(|runtime|[0x8140000000034005,0x8140000000034007]
            .iter().all(|&id|runtime.is_creature(id)));
    // Only advertise Tou-Tou if the destination has both objectives and a way out.
    let tou_ready = portal_routes.get(crate::portals::LIGHTHOUSE_DOOR).is_some()
        && portal_routes.get(crate::portals::LIGHTHOUSE_EXIT).is_some()
        && content.object(0x8140d7030000004b).is_some_and(|o|
            o.entity == islands::DUSTY && o.placement.cell == 0x0bf10120)
        && content.object(0x8140d7030000004a).is_some_and(|o|
            o.entity == islands::SAPPER && o.placement.cell == 0x0bf10120
                && encounters.as_ref().is_some_and(|e| e.is_creature(o.id)))
        && bootstrap.as_mut().and_then(|b| b.geometry.as_mut()).is_some_and(|geometry| {
            let patched = std::env::var_os("AC2_LIGHTHOUSE_DATA").map(std::path::PathBuf::from);
            match geometry.load_lighthouse(config.game_data.as_deref().unwrap(), patched.as_deref()) {
                Ok(()) => true,
                Err(e) => {
                    eprintln!("Tou-Tou entrance closed ({e}). Set AC2_LIGHTHOUSE_DATA to the matching patched DAT directory.");
                    false
                }
            }
        });
    // The pre-update 7230 cells lack this interior. Never strand a character
    // in the arena without a loaded opponent, entrance room and return portal.
    let duel_ready = portal_routes.get(0x8140d7030000002c).is_some()
        && content.object(0x8140d70300000027).is_some_and(|o|o.entity==islands::DUELIST)
        && encounters.as_ref().is_some_and(|e|e.is_creature(0x8140d70300000027))
        && config.game_data.as_ref().is_some_and(|dir|
            crate::dat::Dat::open(dir.join("cell_1.dat")).and_then(|mut dat|dat.read(0x03d70102)).is_ok());
    let mut scene = crate::scene::Scene::with_content(content);
    if let Some(directory) = config.game_data.as_deref() {
        scene = scene.with_visibility(crate::visibility::Visibility::open(directory)?);
    }
    store.expire_ground_items(crate::recovered_quests::now())?;
    for dropped in store.drops.values() {scene.add_drop(dropped)?;}
    for saved in store.characters.values().filter(|s|!s.deleted){for (item,j) in &saved.professions.1.jobs{
        if j.expires<=crate::recovered_quests::now(){continue}let Some(p)=j.placement()else{continue};
        let m=crate::harvesting::mine(crate::harvesting::map(j.definition).ok_or_else(||invalid("Saved survey definition missing"))?.mine).unwrap();
        scene.prepare_cell(p.cell)?;scene.insert_content_live(crate::content::Object::resource(crate::harvesting::node_id(*item),m.id,m.visual,p)?,true)?;
    }}
    if let Some(runtime) = &mut encounters {
        let mut total=0;let mut outdoor=0;let mut blocks=std::collections::BTreeSet::new();
        for (id, health) in runtime.initial_health() {
            total+=1;
            if let Some(point)=scene.content_placement(id) {
                if (1..=64).contains(&(point.cell&65535)){outdoor+=1;blocks.insert(point.cell>>16);}
            }
            scene.content_stat(id, 0x107, health)?;
            scene.content_stat(id, 0x102, health)?;
        }
        for (id,stat,value) in runtime.inspection_stats() {scene.content_stat(id,stat,value)?;}
        println!(
            "Development encounters enabled with explicit authored rules; original combat parity is unfinished."
        );
        runtime.initialize_spawners(&mut scene,0)?;
        println!("Managed creature point spawners: {total}; outdoors: {outdoor} in {} blocks; {} capacity-limited groups. One lifetime per point; inferred camp capacities and regeneration are authored AC2E policy.",blocks.len(),runtime.spawners().group_count());
    }
    let training_quest_enabled = starter_equipment
        && encounters
            .as_ref()
            .is_some_and(|runtime| runtime.includes_entity(crate::quests::TARGET_ENTITY));
    let mut abilities = if starter_equipment {
        let runtime = crate::abilities::Runtime::load().map_err(io::Error::other)?;
        println!("Loaded {} executable DAT skill-effect profiles; specialized effects and recall entitlements remain incomplete.", runtime.supported());
        Some(runtime)
    } else {
        None
    };
    let mut failed_peers = BTreeSet::new();
    let mut next_offer = 0x8160000000000000u64;
    let mut groups = crate::groups::Runtime::default();
    let mut group_cache: BTreeMap<u64, crate::groups::Member> = BTreeMap::new();
    let mut next_group_refresh = 0u64;
    let mut login_limits = crate::auth::RateLimit::new(60);
    let mut generation = 0u64;
    let mut counters = Counters::default();
    let mut buffer = [0u8; 65536];
    let mut next_report = 10_000;
    let mut next_progression_tick = 0;
    let mut next_stop_check = 0;
    let mut next_checkpoint = 5000;
    let mut diagnosed_events = BTreeSet::new();
    let mut diagnosed_application_errors = BTreeSet::new();
    let mut diagnosed_packet_errors = BTreeSet::new();
    let mut diagnosed_queues = BTreeSet::new();
    let admin = match (config.admin_bind, config.content_overlay.clone(), sidecar) {
        (Some(bind), Some(world), Some(rules)) => Some(crate::admin::start(bind, &config.data,
            config.game_data.clone().ok_or_else(|| invalid("--admin-bind requires --game-data"))?,
            crate::admin::Paths { world, rules })?),
        _ => None,
    };
    let mut next_resource_cleanup=0;
    loop {
        let now = Instant::now();
        let now_ms = now.saturating_duration_since(start).as_millis() as u64;
        if config
            .run_seconds
            .is_some_and(|seconds| start.elapsed() >= Duration::from_secs(seconds))
        {
            break;
        }
        if now_ms >= next_stop_check {
            let stop = config.data.join("stop.request");
            if stop.exists() {
                std::fs::remove_file(stop)?;
                break;
            }
            next_stop_check = now_ms + 250;
        }
        for (port_index, socket) in [&primary, &secondary].into_iter().enumerate() {
            for _ in 0..64 {
                let (len, addr) = match socket.recv_from(&mut buffer) {
                    Ok(value) => value,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::ConnectionReset | io::ErrorKind::Interrupted
                        ) =>
                    {
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                counters.received += 1;
                if (auth_data.is_none() && !addr.ip().is_loopback()) || len > 4096 {
                    counters.rejected += 1;
                    continue;
                }
                let bytes = &buffer[..len];
                let h = match Header::decode(bytes) {
                    Ok(h) => h,
                    Err(_) => {
                        counters.rejected += 1;
                        continue;
                    }
                };
                // Endpoint-dependent NAT may map the same client socket to a
                // different source port when it contacts our secondary port.
                // Only a valid current cookie + net ID + iteration on the same
                // IP can map this ACK back to its original login endpoint.
                let addr = if h.flags == wire::CONNECT_ACK
                    && port_index == 1
                    && !peers.contains_key(&addr)
                {
                    let cookie = wire::decode_handshake(bytes)
                        .ok()
                        .and_then(|(_, payload)| wire::decode_connect_ack(payload).ok());
                    cookie
                        .and_then(|cookie| {
                            peers.iter().find_map(|(original, peer)| {
                                if original.ip() != addr.ip()
                                    || peer.id != h.recipient
                                    || peer.iteration != h.iteration
                                {
                                    return None;
                                }
                                let mut candidate = peer.session.clone();
                                candidate
                                    .connect_ack(cookie, now_ms)
                                    .ok()
                                    .map(|()| *original)
                            })
                        })
                        .unwrap_or(addr)
                } else {
                    addr
                };
                if failed_peers.contains(&addr) {
                    continue;
                }
                let mut deliveries = Vec::new();
                let mut group_requests = Vec::new();
                let mut allegiance_requests=Vec::new();
                let mut allegiance_character_deleted=false;
                // Keep transport recovery outside fallible application handling.
                // A later world/UI rejection must not discard ACK-covered NAKs.
                let mut recovery_packets = Vec::new();
                let result = (|| -> io::Result<Vec<Vec<u8>>> {
                    if h.flags == wire::LOGON {
                        if port_index != 0 {
                            return Err(invalid("login on wrong port"));
                        }
                        if auth_data.is_some() && !login_limits.allow(addr.ip(), now_ms / 1000) {
                            return Err(invalid("Login rate limit."));
                        }
                        let (_, payload) = wire::decode_handshake(bytes).map_err(other)?;
                        let login = wire::Login::decode(payload).map_err(other)?;
                        // Type 1 is the recovered native admin client's no-ticket path.
                        // This is an explicit local development identity, not password authentication.
                        if auth_data.is_none() && !login.supports_developer_auth(&config.account) {
                            return Err(invalid(&format!(
                                "unsupported login: build={:?} type={:#x} flags={:#x} account_match={} crypto_bytes={} extra_bytes={}",
                                login.version,
                                login.auth_type,
                                login.auth_flags,
                                login.account == config.account,
                                login.crypto_data.len(),
                                login.extra_data.len()
                            )));
                        }
                        let proof = crate::auth::login_proof(&login);
                        if let Some(peer) = peers.get(&addr) {
                            if !peer.session.expired(now_ms) && peer.login_proof == proof {
                                return Ok(vec![peer.connect_packet.clone()]);
                            }
                        }
                        if peers.len() >= 64
                            && !peers.contains_key(&addr)
                            && !(auth_data.is_some()
                                && peers
                                    .values()
                                    .any(|peer| peer.session.account == login.account))
                        {
                            return Err(invalid("session capacity"));
                        }
                        if let Some(root) = &auth_data {
                            if !(local_accounts && login.supports_developer_auth(&config.account)) {
                            let token = zeroize::Zeroizing::new(
                                login
                                    .native_ticket()
                                    .map_err(|_| invalid("Public login rejected."))?,
                            );
                            crate::auth::consume(root, &login.account, addr.ip(), &token)?;
                            }
                            // A fresh authenticated login replaces this account's
                            // previous endpoint; it cannot occupy every player slot.
                            let previous: Vec<_> = peers
                                .iter()
                                .filter_map(|(old_addr, peer)| {
                                    (*old_addr != addr && peer.session.account == login.account)
                                        .then_some(*old_addr)
                                })
                                .collect();
                            for old_addr in previous {
                                let old = peers.remove(&old_addr).unwrap();
                                if let Phase::Entering { character }
                                | Phase::InWorld { character } = old.session.phase
                                {
                                    if active_characters.get(&character) == Some(&old_addr) {
                                        active_characters.remove(&character);
                                        if let Some(runtime) = &mut encounters {
                                            runtime.stop(character);
                                        }
                                        deliveries.extend(scene.remove(character));
                                    }
                                }
                            }
                        }
                        generation = generation
                            .checked_add(1)
                            .ok_or_else(|| invalid("session generation exhausted"))?;
                        let id = (1..=u16::MAX)
                            .find(|id| !peers.values().any(|p| p.id == *id))
                            .ok_or_else(|| invalid("session IDs exhausted"))?;
                        let iteration = u16::try_from(generation)
                            .map_err(|_| invalid("restart required before iteration reuse"))?;
                        let secrets = crate::auth::random::<16>()?;
                        let cookie = u64::from_le_bytes(secrets[..8].try_into().unwrap());
                        let incoming = u32::from_le_bytes(secrets[8..12].try_into().unwrap());
                        let outgoing = u32::from_le_bytes(secrets[12..].try_into().unwrap());
                        let connect = wire::Connect {
                            server_time: world_clock.seconds(),
                            cookie,
                            net_id: u32::from(id),
                            outgoing_seed: outgoing,
                            incoming_seed: incoming,
                        };
                        let packet = wire::encode_handshake(
                            Header {
                                flags: wire::CONNECT,
                                recipient: id,
                                iteration,
                                ..Default::default()
                            },
                            &connect.encode(),
                        )
                        .map_err(other)?;
                        let previous = peers.insert(
                            addr,
                            Peer {
                                client_version: login.version.clone(),
                                session: Session::new(login.account.clone(), cookie, now_ms),
                                login_proof: proof,
                                transport: Transport::new(incoming, outgoing, id, iteration),
                                connect_packet: packet.clone(),
                                id,
                                iteration,
                                blob: 0,
                                selection_pending: None,
                                logout_pending: None,
                                ordered_stamp: 0,
                                motion: None,
                                target: None,
                                combat: false,
                                pending_skill: None,
                                recall: None,
                                last_chat_ms: None,
                                area_healing: false,
                                offensive_area: false,
                                binding_target: None,
                                emotes: crate::emotes::State::default(),
                                entering_world_fx: false,
                                esper_story: esper_story.clone(),
                                sundering_story: sundering_story.clone(),
                                drudge_intro: None,
                                portal: None,
                                last_inventory_ms: None,
                                warder_credit: Vec::new(),
                                book_view: None,
                                potion_view: None,
                                mill_bearing: None,
                                item_motion: None,
                                last_examine_ms: None,
                                last_world_use_ms: None,
                                last_npc_dialogue_ms: None,
                                guide_page: 0,
                                npc_dialogue: Default::default(),
                                merchant_open_ms: None,
                                last_shop_refresh_ms: None,
                                native_shop: None,
                                unhandled_scripts: BTreeSet::new(),
                                scene_outbox: VecDeque::new(),
                                scene_bytes: 0,
                                effects: Default::default(),
                                obelisk_speed: false,
                                last_time_sync_ms: now_ms,
                            },
                        );
                        if let Some(previous) = previous {
                            if let Phase::Entering { character } | Phase::InWorld { character } =
                                previous.session.phase
                            {
                                if active_characters.get(&character) == Some(&addr) {
                                    active_characters.remove(&character);
                                    if let Some(runtime) = &mut encounters {
                                        runtime.stop(character);
                                    }
                                    deliveries.extend(scene.remove(character));
                                }
                            }
                        }
                        counters.logins += 1;
                        return Ok(vec![packet]);
                    }
                    let peer = peers
                        .get_mut(&addr)
                        .ok_or_else(|| invalid("unknown peer"))?;
                    if h.recipient != peer.id || h.iteration != peer.iteration {
                        return Err(invalid("stale or wrong session"));
                    }
                    if h.flags == wire::CONNECT_ACK {
                        if port_index != 1 {
                            return Err(invalid("connection acknowledgement on wrong port"));
                        }
                        let (_, payload) = wire::decode_handshake(bytes).map_err(other)?;
                        let cookie = wire::decode_connect_ack(payload).map_err(other)?;
                        let first = peer.session.phase == Phase::Connecting;
                        peer.session.connect_ack(cookie, now_ms).map_err(other)?;
                        if !first {
                            return Ok(vec![peer.transport.send_time_sync(world_clock.seconds(), now).map_err(other)?]);
                        }
                        counters.connected += 1;
                        let characters: Vec<_> = store
                            .characters
                            .values()
                            .filter(|c| c.account == peer.session.account && !c.deleted)
                            .collect();
                        let list = if let Some(profile) = &bootstrap {
                            let selection: Vec<_> = characters
                                .iter()
                                .filter_map(|c| {
                                    c.creation
                                        .as_ref()
                                        .filter(|r| profile.supports(r))
                                        .map(|r| {let mut selection=profile.selection(c.id,r);selection.appearance=crate::starter_gear::appearance(c).ok();selection})
                                })
                                .collect();
                            world::character_set(peer.session.account.as_bytes(), 5, &selection)
                                .map_err(other)?
                        } else if let Some(did) = config.visual_did {
                            let selection: Vec<_> = characters
                                .iter()
                                .map(|c| world::SelectionCharacter {
                                    id: c.id,
                                    name: c.name.clone(),
                                    seconds_greyed_out: 0,
                                    parent_visual_did: did,
                                    appearance: None,
                                })
                                .collect();
                            world::character_set(peer.session.account.as_bytes(), 5, &selection)
                                .map_err(other)?
                        } else {
                            world::empty_character_set(peer.session.account.as_bytes(), 5)
                                .map_err(other)?
                        };
                        // Local asset mode: finish the zero-download DAT phase before
                        // selection can invoke CharacterGenSystem. OnEndDDD initializes
                        // the native VM; skipping it dereferences a null resolver.
                        peer.selection_pending =
                            Some(world::character_set_for(&peer.client_version, list));
                        let mut packets = vec![peer.transport.send_time_sync(world_clock.seconds(), now).map_err(other)?];
                        packets.extend(peer.send_to_queue(5, &0x1003bu32.to_le_bytes(), now)?);
                        return Ok(packets);
                    }
                    if peer.session.phase == Phase::Connecting || peer.session.expired(now_ms) {
                        return Err(invalid("session not connected"));
                    }
                    let received = peer.transport.receive(bytes, now).map_err(other)?;
                    recovery_packets.extend(received.retransmissions);
                    if received.logoff {
                        // Validation includes checksum and current session identity.
                        // The end-of-loop removal releases presence and ownership.
                        store.flush_positions()?;
                        failed_peers.insert(addr);
                        return Ok(Vec::new());
                    }
                    peer.session.touch(now_ms);
                    let mut replies = Vec::new();
                    // Wait for delivery of the DAT notification so a lost first
                    // packet cannot let queue1 race ahead of queue5 initialization.
                    if !peer.transport.has_unacknowledged() {
                        if let Some(list) = peer.selection_pending.take() {
                            replies.extend(peer.send_event(&list, now)?);
                        }
                    }
                    if h.sequence != 0 {
                        replies.push(peer.control(wire::ACK, &received.ack.to_le_bytes())?);
                    }
                    if let Some(echo) = received.echo_request {
                        let mut body = echo.to_le_bytes().to_vec();
                        body.extend(0.0f32.to_le_bytes());
                        replies.push(peer.control(wire::ECHO_RESPONSE, &body)?);
                    }
                    for message in received.messages {
                        if !matches!(message.queue, 3 | 4) {
                            counters.rejected += 1;
                            let opcode = message
                                .data
                                .get(..4)
                                .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
                                .unwrap_or(0);
                            if diagnosed_queues.len() < 16
                                && diagnosed_queues.insert((message.queue, opcode))
                            {
                                eprintln!(
                                    "client queue rejected: queue={} opcode={opcode:#x} bytes={} blob={:#x}",
                                    message.queue,
                                    message.data.len(),
                                    message.blob_id
                                );
                            }
                            continue;
                        }
                        counters.events += 1;
                        let event = match world::decode_client_event(&message.data) {
                            Ok(event) => event,
                            Err(error) => {
                                counters.rejected += 1;
                                let opcode = message
                                    .data
                                    .get(..4)
                                    .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
                                    .unwrap_or(0);
                                if diagnosed_events.len() < 32 && diagnosed_events.insert(opcode) {
                                    eprintln!(
                                        "application decode rejected: opcode={opcode:#x} queue={} bytes={} reason={error}",
                                        message.queue,
                                        message.data.len()
                                    );
                                }
                                continue;
                            }
                        };
                        let application = (|| -> io::Result<Vec<Vec<u8>>> {
                            let mut replies = Vec::new();
                            if let Some(pending) = &peer.logout_pending {
                                // No world actions or early selection across the exit barrier.
                                peer.check_logout_retry(&event)?;
                                if let world::ClientEvent::ScriptCall { function_id: 0x82130013, arguments } = &event {
                                    peer.finish_story(&mut store, pending.character, arguments)?;
                                }
                                return Ok(replies);
                            }
                            let response = match event {
                                world::ClientEvent::RoomChat(request) => {
                                    let character = match peer.session.phase {
                                        Phase::InWorld { character } if scene.can_observe(character, character) => character,
                                        _ => return Err(invalid("room chat outside ready world session")),
                                    };
                                    let saved = store.characters.get(&character).filter(|c| c.account == peer.session.account)
                                        .ok_or_else(|| invalid("room chat does not own character"))?;
                                    let rate_allowed = peer.last_chat_ms.is_none_or(|last| now_ms.saturating_sub(last) >= 500);
                                    let fellowship_room = groups.chat_room(character);
                                    let mut authorized = vec![crate::room_chat::GENERAL];
                                    authorized.extend(fellowship_room);
                                    authorized.extend(allegiances.room(character));
                                    let room = crate::room_chat::room(&request);
                                    let (response, broadcast) = crate::room_chat::reply_in_rooms(&request, &saved.name, rate_allowed, &authorized);
                                    peer.queue_event_batch(vec![response])?;
                                    if let Some(data) = broadcast {
                                        peer.last_chat_ms = Some(now_ms);
                                        let data: Arc<[u8]> = data.into();
                                        for &recipient in active_characters.keys().filter(|id| scene.can_observe(**id, **id)) {
                                            if room != Some(crate::room_chat::GENERAL) && groups.chat_room(recipient) != room && allegiances.room(recipient) != room { continue; }
                                            deliveries.push(crate::scene::Delivery { recipient, data: data.clone() });
                                        }
                                    }
                                    return Ok(replies);
                                }
                                world::ClientEvent::ScriptCall {
                                    function_id,
                                    arguments,
                                } => {
                                    let character = match peer.session.phase {
                                        Phase::InWorld { character } => character,
                                        _ => {
                                            return Err(invalid(
                                                "gameplay request outside ready world session",
                                            ));
                                        }
                                    };
                                    // The 7230 WLib moved StopAttacking. Preserve the original
                                    // function for diagnostics and keep the Legions table strict.
                                    let selector = if peer.client_version == "7230" && function_id == 0x82040020 {
                                        script::STOP_ATTACKING
                                    } else { function_id };
                                    let request = match script::decode_with_story(selector, &arguments, peer.expansion_story(&arguments)) {
                                        Ok(request) => request,
                                        Err(error) => {
                                            if peer.unhandled_scripts.len() < 16
                                                && peer.unhandled_scripts.insert(function_id)
                                            {
                                                eprintln!(
                                                    "script request rejected: function={function_id:#010x} bytes={} reason={error}",
                                                    arguments.len()
                                                );
                                            }
                                            return Err(other(error));
                                        }
                                    };
                                    match request {
                                        script::Request::Loot(request)=>{
                                            if matches!(request,crate::loot::Request::Take{..}) {
                                                match item_motion::begin(peer,character,item_motion::Action::Loot(request),&store,&mut scene,&corpse_loot,&mut encounters,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Loot rejected: {error}"),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            let restore=peer.combat && matches!(request,crate::loot::Request::Transmute{..}) && store.characters[&character].progression.alive();
                                            if restore {
                                                peer.cancel_attack(character, &mut encounters)?;
                                                peer.combat=false;
                                                peer.queue_ordered_batch(vec![script::private_call(script::COMBAT_STATE,&script::integer(0)).map_err(other)?])?;
                                                deliveries.extend(training_combat_visual(peer,character,&store,&mut scene,false,false,false)?);
                                            }
                                            let result=corpse_action(peer,character,request,&mut corpse_loot,&mut store,&mut scene,&inventory_metadata,now_ms);
                                            // Restore stance on success and rejection, without restarting an
                                            // attack against the selected corpse.
                                            if restore {
                                                peer.combat=true;
                                                peer.queue_ordered_batch(vec![script::private_call(script::COMBAT_STATE,&script::integer(1)).map_err(other)?])?;
                                                deliveries.extend(training_combat_visual(peer,character,&store,&mut scene,true,false,false)?);
                                            }
                                            match result{
                                                Ok(updates)=>deliveries.extend(updates),
                                                Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Loot rejected: {error}"),1).map_err(other)?])?,
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::Allegiance(query) => {
                                            let target = query.target.unwrap_or(character);
                                            if !store
                                                .characters
                                                .get(&target)
                                                .is_some_and(|saved| !saved.deleted)
                                                || (target != character
                                                    && !scene.can_observe(character, target))
                                            {
                                                return Err(invalid(
                                                    "That player is not available to examine.",
                                                ));
                                            }
                                            peer.queue_ordered_batch(vec![
                                                allegiances.profile(target,&store.characters,&active_characters.keys().copied().collect())?,
                                            ])?;
                                            return Ok(replies);
                                        }
                                        script::Request::AllegianceAction(action)=>{
                                            if !scene.can_observe(character,character)||allegiance_requests.len()>=4{return Err(invalid("Allegiance requires a ready player; please wait before retrying."))}
                                            allegiance_requests.push((character,action));return Ok(replies);
                                        }
                                        script::Request::Group(request) => {
                                            if !config.initialize_ui
                                                || !scene.can_observe(character, character)
                                            {
                                                return Err(invalid(
                                                    "Groups require a ready player with the HUD enabled.",
                                                ));
                                            }
                                            if group_requests.len() >= 4 {
                                                return Err(invalid(
                                                    "Too many group requests in one packet.",
                                                ));
                                            }
                                            group_requests.push((character, request));
                                            return Ok(replies);
                                        }
                                        script::Request::MerchantSell(request) => {
                                            let result =
                                                (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                    if merchant_catalog.is_none()
                                                        || !peer.merchant_open_ms.is_some_and(
                                                            |last| {
                                                                now_ms.saturating_sub(last)
                                                                    <= 30_000
                                                            },
                                                        )
                                                    {
                                                        return Err(invalid(
                                                            "Open the nearby vendor before selling.",
                                                        ));
                                                    }
                                                    merchant_ready(character, &scene, peer.native_shop.as_ref().map(|shop| shop.merchant()))?;
                                                    if peer.last_inventory_ms.is_some_and(|last| {
                                                        now_ms.saturating_sub(last) < 250
                                                    }) {
                                                        return Err(invalid(
                                                            "Wait briefly before another inventory action.",
                                                        ));
                                                    }
                                                    let saved = &store.characters[&character];
                                                    if peer.combat {return Err(invalid("Leave combat before trading."));}
                                                    let plan = crate::merchants::plan_native_sell(
                                                        character,
                                                        &request,
                                                        &saved.inventory,
                                                        &saved.progression,
                                                    )
                                                    .map_err(io::Error::other)?;
                                                    let mut events = plan.events;
                                                    events.push(
                                                        script::chat(&plan.message, 1)
                                                            .map_err(other)?,
                                                    );
                                                    let updates = item_service_transaction(
                                                        peer,
                                                        character,
                                                        &plan.items,
                                                        &plan.changes,
                                                        events,
                                                        &mut store,
                                                        &mut scene,
                                                        &inventory_metadata,
                                                    )?;
                                                    peer.last_inventory_ms = Some(now_ms);
                                                    peer.merchant_open_ms = Some(now_ms);
                                                    Ok(updates)
                                                })(
                                                );
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::MerchantBuy(request) => {
                                            let result =
                                                (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                    if merchant_catalog.is_none()
                                                        || !peer.merchant_open_ms.is_some_and(
                                                            |last| {
                                                                now_ms.saturating_sub(last)
                                                                    <= 30_000
                                                            },
                                                        )
                                                    {
                                                        return Err(invalid(
                                                            "Open the nearby quartermaster before buying.",
                                                        ));
                                                    }
                                                    let merchant =
                                                        merchant_ready(character, &scene, peer.native_shop.as_ref().map(|shop| shop.merchant()))?;
                                                    let shop = peer.native_shop.as_ref().filter(|shop| shop.merchant() == merchant)
                                                    .ok_or_else(|| invalid("The shop has changed; speak to the quartermaster again."))?;
                                                    if peer.last_inventory_ms.is_some_and(|last| {
                                                        now_ms.saturating_sub(last) < 250
                                                    }) {
                                                        return Err(invalid(
                                                            "Wait briefly before buying again.",
                                                        ));
                                                    }
                                                    let saved = &store.characters[&character];
                                                    if peer.combat {return Err(invalid("Leave combat before trading."));}
                                                    let plan = shop
                                                        .plan_buy(
                                                            character,
                                                            &request,
                                                            &saved.inventory,
                                                            &saved.progression,
                                                            store.next_item_id()?,
                                                        )
                                                        .map_err(io::Error::other)?;
                                                    let mut events = plan.events;
                                                    events.push(shop.refresh(merchant_catalog.as_ref().ok_or_else(|| invalid("Merchant catalog is not enabled."))?).map_err(other)?);
                                                    events.push(
                                                        script::chat(&plan.message, 1)
                                                            .map_err(other)?,
                                                    );
                                                    let updates = item_service_transaction(
                                                        peer,
                                                        character,
                                                        &plan.items,
                                                        &plan.changes,
                                                        events,
                                                        &mut store,
                                                        &mut scene,
                                                        &inventory_metadata,
                                                    )?;
                                                    peer.last_inventory_ms = Some(now_ms);
                                                    peer.merchant_open_ms = Some(now_ms);
                                                    Ok(updates)
                                                })(
                                                );
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::MerchantRefresh(merchant) => {
                                            let result = (|| -> io::Result<()> {
                                                if peer.last_shop_refresh_ms.is_some_and(|last| now_ms.saturating_sub(last) < 100) {
                                                    return Err(invalid("Wait briefly before refreshing the shop."));
                                                }
                                                if peer.combat
                                                    || !store.characters[&character].progression.alive()
                                                    || !peer.merchant_open_ms.is_some_and(|last| now_ms.saturating_sub(last) <= 30_000)
                                                    || merchant_ready(character, &scene, peer.native_shop.as_ref().map(|shop| shop.merchant())).ok() != Some(merchant)
                                                {
                                                    return Err(invalid("Refresh requires a nearby active shop while alive and out of combat."));
                                                }
                                                let shop = peer.native_shop.as_ref()
                                                    .filter(|shop| shop.merchant() == merchant)
                                                    .ok_or_else(|| invalid("That shop is no longer open."))?;
                                                let catalog = merchant_catalog.as_ref()
                                                    .ok_or_else(|| invalid("Merchant catalog is not enabled."))?;
                                                peer.queue_ordered_batch(vec![shop.refresh(catalog).map_err(other)?])?;
                                                peer.merchant_open_ms = Some(now_ms);
                                                peer.last_shop_refresh_ms = Some(now_ms);
                                                Ok(())
                                            })();
                                            if let Err(error) = result {
                                                replies.extend(peer.send_event(&script::chat(&error.to_string(), 1).map_err(other)?, now)?);
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::MerchantClose(merchant) => {
                                            if peer
                                                .native_shop
                                                .as_ref()
                                                .is_some_and(|shop| shop.merchant() == merchant)
                                            {
                                                peer.queue_ordered_batch(vec![
                                                    crate::merchants::close(merchant)
                                                        .map_err(other)?,
                                                ])?;
                                                peer.native_shop = None;
                                                peer.merchant_open_ms = None;
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::MerchantConsignment(merchant) => {
                                            let text = if peer
                                                .native_shop
                                                .as_ref()
                                                .is_some_and(|shop| shop.merchant() == merchant)
                                                && merchant_ready(character, &scene, peer.native_shop.as_ref().map(|shop| shop.merchant())).ok()
                                                    == Some(merchant)
                                            {
                                                "Consignment listings are not available at this training shop. Use the inventory Sell action for fixed buyback. No items or fees were taken."
                                            } else {
                                                "Speak to a nearby quartermaster to open a shop."
                                            };
                                            peer.queue_ordered_batch(vec![
                                                script::chat(text, 1).map_err(other)?
                                            ])?;
                                            return Ok(replies);
                                        }
                                        script::Request::ExamineClear => {
                                            peer.binding_target = None;
                                            return Ok(replies);
                                        }
                                        script::Request::StoryScenesDone => {
                                            peer.finish_story(&mut store, character, &arguments)?;
                                            return Ok(replies);
                                        }
                                        script::Request::CraftRaise(skill) => {
                                            let result=(||->io::Result<()>{
                                                if !config.initialize_ui||peer.combat||!scene.can_observe(character,character){return Err(invalid("Crafting requires a ready player in peace stance."))}
                                                let change=crate::professions::Change{skill,xp:0,time:crate::recovered_quests::now(),raise:true,activity:None};
                                                let next=store.characters[&character].professions.apply(&change)?;
                                                let event=crate::crafting::skill_update(skill,&next).map_err(other)?;peer.validate_scene_batch(&[event.clone()])?;
                                                store.profession_transaction(&peer.session.account,character,&[],&[],&change)?;
                                                peer.queue_ordered_batch(vec![event])?;Ok(())
                                            })();
                                            if let Err(e)=result{peer.queue_ordered_batch(vec![script::chat(&e.to_string(),1).map_err(other)?])?;}
                                            return Ok(replies);
                                        }
                                        script::Request::CraftValidate(request) => {
                                            let saved = &store.characters[&character];
                                            let allowed = config.initialize_ui
                                                && scene.can_observe(character, character)
                                                && saved.progression.alive()
                                                && !peer.combat
                                                && saved.quests.esper.allowed(request.recipe,crate::recovered_quests::now())
                                                && crate::esper_camp::recipe_for_race(request.recipe, saved.creation.as_ref().map_or(1, |r| r.race))
                                                && saved.quests.arwic.allowed(request.recipe)
                                                && saved.quests.nature.allowed(request.recipe)
                                                && (!crate::lessons::requires_lesson(request.recipe) || saved.quests.osteth.lessons.recipes().contains(&request.recipe))
                                                && (if matches!(request.recipe, crate::lost_wish::ANTIDOTE | crate::lost_wish::PATTERN) {
                                                    saved.quests.lost_wish.valid(&saved.inventory, &request)
                                                } else if request.recipe==islands::ASSEMBLE {
                                                    crate::data_profile::unconverted_7230() && request.spinner==0 &&
                                                    islands::ingredient(&saved.inventory,request.ordinal,request.item)
                                                } else if request.recipe==crate::warder_missions::RECIPE {
                                                    saved.quests.missions.phase(crate::warder_missions::CRAG,crate::recovered_quests::now())==2 &&
                                                    request.ordinal<=3 && request.spinner==0 && saved.inventory.items().any(|x|x.id==request.item &&
                                                    matches!(x.location,crate::inventory::Location::Bag(_)) && crate::warder_missions::PARTS.contains(&x.definition))
                                                }else{crate::professions::allowed(&request,&saved.inventory)});
                                            peer.queue_ordered_batch(vec![
                                                crate::crafting::validation_reply(
                                                    &request, allowed,
                                                )
                                                .map_err(other)?,
                                            ])?;
                                            return Ok(replies);
                                        }
                                        script::Request::CraftExecute(request) => {
                                            let result = if config.initialize_ui
                                            {
                                                craft_item(
                                                    peer,
                                                    character,
                                                    &request,
                                                    &mut store,
                                                    &mut scene,
                                                    &inventory_metadata,
                                                    now_ms,
                                                    bootstrap.as_mut().and_then(|b|b.geometry.as_mut()),
                                                )
                                            } else {
                                                Err(invalid("Crafting is not enabled in this server profile."))
                                            };
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => peer.queue_ordered_batch(vec![
                                                    crate::crafting::completed(
                                                        request.recipe,
                                                        false,
                                                    )
                                                    .map_err(other)?,
                                                    script::chat(&error.to_string(), 1)
                                                        .map_err(other)?,
                                                ])?,
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::Emote(token) => {
                                            let result = (|| -> io::Result<()> {
                                                let saved = &store.characters[&character];
                                                if !config.initialize_ui
                                                    || !scene.can_observe(character, character)
                                                    || !saved.progression.alive()
                                                    || peer.combat
                                                {
                                                    return Err(invalid(
                                                        "Emotes require a ready, living character out of combat.",
                                                    ));
                                                }
                                                let (next, wire) = peer
                                                    .emotes
                                                    .prepare(
                                                        character,
                                                        saved.instance,
                                                        now_ms,
                                                        token,
                                                    )
                                                    .map_err(other)?;
                                                peer.validate_scene_batch(&[wire.clone()])?;
                                                let updates = scene
                                                    .broadcast(character, wire)
                                                    .map_err(other)?;
                                                peer.emotes = next;
                                                deliveries.extend(updates);
                                                Ok(())
                                            })(
                                            );
                                            if let Err(error) = result {
                                                replies.extend(
                                                    peer.send_event(
                                                        &script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                );
                                            }
                                        }
                                        script::Request::UseSkill {
                                            request_id,
                                            skill,
                                            target,
                                        } => {
                                            let remaining = store.characters[&character].skills.shared_remaining(skill, world_clock.at(now));
                                            if remaining > 0. {
                                                peer.queue_ordered_batch(vec![
                                                    script::chat(&format!("Skills are recovering. Wait {} second(s).",remaining.ceil()),1).map_err(other)?,
                                                    script::skill_finished(request_id).map_err(other)?,
                                                ])?;
                                                return Ok(replies);
                                            }
                                            if store.characters[&character].skills.untraining_id()==skill {
                                                peer.queue_ordered_batch(vec![script::chat("This skill is being untrained.",1).map_err(other)?,script::skill_finished(request_id).map_err(other)?])?;
                                                return Ok(replies);
                                            }
                                            if peer.pending_skill.is_some() || peer.recall.is_some() {
                                                peer.queue_ordered_batch(vec![
                                                    script::chat("Finish or cancel your current attack before using another skill.", 1).map_err(other)?,
                                                    script::skill_finished(request_id).map_err(other)?,
                                                ])?;
                                                return Ok(replies);
                                            }
                                            if abilities
                                                .as_ref()
                                                .is_some_and(|runtime| skill!=crate::skills::LIFESTONE_RECALL && runtime.supports(skill)
                                                    && !store.characters[&character].creation.as_ref().and_then(|r|crate::appearance::body(r.race,r.sex)).is_some_and(|b|b.starters.contains(&skill)))
                                            {
                                                let result = (|| -> io::Result<()> {
                                                    let saved = &store.characters[&character];
                                                    let aim = if [0, u64::MAX, character].contains(&target) {
                                                        crate::abilities::Aim::Own
                                                    } else if encounters
                                                        .as_ref()
                                                        .is_some_and(|runtime| runtime.is_creature(target))
                                                    {
                                                        crate::abilities::Aim::Creature(target)
                                                    } else if store.characters.contains_key(&target)
                                                        && scene.can_observe(character, target)
                                                    {
                                                        let distance = scene
                                                            .player_placement(character)
                                                            .zip(scene.player_placement(target))
                                                            .map_or(f32::MAX, |(a, b)| {
                                                                a.distance(b).unwrap_or(f32::MAX)
                                                            });
                                                        crate::abilities::Aim::Player(target, distance)
                                                    } else {
                                                        crate::abilities::Aim::Other
                                                    };
                                                    let aim = abilities.as_ref().unwrap().normalize_aim(skill, aim);
                                                    let hand = |slot| {
                                                        saved
                                                            .inventory
                                                            .items()
                                                            .find(|item| item.location == crate::inventory::Location::Equipped(slot))
                                                            .map_or(crate::abilities::Hand::Empty, |item| {
                                                                match inventory_metadata
                                                                    .get(&item.definition)
                                                                    .and_then(|entry| *entry)
                                                                    .and_then(|metadata| metadata.implement)
                                                                {
                                                                    Some(bits) => crate::abilities::Hand::Implement(bits),
                                                                    None => crate::abilities::Hand::Unknown,
                                                                }
                                                            })
                                                    };
                                                    if !matches!(aim,crate::abilities::Aim::Own) {
                                                        let from=scene.player_placement(character);
                                                        let to=scene.player_placement(target).or_else(||scene.content_placement(target));
                                                        if let Some(world)=bootstrap.as_mut().and_then(|b|b.geometry.as_mut()) {
                                                            if !from.zip(to).is_some_and(|(a,b)|world.clear(a,b,1.)) {return Err(invalid("Your target is obstructed."));}
                                                        }
                                                        if let crate::abilities::Aim::Player(_,_) = aim {
                                                            if !store.characters[&target].progression.alive() {return Err(invalid("Your target must be alive."));}
                                                        }
                                                    }
                                                    let cast = abilities
                                                        .as_mut()
                                                        .unwrap()
                                                        .prepare_equipped(
                                                            character,
                                                            skill,
                                                            aim,
                                                            (hand(0x40), hand(0x80)),
                                                            &saved.skills,
                                                            &saved.progression,
                                                            now_ms,
                                                            crate::armor_magic::worn(&saved.inventory,
                                                                saved.creation.as_ref().map_or(1, |r| r.race), skill),
                                                        )
                                                        .map_err(io::Error::other)?;
                                                    let (story, fx) = cast.presentation();
                                                    let instance = saved.instance;
                                                    let reset_started = world_clock.at(now);
                                                    let reset_events = crate::ui::skill_started(skill, saved.skills.get(skill).unwrap(), reset_started).map_err(other)?;
                                                    if let crate::abilities::Outcome::Travel(_) = cast.outcome() {
                                                        return Err(invalid("This recall destination is not yet available."));
                                                    }
                                                    if let Some(runtime)=encounters.as_ref() {
                                                        let (burns, mends) = cast.vital_count();
                                                        runtime.admit_effects(cast.rating_count(), burns, mends, cast.regen_count())?;
                                                        runtime.admit_status_fx(cast.status_fx().len())?;
                                                    } else if !cast.status_fx().is_empty() {
                                                        return Err(invalid("Lasting skill effects require combat rules on this server."));
                                                    }
                                                    if let crate::abilities::Outcome::Support {
                                                        target,
                                                        health,
                                                        vigor,
                                                        mend,
                                                        regen,
                                                    } = cast.outcome().clone()
                                                    {
                                                        let runtime = encounters
                                                            .as_mut()
                                                            .ok_or_else(|| invalid("Healing others requires combat rules on this server."))?;
                                                        let secondary = if peer.area_healing {
                                                            specialties::Area {
                                                                caster: character, center: target,
                                                                health: health / 2, vigor: vigor / 2,
                                                                members: groups.members(character),
                                                                scene: &scene, store: &store,
                                                                geometry: bootstrap.as_mut().and_then(|b| b.geometry.as_mut()),
                                                            }.recipients()
                                                        } else { Vec::new() };
                                                        runtime.admit_effects(
                                                            cast.rating_count(), 0, mend.len()
                                                                + usize::from(health > 0 || vigor > 0) + secondary.len(),
                                                            cast.regen_count(),
                                                        )?;
                                                        let next = cast.next().clone();
                                                        let mut events = next.private_changes(cast.previous());
                                                        events.extend(reset_events);
                                                        let mut restored = Vec::new();
                                                        if health > 0 {
                                                            restored.push(format!("{health} health"));
                                                        }
                                                        if vigor > 0 {
                                                            restored.push(format!("{vigor} vigor"));
                                                        }
                                                        let mut line = if restored.is_empty() {
                                                            "The effect continues on your target.".to_owned()
                                                        } else {
                                                            format!("You restore {} on your target.", restored.join(" and "))
                                                        };
                                                        if !mend.is_empty() || !regen.is_empty() || !cast.caster_regen().is_empty() {
                                                            line.push_str(" It keeps working for a while.");
                                                        }
                                                        if !secondary.is_empty() {
                                                            line.push_str(&format!(" The area heal reaches {} more fellowship members.", secondary.len()));
                                                        }
                                                        let ratings = rating_sentence(&cast);
                                                        if !ratings.is_empty() {
                                                            line.push(' ');
                                                            line.push_str(&ratings);
                                                        }
                                                        events.push(script::chat(&line, 1).map_err(other)?);
                                                        let stance = cast_stance::prepare(peer, saved, story, &mut events)?;
                                                        if !cast.commands().is_empty() {
                                                            store.progression_batch(&peer.session.account, character, cast.commands())?;
                                                        }
                                                        if health > 0 || vigor > 0 {
                                                            runtime.mend(
                                                                character,
                                                                skill,
                                                                target,
                                                                crate::encounters::Over { effect: 0, health, vigor, period_ms: 1000, duration_ms: 0 },
                                                                0,
                                                                now_ms,
                                                            )?;
                                                        }
                                                        runtime.mend_batch(character, skill, target, &mend, 0, now_ms)?;
                                                        for member in secondary {
                                                            runtime.mend(character, skill, member,
                                                                specialties::instant(health / 2, vigor / 2), fx, now_ms)?;
                                                        }
                                                        runtime.boost_regen_from(character, target, skill, &regen, now_ms)?;
                                                        runtime.boost_regen_batch(character, skill, cast.caster_regen(), now_ms)?;
                                                        runtime.apply_status_fx(character,skill,cast.status_fx(),now_ms)?;
                                                        if !cast.status_fx().iter().any(|&(who,effect)|who==target && effect.fx==fx) {runtime.queue_fx(target,fx);}
                                                        store_ratings(&mut encounters, &cast, now_ms)?;
                                                        let healed = cast.healed();
                                                        cast.commit();
                                                        store.characters.get_mut(&character).unwrap().skills.record_use(skill, reset_started);
                                                        peer.queue_ordered_batch(events)?;
                                                        deliveries.extend(cast_stance::publish(stance, peer, &mut scene)?);
                                                        deliveries.extend(skill_visual(peer, &mut scene, character, instance, story, skill, request_id));
                                                        let release=crate::skill_presentation::profile(skill).release_fx;
                                                        if release!=0 {deliveries.extend(player_fx(peer,&mut scene,character,instance,release));}
                                                        deliveries.extend(scene.player_stats(character, &next));
                                                        if let Ok(healed) = i32::try_from(healed) {
                                                            if healed > 0 {
                                                                deliveries.extend(publish_health_story(peer, &mut scene, character, instance, character, healed, Some(skill)));
                                                            }
                                                        }
                                                        return Ok(());
                                                    }
                                                    if let Some((target, strike)) = cast.encounter_strike() {
                                                        let ratings = rating_sentence(&cast);
                                                        let mut events = reset_events;
                                                        events.push(script::private_call(script::COMBAT_STATE, &script::integer(1)).map_err(other)?);
                                                        if !ratings.is_empty() {
                                                            events.push(script::chat(&ratings, 1).map_err(other)?);
                                                        }
                                                        peer.validate_scene_batch(&events)?;
                                                        encounters
                                                            .as_mut()
                                                            .ok_or_else(|| invalid("Combat rules are not enabled on this server."))?
                                                            .strike(
                                                                character,
                                                                target,
                                                                now_ms,
                                                                &scene,
                                                                &store,
                                                                strike,
                                                            )?;
                                                        if peer.offensive_area {
                                                            encounters.as_mut().unwrap().allow_splash(character);
                                                        }
                                                        store_ratings(&mut encounters, &cast, now_ms)?;
                                                        let own_fx:Vec<_>=cast.status_fx().iter().copied().filter(|(who,_)|*who==character).collect();
                                                        if let Some(runtime)=encounters.as_mut() {runtime.apply_status_fx(character,skill,&own_fx,now_ms)?;}
                                                        cast.commit();
                                                        store.characters.get_mut(&character).unwrap().skills.record_use(skill, reset_started);
                                                        peer.queue_ordered_batch(events)?;
                                                        peer.combat = true;
                                                        peer.target = Some(target);
                                                        // The strike's Swing or Stop finishes the skill.
                                                        peer.pending_skill = Some((request_id,skill));
                                                        deliveries.extend(training_combat_visual(
                                                            peer, character, &store, &mut scene, true,
                                                            false, false,
                                                        )?);
                                                        return Ok(());
                                                    }
                                                    let next = cast.next().clone();
                                                    let mut events =
                                                        next.private_changes(cast.previous());
                                                    events.extend(reset_events);
                                                    let recovered_vigor = next
                                                        .vigor
                                                        .saturating_sub(cast.previous().vigor);
                                                    let ratings = rating_sentence(&cast);
                                                    let mut text = match (cast.healed(), recovered_vigor) {
                                                        (0, 0) => String::new(),
                                                        (0, vigor) => format!("You recover {vigor} vigor."),
                                                        (health, 0) => format!("You recover {health} health."),
                                                        (health, vigor) => format!("You recover {health} health and {vigor} vigor."),
                                                    };
                                                    if !ratings.is_empty() {
                                                        if !text.is_empty() { text.push(' '); }
                                                        text.push_str(&ratings);
                                                    }
                                                    if text.is_empty() {
                                                        text = "The skill takes effect.".into();
                                                    }
                                                    events.push(script::chat(&text, 1).map_err(other)?);
                                                    let stance = cast_stance::prepare(peer, saved, story, &mut events)?;
                                                    let fiend = if let crate::abilities::Outcome::SandFiend { rank } = *cast.outcome() {
                                                        if encounters.is_none() || peer.portal.is_some() || peer.item_motion.is_some() {
                                                            return Err(invalid("Finish your current action before summoning a Sand Fiend."));
                                                        }
                                                        let object = wards.prepare_fiend(character, &mut scene,
                                                            bootstrap.as_mut().and_then(|b| b.geometry.as_mut()))?;
                                                        Some((object, rank))
                                                    } else { None };
                                                    let healed = cast.healed();
                                                    let status_fx=cast.status_fx().to_vec();
                                                    let (mend, regen) = match cast.outcome() {
                                                        crate::abilities::Outcome::Restore { mend, regen, .. } => (mend.clone(), regen.clone()),
                                                        _ => (Vec::new(), Vec::new()),
                                                    };
                                                    if (!mend.is_empty() || !regen.is_empty() || !cast.caster_ratings().is_empty() || cast.other_ratings().is_some()) && encounters.is_none() {
                                                        return Err(invalid("Lasting skill effects require combat rules on this server."));
                                                    }
                                                    if !cast.commands().is_empty() {
                                                        store.progression_batch(
                                                            &peer.session.account,
                                                            character,
                                                            cast.commands(),
                                                        )?;
                                                    }
                                                    store_ratings(&mut encounters, &cast, now_ms)?;
                                                    if let Some(runtime) = encounters.as_mut() {
                                                        runtime.mend_batch(character, skill, character, &mend, 0, now_ms)?;
                                                        runtime.boost_regen_batch(character, skill, &regen, now_ms)?;
                                                        runtime.remember_aura(character, skill, cast.caster_ratings(), &regen, now_ms);
                                                    }
                                                    cast.commit();
                                                    store.characters.get_mut(&character).unwrap().skills.record_use(skill, reset_started);
                                                    if let Some(runtime) = encounters.as_mut() {
                                                        runtime.apply_status_fx(character,skill,&status_fx,now_ms)?;
                                                    }

                                                    if let Some((object, rank)) = fiend {
                                                        deliveries.extend(wards.place_fiend(character, object, rank, &mut scene, now_ms)?);
                                                    }
                                                    peer.queue_ordered_batch(events)?;
                                                    deliveries.extend(cast_stance::publish(stance, peer, &mut scene)?);
                                                    if healed > 0 {
                                                        if let Ok(healed) = i32::try_from(healed) {
                                                            deliveries.extend(
                                                                publish_health_story(
                                                                    peer, &mut scene, character,
                                                                    instance, character, healed, Some(skill),
                                                                ),
                                                            );
                                                        }
                                                    }
                                                    deliveries.extend(skill_visual(peer, &mut scene, character, instance, story, skill, request_id));
                                                    let release=crate::skill_presentation::profile(skill).release_fx;
                                                    if release!=0 {deliveries.extend(player_fx(peer,&mut scene,character,instance,release));}
                                                    if fx != 0 && !status_fx.iter().any(|&(who,effect)|who==character && effect.fx==fx) {
                                                        deliveries.extend(player_fx(peer, &mut scene, character, instance, fx));
                                                    }
                                                    deliveries.extend(
                                                        scene.player_stats(character, &next),
                                                    );
                                                    Ok(())
                                                })(
                                                );
                                                if let Err(error) = result {
                                                    peer.queue_ordered_batch(vec![
                                                        script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        script::skill_finished(request_id)
                                                            .map_err(other)?,
                                                    ])?;
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui
                                                && starter_equipment
                                                && store.characters[&character].creation.as_ref()
                                                    .and_then(|r| crate::appearance::body(r.race, r.sex))
                                                    .is_some_and(|body| body.starters.contains(&skill))
                                            {
                                                let attack = (|| -> io::Result<()> {
                                                    let saved = &store.characters[&character];
                                                    if saved.skills.get(skill).is_none() {
                                                        return Err(invalid(
                                                            "The development training attack is not learned.",
                                                        ));
                                                    }
                                                    let body = saved.creation.as_ref().and_then(|r| crate::appearance::body(r.race, r.sex)).unwrap();
                                                    let category = body.starters.iter().position(|id| *id == skill).unwrap();
                                                    if category != crate::starter_gear::equipped_category(&saved.inventory) {
                                                        return Err(invalid("Equip the matching melee, missile or magic weapon before using this skill."));
                                                    }
                                                    let commit = abilities.as_mut().ok_or_else(|| invalid("Skills unavailable."))?
                                                        .prepare_starter(character, skill, now_ms).map_err(io::Error::other)?;
                                                    let started = world_clock.at(now);
                                                    let mut events = crate::ui::skill_started(skill, saved.skills.get(skill).unwrap(), started)
                                                        .map_err(other)?;
                                                    events.push(script::private_call(script::COMBAT_STATE, &script::integer(1)).map_err(other)?);
                                                    peer.validate_scene_batch(&events)?;
                                                    encounters
                                                        .as_mut()
                                                        .ok_or_else(|| invalid("Combat rules are not enabled on this server."))?
                                                        .basic_skill(character, target, now_ms, &scene, &store)?;
                                                    commit();
                                                    store.characters.get_mut(&character).unwrap().skills.record_use(skill, started);
                                                    peer.queue_ordered_batch(events)?;
                                                    peer.combat = true;
                                                    peer.target = Some(target);
                                                    peer.pending_skill = Some((request_id,skill));
                                                    deliveries.extend(training_combat_visual(
                                                        peer, character, &store, &mut scene, true,
                                                        false, false,
                                                    )?);
                                                    Ok(())
                                                })(
                                                );
                                                if let Err(error) = attack {
                                                    // A queued strike owns its completion until
                                                    // the tick accepts it or cancels it.
                                                    peer.pending_skill = None;
                                                    peer.queue_ordered_batch(vec![
                                                        script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        script::skill_finished(request_id)
                                                            .map_err(other)?,
                                                    ])?;
                                                }
                                                return Ok(replies);
                                            }
                                            if !config.initialize_ui
                                                || !config.lifestones
                                                || skill != crate::skills::LIFESTONE_RECALL
                                            {
                                                peer.queue_ordered_batch(vec![script::chat("This skill requires an effect handler that is not implemented yet.",1).map_err(other)?,script::skill_finished(request_id).map_err(other)?])?;
                                                return Ok(replies);
                                            }
                                            if store.characters[&character]
                                                .skills
                                                .get(skill)
                                                .is_none()
                                            {
                                                peer.queue_ordered_batch(vec![script::chat("Bind to a lifestone before recalling.",1).map_err(other)?,script::skill_finished(request_id).map_err(other)?])?;
                                                return Ok(replies);
                                            }
                                            match recall::begin(peer, character, Some(request_id), &store, &mut scene, now_ms, world_clock.at(now)) {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => peer.queue_ordered_batch(vec![
                                                    script::chat(&error.to_string(), 1).map_err(other)?,
                                                    script::skill_finished(request_id).map_err(other)?,
                                                ])?,
                                            }
                                        }
                                        script::Request::Examine(target) => {
                                            if !config.initialize_ui {
                                                return Err(invalid(
                                                    "examination requires initialized player UI",
                                                ));
                                            }
                                            if peer.last_examine_ms.is_some_and(|last| {
                                                now_ms.saturating_sub(last) < 100
                                            }) {
                                                return Err(invalid(
                                                    "examination request cooldown",
                                                ));
                                            }
                                            peer.last_examine_ms = Some(now_ms);
                                            if unreal_gameplay {
                                                peer.binding_target = store.characters[&character].inventory.items()
                                                    .any(|item| item.id == target && matches!(item.location, crate::inventory::Location::Bag(_)))
                                                    .then_some(target);
                                            }
                                            match examine_target(
                                                character,
                                                target,
                                                &store,
                                                &scene,
                                                &examination_names,
                                                encounters.as_ref(),
                                                &corpse_loot,
                                                now_ms,
                                            ) {
                                                Ok(packet) => {
                                                    deliveries.push(crate::scene::Delivery {
                                                        recipient: character,
                                                        data: packet.into(),
                                                    })
                                                }
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                        }
                                        script::Request::UseObject(request) => {
                                            let player = &store.characters[&character];
                                            if request.owner == character && request.target == 0 && player.progression.alive() {
                                                let denial = player.inventory.items().find(|i| i.id == request.item)
                                                    .and_then(|i| crate::item_services::starter_egg_rejection(i, player.progression.level().number));
                                                if let Some(message) = denial {
                                                    let args = ac2_net::protocol::pack_values(&message.arguments());
                                                    peer.queue_ordered_batch(vec![script::private_call(message.function(), &args).map_err(other)?])?;
                                                    return Ok(replies);
                                                }
                                            }
                                            if config.initialize_ui && request.owner == character {
                                                let definition = store.characters[&character].inventory.items()
                                                    .find(|item| item.id == request.item).map(|item| item.definition);
                                                let result = match definition {
                                                    Some(crate::totem::TOTEM) if store.characters[&character].inventory.items()
                                                        .any(|i| i.id == request.item && crate::totem::charge(i).is_some()) => Some(specialties::bind_weapon(
                                                            peer, character, specialties::Binding::Transfer(Some(request.item)),
                                                            if request.target == 0 { peer.binding_target.unwrap_or(0) } else { request.target },
                                                            &mut store, &mut scene, &inventory_metadata, now_ms,
                                                        )),
                                                    Some(specialties::CHARM) => Some(specialties::bind_weapon(
                                                        peer, character, specialties::Binding::Infuse(request.item), request.target,
                                                        &mut store, &mut scene, &inventory_metadata, now_ms,
                                                    )),
                                                    Some(specialties::ROCK) if unreal_gameplay => Some(if encounters.is_some() {
                                                        wards.summon(peer, character, request.item, false, &mut store, &mut scene,
                                                            bootstrap.as_mut().and_then(|b| b.geometry.as_mut()), now_ms)
                                                    } else { Err(invalid("Summoning requires combat rules on this server.")) }),
                                                    _ => None,
                                                };
                                                if let Some(result) = result {
                                                    match result {
                                                        Ok(updates) => deliveries.extend(updates),
                                                        Err(error) => peer.queue_ordered_batch(vec![script::chat(&error.to_string(), 1).map_err(other)?])?,
                                                    }
                                                    return Ok(replies);
                                                }
                                            }
                                            if request.item>>48==0x8190 || store.characters[&character].inventory.items().any(|i|i.id==request.item&&(crate::harvesting::map(i.definition).is_some()||crate::harvesting::tool(i.definition).is_some())){
                                                if request.owner!=character{return Err(invalid("Gathering owner mismatch"))}
                                                match use_gathering(peer,character,request.item,request.target,&mut store,&mut scene,&inventory_metadata,&corpse_loot,bootstrap.as_mut().and_then(|b|b.geometry.as_mut()),now_ms){
                                                    Ok(updates)=>deliveries.extend(updates),Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }return Ok(replies);
                                            }
                                            if let Some(site)=crate::order_cache::site(request.target).filter(|_|config.initialize_ui) {
                                                if request.owner!=character{return Err(invalid("Order Cache owner mismatch"));}
                                                match open_order_cache(peer,character,site,request.item,&mut corpse_loot,&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if request.item==islands::CHEST_INSTANCE || crate::order_cache::site(request.item).is_some() || corpse_loot.contains(request.item,now_ms) || scene.examination_content(character,request.item)
                                                .is_some_and(|o|matches!(o.service,Some(crate::services::Service::Chest{..}))
                                                    && !(config.initialize_ui && crate::lessons::target(o.entity)
                                                        && matches!(o.entity,islands::UNEARTHED | islands::DECREPIT | islands::FORSAKEN | islands::SHAMAN_CACHE | islands::DUSTY))){
                                                if request.owner!=character{return Err(invalid("Container owner mismatch"));}
                                                match corpse_action(peer,character,crate::loot::Request::Open(request.item),&mut corpse_loot,&mut store,&mut scene,&inventory_metadata,now_ms){
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Loot rejected: {error}"),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if request.target==0 && request.item>>48==crate::inventory::ITEM_NAMESPACE>>48
                                                && !store.characters[&character].inventory.items().any(|i|i.id==request.item) {
                                                if let Some(chest)=scene.viewed_chest(character) {
                                                    if request.owner!=character{return Err(invalid("Chest pickup owner mismatch."));}
                                                    match chest_item_transfer(peer,character,chest,request.item,None,&mut store,&mut scene,&inventory_metadata,&corpse_loot.catalog) {
                                                        Ok(updates)=>deliveries.extend(updates),
                                                        Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                    }
                                                    return Ok(replies);
                                                }
                                            }
                                            if request.item>>48==0x8191 {
                                                let result = (|| {
                                                    if request.owner!=character || request.target!=0 {return Err(invalid("Invalid corpse item use."));}
                                                    let container=if peer.potion_view==Some((character,request.item)){crate::warder_missions::CHEST_INSTANCE}
                                                    else if peer.book_view==Some((character,request.item)){islands::CHEST_INSTANCE}
                                                    else{corpse_loot.contained_item(request.item, character, now_ms,
                                                        |id| scene.can_observe(character,id)).ok_or_else(||invalid("This corpse item is no longer available."))?.0};
                                                    let take=crate::loot::Request::Take{container,player:character,item:Some(request.item),profile:crate::loot::BulkProfile::Legions};
                                                    item_motion::begin(peer,character,item_motion::Action::Loot(take),&store,&mut scene,&corpse_loot,&mut encounters,now_ms)
                                                })();
                                                match result {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Loot rejected: {error}"),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if request.item>>48==0x8180 {
                                                if !config.initialize_ui || request.owner!=character || request.target!=0 {return Err(invalid("Invalid ground item pickup."));}
                                                match item_motion::begin(peer,character,item_motion::Action::Pickup(request.item),&store,&mut scene,&corpse_loot,&mut encounters,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Pickup rejected: {error}"),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            let exchange_target = if request.target != 0 { request.target } else { request.item };
                                            use crate::warder_missions as wm;
                                            let saved_missions=&store.characters[&character].quests.missions;
                                            if config.initialize_ui && scene.examination_content(character,exchange_target).is_some_and(|o|
                                                matches!(o.entity,wm::CAPTAIN|wm::CORPORAL|wm::WARDER) ||
                                                (o.entity==wm::DANTRY && saved_missions.raid_credit &&
                                                    (request.target!=0 || saved_missions.claim_for(wm::DANTRY,crate::recovered_quests::now()).is_some() || saved_missions.phase(wm::SEEK,crate::recovered_quests::now())!=0 ||
                                                     !saved_missions.entries.get(&wm::BOOK).is_some_and(|s|s.done!=0 && crate::recovered_quests::now()<s.done.saturating_add(wm::REPEAT)))) ||
                                                wm::pickup(o.id)==Some(o.entity) || o.id==wm::CHEST_INSTANCE ||
                                                request.target!=0 && matches!(o.id,wm::ESPER|wm::LIBRARY)) {
                                                if request.owner!=character{return Err(invalid("Warder use owner mismatch."));}
                                                match mission_interaction(peer,character,exchange_target,(request.target!=0).then_some(request.item),None,&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && request.target == 0 && scene.examination_content(character,request.item)
                                                .is_some_and(|o|matches!(o.entity,crate::pumping_iron::JOMER|crate::pumping_iron::WELL)
                                                    || (o.id==crate::pumping_iron::SITE && o.entity==crate::pumping_iron::FERROUS)) {
                                                if request.owner!=character {return Err(invalid("Pump use owner mismatch."));}
                                                match pump_exchange(peer,character,request.item,None,&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && scene.examination_content(character,exchange_target).is_some_and(|o|o.entity==crate::warder_notebook::SCOUT) {
                                                if request.owner!=character{return Err(invalid("Quest use owner mismatch."));}
                                                match use_notebook(peer,character,exchange_target,(request.target!=0).then_some(request.item),&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }return Ok(replies);
                                            }
                                            if config.initialize_ui && request.target==0 && scene.examination_content(character,exchange_target).is_some_and(|o|
                                                (unreal_gameplay || matches!(o.entity,crate::warder_referrals::ESPER|0x470015c0|0x470015c6)) &&
                                                crate::warder_referrals::speaker_entity(o.id,o.entity,o.name.as_deref()).is_some() && (o.entity!=crate::warder_referrals::ESPER ||
                                                    store.characters[&character].quests.esper.phase==4 &&
                                                    crate::recovered_quests::now()<store.characters[&character].quests.esper.completed.saturating_add(crate::esper_camp::REPEAT) &&
                                                    !(store.characters[&character].quests.windmill.warder_pending(crate::recovered_quests::now())))) {
                                                if request.owner!=character{return Err(invalid("Quest use owner mismatch."));}
                                                match use_warder_npc(peer,character,exchange_target,&mut store,&mut scene,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }return Ok(replies);
                                            }
                                            if config.initialize_ui && scene.examination_content(character,exchange_target).is_some_and(|o|o.entity==crate::esper_camp::WARDER)
                                                && !(request.target==0 && store.characters[&character].quests.windmill.warder_pending(crate::recovered_quests::now())) {
                                                if request.owner!=character{return Err(invalid("Quest use owner mismatch."));}
                                                let result=(||->io::Result<Vec<crate::scene::Delivery>> {
                                                    let event=npc_use_completion(character,exchange_target,&scene)?;
                                                    peer.admit_npc_dialogue(now_ms)?;
                                                    let action=if request.target!=0{crate::esper_camp::Action::Return(request.item)}else{crate::esper_camp::Action::Talk};
                                                    esper_transaction(peer,character,Some(exchange_target),action,vec![event],&mut store,&mut scene,&inventory_metadata)
                                                })();
                                                match result {Ok(updates)=>deliveries.extend(updates),Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Esper quest: {error}"),1).map_err(other)?])?}
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && scene.examination_content(character,exchange_target).is_some_and(|o|matches!(o.entity,crate::windmill::MILLER|crate::windmill::WINDMILL) || o.entity==crate::windmill::WARDER&&store.characters[&character].quests.windmill.warder_started>0) {
                                                if request.owner!=character{return Err(invalid("Windmill owner mismatch"));}
                                                match use_windmill(peer,character,exchange_target,(request.target!=0).then_some(request.item),&mut store,&mut scene,&inventory_metadata,now_ms){
                                                    Ok(updates)=>deliveries.extend(updates),Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }return Ok(replies);
                                            }
                                            if config.initialize_ui && scene.examination_content(character, exchange_target).is_some_and(|o|matches!(o.entity,crate::nature_gathering::BUSH|crate::nature_gathering::SHRINE)) {
                                                if request.owner != character { return Err(invalid("Nature use owner mismatch.")); }
                                                match use_nature_material(peer,character,exchange_target,(request.target!=0).then_some(request.item),&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && scene.examination_content(character, exchange_target).is_some_and(|o|crate::nature_exchanges::rule(o.entity).is_some()) {
                                                if request.owner != character { return Err(invalid("Exchange owner mismatch.")); }
                                                match use_nature_exchange(peer, character, exchange_target, (request.target != 0).then_some(request.item), &mut store, &mut scene, &inventory_metadata, now_ms) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => peer.queue_ordered_batch(vec![script::chat(&error.to_string(), 1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            // Stock Legions retains its existing first delivery and beetle bounty.
                                            // The additional Cavendo offers follow those two visits.
                                            let target=if request.target==0 {request.item}else{request.target};
                                            if let Some(npc)=scene.examination_content(character,target).map(|o|o.entity)
                                                .filter(|&d|config.initialize_ui && crate::lessons::target(d)) {
                                                let saved=&store.characters[&character];
                                                let old_job=npc==crate::lessons::KANTEN && unreal_gameplay && request.target==0 &&
                                                    !saved.quests.osteth.lessons.report_due(crate::recovered_quests::now()) &&
                                                    (!saved.quests.recovered.0.contains_key(&crate::recovered_quests::DEBT) ||
                                                     saved.quests.recovered.offers_bounty(npc,saved.progression.level().number,crate::recovered_quests::now(),saved.inventory.free_slot().is_none()));
                                                if !old_job {
                                                    let result=(||{
                                                        if request.owner!=character{return Err(invalid("Use an item belonging to this character."))}
                                                        let event=npc_use_completion(character,target,&scene)?;
                                                        peer.admit_npc_dialogue(now_ms)?;
                                                        if npc==islands::KAHUAWA && !duel_ready {
                                                            return Err(invalid("Shi Kahuawa's arena is unavailable on this server."));
                                                        }
                                                        if npc==islands::SHRINE && request.target==0 {
                                                            let run=store.characters[&character].quests.osteth.lessons.0.get(&islands::MANIA);
                                                            if !run.is_some_and(|r|r.phase==1 && r.ended==0 && !r.due(crate::lessons::job(islands::MANIA),crate::recovered_quests::now())) {
                                                                return Err(invalid("Speak with Polauri in Hakata before visiting the shrine."));
                                                            }
                                                            if !encounters.as_mut().is_some_and(|e|e.activate_deacon(now_ms)) {
                                                                return Err(invalid("The Moarsman Deacon is already present or unavailable."));
                                                            }
                                                            peer.queue_ordered_batch(vec![event, crate::interaction::dialogue(
                                                                "Moarsman Shrine", "The shrine stirs. Step back to make room for the Moarsman Deacon."
                                                            ).map_err(other)?])?;
                                                            return Ok(Vec::new());
                                                        }
                                                        let a=if request.target==0 && npc==islands::EHRIETAWA {
                                                            crate::lessons::Action::VisitEhrietawa{lighthouse_open:tou_ready}
                                                        } else if request.target==0 {crate::lessons::Action::Use(npc)}
                                                            else if matches!(npc,crate::lessons::CASK | islands::CHEST | islands::DERU | islands::GEYSER) {crate::lessons::Action::Give{npc,item:request.item,amount:1}}
                                                            else{return Err(invalid("Drag the requested item to its recipient."))};
                                                        let mut sent=osteth_service(peer,character,crate::osteth::Action::Lesson(a),Some(target),vec![event].into(),&mut store,&mut scene,&inventory_metadata)?;
                                                        if npc==islands::KAHUAWA && store.characters[&character].quests.osteth.lessons.0
                                                            .get(&islands::BRAVEST).is_some_and(|r|r.phase==4 && r.ended==0) {
                                                            // Conversation teleports the challenger. Do not install a public portal here.
                                                            let route=crate::portals::Route{destination:crate::movement::Placement{
                                                                cell:0x03d70102,coordinates:[f32::from_bits(0xc2d8434f),f32::from_bits(0xc2b3d247),f32::from_bits(0x430d566d)],heading:31},level:27};
                                                            match use_portal(peer,character,target,route,&store,&mut scene,now_ms) {
                                                                Ok(more)=>sent.extend(more),
                                                                Err(e)=>peer.queue_ordered_batch(vec![script::chat(&e.to_string(),1).map_err(other)?])?,
                                                            }
                                                        }
                                                        Ok(sent)
                                                    })();
                                                    match result {
                                                        Ok(events)=>deliveries.extend(events),
                                                        Err(e)=>peer.queue_ordered_batch(vec![script::chat(&e.to_string(),1).map_err(other)?])?,
                                                    }
                                                    return Ok(replies);
                                                }
                                            }
                                            if unreal_gameplay && request.target == 0 {
                                                let npc = scene.examination_content(character, request.item).and_then(|o| crate::recovered_quests::npc_bounty(o.entity));
                                                let c = &store.characters[&character];
                                                let time = crate::recovered_quests::now();
                                                if let Some(bounty) = npc.filter(|b| b.npc != crate::recovered_quests::KANTEN || c.quests.recovered.offers_bounty(b.npc, c.progression.level().number, time, c.inventory.free_slot().is_none())) {
                                                    if request.owner != character { return Err(invalid("Quest use owner mismatch")); }
                                                    if let Err(error) = use_npc_bounty(peer, character, request.item, bounty, &mut store, &scene, now_ms, time) {
                                                        peer.queue_ordered_batch(vec![script::chat(&error.to_string(), 1).map_err(other)?])?;
                                                    }
                                                    return Ok(replies);
                                                }
                                            }
                                            let quest_target=if request.target==0 { request.item } else {
                                                let item=store.characters[&character].inventory.items().find(|i|i.id==request.item && matches!(i.location,crate::inventory::Location::Bag(_)));
                                                let npc=scene.examination_content(character,request.target);
                                                if item.zip(npc).is_some_and(|(i,n)|crate::recovered_quests::accepts_delivery(n.entity,i.definition) || crate::omishan_collection::accepts(n.entity,i.definition) || (n.entity==crate::slavetaker::COUNSELOR && i.definition==crate::slavetaker::HEAD)) {request.target} else {0}
                                            };
                                            if config.initialize_ui && scene.examination_content(character,quest_target).is_some_and(|o|crate::slavetaker::npc(o.entity) ||
                                                unreal_gameplay && (crate::recovered_quests::delivery_npc(o.entity) || crate::omishan_collection::handles(o.entity,request.target!=0,&store.characters[&character].quests.recovered,crate::recovered_quests::now()))) {
                                                if request.owner!=character{return Err(invalid("Quest use owner mismatch"));}
                                                match use_recovered_delivery(peer,character,quest_target,(request.target!=0).then_some(request.item),&mut store,&mut scene,&inventory_metadata) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            let arwic_target=if request.target!=0 && store.characters[&character].inventory.items().any(|i|
                                                i.id==request.item && matches!(i.definition,crate::arwic_mines::HAMMER|crate::arwic_mines::SWORD) && matches!(i.location,crate::inventory::Location::Bag(_))) {request.target}else{request.item};
                                            if config.initialize_ui && scene.examination_content(character,arwic_target).is_some_and(|o|o.entity==crate::arwic_mines::NPC) {
                                                if request.owner!=character || (request.target!=0 && arwic_target!=request.target) {return Err(invalid("Quest use owner or target mismatch."));}
                                                let result=(|| {
                                                    let event=npc_use_completion(character,arwic_target,&scene)?;
                                                    peer.admit_npc_dialogue(now_ms)?;
                                                    let saved=&store.characters[&character];
                                                    let quests=&saved.quests;
                                                    if request.target != 0 {
                                                        let expected = match quests.arwic.phase {
                                                            2 => crate::arwic_mines::HAMMER,
                                                            4 => crate::arwic_mines::SWORD,
                                                            _ => return Err(invalid("The Overseer is not expecting an item.")),
                                                        };
                                                        if crate::arwic_mines::owned(&saved.inventory, expected) != Some(request.item) {
                                                            return Err(invalid("That is not the requested lesson item."));
                                                        }
                                                    }
                                                    if quests.arwic.phase==5 && quests.windmill.needs_referral(crate::recovered_quests::now(),quests.arwic.completed) {
                                                        windmill_transaction(peer,character,Some(arwic_target),crate::windmill::Action::Refer,vec![event],&mut store,&mut scene,&inventory_metadata)
                                                    }else{arwic_exchange(peer,character,Some(arwic_target),crate::arwic_mines::Action::Talk,vec![event],&mut store,&mut scene,&inventory_metadata)}
                                                })();
                                                match result {Ok(updates)=>deliveries.extend(updates),Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,}
                                                return Ok(replies);
                                            }
                                            let experiment=config.initialize_ui && request.target!=0 &&
                                                scene.examination_content(character,request.target).is_some_and(|o|o.entity==crate::osteth::CAULDRON) &&
                                                store.characters[&character].inventory.items().any(|i|i.id==request.item && i.definition==crate::crafting::MUCOR);
                                            let training_glyph = store.characters[&character].inventory.items().any(|i|
                                                i.id==request.item && ((unreal_gameplay && i.definition==crate::shelter::GLYPH) ||
                                                    (tower_enabled && i.definition==crate::sundering::GLYPH)));
                                            if request.target!=0 && !training_glyph && !experiment {
                                                return Err(invalid("Select a supported training glyph before targeting a portal."));
                                            }
                                            let service_entity = scene.examination_content(character, request.item)
                                                .map(|object| object.entity);
                                            if config.initialize_ui && store.characters[&character].inventory.items().any(|i|
                                                i.id==request.item && i.definition==crate::arwic_mines::GUIDE && matches!(i.location,crate::inventory::Location::Bag(_))) {
                                                if request.owner!=character || !store.characters[&character].progression.alive() {return Err(invalid("Read a book from your living character's backpack."));}
                                                peer.admit_npc_dialogue(now_ms)?;
                                                peer.queue_ordered_batch(vec![crate::arwic_mines::read_page(peer.guide_page).map_err(other)?])?;
                                                peer.guide_page=(peer.guide_page+1)%crate::arwic_mines::content().guide_pages.len();
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && store.characters[&character].inventory.items().any(|i|
                                                i.id == request.item && i.definition == crate::lost_wish::SCROLL) {
                                                if request.owner != character || request.target != 0 { return Err(invalid("Pattern owner or target mismatch.")); }
                                                let point = scene.player_placement(character).ok_or_else(|| invalid("Enter the world first."))?;
                                                let event = crate::interaction::success(character, request.item, point, 0.0).map_err(other)?;
                                                match lost_wish_service(peer, character, crate::lost_wish::Action::Learn(request.item),
                                                    vec![event], &mut store, &mut scene, &inventory_metadata) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && (experiment || matches!(service_entity,Some(crate::osteth::CAULDRON | crate::osteth::SHRINE | crate::osteth::FOUNT))
                                                || store.characters[&character].inventory.items().any(|i|i.id==request.item && i.definition==crate::osteth::POTION)) {
                                                if request.owner!=character || request.target!=0 && !experiment {return Err(invalid("Quest use owner or target mismatch."));}
                                                let result = (|| {
                                                    let (action,event)=if experiment {
                                                        (crate::osteth::Action::Give(crate::osteth::CAULDRON,request.item),npc_use_completion(character,request.target,&scene)?)
                                                    } else if let Some(entity)=service_entity {
                                                        let event=npc_use_completion(character,request.item,&scene)?;
                                                        peer.admit_npc_dialogue(now_ms)?;
                                                        (crate::osteth::Action::Use(entity),event)
                                                    } else {
                                                        let point=scene.player_placement(character).ok_or_else(||invalid("Enter the world first."))?;
                                                        (crate::osteth::Action::Drink(request.item),crate::interaction::success(character,request.item,point,0.0).map_err(other)?)
                                                    };
                                                    osteth_service(peer,character,action,if experiment {Some(target)} else {service_entity.map(|_| request.item)},vec![event].into(),&mut store,&mut scene,&inventory_metadata)
                                                })();
                                                match result {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && service_entity.is_some_and(crate::exploration_quests::supported) {
                                                if request.owner!=character || request.target!=0 {return Err(invalid("Quest use owner or target mismatch."));}
                                                match use_exploration_npc(peer,character,request.item,&mut store,&mut scene,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if config.initialize_ui && service_entity.is_some_and(|npc|
                                                crate::hunting_quests::supported(npc) && (unreal_gameplay ||
                                                crate::hunting_quests::profiles().iter().any(|q| q.npc == npc && crate::hunting_quests::arwic_index(q.id).is_some()))) {
                                                if request.owner!=character || request.target!=0 {return Err(invalid("Quest use owner or target mismatch."));}
                                                match use_hunting_npc(peer,character,request.item,&mut store,&mut scene,now_ms,&inventory_metadata) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                }
                                                return Ok(replies);
                                            }
                                            if scene.examination_content(character,request.item).is_some_and(|o|o.service==Some(crate::services::Service::Sign)) {
                                                if request.owner!=character || !store.characters[&character].progression.alive(){return Err(invalid("Use the sign with your living character."));}
                                                if !scene.combat_distance(character,request.item).is_some_and(|d|d<=4.) {
                                                    peer.queue_ordered_batch(vec![script::chat("Move within four metres to read this sign.",1).map_err(other)?])?;
                                                } else if let Some(message)=service_entity.and_then(|id|examination_names.description_chat(id)) {
                                                    peer.queue_ordered_batch(vec![message.map_err(other)?])?;
                                                } else {
                                                    peer.queue_ordered_batch(vec![examine_target(character,request.item,&store,&scene,&examination_names,encounters.as_ref(),&corpse_loot,now_ms)?])?;
                                                }
                                                return Ok(replies);
                                            }
                                            if scene.examination_content(character,request.item).is_some_and(|o|matches!(o.service,Some(crate::services::Service::Door{..}))) {
                                                let result=(||->io::Result<Vec<crate::scene::Delivery>>{
                                                    if request.owner!=character || !store.characters[&character].progression.alive() {return Err(invalid("Use a door with your living character."));}
                                                    if peer.last_world_use_ms.is_some_and(|last|now_ms.saturating_sub(last)<750) {return Err(invalid("Wait for the door to finish moving."));}
                                                    let updates=scene.use_door(character,request.item)?;peer.last_world_use_ms=Some(now_ms);Ok(updates)
                                                })();
                                                match result {Ok(updates)=>deliveries.extend(updates),Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,}
                                                return Ok(replies);
                                            }
                                            if service_entity.is_some_and(|entity|
                                                (unreal_gameplay && crate::shelter::supported(entity, request.item)) ||
                                                (empyrean_ready && crate::shelter::empyrean_guide(entity, request.item))) {
                                                if request.owner != character {return Err(invalid("Shelter use owner mismatch."));}
                                                if !tower_enabled && service_entity.is_some_and(|entity|crate::sundering::servitor(request.item,entity)) {
                                                    peer.queue_ordered_batch(vec![script::chat("The tower quest is unavailable in this world pack. Use the Quick Exit to Arwic.",1).map_err(other)?])?;
                                                    return Ok(replies);
                                                }
                                                match use_shelter_guide(peer,character,request.item,None,&mut store,&mut scene,&inventory_metadata,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>replies.extend(peer.send_event(&script::chat(&error.to_string(),1).map_err(other)?,now)?),
                                                }
                                                return Ok(replies);
                                            }
                                            if service_entity == Some(TRAINING_MENTOR_ENTITY)
                                                && training_quest_enabled
                                            {
                                                if request.owner != character {
                                                    return Err(invalid(
                                                        "Mentor use owner mismatch.",
                                                    ));
                                                }
                                                match use_training_mentor(
                                                    peer,
                                                    character,
                                                    request.item,
                                                    &mut store,
                                                    &mut scene,
                                                    &inventory_metadata,
                                                    now_ms,
                                                ) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(&error.to_string(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            if scene.examination_content(character,request.item).is_some_and(|o|o.service==Some(crate::services::Service::Vendor))
                                                && merchant_catalog.is_some()
                                            {
                                                if request.owner != character {
                                                    return Err(invalid(
                                                        "Merchant use owner mismatch.",
                                                    ));
                                                }
                                                match merchant_action(
                                                    peer,
                                                    character,
                                                    crate::merchants::Action::List,
                                                    &mut store,
                                                    &mut scene,
                                                    &inventory_metadata,
                                                    merchant_catalog.as_ref().ok_or_else(|| {
                                                        invalid("Merchant catalog is not enabled.")
                                                    })?,
                                                    &mut next_offer,
                                                    now_ms,
                                                    Some(request.item),
                                                ) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(&error.to_string(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            let cache_potion=store.characters[&character].inventory.items()
                                                .find(|i|i.id==request.item && matches!(i.location,crate::inventory::Location::Bag(_)))
                                                .and_then(crate::order_cache::instance).and_then(|s|s.potion());
                                            if let Some(potion)=cache_potion {
                                                if request.owner!=character || !config.initialize_ui {return Err(invalid("Cache potion owner mismatch"));}
                                                if let Err(error)=use_cache_potion(peer,character,request.item,potion,&mut store,&mut scene,encounters.as_mut(),now_ms) {
                                                    replies.extend(peer.send_event(&script::chat(&error.to_string(),1).map_err(other)?,now)?);
                                                }
                                                return Ok(replies);
                                            }
                                            if store.characters[&character].inventory.items().any(|i|i.id==request.item&&crate::recovered_quests::use_profile(i.definition).is_some()) {
                                                if request.owner!=character{return Err(invalid("Quest elixir owner mismatch"));}
                                                if let Err(error)=use_recovered_elixir(peer,character,request.item,&mut store,&mut scene) {
                                                    replies.extend(peer.send_event(&script::chat(&error.to_string(),1).map_err(other)?,now)?);
                                                }
                                                return Ok(replies);
                                            }
                                            if store.characters[&character].inventory.items().any(
                                                |item| {
                                                    item.id == request.item
                                                        && matches!(
                                                            item.definition,
                                                            crate::item_services::POTION_DEFINITION
                                                                | crate::crafting::VIGOR_OUTPUT | islands::HONEY
                                                        )
                                                },
                                            ) {
                                                if !config.initialize_ui
                                                    || !starter_equipment
                                                    || request.owner != character
                                                {
                                                    return Err(invalid(
                                                        "Training potion use is not enabled or not owned by this character.",
                                                    ));
                                                }
                                                match use_training_potion(
                                                    peer,
                                                    character,
                                                    request.item,
                                                    &mut store,
                                                    &mut scene,
                                                    now_ms,
                                                ) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(&error.to_string(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            if training_glyph {
                                                if request.owner!=character {return Err(invalid("Glyph owner mismatch"));}
                                                match use_shelter_glyph(peer,character,request.item,request.target,&store,&mut scene,now_ms) {
                                                    Ok(updates)=>deliveries.extend(updates),
                                                    Err(error)=>replies.extend(peer.send_event(&script::chat(&error.to_string(),1).map_err(other)?,now)?),
                                                }
                                                return Ok(replies);
                                            }
                                            if crate::starters::vault(request.item).is_some() && store.characters[&character].quests.shelter_phase()<5 {
                                                replies.extend(peer.send_event(&script::chat(crate::shelter::guidance(store.characters[&character].quests.shelter_phase()),1).map_err(other)?,now)?);
                                                return Ok(replies);
                                            }
                                            // Older prepared worlds contain two proxy IDs in the vault.
                                            // Route each to the same recovered shard interaction.
                                            let shard = config.portals.then(|| crate::starters::shard_route(request.item)).flatten();
                                            if request.item == crate::portals::LIGHTHOUSE_DOOR && !tou_ready {
                                                return Err(invalid("The lighthouse is closed."));
                                            }
                                            if let Some(route) = portal_routes.get(request.item).or(shard) {
                                                if request.owner != character {
                                                    return Err(invalid(
                                                        "portal owner differs from active character",
                                                    ));
                                                }
                                                match use_portal(
                                                    peer,
                                                    character,
                                                    request.item,
                                                    route,
                                                    &store,
                                                    &mut scene,
                                                    now_ms,
                                                ) {
                                                    Ok(updates) => deliveries.extend(updates),
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(&error.to_string(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            if config.portals
                                                && scene
                                                    .examination_content(character, request.item)
                                                    .is_some_and(|object| {
                                                        matches!(
                                                            object.entity,
                                                            0x4700084d
                                                                | 0x4700079d
                                                                | 0x47001451
                                                                | 0x47001454
                                                                | 0x4700369a
                                                        )
                                                    })
                                            {
                                                replies.extend(peer.send_event(&script::chat("This portal's destination is unavailable.",1).map_err(other)?,now)?);
                                                return Ok(replies);
                                            }
                                            if config.lifestones
                                                && scene
                                                    .examination_content(character, request.item)
                                                    .is_some_and(|object| {
                                                        object.entity == 0x470007de
                                                    })
                                            {
                                                let result = (|| -> io::Result<Vec<Vec<u8>>> {
                                                    if request.owner != character
                                                        || peer.combat
                                                        || !store.characters[&character]
                                                            .progression
                                                            .alive()
                                                    {
                                                        return Err(invalid(
                                                            "Bind while alive and out of combat.",
                                                        ));
                                                    }
                                                    if peer.last_world_use_ms.is_some_and(|last| {
                                                        now_ms.saturating_sub(last) < 1000
                                                    }) {
                                                        return Err(invalid(
                                                            "Wait before using the lifestone again.",
                                                        ));
                                                    }
                                                    let player = scene
                                                        .player_placement(character)
                                                        .ok_or_else(|| {
                                                            invalid("Player is not ready.")
                                                        })?;
                                                    let stone = scene
                                                        .content_placement(request.item)
                                                        .ok_or_else(|| {
                                                            invalid("Lifestone is not available.")
                                                        })?;
                                                    let distance: f64 = player
                                                        .coordinates
                                                        .into_iter()
                                                        .zip(stone.coordinates)
                                                        .map(|(a, b)| {
                                                            (f64::from(a) - f64::from(b)).powi(2)
                                                        })
                                                        .sum();
                                                    if player.cell != stone.cell || distance > 16.0
                                                    {
                                                        return Err(invalid(
                                                            "Move within four meters of the lifestone.",
                                                        ));
                                                    }
                                                    let saved = &store.characters[&character];
                                                    let skills = saved
                                                        .skills
                                                        .with_lifestone_recall(
                                                            &saved.progression,
                                                            saved
                                                                .creation
                                                                .as_ref()
                                                                .map_or(1, |request| request.race),
                                                        )
                                                        .map_err(other)?;
                                                    let mut events = vec![crate::ui::skill_update(crate::skills::LIFESTONE_RECALL,skills.get(crate::skills::LIFESTONE_RECALL).unwrap()).map_err(other)?,crate::ui::lifestone_bound(character,request.item,player).map_err(other)?,script::chat("You are bound to this lifestone. Recall is available in your skill list; @recall also returns under development travel rules.",1).map_err(other)?];
                                                    if saved.quests.journey_phase() == 1 {
                                                        events.extend(saved.quests.apply(&crate::quests::Command::BoundLifestone).map_err(other)?.updates_since(&saved.quests).map_err(other)?);
                                                    }
                                                    peer.validate_scene_batch(&events)?;
                                                    store.bind_lifestone(
                                                        &peer.session.account,
                                                        character,
                                                        player,
                                                    )?;
                                                    peer.last_world_use_ms = Some(now_ms);
                                                    Ok(events)
                                                })(
                                                );
                                                match result {
                                                    Ok(events) => {
                                                        peer.queue_ordered_batch(events)?
                                                    }
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(&error.to_string(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            if unreal_gameplay && service_entity.is_some_and(|d|crate::npc_dialogue::profiles().contains_key(&d))
                                                && encounters.as_ref().is_none_or(|e|!e.is_creature(request.item)) {
                                                if request.owner!=character {return Err(invalid("NPC use owner mismatch."));}
                                                if let Err(error)=use_npc_dialogue(peer,character,request.item,&store,&scene,now_ms) {
                                                    peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?;
                                                }
                                                return Ok(replies);
                                            }
                                            if service_entity.is_some() {
                                                if request.owner!=character || !store.characters[&character].progression.alive(){return Err(invalid("Use the object with your living character."));}
                                                if !scene.combat_distance(character,request.item).is_some_and(|d|d<=4.) {
                                                    peer.queue_ordered_batch(vec![script::chat("Move within four metres to use this object.",1).map_err(other)?])?;
                                                }else{
                                                    let creature=encounters.as_ref().is_some_and(|e|e.is_creature(request.item));
                                                    let dead=scene.examination_content(character,request.item).is_some_and(|o|o.stat(0x102)==Some(0));
                                                    let saved=&store.characters[&character];
                                                    let creature_text=if creature {crate::shelter::creature_guidance(&saved.quests,&saved.inventory,service_entity.unwrap(),dead)
                                                        .or_else(||Some(if dead {"This corpse has no remaining loot."}else{"Select this creature and use an attack or combat skill."}.to_owned()))}else{None};
                                                    let guidance=creature_text.as_deref().unwrap_or_else(||crate::professions::catalog().workshops.iter().find(|w|Some(w.id)==service_entity).map(|w|match w.effect{
                                                        0x6f002ee6=>"Refining workshop: open Skills > Craft, select Refining, then choose a recipe and quantity. Stay within eight meters while crafting.",
                                                        0x6f002ee7=>"Use a Good Luck Charm on crafted gear here. Clackety teaches Drudge Armor extraction. Extraction destroys the source armor, even on failure. Use a charged Totem on matching gear to apply its bonus.",
                                                        _=>"Crafting workshop: open Skills > Craft and choose a profession. Select a recipe and level, fill its ingredients, then craft while within eight meters. Earn crafting XP and use Raise to advance.",
                                                    }).unwrap_or("Examining this object. Additional scripted actions are not available yet."));
                                                    peer.queue_ordered_batch(vec![examine_target(character,request.item,&store,&scene,&examination_names,encounters.as_ref(),&corpse_loot,now_ms)?,script::chat(guidance,1).map_err(other)?])?;
                                                }
                                                return Ok(replies);
                                            }
                                            let result = if config.initialize_ui {
                                                change_hand_item(
                                                    peer,
                                                    character,
                                                    &request,
                                                    HandChange::Toggle,
                                                    &mut store,
                                                    &mut scene,
                                                    &inventory_metadata,
                                                    now_ms,
                                                )
                                            } else {
                                                Err(invalid("Inventory is not initialized."))
                                            };
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(
                                                            &format!("Item use rejected: {error}"),
                                                            1,
                                                        )
                                                        .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                        }
                                        script::Request::Equip(request) => {
                                            let result =
                                                (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                    if !config.initialize_ui {
                                                        return Err(invalid(
                                                            "Inventory is not initialized.",
                                                        ));
                                                    }
                                                    let action = HandChange::Equip {
                                                        slot: u16::try_from(request.slot).map_err(
                                                            |_| invalid("Invalid equipment slot."),
                                                        )?,
                                                        source: u16::try_from(request.source)
                                                            .map_err(|_| {
                                                                invalid(
                                                                    "Invalid backpack position.",
                                                                )
                                                            })?,
                                                    };
                                                    change_hand_item(
                                                        peer,
                                                        character,
                                                        &crate::equipment::UseRequest {
                                                            target:0,
                                                            owner: request.owner,
                                                            item: request.item,
                                                        },
                                                        action,
                                                        &mut store,
                                                        &mut scene,
                                                        &inventory_metadata,
                                                        now_ms,
                                                    )
                                                })(
                                                );
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => {
                                                    peer.queue_ordered_batch(vec![script::chat(
                                                        &format!("Equip rejected: {error}"),
                                                        1,
                                                    )
                                                    .map_err(other)?])?
                                                }
                                            }
                                            return Ok(replies);
                                        }
                                        script::Request::UnEquip(request) => {
                                            let result =
                                                (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                    if !config.initialize_ui {
                                                        return Err(invalid(
                                                            "Inventory is not initialized.",
                                                        ));
                                                    }
                                                    let slot = u16::try_from(request.slot)
                                                        .map_err(|_| {
                                                            invalid("Invalid equipment slot.")
                                                        })?;
                                                    let destination =
                                                        u16::try_from(request.destination)
                                                            .map_err(|_| {
                                                                invalid(
                                                                    "Invalid backpack position.",
                                                                )
                                                            })?;
                                                    let item = crate::equipment::UseRequest {
                                                        target:0,
                                                        owner: request.owner,
                                                        item: request.item,
                                                    };
                                                    change_hand_item(
                                                        peer,
                                                        character,
                                                        &item,
                                                        HandChange::Unequip { slot, destination },
                                                        &mut store,
                                                        &mut scene,
                                                        &inventory_metadata,
                                                        now_ms,
                                                    )
                                                })(
                                                );
                                            match result {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(
                                                            &format!("Unequip rejected: {error}"),
                                                            1,
                                                        )
                                                        .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                        }
                                        script::Request::ChestMove(request) => {
                                            let chest = if request.direction == 20 {request.moved.owner} else {request.target};
                                            match chest_item_transfer(peer,character,chest,request.moved.item,Some(&request),&mut store,&mut scene,&inventory_metadata,&corpse_loot.catalog) {
                                                Ok(updates)=>deliveries.extend(updates),
                                                Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                            }
                                        }
                                        script::Request::InventoryGive(request) => {
                                            let receiver = scene.examination_content(character,request.recipient).map(|npc|npc.entity);
                                            let pump = receiver == Some(crate::pumping_iron::WELL) ||
                                                (receiver == Some(crate::windmill::MILLER) && store.characters[&character].inventory.items().any(|i|
                                                    i.id==request.item && matches!(i.definition,crate::pumping_iron::FERROUS|crate::pumping_iron::BROKEN|crate::pumping_iron::GEM)));
                                            let result = if let Some(npc)=receiver.filter(|&d| config.initialize_ui && crate::lessons::target(d)) {
                                                (||{
                                                    npc_use_reach(character,request.recipient,&scene)?;
                                                    let amount=u32::try_from(request.quantity).map_err(|_|invalid("Invalid item quantity."))?;
                                                    let held=store.characters[&character].inventory.items().find(|i|i.id==request.item &&
                                                        request.owner==character && amount>0 && amount<=i.quantity && i.location==crate::inventory::Location::Bag(request.slot))
                                                        .ok_or_else(||invalid("Offer that item from its current slot."))?;
                                                    let info=inventory_metadata.get(&held.definition).copied().flatten().ok_or_else(||invalid("Missing item metadata."))?;
                                                    let split=if held.quantity>amount{Some(store.next_item_id()?)}else{None};
                                                    let event=request.give_receipt(held.definition,info,split).map_err(other)?;
                                                    let mut events=vec![event];
                                                    if islands::returns(npc, held.definition) {
                                                        events.push(request.returned_item(held.definition,info).map_err(other)?);
                                                    }
                                                    let a=crate::lessons::Action::Give{npc,item:held.id,amount};
                                                    osteth_service(peer,character,crate::osteth::Action::Lesson(a),Some(request.recipient),events.into(),&mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else if config.initialize_ui && matches!(receiver,Some(crate::osteth::CAULDRON | crate::osteth::SHRINE | crate::osteth::FOUNT)) {
                                                (|| {
                                                    npc_use_reach(character,request.recipient,&scene)?;
                                                    let item=store.characters[&character].inventory.items().find(|i| i.id==request.item &&
                                                        request.owner==character && request.quantity==1 && i.location==crate::inventory::Location::Bag(request.slot))
                                                        .ok_or_else(||invalid("Give one item from its current slot."))?;
                                                    let info=inventory_metadata.get(&item.definition).copied().flatten().ok_or_else(||invalid("Missing quest item metadata."))?;
                                                    let event=request.completion(item.definition,info).map_err(other)?;
                                                    osteth_service(peer,character,crate::osteth::Action::Give(receiver.unwrap(),request.item),Some(request.recipient),
                                                        vec![event].into(),&mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else if config.initialize_ui && receiver==Some(crate::slavetaker::COUNSELOR) {
                                                (|| {
                                                    let saved=&store.characters[&character];
                                                    let head=crate::slavetaker::HEAD;
                                                    if peer.combat || !saved.progression.alive() || request.owner!=character || request.quantity!=1 ||
                                                        !saved.inventory.items().any(|x|x.id==request.item && x.definition==head && x.location==crate::inventory::Location::Bag(request.slot)){
                                                        return Err(invalid("Give the Slavetaker's head from your backpack while at peace."));
                                                    }
                                                    npc_use_completion(character,request.recipient,&scene)?;
                                                    let info=inventory_metadata.get(&head).copied().flatten().ok_or_else(||invalid("Missing head metadata."))?;
                                                    let receipt=request.completion(head,info).map_err(other)?;
                                                    recovered_item_exchange(peer,character,crate::slavetaker::COUNSELOR,Some(request.item),vec![receipt],&mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else if config.initialize_ui && matches!(receiver,Some(crate::warder_missions::WARDER|crate::warder_missions::CORPORAL|crate::warder_missions::CAPTAIN|crate::warder_missions::DANTRY)) {
                                                mission_interaction(peer,character,request.recipient,Some(request.item),Some(&request),&mut store,&mut scene,&inventory_metadata,now_ms)
                                            } else if config.initialize_ui && pump {
                                                pump_exchange(peer,character,request.recipient,Some(&request),&mut store,&mut scene,&inventory_metadata,now_ms)
                                            } else if config.initialize_ui && matches!(receiver,Some(crate::windmill::MILLER|crate::windmill::WINDMILL)) {
                                                give_windmill(peer,character,&request,&mut store,&mut scene,&inventory_metadata,&mut encounters,&mut bootstrap,now_ms)
                                            } else if config.initialize_ui && receiver == Some(crate::warder_notebook::SCOUT) {
                                                (|| {
                                                    use crate::warder_notebook::{Action,NOTEBOOK};
                                                    let saved=&store.characters[&character];
                                                    if request.owner!=character || request.quantity!=1 ||
                                                        !saved.inventory.items().any(|i| i.id==request.item && i.definition==NOTEBOOK &&
                                                            i.location==crate::inventory::Location::Bag(request.slot)) {
                                                        return Err(invalid("Give the Scout his Notebook from your backpack."));
                                                    }
                                                    npc_use_completion(character,request.recipient,&scene)?;
                                                    peer.admit_npc_dialogue(now_ms)?;
                                                    let info=inventory_metadata.get(&NOTEBOOK).copied().flatten()
                                                        .ok_or_else(||invalid("Missing Notebook metadata."))?;
                                                    let receipt=request.completion(NOTEBOOK,info).map_err(other)?;
                                                    notebook_transaction(peer,character,Action::Return(request.item),vec![receipt],
                                                        &mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else if config.initialize_ui && receiver == Some(crate::esper_camp::WARDER) {
                                                (|| {
                                                    use crate::esper_camp::{Action, BONE};
                                                    let saved = &store.characters[&character];
                                                    if request.owner != character || request.quantity != 1 ||
                                                        !saved.inventory.items().any(|i| i.id == request.item && i.definition == BONE &&
                                                            i.location == crate::inventory::Location::Bag(request.slot)) {
                                                        return Err(invalid("Give the Esper Warder one Drudge Cadre Bone from your backpack."));
                                                    }
                                                    npc_use_completion(character,request.recipient,&scene)?;
                                                    peer.admit_npc_dialogue(now_ms)?;
                                                    let info = inventory_metadata.get(&BONE).copied().flatten()
                                                        .ok_or_else(|| invalid("Missing Cadre Bone metadata."))?;
                                                    let receipt = request.completion(BONE,info).map_err(other)?;
                                                    esper_transaction(peer,character,Some(request.recipient),Action::Return(request.item),
                                                        vec![receipt],&mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else if config.initialize_ui && receiver == Some(crate::arwic_mines::NPC) {
                                                (|| {
                                                    use crate::arwic_mines::{Action, SWORD, owned};
                                                    let saved = &store.characters[&character];
                                                    if request.owner != character || request.quantity != 1 || saved.quests.arwic.phase != 4
                                                        || owned(&saved.inventory, SWORD) != Some(request.item)
                                                        || !saved.inventory.items().any(|i| i.id == request.item &&
                                                            i.location == crate::inventory::Location::Bag(request.slot)) {
                                                        return Err(invalid("Give the requested Arwic Mines Short Sword from your backpack."));
                                                    }
                                                    npc_use_completion(character,request.recipient,&scene)?;
                                                    peer.admit_npc_dialogue(now_ms)?;
                                                    let info = inventory_metadata.get(&SWORD).copied().flatten()
                                                        .ok_or_else(|| invalid("Missing quest sword metadata."))?;
                                                    let give = request.completion(SWORD, info).map_err(other)?;
                                                    arwic_exchange(peer,character,Some(request.recipient),Action::Talk,vec![give],
                                                        &mut store,&mut scene,&inventory_metadata)
                                                })()
                                            } else {
                                                use_shelter_guide(peer,character,request.recipient,Some(&request),&mut store,&mut scene,&inventory_metadata,now_ms)
                                            };
                                            match result {
                                                Ok(updates)=>deliveries.extend(updates),
                                                Err(error)=>peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                            }
                                        }
                                        script::Request::InventoryDrop(request) => {
                                            if !config.initialize_ui {return Err(invalid("Inventory is not initialized."));}
                                            match item_motion::begin(peer,character,item_motion::Action::Drop(request),&store,&mut scene,&corpse_loot,&mut encounters,now_ms) {
                                                Ok(updates)=>deliveries.extend(updates),
                                                Err(error)=>peer.queue_ordered_batch(vec![script::chat(&format!("Drop rejected: {error}"),1).map_err(other)?])?,
                                            }
                                        }
                                        script::Request::InventoryMove(request) => {
                                            if peer.last_inventory_ms.is_some_and(|last| {
                                                now_ms.saturating_sub(last) < 100
                                            }) {
                                                return Err(invalid("inventory action cooldown"));
                                            }
                                            let result = (|| -> io::Result<(crate::inventory::Command, Vec<u8>)> {
                                                if !config.initialize_ui { return Err(invalid("Inventory is not initialized.")); }
                                                let saved = &store.characters[&character];
                                                if !saved.progression.alive() { return Err(invalid("You cannot move items while dead.")); }
                                                let command = request.checked_command(character, &saved.inventory).map_err(other)?;
                                                let candidate = saved.inventory.apply(&command).map_err(other)?;
                                                let item = candidate.items().find(|item| item.id == request.item).ok_or_else(||invalid("Item is not owned."))?;
                                                let metadata = inventory_metadata.get(&item.definition).and_then(|entry| *entry).ok_or_else(||invalid("Bag sorting is unavailable for this item definition."))?;
                                                let acknowledgment = request.acknowledgment(item, metadata).map_err(other)?;
                                                Ok((command, acknowledgment))
                                            })();
                                            match result {
                                                Ok((command, acknowledgment)) => {
                                                    let events = vec![acknowledgment];
                                                    peer.validate_scene_batch(&events)?;
                                                    store.inventory_command(
                                                        &peer.session.account,
                                                        character,
                                                        command,
                                                    )?;
                                                    peer.last_inventory_ms = Some(now_ms);
                                                    peer.queue_ordered_batch(events)?;
                                                }
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(
                                                            &format!("Item move rejected: {error}"),
                                                            1,
                                                        )
                                                        .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                        }
                                        script::Request::Resurrect => {
                                            match resurrect_character(
                                                peer,
                                                character,
                                                &mut store,
                                                &mut scene,
                                                &mut encounters,
                                                config.lifestones,
                                                &mut bootstrap,
                                            ) {
                                                Ok(updates) => deliveries.extend(updates),
                                                Err(error) => replies.extend(
                                                    peer.send_event(
                                                        &script::chat(&error.to_string(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                ),
                                            }
                                        }
                                        script::Request::Skill { action, skill } => {
                                            if !config.initialize_ui {
                                                replies.extend(peer.send_event(&script::chat("Skills are not available in this session.",1).map_err(other)?,now)?);
                                                return Ok(replies);
                                            }
                                            if action == crate::skills::Action::Raise {
                                                if peer.last_inventory_ms.is_some_and(|last| {
                                                    now_ms.saturating_sub(last) < 100
                                                }) {
                                                    return Err(invalid(
                                                        "skill advancement cooldown",
                                                    ));
                                                }
                                                let saved = &store.characters[&character];
                                                let race = saved
                                                    .creation
                                                    .as_ref()
                                                    .map_or(1, |request| request.race);
                                                match saved.skills.advance(
                                                    skill,
                                                    &saved.progression,
                                                    race,
                                                ) {
                                                    Ok((skills, progression)) => {
                                                        let mut events = progression
                                                            .private_updates()
                                                            .into_iter()
                                                            .filter(|wire| {
                                                                wire[..4]
                                                                    == 0x100d4u32.to_le_bytes()
                                                            })
                                                            .collect::<Vec<_>>();
                                                        events.push(
                                                            crate::ui::skill_update(
                                                                skill,
                                                                skills.get(skill).unwrap(),
                                                            )
                                                            .map_err(other)?,
                                                        );
                                                        peer.validate_scene_batch(&events)?;
                                                        store.raise_skill(
                                                            &peer.session.account,
                                                            character,
                                                            skill,
                                                        )?;
                                                        peer.last_inventory_ms = Some(now_ms);
                                                        peer.queue_ordered_batch(events)?;
                                                    }
                                                    Err(error) => replies.extend(
                                                        peer.send_event(
                                                            &script::chat(error.message(), 1)
                                                                .map_err(other)?,
                                                            now,
                                                        )?,
                                                    ),
                                                }
                                                return Ok(replies);
                                            }
                                            if store.debit_untraining(character)? {
                                                for wire in store.characters[&character].progression.private_updates() {
                                                    if wire[..4]==0x100d4u32.to_le_bytes(){deliveries.push(crate::scene::Delivery{recipient:character,data:wire.into()});}
                                                }
                                                let saved=&store.characters[&character];
                                                deliveries.push(crate::scene::Delivery{recipient:character,
                                                    data:crate::ui::skills_state(&saved.skills,&saved.progression).map_err(other)?.into()});
                                            }
                                            let command = match action {
                                                crate::skills::Action::Train => {
                                                    crate::skills::Command::Train(skill)
                                                }
                                                crate::skills::Action::Untrain => {
                                                    crate::skills::Command::Untrain(skill)
                                                }
                                                crate::skills::Action::CancelUntrain => crate::skills::Command::CancelUntrain,
                                                crate::skills::Action::Raise => {
                                                    return Err(invalid(
                                                        "advancement dispatch invariant",
                                                    ));
                                                }
                                            };
                                            let saved = &store.characters[&character];
                                            let race = saved
                                                .creation
                                                .as_ref()
                                                .map_or(1, |request| request.race);
                                            if let Err(error) = saved.skills.apply(
                                                command,
                                                &saved.progression,
                                                race,
                                            ) {
                                                replies.extend(
                                                    peer.send_event(
                                                        &script::chat(error.message(), 1)
                                                            .map_err(other)?,
                                                        now,
                                                    )?,
                                                );
                                                return Ok(replies);
                                            }
                                            store.skill_command(
                                                &peer.session.account,
                                                character,
                                                command,
                                            )?;
                                            let saved = &store.characters[&character];
                                            let wire = crate::ui::skills_state(&saved.skills, &saved.progression).map_err(other)?;
                                            deliveries.push(crate::scene::Delivery {
                                                recipient: character,
                                                data: wire.into(),
                                            });
                                        }
                                        script::Request::GameplayOptions(options) => {
                                            store.update_gameplay_options(&peer.session.account, character, options)?;
                                        }
                                        script::Request::UiSettings(settings) => {
                                            store.update_ui(
                                                &peer.session.account,
                                                character,
                                                settings,
                                            )?;
                                        }
                                        script::Request::Hotbar(update) => {
                                            store.update_hotbar(
                                                &peer.session.account,
                                                character,
                                                update,
                                            )?;
                                        }
                                        script::Request::Target(target) => {
                                            select_target(peer, character, target, &scene, &store, &mut encounters, now_ms)?;
                                        }
                                        request @ (script::Request::Combat(_)
                                        | script::Request::Attack(_)
                                        | script::Request::StopAttack(_)) => {
                                            // A delayed stop for an old target must not
                                            // cancel a newly selected/current attack.
                                            if let script::Request::StopAttack(target) = &request {
                                                let current = encounters
                                                    .as_ref()
                                                    .and_then(|runtime| {
                                                        runtime.attacking_target(character)
                                                    })
                                                    .or(peer.target);
                                                if current != Some(*target) {
                                                    return Ok(replies);
                                                }
                                            }
                                            if peer.pending_skill.is_some() {
                                                peer.cancel_attack(character, &mut encounters)?;
                                            }
                                            let mut finishing_swing = false;
                                            let enabled = match request {
                                                script::Request::StopAttack(_) => {
                                                    if let Some(runtime) = &mut encounters {
                                                        runtime.stop_repeating(character);
                                                        finishing_swing = runtime.attacking_target(character).is_some();
                                                    }
                                                    // Targeted cancellation does not leave combat
                                                    // stance (native StopAttacking vs PeaceMode).
                                                    peer.combat
                                                }
                                                script::Request::Combat(enabled) => {
                                                    if enabled
                                                        && !store.characters[&character]
                                                            .progression
                                                            .alive()
                                                    {
                                                        replies.extend(
                                                            peer.send_event(
                                                                &script::chat(
                                                                    "You cannot fight while dead.",
                                                                    1,
                                                                )
                                                                .map_err(other)?,
                                                                now,
                                                            )?,
                                                        );
                                                        return Ok(replies);
                                                    }
                                                    if !enabled {
                                                        if let Some(runtime) = &mut encounters {
                                                            runtime.stop(character);
                                                        }
                                                    } else if let Some(target) = peer.target.filter(|target| {
                                                        encounters.as_ref().is_some_and(|runtime| {
                                                            runtime.is_creature(*target)
                                                        })
                                                    }) {
                                                        if let Err(error) = encounters.as_mut().unwrap().start(
                                                            character, target, now_ms, &scene, &store,
                                                        ) {
                                                            // Stance and selection survive an interrupted attack.
                                                            encounters.as_mut().unwrap().stop(character);
                                                            replies.extend(peer.send_event(
                                                                &script::chat(&error.to_string(), 1)
                                                                    .map_err(other)?,
                                                                now,
                                                            )?);
                                                        }
                                                    }
                                                    enabled
                                                }
                                                script::Request::Attack(target) => {
                                                    if target.is_some_and(|target| {
                                                        target == character
                                                            || !scene.can_observe(character, target)
                                                    }) {
                                                        return Err(invalid(
                                                            "attack target is not a visible other object",
                                                        ));
                                                    }
                                                    if let Some(target) = target {
                                                        let started=encounters.as_mut().ok_or_else(||invalid("Combat rules are not enabled on this server."))
                                                            .and_then(|runtime|runtime.start(character,target,now_ms,&scene,&store));
                                                        if let Err(error) = started {
                                                            if let Some(runtime) = &mut encounters {
                                                                runtime.stop(character);
                                                            }
                                                            peer.target = Some(target);
                                                            replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            );
                                                            replies.extend(
                                                                peer.send_event(
                                                                    &script::private_call(
                                                                        script::COMBAT_STATE,
                                                                        &script::integer(
                                                                            u32::from(peer.combat),
                                                                        ),
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            );
                                                            // A rejected target stops attacking. Publish the
                                                            // matching pose as well as the private HUD state,
                                                            // including to observers and late scene snapshots.
                                                            if config.initialize_ui {
                                                                deliveries.extend(training_combat_visual(
                                                                    peer, character, &store, &mut scene,
                                                                    peer.combat, false, false,
                                                                )?);
                                                            }
                                                            return Ok(replies);
                                                        }
                                                    } else if let Some(runtime) = &mut encounters {
                                                        runtime.stop(character);
                                                    }
                                                    peer.target = target;
                                                    true
                                                }
                                                _ => unreachable!(),
                                            };
                                            let response = script::private_call(
                                                script::COMBAT_STATE,
                                                &script::integer(u32::from(enabled)),
                                            )
                                            .map_err(other)?;
                                            // Movement/creation bursts must not discard a stance
                                            // acknowledgement after the attack state has changed.
                                            peer.queue_ordered_batch(vec![response])?;
                                            peer.combat = enabled;
                                            // Re-entering the same mode can interrupt the release
                                            // playing on the attacker and nearby clients.
                                            if config.initialize_ui && !finishing_swing {
                                                deliveries.extend(training_combat_visual(
                                                    peer, character, &store, &mut scene, enabled,
                                                    false, false,
                                                )?);
                                            }
                                        }
                                        request @ (script::Request::Say(_)
                                        | script::Request::EmoteText(_)
                                        | script::Request::Tell { .. }) => {
                                            if peer.last_chat_ms.is_some_and(|last| {
                                                now_ms.saturating_sub(last) < 500
                                            }) {
                                                return Err(invalid("chat rate limit"));
                                            }
                                            let name = &store.characters[&character].name;
                                            match request {
                                                script::Request::Say(text) => {
                                                    let command = text.trim().to_ascii_lowercase();
                                                    if unreal_gameplay && matches!(command.as_str(), "@bind" | "@extract" | "@transfer" | "@ward" | "@companion") {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let bag = &store.characters[&character].inventory;
                                                        let result = if matches!(command.as_str(), "@bind" | "@extract" | "@transfer") {
                                                            let action = match command.as_str() {
                                                                "@extract" => Some(specialties::Binding::Extract),
                                                                "@transfer" => Some(specialties::Binding::Transfer(None)),
                                                                _ => specialties::focus_in_bag(bag, specialties::CHARM).map(specialties::Binding::Infuse),
                                                            };
                                                            match (peer.binding_target, action) {
                                                                (Some(weapon), Some(action)) => specialties::bind_weapon(
                                                                    peer, character, action, weapon, &mut store, &mut scene, &inventory_metadata, now_ms,
                                                                ),
                                                                (None, _) => Err(invalid("Examine a crafted weapon or armor in your backpack first.")),
                                                                (_, None) => Err(invalid("Carry a Good Luck Charm.")),
                                                            }
                                                        } else if encounters.is_none() {
                                                            Err(invalid("Summoning requires combat rules on this server."))
                                                        } else if let Some(focus) = specialties::focus_in_bag(bag, specialties::ROCK) {
                                                            wards.summon(peer, character, focus, command == "@companion", &mut store, &mut scene,
                                                                bootstrap.as_mut().and_then(|b| b.geometry.as_mut()), now_ms)
                                                        } else {
                                                            Err(invalid("Craft a Pet Rock in Spellbinding Practice and carry it in your backpack."))
                                                        };
                                                        match result {
                                                            Ok(updates) => deliveries.extend(updates),
                                                            Err(error) => peer.queue_ordered_batch(vec![script::chat(&error.to_string(), 1).map_err(other)?])?,
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if unreal_gameplay && command == "@dismiss" {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        match encounters.as_mut().ok_or_else(|| invalid("Summons are unavailable."))
                                                            .and_then(|runtime| wards.dismiss(character, &mut scene, runtime)) {
                                                            Ok(updates) => deliveries.extend(updates),
                                                            Err(error) => peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?,
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if unreal_gameplay && matches!(command.as_str(), "@cleave on" | "@cleave off") {
                                                        peer.offensive_area = command == "@cleave on";
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let message = if peer.offensive_area {
                                                            "Cleave enabled. Eligible direct attacks can also strike nearby creatures."
                                                        } else { "Cleave disabled." };
                                                        peer.queue_ordered_batch(vec![script::chat(message, 1).map_err(other)?])?;
                                                        return Ok(replies);
                                                    }
                                                    if unreal_gameplay && matches!(command.as_str(), "@area" | "@area on" | "@area off") {
                                                        let enabled = match command.as_str() {
                                                            "@area on" => true,
                                                            "@area off" => false,
                                                            _ => !peer.area_healing,
                                                        };
                                                        let message = if enabled {
                                                            "Area healing enabled. Cast a direct heal on a fellowship member to share it with nearby members."
                                                        } else { "Area healing disabled." };
                                                        peer.queue_ordered_batch(vec![script::chat(message, 1).map_err(other)?])?;
                                                        peer.area_healing = enabled;
                                                        peer.last_chat_ms = Some(now_ms);
                                                        return Ok(replies);
                                                    }
                                                    if matches!(
                                                        text.trim().to_ascii_lowercase().as_str(),
                                                        "@source" | "@license" | "/source"
                                                    ) {
                                                        peer.queue_ordered_batch(vec![
                                                            script::chat(
                                                                &crate::licensing::notice(),
                                                                1,
                                                            )
                                                            .map_err(other)?,
                                                        ])?;
                                                        return Ok(replies);
                                                    }
                                                    if let Some(action) =
                                                        crate::merchants::parse_command(&text)
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let result = action.map_err(io::Error::other).and_then(|action| {
                                                            if merchant_catalog.is_none() { return Err(invalid("Vendors are not enabled for this content profile.")); }
                                                            merchant_action(peer, character, action, &mut store, &mut scene, &inventory_metadata, merchant_catalog.as_ref().ok_or_else(|| invalid("Merchant catalog is not enabled."))?, &mut next_offer, now_ms, None)
                                                        });
                                                        match result {
                                                            Ok(updates) => {
                                                                deliveries.extend(updates)
                                                            }
                                                            Err(error) => replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            ),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    let words =
                                                        text.split_whitespace().collect::<Vec<_>>();
                                                    if text.trim().eq_ignore_ascii_case("@talk") && unreal_gameplay {
                                                        peer.last_chat_ms=Some(now_ms);
                                                        let result=(|| -> io::Result<()> {
                                                            let target=peer.target.ok_or_else(||invalid("Select an NPC to speak with."))?;
                                                            if encounters.as_ref().is_some_and(|e|e.is_creature(target)) {
                                                                return Err(invalid("That creature cannot hold a conversation."));
                                                            }
                                                            use_npc_dialogue(peer,character,target,&store,&scene,now_ms)
                                                        })();
                                                        if let Err(error)=result {
                                                            peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?])?;
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if text.trim().eq_ignore_ascii_case("@spawns") {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let lines=if !config.map_travel {
                                                            vec!["Spawn surveying is available only with local test map travel.".into()]
                                                        } else if let Some((runtime,point))=encounters.as_ref().zip(scene.player_placement(character)) {
                                                            runtime.outdoor_survey(&scene,point)
                                                        } else {
                                                            vec!["No encounter population is loaded.".into()]
                                                        };
                                                        // Arrival in a populated block can fill the
                                                        // reliable send window. Queue the whole survey
                                                        // instead of dropping its reply at Capacity.
                                                        let batch=lines.iter().map(|line|script::chat(line,1).map_err(other))
                                                            .collect::<io::Result<Vec<_>>>()?;
                                                        peer.queue_ordered_batch(batch)?;
                                                        return Ok(replies);
                                                    }
                                                    if words.first().is_some_and(|word| word.eq_ignore_ascii_case("@maptravel")) {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let result = (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                            let landscape = map_landscape.as_mut().ok_or_else(|| invalid("Map travel is disabled on this server."))?;
                                                            let land = crate::map_travel::point(&words)?;
                                                            let heading = scene.player_placement(character).ok_or_else(|| invalid("Player is not ready."))?.heading;
                                                            let destination = landscape.destination(land, heading)?;
                                                            map_travel_character(peer, character, destination, &mut store, &mut scene, &mut encounters, &mut bootstrap, now_ms)
                                                        })();
                                                        match result {
                                                            Ok(updates) => deliveries.extend(updates),
                                                            Err(error) => replies.extend(peer.send_event(&script::chat(&error.to_string(), 1).map_err(other)?, now)?),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if words.first().is_some_and(|word| {
                                                        word.eq_ignore_ascii_case("@craft")
                                                    }) {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let result = (|| -> io::Result<Vec<crate::scene::Delivery>> {
                                                            if !config.initialize_ui {
                                                                return Err(invalid("Crafting is not enabled."));
                                                            }
                                                            let recipe = match words.as_slice() {
                                                                [_, name] if name.eq_ignore_ascii_case("health") => crate::crafting::HEALTH_RECIPE,
                                                                [_, name] if name.eq_ignore_ascii_case("vigor") => crate::crafting::VIGOR_RECIPE,
                                                                _ => return Err(invalid("Use @craft health or @craft vigor. Training recipes consume one Mucor Mushroom and 100 Tallow; no craft skill or chance roll is required.")),
                                                            };
                                                            let request = crate::crafting::select_inventory(recipe, &store.characters[&character].inventory, true)
                                                                .map_err(|_| invalid("You need one Mucor Mushroom and a full 100-unit Tallow bundle in your bag."))?;
                                                            craft_item(peer, character, &request, &mut store, &mut scene, &inventory_metadata, now_ms, bootstrap.as_mut().and_then(|b|b.geometry.as_mut()))
                                                        })();
                                                        match result {
                                                            Ok(updates) => {
                                                                deliveries.extend(updates)
                                                            }
                                                            Err(error) => replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            ),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if words.first().is_some_and(|word| {
                                                        word.eq_ignore_ascii_case("@group")
                                                    }) && config.initialize_ui
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let online = group_online(
                                                            &active_characters,
                                                            &store,
                                                            &scene,
                                                        );
                                                        let verb =
                                                            words.get(1).copied().unwrap_or("");
                                                        let name =
                                                            words.get(2..).unwrap_or(&[]).join(" ");
                                                        let target = online
                                                            .values()
                                                            .find(|member| {
                                                                member
                                                                    .name
                                                                    .eq_ignore_ascii_case(&name)
                                                            })
                                                            .map(|member| member.id);
                                                        let request = match verb
                                                            .to_ascii_lowercase()
                                                            .as_str()
                                                        {
                                                            "create" if !name.is_empty() => Some(
                                                                crate::groups::Request::Create {
                                                                    name,
                                                                    looting: 2,
                                                                    social: true,
                                                                },
                                                            ),
                                                            "invite" => target.map(
                                                                crate::groups::Request::Invite,
                                                            ),
                                                            "accept" => target.map(
                                                                crate::groups::Request::Accept,
                                                            ),
                                                            "decline" => target.map(
                                                                crate::groups::Request::Decline,
                                                            ),
                                                            "dismiss" => target.map(
                                                                crate::groups::Request::Dismiss,
                                                            ),
                                                            "leave" if name.is_empty() => {
                                                                Some(crate::groups::Request::Leave)
                                                            }
                                                            "disband" if name.is_empty() => Some(
                                                                crate::groups::Request::Disband,
                                                            ),
                                                            _ => None,
                                                        };
                                                        if let Some(request) = request {
                                                            if group_requests.len() >= 4 {
                                                                return Err(invalid(
                                                                    "Too many group requests in one packet.",
                                                                ));
                                                            }
                                                            group_requests
                                                                .push((character, request));
                                                        } else {
                                                            replies.extend(peer.send_event(&script::chat("Groups use individual XP and personal rewards. Commands: @group create NAME; invite/accept/decline/dismiss PLAYER; leave; disband. Use @g MESSAGE for group chat. Named players must be online.", 1).map_err(other)?, now)?);
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if words.first().is_some_and(|word| {
                                                        word.eq_ignore_ascii_case("@g")
                                                    }) && config.initialize_ui
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        let members = groups.members(character);
                                                        if members.is_empty() || words.len() < 2 {
                                                            replies.extend(peer.send_event(&script::chat("Join a group and use @g MESSAGE.", 1).map_err(other)?, now)?);
                                                        } else {
                                                            let packet: Arc<[u8]> = script::chat(
                                                                &format!(
                                                                    "[Group] {name}: {}",
                                                                    words[1..].join(" ")
                                                                ),
                                                                0x10,
                                                            )
                                                            .map_err(other)?
                                                            .into();
                                                            for recipient in members {
                                                                deliveries.push(
                                                                    crate::scene::Delivery {
                                                                        recipient,
                                                                        data: packet.clone(),
                                                                    },
                                                                );
                                                            }
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if words.first().is_some_and(|word| {
                                                        word.eq_ignore_ascii_case("@quest")
                                                    }) && config.initialize_ui
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        if !training_quest_enabled
                                                            && !(store.characters[&character].is_drudge() && words.len()==2
                                                                && words[1].eq_ignore_ascii_case("shelter"))
                                                            && store.characters[&character]
                                                                .quests
                                                                .get()
                                                                .is_none()
                                                        {
                                                            replies.extend(peer.send_event(&script::chat("The training quest is not enabled on this server.",1).map_err(other)?,now)?);
                                                            return Ok(replies);
                                                        }
                                                        let action = words[1..].join(" ");
                                                        match quest_action(
                                                            peer, character, &action, &mut store,
                                                            &mut scene, None,
                                                        ) {
                                                            Ok(updates) => {
                                                                deliveries.extend(updates)
                                                            }
                                                            Err(error) => replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            ),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if text.trim().eq_ignore_ascii_case("@recall")
                                                        && config.lifestones
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        match recall::begin(peer, character, None, &store, &mut scene, now_ms, world_clock.at(now)) {
                                                            Ok(updates) => {
                                                                deliveries.extend(updates)
                                                            }
                                                            Err(error) => replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            ),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    if text
                                                        .trim()
                                                        .eq_ignore_ascii_case("@resurrect")
                                                        && encounters.is_some()
                                                    {
                                                        peer.last_chat_ms = Some(now_ms);
                                                        match resurrect_character(
                                                            peer,
                                                            character,
                                                            &mut store,
                                                            &mut scene,
                                                            &mut encounters,
                                                            config.lifestones,
                                                            &mut bootstrap,
                                                        ) {
                                                            Ok(updates) => {
                                                                deliveries.extend(updates)
                                                            }
                                                            Err(error) => replies.extend(
                                                                peer.send_event(
                                                                    &script::chat(
                                                                        &error.to_string(),
                                                                        1,
                                                                    )
                                                                    .map_err(other)?,
                                                                    now,
                                                                )?,
                                                            ),
                                                        }
                                                        return Ok(replies);
                                                    }
                                                    let packet = script::chat(
                                                        &format!("{name}: {text}"),
                                                        0x10,
                                                    )
                                                    .map_err(other)?;
                                                    deliveries.extend(
                                                        scene
                                                            .broadcast(character, packet)
                                                            .map_err(other)?,
                                                    );
                                                }
                                                script::Request::EmoteText(text) => {
                                                    let packet = script::heard_chat(script::HeardChat::Emote, character, name, &text).map_err(other)?;
                                                    deliveries.extend(scene.broadcast(character, packet).map_err(other)?);
                                                }
                                                script::Request::Tell { recipient, text } => {
                                                    let recipient_id = store
                                                        .characters
                                                        .values()
                                                        .find(|c| {
                                                            !c.deleted
                                                                && c.name.eq_ignore_ascii_case(
                                                                    &recipient,
                                                                )
                                                                && active_characters
                                                                    .contains_key(&c.id)
                                                                && scene.can_observe(c.id, c.id)
                                                        })
                                                        .map(|c| c.id);
                                                    if let Some(recipient_id) = recipient_id {
                                                        let packet = script::heard_chat(script::HeardChat::Tell, character, name, &text).map_err(other)?;
                                                        deliveries.push(crate::scene::Delivery {
                                                            recipient: recipient_id,
                                                            data: packet.into(),
                                                        });
                                                        let receipt = script::tell_receipt(&store.characters[&recipient_id].name, &text);
                                                        replies.extend(peer.send_event(&receipt, now)?);
                                                    } else {
                                                        replies.extend(
                                                            peer.send_event(
                                                                &script::chat(
                                                                    "That player is not online.",
                                                                    1,
                                                                )
                                                                .map_err(other)?,
                                                                now,
                                                            )?,
                                                        );
                                                    }
                                                }
                                                _ => unreachable!(),
                                            }
                                            peer.last_chat_ms = Some(now_ms);
                                        }
                                    }
                                    return Ok(replies);
                                }
                                world::ClientEvent::DeleteCharacter {
                                    account,
                                    character_id,
                                } => {
                                    if peer.session.phase != Phase::CharacterSelection
                                        || account != peer.session.account.as_bytes()
                                        || active_characters.contains_key(&character_id)
                                    {
                                        return Err(invalid(
                                            "deletion outside owned inactive selection",
                                        ));
                                    }
                                    let list = world::character_set_for(&peer.client_version, selection_list_excluding(
                                        &store, &peer.session.account, bootstrap.as_ref(),
                                        config.visual_did, Some(character_id),
                                    )?);
                                    let characters: Vec<_> = store.characters.values()
                                        .filter(|c| c.account == peer.session.account && !c.deleted && c.id != character_id)
                                        .map(|c| world::MinimalCharacter { id: c.id, name: c.name.clone() })
                                        .collect();
                                    let minimal = world::minimal_character_set(peer.session.account.as_bytes(), 5, &characters).map_err(other)?;
                                    // Prepare all reliable output before persisting deletion. On failure,
                                    // restore the transport's counters, cipher and pending packet window.
                                    let saved_transport = peer.transport.clone();
                                    let saved_blob = peer.blob;
                                    let prepared = (|| -> io::Result<Vec<Vec<u8>>> {
                                        let mut packets = peer.send_event(&world::character_deleted(character_id), now)?;
                                        packets.extend(peer.send_event(&minimal, now)?);
                                        packets.extend(peer.send_event(&list, now)?);
                                        store.delete(&peer.session.account, character_id)?;
                                        allegiance_character_deleted=true;
                                        Ok(packets)
                                    })();
                                    match prepared {
                                        Ok(packets) => replies.extend(packets),
                                        Err(error) => {
                                            peer.transport = saved_transport;
                                            peer.blob = saved_blob;
                                            return Err(error);
                                        }
                                    }
                                    return Ok(replies);
                                }
                                world::ClientEvent::Position(update) => {
                                    if matches!(&peer.portal, Some(portal::Transit::Departing { .. } | portal::Transit::AwaitingScene { .. })) {
                                        // Discard in-flight source motion and keep the arrival position
                                        // authoritative until the owner renders its destination.
                                        return Ok(replies);
                                    }
                                    if let Phase::InWorld { character }
                                    | Phase::Entering { character } = peer.session.phase
                                    {
                                        if !store.characters[&character].progression.alive() {
                                            return Err(invalid(
                                                "dead character movement rejected",
                                            ));
                                        }
                                    }
                                    let character = match peer.session.phase {
                                        Phase::Entering { character }
                                        | Phase::InWorld { character } => character,
                                        _ => return Err(invalid("movement outside world session")),
                                    };
                                    let motion = peer
                                        .motion
                                        .as_mut()
                                        .ok_or_else(|| invalid("missing world placement"))?;
                                    if update.placement.cell != motion.placement.cell
                                        && !bootstrap
                                            .as_mut()
                                            .is_some_and(|p| p.contains_cell(update.placement.cell))
                                    {
                                        return Err(invalid(
                                            "movement references unavailable cell",
                                        ));
                                    }
                                    scene.prepare_cell(update.placement.cell)?;
                                    let origin = motion.placement;
                                    motion.accept(update).map_err(other)?;
                                    if let Some((until, _)) = &mut peer.drudge_intro {
                                        if !origin.distance(motion.placement).is_some_and(|d| d < 0.05) {
                                            *until = 0;
                                        }
                                    }
                                    let fall_damage = motion.fall.resolve_landing(
                                        update.placement.coordinates[2],
                                        store.characters[&character].progression.max_health(),
                                        ||bootstrap.as_mut().is_some_and(|b|b.terrain_contact(update.placement)),
                                    );
                                    store.set_placement(character, motion.placement)?;
                                    deliveries.extend(
                                        scene
                                            .update(character, motion.position_stamp, &update)
                                            .map_err(other)?,
                                    );
                                    if peer.entering_world_fx {
                                        let events=player_fx_action(peer,&mut scene,character,store.characters[&character].instance,0x41000010,true);
                                        if !events.is_empty(){deliveries.extend(events);peer.entering_world_fx=false;}
                                    }
                                    if fall_damage>0 && matches!(peer.session.phase,Phase::InWorld{..}) {
                                        let old=store.characters[&character].progression.clone();
                                        store.progression_command(&peer.session.account,character,crate::progression::Command::Damage(fall_damage))?;
                                        let state=store.characters[&character].progression.clone();
                                        deliveries.extend(scene.player_stats(character,&state));
                                        let mut events=state.private_changes(&old);
                                        events.push(script::chat(&format!("You take {} fall damage.",old.health-state.health),1).map_err(other)?);
                                        if !state.alive(){
                                            if let Some(runtime)=&mut encounters {runtime.stop(character);}
                                            peer.combat=false;peer.target=None;
                                            if let Some((request,_))=peer.pending_skill.take(){events.push(script::skill_finished(request).map_err(other)?);}
                                            events.push(script::private_call(script::COMBAT_STATE,&script::integer(0)).map_err(other)?);
                                            events.push(crate::ui::death_notice("You died from a fall.").map_err(other)?);
                                            events.push(crate::ui::lock_player(true).map_err(other)?);
                                        }
                                        deliveries.extend(publish_health_story(peer,&mut scene,character,store.characters[&character].instance,character,-((old.health-state.health) as i32),None));
                                        peer.queue_ordered_batch(events)?;
                                    }
                                    return Ok(replies);
                                }
                                world::ClientEvent::LookAt { target } => {
                                    let character = match peer.session.phase {
                                        Phase::InWorld { character } => character,
                                        _ => {
                                            return Err(invalid(
                                                "target look outside ready world session",
                                            ));
                                        }
                                    };
                                    deliveries
                                        .extend(scene.look_at(character, target).map_err(other)?);
                                    return Ok(replies);
                                }
                                world::ClientEvent::Look { yaw, pitch } => {
                                    if peer.motion.is_none() {
                                        return Err(invalid("look outside world session"));
                                    }
                                    let character = match peer.session.phase {
                                        Phase::Entering { character }
                                        | Phase::InWorld { character } => character,
                                        _ => return Err(invalid("look outside world session")),
                                    };
                                    deliveries
                                        .extend(scene.look(character, yaw, pitch).map_err(other)?);
                                    return Ok(replies);
                                }
                                world::ClientEvent::CreateCharacter { account, request } => {
                                    if account != peer.session.account.as_bytes()
                                        || peer.session.phase != Phase::CharacterSelection
                                    {
                                        return Err(invalid(
                                            "character creation outside owned selection session",
                                        ));
                                    }
                                    if let Some(profile) =
                                        bootstrap.as_ref().filter(|p| p.supports(&request))
                                    {
                                        if store
                                            .characters
                                            .values()
                                            .any(|c| c.name.eq_ignore_ascii_case(&request.name))
                                        {
                                            world::reject_character_creation(
                                                world::CreationRejection::NameInUse,
                                            )
                                        } else if store
                                            .characters
                                            .values()
                                            .filter(|c| {
                                                c.account == peer.session.account && !c.deleted
                                            })
                                            .count()
                                            >= 5
                                        {
                                            world::reject_character_creation(
                                                world::CreationRejection::NoMoreSlots,
                                            )
                                        } else {
                                            match store
                                                .create_native(&peer.session.account, &request)
                                            {
                                                Ok(character) => {
                                                    eprintln!(
                                                        "created character id={} with persisted native choices; racial appearance profile",
                                                        character.id
                                                    );
                                                    world::confirm_character_creation(
                                                        &profile.selection(character.id, &request),
                                                    )
                                                    .map_err(other)?
                                                }
                                                Err(error) => {
                                                    eprintln!(
                                                        "character persistence rejected: {error}"
                                                    );
                                                    world::reject_character_creation(
                                                        world::CreationRejection::Corrupt,
                                                    )
                                                }
                                            }
                                        }
                                    } else {
                                        if bootstrap.is_none() {
                                            eprintln!(
                                                "character creation refused: server has no game data. Start with --game-data. Requested entity={:#x} race={} sex={:#x} start={:#x}",
                                                request.entity_did,
                                                request.race,
                                                request.sex,
                                                request.start_area
                                            );
                                        } else {
                                            eprintln!(
                                                "unsupported creation profile: entity={:#x} race={} sex={:#x} start={:#x}",
                                                request.entity_did,
                                                request.race,
                                                request.sex,
                                                request.start_area
                                            );
                                        }
                                        world::reject_character_creation(
                                            world::CreationRejection::Undefined,
                                        )
                                    }
                                }
                                world::ClientEvent::EnterWorld {
                                    character_id,
                                    account,
                                } => {
                                    let owned = account == peer.session.account.as_bytes()
                                        && store.characters.get(&character_id).is_some_and(|c| {
                                            c.account == peer.session.account && !c.deleted
                                        });
                                    let error = if owned {
                                        if peer.session.phase != Phase::CharacterSelection {
                                            return Err(invalid("world entry outside selection"));
                                        }
                                        if active_characters.contains_key(&character_id) {
                                            return Err(invalid("character already active"));
                                        }
                                        if let Some(profile) = &mut bootstrap {
                                            if !profile.supports_client(&peer.client_version) {
                                                eprintln!(
                                                    "world entry refused: client {} cannot load this DAT bootstrap's GameplayOptionsProfile; use a matching client/data build",
                                                    peer.client_version
                                                );
                                                replies.extend(peer.send_event(
                                                &world::character_error(
                                                    world::CharacterError::CouldNotPlaceCharacter,
                                                ),
                                                now,
                                            )?);
                                                return Ok(replies);
                                            }
                                            if let Some(request) = store
                                                .characters
                                                .get(&character_id)
                                                .and_then(|c| c.creation.as_ref())
                                                .filter(|r| profile.supports(r))
                                                .cloned()
                                            {
                                                peer.drudge_intro = None;
                                                if let Some(intro) = drudge.as_ref().filter(|_| request.race == crate::appearance::DRUDGE
                                                    && store.characters[&character_id].instance == 0 && store.placement(character_id).is_none()) {
                                                    let geometry = profile.geometry.as_mut().ok_or_else(||invalid("Drudge arrival needs terrain"))?;
                                                    let floor = crate::drudge::landing(geometry, &intro.starts, character_id)?;
                                                    store.start_drudge(&peer.session.account, character_id, floor)?;
                                                }
                                                let saved_placement = store
                                                    .placement(character_id)
                                                    .unwrap_or_else(|| {
                                                        if request.race == crate::appearance::EMPYREAN && !empyrean_ready {
                                                            // Keep the old start for packs without a working Quick Exit.
                                                            let mut start = crate::movement::Placement::HUMAN_START;
                                                            start.coordinates[2] = -45.01953;
                                                            start
                                                        } else {
                                                            profile.start(&request)
                                                        }
                                                    });
                                                let placement=if store.characters[&character_id].progression.alive() &&
                                                    scene.content_placement(0x8140000000030048).is_some() {
                                                    crate::shelter::recover_vault_arrival(saved_placement)
                                                } else {saved_placement};
                                                if placement!=saved_placement {
                                                    store.relocate(&peer.session.account,character_id,placement)?;
                                                    eprintln!("Recovered character {character_id} from obstructed Vault arrival");
                                                }
                                                if !profile.contains_cell(placement.cell) {
                                                    return Err(invalid(
                                                        "saved placement references unavailable cell",
                                                    ));
                                                }
                                                if starter_equipment {
                                                    match store.grant_starter_gear(&peer.session.account, character_id) {
                                                        Ok(true) => eprintln!("Racial starter gear saved for character {character_id}"),
                                                        Ok(false) => {},
                                                        Err(error) => eprintln!("Starter gear deferred for character {character_id}: {error}"),
                                                    }
                                                }
                                                if config.lifestones {
                                                    let saved = &store.characters[&character_id];
                                                    if saved.binding.is_some()
                                                        && saved.progression.alive()
                                                        && saved
                                                            .skills
                                                            .get(crate::skills::LIFESTONE_RECALL)
                                                            .is_none()
                                                        && saved.skills.entries().count() < 128
                                                    {
                                                        store.ensure_lifestone_recall(
                                                            &peer.session.account,
                                                            character_id,
                                                        )?;
                                                    }
                                                }
                                                if store.ensure_starter_skills(
                                                    &peer.session.account,
                                                    character_id,
                                                )?
                                                {
                                                    eprintln!(
                                                        "Starter skills saved for character {character_id}"
                                                    );
                                                }
                                                let instance = store.begin_instance(
                                                    &peer.session.account,
                                                    character_id,
                                                )?;
                                                let mut events = profile
                                                    .events_at_state(
                                                        character_id,
                                                        &request,
                                                        placement,
                                                        instance,
                                                        &store.characters[&character_id]
                                                            .progression,
                                                    )
                                                    .map_err(other)?;
                                                let visual=crate::starter_gear::appearance(&store.characters[&character_id]).map_err(other)?;
                                                let old_visual=crate::appearance::visual_len(&events[1][12..]).ok_or_else(||invalid("Invalid player appearance"))?;
                                                events[1].splice(12..12+old_visual,visual);
                                                let owner = peer.session.account.clone();
                                                peer.session
                                                    .request_enter(character_id, &owner, true)
                                                    .map_err(other)?;
                                                peer.ordered_stamp = 0;
                                                peer.clear_scene_outbox();
                                                peer.target = None;
                                                peer.combat = false;
                                                peer.pending_skill = None;
                                                peer.motion =
                                                    Some(Motion::new(placement, instance));
                                                if let Some(skills) = abilities.as_mut() {
                                                    skills.clear_combos(character_id);
                                                }
                                                active_characters.insert(character_id, addr);
                                                scene
                                                    .enter_hidden(
                                                        crate::scene::Body::new(
                                                            character_id,
                                                            placement,
                                                            events[1].clone(),
                                                        )
                                                        .map_err(other)?
                                                        .with_progression(
                                                            &store.characters[&character_id]
                                                                .progression,
                                                        )
                                                        .with_hands(store.characters[&character_id].inventory.items()
                                                            .filter(|item| matches!(item.location, crate::inventory::Location::Equipped(_)))
                                                            .filter(|item| inventory_metadata.get(&item.definition).and_then(|entry| *entry).and_then(|entry| entry.equipment).is_some_and(|hand| hand.hand_slot(item).is_some()))
                                                            .map(|item| inventory_spawn(item, character_id, instance, instance, &inventory_metadata))
                                                            .collect::<io::Result<Vec<_>>>()?)
                                                        .map_err(other)?,
                                                    )
                                                    .map_err(other)?;
                                                for (index, event) in events.iter().enumerate() {
                                                    replies.extend(peer.send_world_event(
                                                        event,
                                                        index == 2,
                                                        now,
                                                    )?);
                                                }
                                                // Inventory and saved UI can create visible attachments
                                                // too; load them while the arriving player is protected.
                                                if let Some(packet) = initial_ui.as_deref() {
                                                    let saved = match peer.session.phase {
                                                        Phase::Entering { character } => {
                                                            store.characters.get(&character).filter(|c| {
                                                                c.ui.is_some()
                                                                    || c.hotbar.is_initialized()
                                                                    || c.inventory.items().next().is_some()
                                                                    || c.progression != crate::progression::Progression::default()
                                                                    || !c.skills.is_empty()
                                                                    || c.quests != crate::quests::Book::default()
                                                                    || c.gameplay_options.is_some()
                                                            })
                                                        }
                                                        _ => None,
                                                    };
                                                    if let Some(saved) = saved {
                                                        let starter_bar = saved
                                                            .creation
                                                            .as_ref()
                                                            .map_or_else(
                                                                crate::preferences::Hotbar::default,
                                                                |request| {
                                                                    crate::preferences::Hotbar::starter(
                                                                        request.race,
                                                                        request.sex,
                                                                    )
                                                                },
                                                            );
                                                        let hotbar = if !saved.hotbar.is_initialized()
                                                        {
                                                            &starter_bar
                                                        } else {
                                                            &saved.hotbar
                                                        };
                                                        let (strip, registry) = crate::effects::Strip::restore(
                                                            saved, effects_epoch_ms + now_ms, world_clock.at(now),
                                                        );
                                                        let restored = crate::ui::player_with_effects(
                                                            saved.ui.as_ref(),
                                                            Some(hotbar),
                                                            Some(&saved.inventory),
                                                            Some(&saved.progression),
                                                            Some(&saved.skills),
                                                            Some(&saved.quests),
                                                            saved.gameplay_options.as_ref(),
                                                            registry,
                                                        )
                                                        .map_err(other)?;
                                                        let instance=peer.motion.as_ref().ok_or_else(||invalid("inventory bootstrap without avatar lifetime"))?.instance;
                                                        let mut events = saved
                                                            .inventory
                                                            .items()
                                                            .map(|item| {
                                                                inventory_spawn(
                                                                    item,
                                                                    saved.id,
                                                                    instance,
                                                                    instance,
                                                                    &inventory_metadata,
                                                                )
                                                            })
                                                            .collect::<io::Result<Vec<_>>>()?;
                                                        events.push(restored);
                                                        events.extend(crate::ui::shared_skill_reset(saved.skills.shared_reset()));
                                                        peer.queue_event_batch(events)?;
                                                        peer.effects = strip;
                                                    } else {
                                                        peer.queue_scene(Arc::from(packet))?;
                                                    }
                                                }
                                                if config.initialize_ui {
                                                    peer.queue_event_batch(crate::crafting::initialization_with_quests(
                                                        config.initialize_ui,
                                                        &store.characters[&character_id].professions,
                                                        &store.characters[&character_id].quests,
                                                        store.characters[&character_id].creation.as_ref().map_or(1, |r| r.race),
                                                    ).map_err(other)?)?;
                                                }
                                                if empyrean_ready && placement.cell >> 16 == 0x03d8 {
                                                    let saved=&store.characters[&character_id];
                                                    let mut directions=Vec::new();
                                                    if tower_enabled {
                                                        directions.push(script::chat(saved.quests.sundering.guidance(Some(&saved.inventory)),1).map_err(other)?);
                                                    }
                                                    if !tower_enabled || saved.quests.sundering==crate::sundering::Step::Start {
                                                        directions.push(script::chat("To skip training, take the west passage, read the Exit Warning Stone, use the Warning Skull, then enter the Quick Exit to Arwic.",1).map_err(other)?);
                                                    }
                                                    peer.queue_event_batch(directions)?;
                                                }
                                                // The destination must be available to render
                                                // before the client acknowledges it. Receiving
                                                // these objects does not make the player attackable.
                                                deliveries.extend(scene.preload(character_id).map_err(other)?);
                                                eprintln!(
                                                    "world bootstrap sent for character {character_id}"
                                                );
                                                return Ok(replies);
                                            }
                                        }
                                        world::CharacterError::CouldNotPlaceCharacter
                                    } else {
                                        world::CharacterError::CharacterNotOwned
                                    };
                                    world::character_error(error)
                                }
                                world::ClientEvent::LogOffCharacter { character_id } => {
                                    if !matches!(peer.session.phase, Phase::Entering { character } | Phase::InWorld { character } if character == character_id)
                                    {
                                        return Err(invalid(
                                            "logout does not own the active character",
                                        ));
                                    }
                                    let list = world::character_set_for(
                                        &peer.client_version,
                                        selection_list(
                                            &store,
                                            &peer.session.account,
                                            bootstrap.as_ref(),
                                            config.visual_did,
                                        )?,
                                    );
                                    store.flush_positions()?;
                                    peer.begin_logout(character_id, list)?;
                                    active_characters.remove(&character_id);
                                    if let Some(runtime) = &mut encounters {
                                        runtime.stop(character_id);
                                    }
                                    deliveries.extend(scene.remove(character_id));
                                    return Ok(replies);
                                }
                                world::ClientEvent::SceneRenderingComplete => {
                                    let first =
                                        matches!(peer.session.phase, Phase::Entering { .. });
                                    peer.session.scene_complete().map_err(other)?;
                                    if let Phase::InWorld { character } = peer.session.phase {
                                        deliveries
                                            .extend(scene.activate(character).map_err(other)?);
                                        deliveries.extend(portal::scene_ready(peer, character, &mut scene)?);
                                        if first {
                                            // Start only after the client has a world and can acknowledge
                                            // playback. Drudges have no tutorial portal or physical shard.
                                            if let Some(intro) = drudge.as_ref().filter(|_| store.characters[&character].drudge_intro_pending) {
                                                peer.queue_ordered_batch(vec![
                                                    crate::drudge::welcome().map_err(other)?,
                                                    portal::award_scene(crate::drudge::SCENE)?,
                                                    script::private_call(0x82130021, &intro.story).map_err(other)?,
                                                ])?;
                                                peer.drudge_intro = Some((now_ms.saturating_add(110_000), intro.story.clone()));
                                            }
                                            // Pyreal Player.StartFX(Enter_World) lasts until the first accepted movement.
                                            let events=player_fx(peer,&mut scene,character,store.characters[&character].instance,0x41000010);
                                            peer.entering_world_fx=!events.is_empty();
                                            deliveries.extend(events);
                                            peer.queue_ordered_batch(vec![crate::room_chat::assignments().map_err(other)?])?;
                                            for update in allegiances.updates(character,&store.characters,&active_characters.keys().copied().collect())?{peer.queue_ordered_batch(vec![update.data])?;}
                                        }
                                        if first && config.map_travel {
                                            peer.queue_ordered_batch(vec![script::chat(crate::map_travel::CAPABILITY, 1).map_err(other)?])?;
                                        }
                                        eprintln!(
                                            "Scene ready for character {character}: cell={:08x}, visible content={}",
                                            scene
                                                .player_placement(character)
                                                .map_or(0, |point| point.cell),
                                            scene.visible_content_count(character).unwrap_or(0)
                                        );
                                        if first
                                            && !store.characters[&character].progression.alive()
                                        {
                                            for wire in [
                                                crate::ui::death_notice("You have fallen.")
                                                    .map_err(other)?,
                                                crate::ui::lock_player(true).map_err(other)?,
                                            ] {
                                                deliveries.push(crate::scene::Delivery {
                                                    recipient: character,
                                                    data: wire.into(),
                                                });
                                            }
                                        }
                                    }
                                    eprintln!("client reported SceneRenderingComplete");
                                    return Ok(replies);
                                }
                            };
                            replies.extend(peer.send_event(&response, now)?);
                            Ok(replies)
                        })();
                        match application {
                            Ok(events) => replies.extend(events),
                            Err(error) => {
                                counters.rejected += 1;
                                let reason: String = error.to_string().chars().take(512).collect();
                                if diagnosed_application_errors.len() < 32
                                    && diagnosed_application_errors.insert(reason)
                                {
                                    eprintln!("application event rejected: {error}");
                                }
                            }
                        }
                    }
                    Ok(replies)
                })();
                for packet in recovery_packets {
                    primary.send_to(&packet, addr)?;
                }
                match result {
                    Ok(replies) => {
                        for reply in replies {
                            primary.send_to(&reply, addr)?;
                        }
                    }
                    Err(error) => {
                        counters.rejected += 1;
                        let reason: String = error.to_string().chars().take(512).collect();
                        if diagnosed_packet_errors.len() < 32
                            && diagnosed_packet_errors.insert(reason)
                        {
                            eprintln!(
                                "packet rejected: flags={:#x} sequence={} bytes={} reason={error} state={}",
                                h.flags,
                                h.sequence,
                                len,
                                peers
                                    .get(&addr)
                                    .map(|peer| peer.transport.diagnostic())
                                    .unwrap_or_else(|| "no peer".into())
                            );
                        }
                    }
                }
                for (character, request) in group_requests {
                    let online = group_online(&active_characters, &store, &scene);
                    let result = (|| -> io::Result<()> {
                        let plan = groups
                            .prepare(character, &request, now_ms, &online)
                            .map_err(io::Error::other)?;
                        let packets = group_admit(plan.deliveries(), &active_characters, &peers)?;
                        groups.commit(plan).map_err(io::Error::other)?;
                        group_publish(packets, &mut peers)
                    })();
                    if let Err(error) = result {
                        if let Some(peer) = active_characters
                            .get(&character)
                            .and_then(|addr| peers.get_mut(addr))
                        {
                            if peer
                                .queue_ordered_batch(vec![
                                    script::chat(&error.to_string(), 1).map_err(other)?
                                ])
                                .is_err()
                            {
                                failed_peers.insert(addr);
                            }
                        }
                    }
                }
                if allegiance_character_deleted {
                    // Character deletion is already durable. Persist the matching
                    // social cleanup before accepting further channel traffic.
                    allegiances.retain_characters(|id|store.characters.get(&id).is_some_and(|c|!c.deleted))?;
                    let online:BTreeSet<u64>=active_characters.keys().copied().filter(|id|scene.can_observe(*id,*id)).collect();
                    for id in &online {
                        for update in allegiances.updates(*id,&store.characters,&online)? {
                            if let Some(address)=active_characters.get(id) {
                                if let Some(peer)=peers.get_mut(address) {
                                    if peer.queue_ordered_batch(vec![update.data]).is_err(){failed_peers.insert(*address);}
                                }
                            }
                        }
                    }
                }
                for (character,action) in allegiance_requests {
                    let online=active_characters.keys().copied().filter(|id|scene.can_observe(*id,*id)).collect();
                    match allegiances.act(character,action,now_ms,&online,&store.characters){
                        Ok(updates)=>{
                            for update in updates {if let Some(peer)=active_characters.get(&update.recipient).and_then(|address|peers.get_mut(address)){
                                if peer.queue_ordered_batch(vec![update.data]).is_err(){if let Some(address)=active_characters.get(&update.recipient){failed_peers.insert(*address);}}
                            }}
                        }
                        Err(error)=>if let Some(peer)=active_characters.get(&character).and_then(|address|peers.get_mut(address)){
                            if peer.queue_ordered_batch(vec![script::chat(&error.to_string(),1).map_err(other)?]).is_err(){failed_peers.insert(addr);}
                        }
                    }
                }
                let credits=peers.get_mut(&addr).map(|p|std::mem::take(&mut p.warder_credit)).unwrap_or_default();
                for (player,credit) in credits {
                    share_warder(player,credit,None,&groups,&active_characters,&mut peers,&mut store,&mut scene,&inventory_metadata,&mut deliveries);
                }
                deliver_scene(
                    deliveries,
                    &active_characters,
                    &mut peers,
                    encounters.as_ref(), now_ms,
                    &mut failed_peers,
                )?;
            }
        }
        let mut item_updates=scene.expire_mill(now)?;
        for (addr,peer) in &mut peers {
            if peer.combat || peer.pending_skill.is_some() {
                if let Some((until, _)) = &mut peer.drudge_intro { *until = 0; }
            }
            match portal::tick(peer, &mut store, &mut scene, &inventory_metadata, &mut encounters, &mut bootstrap, now_ms) {
                Ok(updates) => item_updates.extend(updates),
                Err(_) => { failed_peers.insert(*addr); },
            }
            match recall::tick(peer, &mut store, &mut scene, &mut encounters, &mut bootstrap, now_ms, world_clock.at(now)) {
                Ok(updates) => item_updates.extend(updates),
                Err(_) => { failed_peers.insert(*addr); },
            }
            match item_motion::tick(peer,&mut store,&mut scene,&mut corpse_loot,&inventory_metadata,now_ms) {
                Ok(updates)=>item_updates.extend(updates),Err(_)=>{failed_peers.insert(*addr);},
            }
        }
        deliver_scene(item_updates,&active_characters,&mut peers,encounters.as_ref(), now_ms,&mut failed_peers)?;
        if let Some(admin) = &admin {
            admin.players.store(active_characters.len(), std::sync::atomic::Ordering::Relaxed);
            // Live edits arrive prepared; applying one costs microseconds per object.
            while let Ok(job) = admin.jobs.try_recv() {
                let started = Instant::now();
                let reply = match crate::live_edit::apply(&job.change, &mut scene, encounters.as_mut(), &mut corpse_loot, now_ms) {
                    Ok((deliveries, mut summary)) => {
                        summary.apply_us = started.elapsed().as_micros() as u64;
                        deliver_scene(deliveries, &active_characters, &mut peers, encounters.as_ref(), now_ms, &mut failed_peers)?;
                        println!("Live edit: +{} -{} ~{} objects, {} rule targets, applied in {} ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Âµs.",
                            summary.added, summary.removed, summary.replaced, summary.rules, summary.apply_us);
                        Ok(summary)
                    }
                    Err(error) => Err(error.to_string()),
                };
                let _ = job.reply.send(reply);
            }
        }
        if now_ms>=next_resource_cleanup{
            next_resource_cleanup=now_ms+10_000;let time=crate::recovered_quests::now();
            for id in store.expire_ground_items(time)? {
                let updates = scene.remove_drop(id)?;
                deliver_scene(updates,&active_characters,&mut peers,encounters.as_ref(),now_ms,&mut failed_peers)?;
            }
            let live:std::collections::BTreeSet<_>=store.characters.values().filter(|c|!c.deleted).flat_map(|c|c.professions.1.jobs.iter()).filter(|(_,j)|j.point.is_some()&&j.expires>time&&j.remaining>0).map(|(id,_)|crate::harvesting::node_id(*id)).collect();
            let expired:Vec<_>=scene.content_objects().filter(|o|o.id>>48==0x8190&&!live.contains(&o.id)).map(|o|o.id).collect();
            for id in expired{let updates=scene.remove_content_live(id)?;deliver_scene(updates,&active_characters,&mut peers,encounters.as_ref(), now_ms,&mut failed_peers)?;}
        }
        let chest_updates=scene.expire_chest_views(now_ms,|id|store.characters.get(&id).is_some_and(|c|!c.deleted && c.progression.alive()))?;
        deliver_scene(chest_updates,&active_characters,&mut peers,encounters.as_ref(), now_ms,&mut failed_peers)?;
        if let Some(runtime) = &mut encounters {
            let ward_updates = wards.tick(
                &mut scene, &store, runtime, bootstrap.as_mut().and_then(|b| b.geometry.as_mut()),
                |owner| active_characters.get(&owner).and_then(|addr| peers.get(addr))
                    .is_some_and(|peer| peer.portal.is_none() && peer.recall.is_none() && peer.logout_pending.is_none()),
                now_ms,
                (world_clock.at(now) * 1000.) as u64,
            )?;
            deliver_scene(ward_updates, &active_characters, &mut peers, Some(runtime), now_ms, &mut failed_peers)?;
            let events = runtime.tick_with_fellowships(
                now_ms,
                &scene,
                &mut store,
                // A first-time Drudge can be surrounded by outdoor enemies.
                // Stop filtering on receipt, movement, combat or timeout.
                active_characters.iter().filter_map(|(&id, addr)| {
                    let watching = peers.get(addr).and_then(|p| p.drudge_intro.as_ref())
                        .is_some_and(|(until, _)| now_ms < *until);
                    (!watching).then_some(id)
                }),
                bootstrap.as_mut().and_then(|b|b.geometry.as_mut()),
                Some(&groups),
            )?;
            let mut updates = Vec::new();
            for event in events {
                if let crate::encounters::Event::Hit { victim, .. } = &event {
                    if store.characters.get(victim).is_some_and(|c| !c.progression.alive()) {
                        if let Some(skills) = abilities.as_mut() { skills.clear_combos(*victim); }
                    }
                }
                match event {
                    crate::encounters::Event::IdolVisual(actor, action) => {
                        match scene.idol_presentation(actor, action) {
                            Ok(deliveries) => updates.extend(deliveries),
                            Err(error) => {
                                let reason = format!("Creature presentation {actor:#x}: {error}");
                                if diagnosed_application_errors.len() < 32
                                    && diagnosed_application_errors.insert(reason.clone())
                                {
                                    eprintln!("{reason}");
                                }
                            }
                        }
                    }
                    crate::encounters::Event::Hit {
                        victim,
                        attacker,
                        health_change,
                        skill,
                    } => {
                        if store.characters.contains_key(&victim) {
                            if let Some(peer) = active_characters
                                .get(&victim)
                                .and_then(|addr| peers.get_mut(addr))
                            {
                                updates.extend(publish_health_story(
                                    peer,
                                    &mut scene,
                                    victim,
                                    store.characters[&victim].instance,
                                    attacker,
                                    health_change,
                                    skill,
                                ));
                            }
                        } else {
                            match scene.content_damage_story(victim, attacker, health_change, skill) {
                                Ok(deliveries) => updates.extend(deliveries),
                                Err(error) => {
                                    let reason = format!("Damage story {victim:#x}: {error}");
                                    if diagnosed_application_errors.len() < 32
                                        && diagnosed_application_errors.insert(reason.clone())
                                    {
                                        eprintln!("{reason}");
                                    }
                                }
                            }
                        }
                    }
                    crate::encounters::Event::Move {actor,placement,motion} => {
                        // Use the same sample instant as the movement budget.
                        // Timestamping after variable collision/serialization work
                        // compresses or stretches otherwise steady native steps.
                        updates.extend(scene.creature_sample(actor,placement,(world_clock.at(now)*1000.0) as u64,motion)?);
                    }
                    crate::encounters::Event::Projectile { player, target, profile, flight_ms, speed } => {
                        // A saturated cosmetic pool must never terminate the world server.
                        match projectiles.fire(&scene, player, target, profile, flight_ms, speed, now_ms) {
                            Ok(deliveries) => updates.extend(deliveries),
                            Err(error) => {
                                let reason=format!("Projectile presentation: {error}");
                                if diagnosed_application_errors.len()<32 && diagnosed_application_errors.insert(reason.clone()) {
                                    eprintln!("{reason}");
                                }
                            }
                        }
                    }
                    crate::encounters::Event::SkillSwing{player,behavior,skill} => {
                        if let Some(peer)=active_characters.get(&player).and_then(|addr|peers.get_mut(addr)) {
                            if behavior!=0 {
                                if let Some((request,_))=peer.pending_skill.take() {
                                    updates.extend(skill_visual(peer,&mut scene,player,store.characters[&player].instance,behavior,skill,request));
                                }
                            } else {
                                updates.extend(training_combat_visual(peer,player,&store,&mut scene,true,true,true)?);
                                peer.pending_skill=None;
                            }
                        }
                    }
                    crate::encounters::Event::Fx{target,fx} | crate::encounters::Event::StopFx{target,fx} => {
                        let stop=matches!(event,crate::encounters::Event::StopFx{..});
                        if let Some(peer)=active_characters.get(&target).and_then(|addr|peers.get_mut(addr)) {
                            updates.extend(player_fx_action(peer,&mut scene,target,store.characters[&target].instance,fx,stop));
                        } else if let Ok(deliveries)=scene.content_effect_action(target,fx,stop) {updates.extend(deliveries);}
                    }
                    crate::encounters::Event::Swing(player) | crate::encounters::Event::ClawSwing {player, ..} => {
                        if let Some(addr) = active_characters.get(&player) {
                            if let Some(peer) = peers.get_mut(addr) {
                                let auto = match event {
                                    crate::encounters::Event::ClawSwing {skill,behavior,rate,..} => Some((skill,behavior,rate)),
                                    _ => None,
                                };
                                let casting = auto.is_none() && peer.pending_skill.is_some();
                                match combat_presentation(
                                    peer, player, &store, &mut scene, true, true, casting, auto,
                                ) {
                                    Ok(deliveries) => updates.extend(deliveries),
                                    Err(error) => {
                                        eprintln!(
                                            "Combat presentation failed for character {player}: {error}"
                                        );
                                        failed_peers.insert(*addr);
                                    }
                                }
                                peer.pending_skill=None;
                            }
                        }
                    }
                    crate::encounters::Event::Loot {actor,player,entity,level,home,ai}=>{
                        use crate::warder_missions as m;
                        if matches!(entity,m::GUARD|m::MYSTIC|m::KEEPER|crate::warder_notebook::BANDIT) {
                            share_warder(player,m::Credit::Kill(entity),Some(actor),&groups,&active_characters,&mut peers,&mut store,&mut scene,&inventory_metadata,&mut updates);
                        }
                        // 1485308826: phase 20 at 52217, grant 52220 and
                        // Create 52226 owned by the player before any open.
                        // Keep the existing quest-bound corpse path for a full bag.
                        if entity==islands::SCOUT && !ai.loot_proof && crate::data_profile::unconverted_7230() {
                            let saved=&store.characters[&player];
                            if saved.inventory.free_slot().is_some() && islands::orders_drop(
                                &saved.quests.osteth.lessons,entity,&saved.inventory,crate::recovered_quests::now()).is_some() {
                                if let Some(peer)=active_characters.get(&player).and_then(|addr|peers.get_mut(addr)) {
                                    let action=crate::osteth::Action::Lesson(crate::lessons::Action::IslandTake(islands::NOTE));
                                    match osteth_service(peer,player,action,None,Vec::new().into(),&mut store,&mut scene,&inventory_metadata) {
                                        Ok(sent)=>updates.extend(sent),
                                        Err(e)=>eprintln!("Burun Orders delivery for {player}: {e}"),
                                    }
                                }
                            }
                        }
                        let saved=&store.characters[&player];
                        let hammer=entity==crate::arwic_mines::OUTCAST && !ai.loot_proof
                            && home.cell>>16==0x7cb9 && home.cell&65535>=256
                            && saved.quests.arwic.can_loot(&saved.inventory);
                        let shreth_run = if entity == crate::omishan_collection::HUNTER && !ai.loot_proof {
                            crate::omishan_collection::drop_run(&saved.quests.recovered,&saved.inventory,crate::recovered_quests::now())
                        } else {None};
                        let slavetaker_run = if entity == crate::slavetaker::BURUN && !ai.loot_proof {
                            crate::slavetaker::drop_run(&saved.quests.recovered,&saved.inventory,crate::recovered_quests::now())
                        } else {None};
                        let shelter_item=crate::shelter::drop(&saved.quests,&saved.inventory,entity)
                            .or_else(|| if !ai.loot_proof && home.cell>>16==0x03d8 {
                                crate::sundering::drop(&saved.quests,&saved.inventory,entity)
                            } else {None})
                            .and_then(|definition|crate::shelter::item(definition,1,0));
                        let key_run=if entity==crate::warder_missions::GUARD && home.cell>>16==0x9a98 && !ai.loot_proof {
                            saved.quests.missions.key_run(crate::recovered_quests::now())
                        }else{None};
                        let now=crate::recovered_quests::now();
                        let ingredient=saved.quests.osteth.brew.drop(entity,now);
                        let trophy=if ai.loot_proof || ingredient.is_some() {None}
                            else if entity==crate::lessons::VELD {
                                saved.quests.osteth.lessons.carenzi(&saved.inventory,now)
                            } else if crate::data_profile::unconverted_7230() {
                                islands::orders_drop(&saved.quests.osteth.lessons,entity,&saved.inventory,now)
                                    .or_else(||islands::grub_drop(&saved.quests.osteth.lessons,entity,&saved.inventory,now))
                                    .or_else(||islands::mucor_drop(&saved.quests.osteth.lessons,entity,&saved.inventory,now)
                                        .filter(|_|corpse_loot.mucor_claw_roll(actor)))
                                    .or_else(||saved.quests.osteth.lessons.reedshark(entity,&saved.inventory,now))
                            } else {None};
                        let lesson_run=trophy.as_ref().map(|(_,start)|*start);
                        let brew_run=ingredient.as_ref().map(|_|saved.quests.osteth.brew.started);
                        let quest_item=if let Some((item,_))=trophy {Some(item)} else if let Some(item)=ingredient { Some(item) }
                            else if key_run.is_some(){Some(crate::warder_missions::item(crate::warder_missions::KEY,1,0))}
                            else if shelter_item.is_some() {shelter_item}
                            else if let Some(item) = saved.quests.lost_wish.drop(entity, &saved.inventory) { Some(item) }
                            else if slavetaker_run.is_some() {Some(crate::slavetaker::head())}
                            else if shreth_run.is_some() {Some(crate::omishan_collection::rawhide())}
                            else if hammer {Some(crate::arwic_mines::item(crate::arwic_mines::HAMMER,1,0,1)?)}
                            else if entity==crate::warder_notebook::BANDIT&&!ai.loot_proof&&saved.quests.notebook.can_loot(&saved.inventory,crate::recovered_quests::now()) {Some(crate::warder_notebook::item(crate::warder_notebook::NOTEBOOK,1,0)?)}
                            else if entity==crate::esper_camp::CADRE&&!ai.loot_proof&&saved.quests.esper.can_loot(&saved.inventory,crate::recovered_quests::now()) {Some(crate::esper_camp::item(crate::esper_camp::BONE,1,0,1)?)}else{None};
                        let cadre=quest_item.as_ref().is_some_and(|i|i.definition==crate::esper_camp::BONE);
                        let notebook=quest_item.as_ref().is_some_and(|i|i.definition==crate::warder_notebook::NOTEBOOK);
                        let count=corpse_loot.add_with_quest_at_level(actor,player,now_ms,entity,level,ai,quest_item,Some(home));
                        let eligible=groups.members(player).into_iter().filter(|id|active_characters.contains_key(id) && scene.can_observe(*id,actor)).collect();
                        corpse_loot.share(actor,groups.loot_recipients(player,actor,&eligible));
                        if let Some(started) = lesson_run.or(brew_run).or(shreth_run).or(slavetaker_run).or(key_run) {corpse_loot.bind_quest_run(actor,started);}
                        if cadre {corpse_loot.bind_quest_run(actor,saved.quests.esper.started);}
                        if notebook {corpse_loot.bind_quest_run(actor,saved.quests.notebook.started);}
                        if count>0 {updates.push(crate::scene::Delivery{recipient:player,data:script::chat("Loot remains on the defeated creature. Double-click its body to open it.",1).map_err(other)?.into()});}
                    }
                    crate::encounters::Event::Quest { player, previous, book } => {
                        for (&id, state) in &book.recovered.0 {
                            if state.completed == 0 || previous.recovered.0.get(&id).is_some_and(|s| s.completed != 0) { continue; }
                            if let Some(table) = crate::recovered_quests::receipt_table(id) {
                                updates.push(crate::scene::Delivery {recipient:player,
                                    data:script::quest_xp(table, state.rewarded_xp).into()});
                            }
                        }
                        if book.osteth.incursion.completed != 0 && previous.osteth.incursion.completed == 0 {
                            updates.push(crate::scene::Delivery {recipient:player,
                                data:script::quest_xp(0x25001556, crate::osteth::INCURSION_XP).into()});
                        }
                        if previous.lost_wish.started == 0 && book.lost_wish.started != 0 {
                            updates.push(crate::scene::Delivery {recipient:player,
                                data:crate::crafting::learned_recipe(crate::lost_wish::ANTIDOTE).map_err(other)?.into()});
                        }
                        for event in book.updates_since(&previous).map_err(other)? {
                            updates.push(crate::scene::Delivery {recipient:player,data:event.into()});
                        }
                        if book.ready() {
                            updates.push(crate::scene::Delivery {recipient:player,data:script::chat(&book.guidance(),1).map_err(other)?.into()});
                        }
                    }
                    crate::encounters::Event::Vigor { actor, vigor } => {
                        updates.extend(scene.content_stat(actor, 0x103, vigor)?);
                    }
                    crate::encounters::Event::Health { actor, health } => {
                        updates.extend(scene.content_stat(actor, 0x102, health)?);
                        if health==0 {updates.extend(scene.corpse_name(actor,&examination_names)?);}
                        for (&recipient, addr) in &active_characters {
                            if peers
                                .get(addr)
                                .is_some_and(|peer| peer.target == Some(actor))
                                && scene.can_observe(recipient, actor)
                            {
                                updates.push(crate::scene::Delivery {
                                    recipient,
                                    data: selection_status(recipient, actor, &scene, &store)?
                                        .into(),
                                });
                            }
                        }
                    }
                    crate::encounters::Event::Stats { actor, max_health, health, level } => {
                        updates.extend(scene.content_stat(actor, 0x107, max_health)?);
                        updates.extend(scene.content_stat(actor, 0x102, health)?);
                        updates.extend(scene.content_stat(actor, 0x12e, level.unwrap_or(0))?);
                    }
                    crate::encounters::Event::Despawn(actor) => {
                        if scene.content_placement(actor).is_some(){updates.extend(scene.despawn_content(actor)?);}
                        runtime.removed(actor,now_ms);
                    }
                    crate::encounters::Event::Respawn { actor, health, vigor } => {
                        corpse_loot.remove(actor);
                        scene.content_stat(actor, 0x102, health)?;
                        if let Some(max_vigor) = vigor {
                            scene.content_stat(actor, 0x103, max_vigor)?;
                        }
                        updates.extend(scene.respawn_content(actor)?);
                        runtime.spawned(actor)?;
                    }
                    crate::encounters::Event::Owner {
                        player,
                        previous,
                        state,
                    } => {
                        updates.extend(scene.player_stats(player, &state));
                        let skills = &store.characters[&player].skills;
                        if config.initialize_ui
                            && skills.available_credits(&previous)
                                != skills.available_credits(&state)
                        {
                            updates.push(crate::scene::Delivery {
                                recipient: player,
                                data: crate::ui::skill_counters(skills, &state)
                                    .map_err(other)?
                                    .into(),
                            });
                        }
                        for wire in state.private_changes(&previous) {
                            updates.push(crate::scene::Delivery {
                                recipient: player,
                                data: wire.into(),
                            });
                        }
                        if previous.alive() && !state.alive() {
                            fail_mist(&mut store, player, crate::recovered_quests::now(), &mut updates)?;
                            for wire in [
                                crate::ui::death_notice("You were defeated by a creature.")
                                    .map_err(other)?,
                                crate::ui::lock_player(true).map_err(other)?,
                            ] {
                                updates.push(crate::scene::Delivery {
                                    recipient: player,
                                    data: wire.into(),
                                });
                            }
                        }
                    }
                    crate::encounters::Event::Note { player, text } => {
                        updates.push(crate::scene::Delivery {
                            recipient: player,
                            data: script::chat(&text, 1).map_err(other)?.into(),
                        })
                    }
                    crate::encounters::Event::Stop(player) => {
                        if let Some(peer) = active_characters
                            .get(&player)
                            .and_then(|addr| peers.get_mut(addr))
                        {
                            if !store.characters[&player].progression.alive(){peer.combat=false;}
                            if let Some((request_id,_)) = peer.pending_skill.take() {
                                updates.push(crate::scene::Delivery {
                                    recipient: player,
                                    data: script::skill_finished(request_id).map_err(other)?.into(),
                                });
                            }
                            match training_combat_visual(
                                peer, player, &store, &mut scene, peer.combat, false, false,
                            ) {
                                Ok(deliveries) => updates.extend(deliveries),
                                Err(_) => {
                                    if let Some(addr) = active_characters.get(&player) {
                                        failed_peers.insert(*addr);
                                    }
                                }
                            }
                        }
                        let combat=active_characters.get(&player).and_then(|addr|peers.get(addr)).is_some_and(|p|p.combat);
                        updates.push(crate::scene::Delivery {recipient:player,
                            data:script::private_call(script::COMBAT_STATE,&script::integer(u32::from(combat))).map_err(other)?.into()});
                    }
                }
            }
            deliver_scene(
                updates,
                &active_characters,
                &mut peers,
                Some(runtime), now_ms,
                &mut failed_peers,
            )?;
        }
        deliver_scene(projectiles.retire(now_ms), &active_characters, &mut peers, encounters.as_ref(), now_ms, &mut failed_peers)?;
        if now_ms >= next_progression_tick {
            next_progression_tick = now_ms + 250;
            let mut updates=Vec::new();
            let quest_time = crate::recovered_quests::now();
            for &character in active_characters.keys() {
                let owner=&store.characters[&character];
                if owner.progression.alive() && owner.quests.osteth.lessons.expired(quest_time) {
                    let before=owner.quests.clone();
                    let account=owner.account.clone();
                    store.osteth_transaction(&account,character,crate::osteth::Action::Lesson(crate::lessons::Action::Expire),quest_time)?;
                    for data in store.characters[&character].quests.updates_since(&before).map_err(other)? {
                        updates.push(crate::scene::Delivery{recipient:character,data:data.into()});
                    }
                }
                let owner=&store.characters[&character];
                if owner.quests.osteth.mist.overdue(quest_time) || !owner.progression.alive() && owner.quests.osteth.mist.underway() {
                    fail_mist(&mut store,character,quest_time,&mut updates)?;
                }
                // The last kill earns a hide even in combat. Keep the claim pending
                // through full bags, portal transitions and a restart before delivery.
                let saved = &store.characters[&character];
                if saved.quests.lost_wish.pending_hide() && saved.inventory.free_slot().is_some()
                    && saved.progression.alive() && scene.can_observe(character, character) {
                    if let Some(peer) = peers.get_mut(&active_characters[&character]).filter(|p| p.logout_pending.is_none()) {
                        match lost_wish_service(peer, character, crate::lost_wish::Action::GrantHide,
                            Vec::new(), &mut store, &mut scene, &inventory_metadata) {
                            Ok(deliveries) => updates.extend(deliveries),
                            Err(err) => {
                                eprintln!("Lost Wish hide delivery deferred for {character}: {err}");
                                failed_peers.insert(active_characters[&character]);
                            }
                        }
                    }
                }
                let saved = &store.characters[&character];
                let courage = saved.quests.exploration.boon(crate::exploration_quests::Boon::Courage, quest_time).is_some();
                let vim = islands::shiny_worn(&saved.inventory);
                let focus = saved.quests.windmill.renewed_focus(quest_time).is_some();
                let heart = saved.quests.esper.sound_heart(quest_time).is_some();
                let boon = saved.quests.osteth.boon(quest_time).is_some();
                if saved.progression.moarsman_vim != vim || saved.progression.tanacha_boon != boon || saved.progression.obelisk_courage != courage || saved.progression.renewed_focus != focus || saved.progression.sound_heart != heart {
                    let previous = saved.progression.clone();
                    let account = saved.account.clone();
                    if previous.obelisk_courage != courage {
                        store.progression_command(&account, character, crate::progression::Command::SetObeliskCourage(courage))?;
                    }
                    if previous.sound_heart != heart {
                        store.progression_command(&account, character, crate::progression::Command::SetSoundHeart(heart))?;
                    }
                    if previous.tanacha_boon != boon {
                        store.progression_command(&account, character, crate::progression::Command::SetTanachaBoon(boon))?;
                    }
                    if previous.moarsman_vim != vim {
                        store.progression_command(&account, character, crate::progression::Command::SetMoarsmanVim(vim))?;
                    }
                    if previous.renewed_focus != focus {
                        store.progression_command(&account, character, crate::progression::Command::SetRenewedFocus(focus))?;
                    }
                    let state = &store.characters[&character].progression;
                    updates.extend(scene.player_stats(character, state));
                    updates.extend(state.private_changes(&previous).into_iter().map(|wire| crate::scene::Delivery {
                        recipient: character, data: wire.into(),
                    }));
                }
                if store.debit_untraining(character)? {
                    let saved=&store.characters[&character];
                    updates.push(crate::scene::Delivery {recipient:character,
                        data:crate::ui::skills_state(&saved.skills,&saved.progression).map_err(other)?.into()});
                    for wire in saved.progression.private_updates() {
                        if wire[..4]==0x100d4u32.to_le_bytes() {
                            updates.push(crate::scene::Delivery {recipient:character,data:wire.into()});
                        }
                    }
                }
            }
            deliver_scene(updates,&active_characters,&mut peers,encounters.as_ref(), now_ms,&mut failed_peers)?;
        }
        let mut remove = std::mem::take(&mut failed_peers);
        for (addr, peer) in &mut peers {
            if let Phase::InWorld { character } = &peer.session.phase {
                let effect_time = effects_epoch_ms + now_ms;
                if peer.logout_pending.is_none() && peer.effects.due(effect_time) {
                    let mut snapshot = encounters.as_ref().map(|r| r.player_effects(*character, now_ms)).unwrap_or_default();
                    // Skill effects use process time, while persisted quest effects may predate this server run.
                    for lifetime in snapshot.values_mut() {
                        lifetime.start = lifetime.start.saturating_add(effects_epoch_ms);
                        lifetime.until = lifetime.until.saturating_add(effects_epoch_ms);
                    }
                    if let Some(saved) = store.characters.get(character) {
                        peer.effects.persistent(saved, &mut snapshot, effect_time);
                    }
                    let speed = snapshot.contains_key(&(*character, 0, crate::exploration_quests::Boon::Speed.effect(), 0));
                    let mut updates = peer.effects.update(snapshot, effect_time, world_clock.at(now)).map_err(other)?;
                    if speed != peer.obelisk_speed {
                        let instance = store.characters[character].instance;
                        let (next, stamp) = peer.emotes.next_visual(instance).map_err(other)?;
                        updates.extend(crate::combat_visual::obelisk_speed(*character, instance, stamp, speed).map_err(other)?);
                        scene.save_visual_stamp(*character, stamp).map_err(other)?;
                        peer.emotes = next;
                        peer.obelisk_speed = speed;
                    }
                    if !updates.is_empty() && peer.queue_ordered_batch(updates).is_err() {
                        remove.insert(*addr);
                        continue;
                    }
                }
            }
            if peer.native_shop.is_some() {
                let valid = match peer.session.phase {
                    Phase::InWorld { character } => {
                        store
                            .characters
                            .get(&character)
                            .is_some_and(|saved| saved.progression.alive())
                            && !peer.combat
                            && peer
                                .merchant_open_ms
                                .is_some_and(|last| now_ms.saturating_sub(last) <= 30_000)
                            && merchant_ready(character, &scene, peer.native_shop.as_ref().map(|shop| shop.merchant())).ok()
                                == peer.native_shop.as_ref().map(|shop| shop.merchant())
                    }
                    _ => false,
                };
                if !valid {
                    let merchant = peer.native_shop.take().unwrap().merchant();
                    peer.merchant_open_ms = None;
                    if peer
                        .queue_ordered_batch(
                            vec![crate::merchants::close(merchant).map_err(other)?],
                        )
                        .is_err()
                    {
                        remove.insert(*addr);
                    }
                }
            }
            if peer.session.expired(now_ms) {
                remove.insert(*addr);
                continue;
            }
            if peer.logout_pending.is_none() && peer.session.phase != Phase::Connecting && now_ms.saturating_sub(peer.last_time_sync_ms) >= 5000 &&
                peer.transport.send_available(8).map_err(other)? {
                primary.send_to(&peer.transport.send_time_sync(world_clock.seconds(), now).map_err(other)?, addr)?;
                peer.last_time_sync_ms = now_ms;
            }
            match peer.transport.retransmit_due(now) {
                Ok(packets) => {
                    for packet in packets {
                        primary.send_to(&packet, addr)?;
                    }
                }
                Err(_) => {
                    remove.insert(*addr);
                }
            }
            if !remove.contains(addr) && peer.flush_scene(&primary, addr, now).is_err() {
                remove.insert(*addr);
            }
            if !remove.contains(addr) {
                match peer.poll_logout(now) {
                    Ok(packets) => {
                        for packet in packets { primary.send_to(&packet, addr)?; }
                    }
                    Err(_) => { remove.insert(*addr); }
                }
            }
        }
        let mut departures = Vec::new();
        for addr in remove {
            if let Some(peer) = peers.remove(&addr) {
                if let Phase::Entering { character } | Phase::InWorld { character } =
                    peer.session.phase
                {
                    if active_characters.get(&character) == Some(&addr) {
                        active_characters.remove(&character);
                        if let Some(runtime) = &mut encounters {
                            runtime.stop(character);
                        }
                        departures.extend(scene.remove(character));
                    }
                }
            }
        }
        let online = group_online(&active_characters, &store, &scene);
        for player in groups
            .participant_ids()
            .into_iter()
            .filter(|id| !online.contains_key(id))
        {
            let result = (|| -> io::Result<()> {
                let plan = groups
                    .prepare_disconnect(player, now_ms, &online)
                    .map_err(io::Error::other)?;
                let packets = group_admit(plan.deliveries(), &active_characters, &peers)?;
                groups.commit(plan).map_err(io::Error::other)?;
                group_publish(packets, &mut peers)
            })();
            if let Err(error) = result {
                eprintln!("Group departure deferred: {error}");
            }
        }
        if now_ms >= next_group_refresh {
            let mut refreshed = BTreeSet::new();
            for player in groups.member_ids() {
                if refreshed.contains(&player) {
                    continue;
                }
                let members = groups.members(player);
                let snapshot = members.iter().any(|id| {
                    online.get(id).is_none_or(|member| {
                        group_cache
                            .get(id)
                            .is_none_or(|old| old.name != member.name || old.level != member.level)
                    })
                });
                if !snapshot
                    && members
                        .iter()
                        .all(|id| group_cache.get(id) == online.get(id))
                {
                    refreshed.extend(members);
                    continue;
                }
                let result = (|| -> io::Result<()> {
                    let updates = if snapshot {
                        groups.refresh(player, &online).map_err(io::Error::other)?
                    } else {
                        let mut updates = Vec::new();
                        for id in &members {
                            let member = online
                                .get(id)
                                .ok_or_else(|| invalid("Group member is unavailable."))?;
                            updates.extend(
                                groups
                                    .member_changes(*id, member, group_cache.get(id))
                                    .map_err(io::Error::other)?,
                            );
                        }
                        updates
                    };
                    let packets = group_admit(&updates, &active_characters, &peers)?;
                    group_publish(packets, &mut peers)
                })();
                if result.is_ok() {
                    for id in members {
                        refreshed.insert(id);
                        if let Some(m) = online.get(&id) {
                            group_cache.insert(id, m.clone());
                        }
                    }
                }
            }
            group_cache.retain(|id, _| groups.contains(*id));
            next_group_refresh = now_ms.saturating_add(1000);
        }
        deliver_scene(
            departures,
            &active_characters,
            &mut peers,
            encounters.as_ref(), now_ms,
            &mut failed_peers,
        )?;
        if now_ms >= next_checkpoint {
            store.flush_positions()?;
            next_checkpoint = now_ms + 5000;
        }
        if now_ms >= next_report {
            println!(
                "sessions={} received={} rejected={} logins={} connected={} events={}",
                peers.len(),
                counters.received,
                counters.rejected,
                counters.logins,
                counters.connected,
                counters.events
            );
            next_report = now_ms + 10_000;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    store.flush_positions()?;
    println!(
        "Stopped: received={} rejected={} logins={} connected={} events={}",
        counters.received, counters.rejected, counters.logins, counters.connected, counters.events
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foundry_corpse_keeps_an_ineligible_key_when_taking_all() {
        let Ok(dir) = std::env::var("AC2_TEST_GAME_DATA") else { return };
        let mut dat = crate::dat::Dat::open(std::path::Path::new(&dir).join("portal.dat")).unwrap();
        let mut metadata = BTreeMap::new();
        let mut loot = crate::loot::Loot::default();
        loot.catalog = crate::loot::Catalog::load(&mut dat, &mut metadata).unwrap();
        let path = std::env::temp_dir().join(format!("ac2-foundry-corpse-{}", std::process::id()));
        let mut store = Store::open(&path).unwrap();
        let character = store.create("local", "Key Hunter").unwrap().id;
        let mut peer = peer();
        let point = Placement::HUMAN_START;
        let target = crate::content::NAMESPACE + 13;
        let mut content = crate::content::Content::default();
        let boss = 0x4700390b;
        content.insert_live(crate::content::Object::resource(target, boss, 0x1f001a01, point).unwrap(), true).unwrap();
        let mut scene = crate::scene::Scene::with_content(content);
        let spawn = crate::content::Object::resource(character, 0x47000001, 0x1f000001, point).unwrap().spawn;
        scene.enter(crate::scene::Body::new(character, point, spawn.as_ref().to_vec()).unwrap()).unwrap();
        let potion = crate::item_services::potion(1, 0);
        metadata.insert(potion.definition, Some(crate::inventory_request::Metadata::load(&mut dat, potion.definition).unwrap()));
        loot.seed_for_test(27).unwrap();
        loot.add_with_quest(target, character, 100, boss, Default::default(), Some(potion.clone()));
        let key = loot.get(target, character, 100).unwrap().items.into_iter().find(|i| i.definition == 0x47003903).unwrap().id;
        use crate::loot::Request;
        let open = Request::Open(target);
        assert!(corpse_action(&mut peer, character, open, &mut loot, &mut store, &mut scene, &metadata, 100).unwrap_err().to_string().contains("level 45"));
        store.progression_command("local", character, crate::progression::Command::AwardXp(1_000_000_000)).unwrap();
        assert!(store.characters[&character].progression.level().number >= 45);
        let single = Request::Take { container: target, player: character, item: Some(key), profile: crate::loot::BulkProfile::Legions };
        assert!(corpse_action(&mut peer, character, single, &mut loot, &mut store, &mut scene, &metadata, 101).unwrap_err().to_string().contains("objective"));
        let all = Request::Take { container: target, player: character, item: None, profile: crate::loot::BulkProfile::Legions };
        corpse_action(&mut peer, character, all, &mut loot, &mut store, &mut scene, &metadata, 102).unwrap();
        assert!(store.characters[&character].inventory.items().any(|i| i.definition == potion.definition));
        assert_eq!(loot.get(target, character, 103).unwrap().items.iter().map(|i|i.id).collect::<Vec<_>>(), vec![key]);
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn dead_player_cannot_advance_dialogue_or_queue_speech() {
        let path=std::env::temp_dir().join(format!("ac2-dead-npc-{}",std::process::id()));
        let mut store=Store::open(&path).unwrap();
        let character=store.create("local","Fallen Reader").unwrap().id;
        store.progression_command("local",character,crate::progression::Command::Damage(100000)).unwrap();
        let mut peer=peer();
        let scene=crate::scene::Scene::with_content(crate::content::Content::default());
        let error=use_npc_dialogue(&mut peer,character,10,&store,&scene,1000).unwrap_err();
        assert!(error.to_string().contains("alive"));
        assert_eq!(peer.npc_dialogue.page(character,10),0);
        assert!(peer.scene_outbox.is_empty() && peer.last_npc_dialogue_ms.is_none());
        drop(store);
        std::fs::remove_file(path.join("characters.journal")).unwrap();
        std::fs::remove_dir(path).unwrap();
    }

    #[test]
    fn selected_creature_vitals_use_current_scene_values() {
        let path=std::env::temp_dir().join(format!("ac2-selection-vitals-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let store=Store::open(&path).unwrap();
        let target=crate::content::NAMESPACE+7;
        let point=Placement::HUMAN_START;
        let mut scene=crate::scene::Scene::with_content(crate::content::Content::fixture(target,point,None));
        let bytes=world::create_stationary_object(&world::StationaryObject {
            character_id:1,parent_visual_did:1,entity_did:2,cell_id:point.cell,
            position:point.coordinates,orientation:point.orientation(),instance_stamp:1,
            visual_ordering_stamp:0,timestamps:[0;4]
        }).unwrap();
        scene.enter(crate::scene::Body::new(1,point,bytes).unwrap()).unwrap();
        for (key,value) in [(0x102,100),(0x107,100),(0x103,30),(0x108,164)] {
            scene.content_stat(target,key,value).unwrap();
        }
        assert_eq!(selection_status(1,target,&scene,&store).unwrap(),crate::ui::selection(target,Some([100,100,30,164])).unwrap());
        scene.content_stat(target,0x103,28).unwrap();
        assert_eq!(selection_status(1,target,&scene,&store).unwrap(),crate::ui::selection(target,Some([100,100,28,164])).unwrap());
        drop(store);std::fs::remove_dir_all(path).unwrap();
    }

    pub(super) fn peer() -> Peer {
        Peer {
            client_version: "7148".into(),
            session: Session::new("local".into(), 1, 0),
            transport: Transport::new(1, 2, 1, 1),
            connect_packet: Vec::new(),
            login_proof: String::new(),
            id: 1,
            iteration: 1,
            blob: 0,
            selection_pending: None,
            logout_pending: None,
            ordered_stamp: 0,
            motion: None,
            target: None,
            combat: false,
            pending_skill: None,
            recall: None,
            last_chat_ms: None,
            area_healing: false,
            offensive_area: false,
            binding_target: None,
            emotes: crate::emotes::State::default(),
            entering_world_fx: false,
            esper_story: None,
            sundering_story: None,
            drudge_intro: None,
            portal: None,
            last_inventory_ms: None,
            warder_credit: Vec::new(),
            book_view: None,
            potion_view: None,
            mill_bearing: None,
            item_motion: None,
            last_examine_ms: None,
            last_world_use_ms: None,
                                last_npc_dialogue_ms: None,
                                guide_page: 0,
                                npc_dialogue: Default::default(),
            merchant_open_ms: None,
            last_shop_refresh_ms: None,
            native_shop: None,
            unhandled_scripts: BTreeSet::new(),
            scene_outbox: VecDeque::new(),
            scene_bytes: 0,
            effects: Default::default(),
            obelisk_speed: false,
            last_time_sync_ms: 0,
        }
    }

    #[test]
    fn rejected_sends_do_not_consume_blob_or_world_order_stamps() {
        let now = Instant::now();
        let mut peer = peer();
        for _ in 0..256 {
            peer.send_world_event(b"fill", false, now).unwrap();
        }
        assert_eq!((peer.blob, peer.ordered_stamp), (256, 0));
        assert!(peer.send_world_event(b"ordered", true, now).is_err());
        assert!(peer.send_to_queue(1, b"selection", now).is_err());
        assert_eq!((peer.blob, peer.ordered_stamp), (256, 0));
        peer.transport.acknowledge(257).unwrap();
        let packets = peer.send_world_event(b"ordered", true, now).unwrap();
        let fragment = wire::Fragment::decode(&packets[0][wire::HEADER_LEN..]).unwrap();
        assert_eq!(fragment.blob_id, (0x0100_0001u64 << 32) | 257);
        assert_eq!(fragment.data, b"ordered");
        assert_eq!((peer.blob, peer.ordered_stamp), (257, 1));
        peer.send_to_queue(1, b"selection", now).unwrap();
        assert_eq!((peer.blob, peer.ordered_stamp), (258, 1));

        // Invalid payloads leave both counters intact. World ordering is a
        // wrapping ushort; successful sends continue through zero.
        assert!(peer.send_world_event(b"", true, now).is_err());
        assert!(peer.send_to_queue(1, b"", now).is_err());
        assert_eq!((peer.blob, peer.ordered_stamp), (258, 1));
        peer.ordered_stamp = u16::MAX;
        assert!(peer.send_world_event(b"wrapped", true, now).is_ok());
        assert_eq!((peer.blob, peer.ordered_stamp), (259, 0));
        peer.blob = u16::MAX.into();
        assert!(peer.send_to_queue(1, b"selection after wrap", now).is_ok());
        assert_eq!(peer.blob, 65536);
        peer.blob = u32::MAX;
        assert!(peer.send_to_queue(1, b"exhausted", now).is_err());
        assert_eq!(peer.blob, u32::MAX);
    }
}
