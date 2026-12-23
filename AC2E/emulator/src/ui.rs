//! Experimental empty-player HUD profile. Protocol layouts, not captured player state.
//! See docs/world-evidence.md for capture and matching-client evidence boundaries.
use crate::{script, world::WorldError};

pub const LOAD: u32 = 0x82120027;
/// SelectionInfo::StreamPack 006097c0 and retained ac2_npc_target.elog.
/// The native target panel is separate from the object's public qualities.
pub fn selection(target: u64, vitals: Option<[u32; 4]>) -> Result<Vec<u8>, WorldError> {
    let values = if let Some([health, maximum, vigor, max_vigor]) = vitals {
        if maximum == 0 || health > maximum || vigor > max_vigor {
            return Err(WorldError::InvalidValue);
        }
        vec![0x40000001, health, 0, maximum, vigor, 0, max_vigor]
    } else {
        vec![0]
    };
    let mut args = Vec::new();
    graph(&mut args, &[Object::native(0xab, &values)]);
    args.extend(script::identity(target));
    script::private_call(0x8212002c, &args)
}
pub fn death_notice(reason: &str) -> Result<Vec<u8>, WorldError> {
    script::private_call(0x8207002b, &script::literal(reason)?)
}
pub fn lock_player(locked: bool) -> Result<Vec<u8>, WorldError> {
    script::private_call(0x82070033, &script::integer(u32::from(locked)))
}
pub fn lifestone_bound(
    owner: u64,
    target: u64,
    point: crate::movement::Placement,
) -> Result<Vec<u8>, WorldError> {
    use_success(owner, target, point, None)
}
pub fn portal_used(
    owner: u64,
    target: u64,
    point: crate::movement::Placement,
    distance: f32,
) -> Result<Vec<u8>, WorldError> {
    if !distance.is_finite() || !(0.0..=crate::starters::use_radius(target)).contains(&distance) {
        return Err(WorldError::InvalidValue);
    }
    use_success(owner, target, point, Some(distance))
}
fn use_success(
    owner: u64,
    target: u64,
    point: crate::movement::Placement,
    portal_distance: Option<f32>,
) -> Result<Vec<u8>, WorldError> {
    if !point.valid() {
        return Err(WorldError::InvalidValue);
    }
    let mut fields = [0u32; 20];
    fields[0] = 2;
    for index in [1, 15] {
        fields[index] = u32::MAX;
    }
    fields[2] = target as u32;
    fields[3] = (target >> 32) as u32;
    fields[4] = 3;
    fields[5] = 0x1f;
    fields[6] = owner as u32;
    fields[7] = (owner >> 32) as u32;
    fields[8] = (-1f32).to_bits();
    fields[11] = 0x405;
    fields[17] = 0x13c;
    let mut tags = [
        1, 1, 0x84, 0xcd, 1, 4, 0x84, 0xcd, 3, 0x82, 0xcd, 2, 0x82, 0xcd, 2, 1, 2, 2, 2, 2,
    ];
    if let Some(distance) = portal_distance {
        fields[8] = distance.to_bits();
        fields[11] = 0;
        fields[12] = owner as u32;
        fields[13] = (owner >> 32) as u32;
        fields[17] = 0x3b4;
        fields[18] = 1;
        tags = [
            1, 1, 0x84, 0xcd, 1, 4, 0x84, 0xcd, 4, 0x82, 0xcd, 2, 0x84, 0xcd, 4, 1, 4, 2, 4, 4,
        ];
    }
    let root: Vec<_> = fields.into_iter().zip(tags).collect();
    let mut position = vec![point.cell];
    position.extend(
        point
            .coordinates
            .into_iter()
            .chain(point.orientation())
            .map(f32::to_bits),
    );
    let mut args = Vec::new();
    graph(
        &mut args,
        &[
            Object::interpreted(0x245, &root),
            Object::native(0x6a, &[0x4e1aec40, 0x25000014, 0]),
            Object::native(0x5a, &position),
        ],
    );
    script::private_call(0x82160021, &args)
}
const REF: u8 = 1;
const INT: u8 = 2;
const NULL: u32 = u32::MAX;

/// Check serialized interpreted-object sizes before enabling this fixed profile.
/// VTableSection::StreamPack 006e89d0 stores two nested word arrays, followed by
/// (size, checksum) package-info pairs. This checks layout, not script semantics.
pub fn validate_wlib(bytes: &[u8]) -> Result<(), WorldError> {
    validate_layouts(bytes, &[(0x1a4, 2), (0x233, 8), (0x14f, 14), (0x24a7, 2)])
}
pub fn validate_inventory_wlib(bytes: &[u8]) -> Result<(), WorldError> {
    validate_layouts(
        bytes,
        &[
            (0x1a2, 3),
            (0x1f9, 6),
            (0x1f8, 51),
            (0x245, 20),
            (0x1f6, 19),
            (0x1f5, 7),
        ],
    )
}
pub fn validate_skills_wlib(bytes: &[u8]) -> Result<(), WorldError> {
    validate_layouts(bytes, &[(0x231, 15)])
}
pub(crate) fn validate_layouts(bytes: &[u8], layouts: &[(usize, u32)]) -> Result<(), WorldError> {
    struct Reader<'a> {
        bytes: &'a [u8],
        pos: usize,
    }
    impl Reader<'_> {
        fn take(&mut self, size: usize) -> Result<&[u8], WorldError> {
            let end = self
                .pos
                .checked_add(size)
                .ok_or(WorldError::LimitExceeded)?;
            let value = self.bytes.get(self.pos..end).ok_or(WorldError::Truncated)?;
            self.pos = end;
            Ok(value)
        }
        fn word(&mut self) -> Result<u32, WorldError> {
            Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
        }
        fn nested(&mut self) -> Result<(), WorldError> {
            let count = self.word()?;
            if count > 32768 {
                return Err(WorldError::LimitExceeded);
            }
            for _ in 0..count {
                let count = self.word()? as usize;
                self.take(count.checked_mul(4).ok_or(WorldError::LimitExceeded)?)?;
            }
            Ok(())
        }
    }
    let mut reader = Reader { bytes, pos: 0 };
    if reader.word()? != 0x56000005 || reader.word()? != 0x1a015342 || reader.word()? != 15 {
        return Err(WorldError::InvalidValue);
    }
    let mut vtable = None;
    let mut sections = 0;
    while reader.pos < bytes.len() {
        sections += 1;
        if sections > 128 {
            return Err(WorldError::LimitExceeded);
        }
        let kind = reader.word()?;
        let size = reader.word()? as usize;
        let start = reader.pos;
        reader.take(size)?;
        if kind == 6 {
            if vtable.is_some() {
                return Err(WorldError::InvalidValue);
            }
            vtable = Some(&bytes[start..start + size]);
        }
    }
    let mut reader = Reader {
        bytes: vtable.ok_or(WorldError::InvalidValue)?,
        pos: 0,
    };
    reader.nested()?;
    reader.nested()?;
    let count = reader.word()? as usize;
    if count > 32768 {
        return Err(WorldError::LimitExceeded);
    }
    let info = reader.take(count.checked_mul(8).ok_or(WorldError::LimitExceeded)?)?;
    for &(package, size) in layouts {
        let entry = info
            .get(package * 8..package * 8 + 4)
            .ok_or(WorldError::InvalidValue)?;
        if entry != size.to_le_bytes() {
            return Err(WorldError::InvalidValue);
        }
    }
    Ok(())
}

struct Object {
    kind: u32,
    native: Vec<u32>,
    fields: Vec<(u32, u8)>,
}
impl Object {
    fn native(kind: u16, payload: &[u32]) -> Self {
        Self {
            kind: 0xffff0000 | u32::from(kind),
            native: payload.to_vec(),
            fields: Vec::new(),
        }
    }
    fn interpreted(package: u16, fields: &[(u32, u8)]) -> Self {
        Self {
            kind: u32::from(package) << 16,
            native: Vec::new(),
            fields: fields.to_vec(),
        }
    }
}
fn word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}
fn graph(bytes: &mut Vec<u8>, objects: &[Object]) {
    word(bytes, 5); // PackBuffer package/reference graph.
    word(bytes, objects.len() as u32);
    for id in 1..=objects.len() {
        word(bytes, id as u32);
    }
    for object in objects {
        word(bytes, 0x44000100); // Serialized reference flags.
        word(bytes, 0); // No external package-state dependency.
        word(bytes, object.kind);
        for value in &object.native {
            word(bytes, *value);
        }
        word(bytes, object.fields.len() as u32);
        for (value, _) in &object.fields {
            word(bytes, *value);
        }
        for (_, tag) in &object.fields {
            bytes.push(*tag);
        }
        while bytes.len() % 4 != 0 {
            bytes.push(0);
        }
    }
}

/// Native Menhir story Act 0x40000021, identical in all three retail
/// porting.from.shardroom captures. Each frame references client DAT assets.
pub fn menhir_story() -> Vec<u8> {
    const ACT: u32 = 0x40000021;
    const TABLE: u32 = 0x250014be;
    // Duration, artwork, voice, localized caption.
    const FRAMES: &[(f64, u32, u32, u32)] = &[
        (3.0, 0x4100497d, 0x2c000311, 0xc96d8b37),
        (3.0, 0x410064fa, 0x00000000, 0xc96e8b37),
        (5.0, 0x410064fb, 0x00000000, 0x00000000),
        (2.0, 0x410064fc, 0x00000000, 0x00000000),
        (3.0, 0x00000000, 0x00000000, 0xc9698b37),
        (2.0, 0x4100497d, 0x00000000, 0x00000000),
        (6.0, 0x00000000, 0x00000000, 0xc96b8b37),
        (5.0, 0x410064fd, 0x00000000, 0xc9648b37),
        (2.0, 0x410064fe, 0x00000000, 0x00000000),
        (3.0, 0x00000000, 0x00000000, 0x40bcc81a),
        (6.0, 0x410064ff, 0x00000000, 0x00000000),
        (2.0, 0x41006500, 0x00000000, 0x40bccc1a),
        (2.0, 0x41006501, 0x00000000, 0x00000000),
        (3.0, 0x41006502, 0x00000000, 0x00000000),
        (3.0, 0x41006503, 0x00000000, 0x40bcc21a),
        (3.0, 0x41006504, 0x00000000, 0x00000000),
        (1.0, 0x00000000, 0x00000000, 0x40bcc61a),
        (6.0, 0x41006505, 0x00000000, 0x00000000),
        (12.0, 0x4100497d, 0x00000000, 0x40bcda1a),
    ];
    let mut words = vec![1, ACT, 0xd41385e6, TABLE, 0, 0x40000008, 1, 0, 1, FRAMES.len() as u32];
    for (index, &(seconds, artwork, voice, caption)) in FRAMES.iter().enumerate() {
        let duration = seconds.to_bits();
        let flags = u32::from(artwork != 0) | (u32::from(voice != 0) << 2) | (u32::from(caption != 0) << 4);
        words.extend([ACT, index as u32 + 1, duration as u32, (duration >> 32) as u32, artwork, 0, voice, caption,
            if caption == 0 { 0 } else { TABLE }, 0, 0, flags]);
    }
    let mut bytes = Vec::new();
    graph(&mut bytes, &[Object::native(0xa4, &words)]);
    bytes
}

/// The story master stores individual gmSceneInfo objects (A3). PlayScenes
/// uses a gmSceneInfoList (A4), with the awarded scene marked playable.
pub fn sundering_story(master: &[u8]) -> std::io::Result<Vec<u8>> {
    expansion_story(master, crate::sundering::SCENE, 0xdebef74e, 2, 33, [0x2c00044c, 0x2c000191])
}

pub fn drudge_story(master: &[u8]) -> std::io::Result<Vec<u8>> {
    expansion_story(master, crate::drudge::SCENE, 0xf016863c, 3, 25, [0x2c00044d, 0x2c000192])
}

pub fn esper_story(master: &[u8]) -> std::io::Result<Vec<u8>> {
    expansion_story(master, crate::warder_missions::SCENE, 0xd41385e2, 3, 15, [0x2c000168, 0x2c00018b])
}

fn expansion_story(master: &[u8], id: u32, name: u32, number: u32, count: u32, voices: [u32; 2])
    -> std::io::Result<Vec<u8>>
{
    let invalid = || std::io::Error::new(std::io::ErrorKind::InvalidData,
        format!("invalid scene {id:08X} in story master"));
    let data: Vec<_> = master.chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let start = data.windows(3).position(|w| w == [0xffff00a3, id, name])
        .ok_or_else(invalid)? + 1;
    let scene = data.get(start..start + 9 + count as usize * 12).ok_or_else(invalid)?;
    let table = scene[2];
    let esper = id == crate::warder_missions::SCENE;
    let voice = match table {
        0x25000a57 if esper && voices.contains(&scene[15]) => scene[15],
        _ if esper => return Err(invalid()),
        0x250014be => voices[0],
        0x250018a3 => voices[1],
        _ => return Err(invalid()),
    };
    if scene[3..9] != [0, if esper {0x40000005} else {0x40000008}, number, 0, 0, count] {
        return Err(invalid());
    }
    for (index, frame) in scene[9..].chunks_exact(12).enumerate() {
        let seconds = f64::from_bits(frame[2] as u64 | ((frame[3] as u64) << 32));
        let recording = if index == 0 { voice } else { 0 };
        let tracks = if esper {
            [5,17,1,17,1,17,1,1,17,17,16,17,16,17,1][index]
        } else if index == 0 { 0x15 } else { 0x11 };
        let picture_ok = if tracks & 1 != 0 {frame[4] >> 24 == 0x41} else {frame[4] == 0};
        let caption_table = if tracks & 16 != 0 {table} else {0};
        if frame[0] != id || frame[1] != index as u32 + 1 || !(0.0..=60.0).contains(&seconds)
            || !picture_ok || frame[5] != 0 || frame[6] != recording
            || (frame[7] == 0) != (caption_table == 0) || frame[8..11] != [caption_table, 0, 0] || frame[11] != tracks
        {
            return Err(invalid());
        }
    }
    let mut words = vec![1];
    words.extend_from_slice(scene);
    words[8] = 1;
    let mut bytes = Vec::new();
    graph(&mut bytes, &[Object::native(0xa4, &words)]);
    Ok(bytes)
}

pub fn hand_equipment_at(
    owner: u64,
    item: u64,
    slot: u16,
    other_hands: u16,
    metadata: crate::inventory_request::Equipment,
    equipped: bool,
    destination: u16,
) -> Result<Vec<u8>, WorldError> {
    // Body apparel uses the same native descriptor as held items. Recovered
    // headwear (0x01) and gloves (0x20) must not fail after profile validation.
    if !matches!(slot, 1 | 2 | 8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x400) || other_hands & !0xc0 != 0 || other_hands & slot != 0 {
        return Err(WorldError::InvalidValue);
    }
    let mut fields = [0; 19];
    fields[1] = 2;
    fields[2] = 1;
    fields[3] = item as u32;
    fields[4] = (item >> 32) as u32;
    fields[5] = u32::from(other_hands);
    fields[7] = u32::from(slot);
    for index in [8, 10] {
        fields[index] = owner as u32;
        fields[index + 1] = (owner >> 32) as u32;
    }
    fields[12] = if equipped {
        if slot == 0x40 { 0xce } else if matches!(slot,0x80|0x400) { 0x8e } else { 0xe }
    } else {
        0x9e
    };
    fields[14] = u32::from(slot | other_hands);
    fields[15] = u32::from(slot);
    let mut tags = [
        2, 1, 2, 0x84, 0xcd, 4, 2, 4, 0x84, 0xcd, 0x84, 0xcd, 2, 2, 2, 4, 0x82, 0xcd, 2,
    ];
    if !equipped {
        if destination >= crate::inventory::BAG_SLOTS {
            return Err(WorldError::InvalidValue);
        }
        fields[6] = u32::from(destination);
        fields[18] = u32::from(destination);
        if destination != 0 {
            tags[6] = 4;
            tags[18] = 4;
        }
        // Retained 820e0056 replies keep both equipment-slot fields tagged 4;
        // they are not constructor-zero fields even when removing equipment.
    }
    let root: Vec<_> = fields.into_iter().zip(tags).collect();
    let data = if equipped {
        vec![
            (0, 4),
            (metadata.primary, if slot==0x400 {2}else{4}),
            (metadata.secondary, if slot==0x400 {2}else{4}),
            (metadata.valid, 4),
            (0, 2),
            (metadata.preferred, 4),
            (0, 4),
        ]
    } else {
        vec![(0, 2); 7]
    };
    let mut arguments = Vec::new();
    graph(
        &mut arguments,
        &[
            Object::interpreted(0x1f6, &root),
            Object::interpreted(0x1f5, &data),
        ],
    );
    script::private_call(if equipped { 0x820e0051 } else { 0x820e0056 }, &arguments)
}

/// Deliberately empty development state: no grants, active effects, XP or gold.
/// This initializes presentation only. It is not an inventory or progression store.
pub fn empty_player() -> Result<Vec<u8>, WorldError> {
    player(None, None)
}
/// Retail 2017 login SkillData: state flags 1 known / 2 bought with credits /
/// 0x20 last-use stamp set, rank at field 10 and credits spent at field 12.
fn skill_object(id: u32, entry: &crate::skills::Trained) -> Object {
    let flags = (if entry.locked && entry.credits == 0 { 1 } else { 3 })
        | if entry.reset_started.is_some() { 0x20 } else { 0 };
    let reset = entry.reset_started.unwrap_or((-1f64).to_bits());
    Object::interpreted(
        0x231,
        &[
            (reset as u32, 0xc3),
            ((reset >> 32) as u32, 0xcd),
            (0, INT),
            (0, 0x83),
            (0, 0xcd),
            (entry.xp as u32, 0x82),
            ((entry.xp >> 32) as u32, 0xcd),
            (flags, INT),
            (0, 0xc3),
            (0xbff00000, 0xcd),
            (u32::from(entry.rank), INT),
            (0, INT),
            (u32::from(entry.credits), INT),
            (0, INT),
            (id, INT),
        ],
    )
}
/// Retail skill hashes are sent at bucket index 2 (47 buckets) in bucket order.
const SKILL_BUCKETS: u32 = 47;
pub fn skill_update(id: u32, entry: &crate::skills::Trained) -> Result<Vec<u8>, WorldError> {
    let mut args = Vec::new();
    graph(&mut args, &[skill_object(id, entry)]);
    script::private_call(0x8214000d, &args)
}
/// Legions SkillSystem::InqSkillTimeLeft reads SkillInfo TIME[0], flag 0x20,
/// and the player's shared reset TIME quality 0x12f / FLOAT quality 0xbb8.
/// Send the duration first; the timestamp change triggers UpdateResetTime.
pub fn shared_skill_reset(started: Option<f64>) -> Vec<Vec<u8>> {
    let mut duration = 0x1006du32.to_le_bytes().to_vec();
    duration.extend(0xbb8u32.to_le_bytes());
    duration.extend(crate::skills::SHARED_RESET_SECONDS.to_le_bytes());
    let mut stamp = 0x10077u32.to_le_bytes().to_vec();
    stamp.extend(0x12fu32.to_le_bytes());
    stamp.extend(started.unwrap_or(-1.).to_le_bytes());
    vec![duration, stamp]
}
pub fn skill_started(id: u32, entry: &crate::skills::Trained, started: f64) -> Result<Vec<Vec<u8>>, WorldError> {
    if !started.is_finite() || started < 0. { return Err(WorldError::InvalidValue); }
    let mut entry = entry.clone();
    entry.reset_started = Some(started.to_bits());
    let mut events = vec![skill_update(id, &entry)?];
    if crate::skills::starts_shared_reset(id) {
        events.extend(shared_skill_reset(Some(started)));
    }
    Ok(events)
}
pub fn skill_remove(id: u32) -> Result<Vec<u8>, WorldError> {
    script::private_call(0x82140014, &script::integer(id))
}
pub fn player(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
) -> Result<Vec<u8>, WorldError> {
    player_inventory(settings, hotbar, None)
}
pub fn player_inventory(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
) -> Result<Vec<u8>, WorldError> {
    player_state(settings, hotbar, inventory, None)
}
pub fn player_state(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
    progression: Option<&crate::progression::Progression>,
) -> Result<Vec<u8>, WorldError> {
    player_all(settings, hotbar, inventory, progression, None)
}
pub fn player_all(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
    progression: Option<&crate::progression::Progression>,
    skills: Option<&crate::skills::Book>,
) -> Result<Vec<u8>, WorldError> {
    player_all_quests(settings, hotbar, inventory, progression, skills, None)
}
pub fn player_all_quests(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
    progression: Option<&crate::progression::Progression>,
    skills: Option<&crate::skills::Book>,
    quests: Option<&crate::quests::Book>,
) -> Result<Vec<u8>, WorldError> {
    player_all_quests_options(settings, hotbar, inventory, progression, skills, quests, None)
}
pub fn player_all_quests_options(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
    progression: Option<&crate::progression::Progression>,
    skills: Option<&crate::skills::Book>,
    quests: Option<&crate::quests::Book>,
    gameplay: Option<&crate::preferences::GameplayOptions>,
) -> Result<Vec<u8>, WorldError> {
    player_with_effects(settings, hotbar, inventory, progression, skills, quests, gameplay, crate::effects::empty_registry())
}

pub(crate) fn player_with_effects(
    settings: Option<&crate::preferences::UiSettings>,
    hotbar: Option<&crate::preferences::Hotbar>,
    inventory: Option<&crate::inventory::Inventory>,
    progression: Option<&crate::progression::Progression>,
    skills: Option<&crate::skills::Book>,
    quests: Option<&crate::quests::Book>,
    gameplay: Option<&crate::preferences::GameplayOptions>,
    registry: ac2_net::protocol::PackedReference,
) -> Result<Vec<u8>, WorldError> {
    let mut args = script::integer(progression.map_or(0, |state| state.gold));
    graph(
        &mut args,
        &[
            Object::interpreted(0x1a4, &[(0, INT), (2, REF)]),
            Object::native(0x11, &[0]), // Story chapter hash.
        ],
    );
    if let Some(book) = quests {
        args.extend(book.list_with_inventory(inventory)?);
    } else {
        graph(&mut args, &[Object::native(0xa1, &[0])]);
    }
    // GameplayOptionsProfile::StreamPack 006000b0 starts with a u64 mask.
    // A zero mask retains native Clear/default values; no captured settings.
    let options = crate::preferences::options_words_with_gameplay(settings, hotbar, gameplay)?;
    graph(&mut args, &[Object::native(0x9b, &options)]);
    skill_graph(&mut args, skills, progression);
    args.extend(ac2_net::protocol::pack_values(&[ac2_net::protocol::PackValue::Reference(registry)]));
    args.extend(script::integer(0)); // Empty effect/inventory sequence.
    inventory_map(&mut args, inventory, true);
    inventory_map(&mut args, inventory, false);
    pack_backpack(&mut args,inventory);
    args.extend(script::integer(1));
    args.extend(script::integer(0));
    script::private_call(LOAD, &args)
}

pub(crate) fn backpack_contents(inventory: &crate::inventory::Inventory) -> Result<Vec<u8>,WorldError> {
    let mut args=Vec::new();
    pack_backpack(&mut args,Some(inventory));
    script::private_call(0x820e0053,&args)
}

fn pack_backpack(args:&mut Vec<u8>, inventory:Option<&crate::inventory::Inventory>) {
    // The retail backpack graph lists main and three side packs in display order.
    graph(
        args,
        &[
            Object::native(0x65, &[4, 2, 3, 4, 5]),
            Object::interpreted(0x24a7, &[(42, INT), (bag_count(inventory, 0, 42), INT)]),
            Object::interpreted(0x24a7, &[(12, INT), (bag_count(inventory, 42, 54), INT)]),
            Object::interpreted(0x24a7, &[(12, INT), (bag_count(inventory, 54, 66), INT)]),
            Object::interpreted(0x24a7, &[(12, INT), (bag_count(inventory, 66, 78), INT)]),
        ],
    );
    graph(args, &[Object::native(0x3b, &[0])]);
    let mut bag_items = Vec::new();
    if let Some(inventory) = inventory {
        for item in inventory.items() {
            if let crate::inventory::Location::Bag(slot) = item.location {
                bag_items.resize(bag_items.len().max(slot as usize + 1), 0u64);
                bag_items[slot as usize] = item.id;
            }
        }
    }
    // Earlier journals can contain grants at sparse absolute slots.
    if inventory.is_none_or(|inv| inv.dense_bags()) {
        bag_items.retain(|&id| id != 0);
    }
    let mut list = vec![bag_items.len() as u32];
    for id in bag_items {
        list.extend([id as u32, (id >> 32) as u32]);
    }
    graph(args, &[Object::native(0x3b, &list)]);
}

fn bag_count(inventory: Option<&crate::inventory::Inventory>, start: u16, end: u16) -> u32 {
    inventory.map(|inventory|inventory.items().filter(|item|matches!(item.location,crate::inventory::Location::Bag(slot) if slot>=start && slot<end)).count() as u32).unwrap_or(0)
}
fn inventory_map(
    out: &mut Vec<u8>,
    inventory: Option<&crate::inventory::Inventory>,
    equipment: bool,
) {
    use crate::inventory::Location;
    // Unreal receives authoritative visuals in CreateObject. Its native bridge
    // does not yet decode the optional native VisualDesc inside InventProfile.
    // Use the protocol's default null appearance reference for this profile;
    // retain the full native inventory graph for original-client connections.
    let compact = std::env::var("PYREALIUM_UNREAL_LEGIONS_DATA").as_deref() == Ok("1");
    let mut items: Vec<_> = inventory
        .into_iter()
        .flat_map(|inventory| inventory.items())
        .filter(|item| !equipment || matches!(item.location, Location::Equipped(_)))
        .collect();
    // LRHash uses the full u64 remainder; the equipment ARHash uses u32 slots.
    items.sort_unstable_by_key(|item| {
        let key = if equipment {
            match item.location {
                Location::Equipped(slot) => u64::from(slot),
                _ => 0,
            }
        } else {
            item.id
        };
        (key % 11, key)
    });
    let mut payload = vec![items.len() as u32];
    for (index, item) in items.iter().enumerate() {
        if equipment {
            let Location::Equipped(slot) = item.location else {
                unreachable!()
            };
            payload.push(u32::from(slot));
        } else {
            payload.extend([item.id as u32, (item.id >> 32) as u32]);
        }
        payload.push(2 + index as u32 * if compact { 1 } else { 5 });
    }
    let mut objects = vec![Object::native(
        if equipment { 0x11 } else { 0x40 },
        &payload,
    )];
    for item in items {
        let root = objects.len() as u32 + 1;
        let slot = match item.location {
            Location::Equipped(slot) => u32::from(slot),
            _ => 0,
        };
        objects.push(Object::interpreted(
            0x1f9,
            &[
                (if compact { NULL } else { root + 1 }, REF),
                (u32::from(item.equipment_mask), INT),
                (slot, INT),
                (0, INT),
                (item.id as u32, 0x82),
                ((item.id >> 32) as u32, 0xcd),
            ],
        ));
        if compact { continue; }
        objects.push(Object::interpreted(
            0x1a2,
            &[(root + 2, REF), (root + 3, REF), (root + 4, REF)],
        ));
        objects.push(Object::native(0x70, &[1f32.to_bits(); 3]));
        objects.push(Object::native(0xf, &[0])); // No unverified appearance overrides.
        objects.push(Object::native(0x71, &[2, item.visual]));
    }
    graph(out, &objects);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepted_skills_pack_native_last_use_and_shared_reset_without_mutating_training() {
        let state=crate::progression::Progression::default();
        let mut book=crate::skills::Book::default().with_starter_skills(&state,1,0x1000).unwrap();
        let id=book.entries().next().unwrap().0;
        let stamp=123456.125f64;
        let before=book.clone();
        let events=skill_started(id,book.get(id).unwrap(),stamp).unwrap();
        assert_eq!(book,before); // staging a reply cannot spend a cooldown
        book.record_use(id,stamp);
        assert_eq!(events[0],skill_update(id,book.get(id).unwrap()).unwrap());
        assert_eq!(book.shared_reset(),None);
        assert_eq!(events.len(), 1);
        let fields=skill_object(id,book.get(id).unwrap()).fields;
        assert_eq!(fields[0],(stamp.to_bits() as u32,0xc3));
        assert_eq!(fields[1],((stamp.to_bits()>>32) as u32,0xcd));
        assert_ne!(fields[7].0&0x20,0);
        assert_eq!(fields[10].0,u32::from(before.get(id).unwrap().rank));
        let mut book=book.with_lifestone_recall(&state,1).unwrap();
        let recall=crate::skills::LIFESTONE_RECALL;
        let events=skill_started(recall,book.get(recall).unwrap(),stamp).unwrap();
        book.record_use(recall, stamp);
        book.record_use(id, stamp+10.);
        assert_eq!(book.shared_reset(), Some(stamp));
        assert_eq!(book.shared_remaining(id,stamp+10.),20.);
        assert_eq!(book.shared_remaining(0x5c2,stamp+1.),0.);
        assert_eq!(book.shared_remaining(recall,stamp+30.),0.);
        assert_eq!(&events[1][..8],&[0x6d,0,1,0,0xb8,0xb,0,0]);
        assert_eq!(&events[1][8..],&30f32.to_le_bytes());
        assert_eq!(&events[2][..8],&[0x77,0,1,0,0x2f,1,0,0]);
        assert_eq!(&events[2][8..],&stamp.to_le_bytes());
        for invalid in [-1.,f64::NAN,f64::INFINITY] {
            assert!(skill_started(id,book.get(id).unwrap(),invalid).is_err());
        }
    }
    #[test]
    fn layout_gate_rejects_changed_sizes_truncation_and_unbounded_counts() {
        let mut section = Vec::new();
        for value in [1, 0, 1, 0, 0x24a8] {
            word(&mut section, value);
        }
        section.resize(section.len() + 0x24a8 * 8, 0);
        for (package, size) in [(0x1a4, 2u32), (0x233, 8), (0x14f, 14), (0x24a7, 2)] {
            section[20 + package * 8..24 + package * 8].copy_from_slice(&size.to_le_bytes());
        }
        let mut wlib = Vec::new();
        for value in [0x56000005, 0x1a015342, 15, 6, section.len() as u32] {
            word(&mut wlib, value);
        }
        wlib.extend(&section);
        validate_wlib(&wlib).unwrap();
        for length in [0, 1, 4, 8, 11, 12, 16, 19, 20, 24, wlib.len() - 1] {
            assert!(validate_wlib(&wlib[..length]).is_err());
        }
        for (offset, value) in [
            (8, 16),
            (16, u32::MAX),
            (20, 32769),
            (28, 32769),
            (36, u32::MAX),
            (40 + 0x14f * 8, 13),
        ] {
            let mut invalid = wlib.clone();
            invalid[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(validate_wlib(&invalid).is_err());
        }
        let mut duplicate = wlib.clone();
        duplicate.extend(&wlib[12..]);
        assert!(validate_wlib(&duplicate).is_err());
    }
    #[test]
    fn profile_has_fourteen_arguments_and_closed_reference_graphs() {
        let bytes = empty_player().unwrap();
        let words: Vec<u32> = bytes
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!(&words[..2], &[0x10066, LOAD]);
        assert_eq!(words[2] as usize, bytes.len() - 12);
        let mut p = 3;
        let mut arguments = 0;
        let mut packages = Vec::new();
        while p < words.len() {
            arguments += 1;
            let tag = words[p];
            p += 1;
            if tag == 1 {
                p += 1;
                continue;
            }
            assert_eq!(tag, 5);
            let count = words[p];
            p += 1;
            assert!((1..=5).contains(&count));
            assert_eq!(
                &words[p..p + count as usize],
                &(1..=count).collect::<Vec<_>>()
            );
            p += count as usize;
            for _ in 0..count {
                assert_eq!(words[p], 0x44000100);
                assert_eq!(words[p + 1], 0);
                let kind = words[p + 2];
                p += 3;
                packages.push(kind);
                if kind & 0xffff != 0 {
                    if kind & 0xffff == 0x9b {
                        assert_eq!(&words[p..p + 2], &[0, 0]);
                        p += 2;
                    } else {
                        let n = words[p] & 0x00ff_ffff;
                        p += 1;
                        let stride = if kind & 0xffff == 0x65 {
                            1
                        } else {
                            assert_eq!(n, 0);
                            0
                        };
                        for reference in &words[p..p + n as usize * stride] {
                            assert!((1..=count).contains(reference));
                        }
                        p += n as usize * stride;
                    }
                }
                let n = words[p] as usize;
                p += 1;
                let values = &words[p..p + n];
                p += n;
                let tags = &bytes[p * 4..p * 4 + n];
                for (&value, &tag) in values.iter().zip(tags) {
                    if tag == REF {
                        assert!(value == NULL || (1..=count).contains(&value));
                    }
                }
                p += n.div_ceil(4);
            }
        }
        assert_eq!(arguments, 14);
        assert_eq!(p, words.len());
        assert!(packages.contains(&0x02330000));
        assert!(bytes.len() < 2048);
    }
}

fn skill_graph(args: &mut Vec<u8>, skills: Option<&crate::skills::Book>, progression: Option<&crate::progression::Progression>) {
    let mut trained = skills
        .into_iter()
        .flat_map(|book| book.entries())
        .collect::<Vec<_>>();
    trained.sort_unstable_by_key(|(id, _)| (id % SKILL_BUCKETS, *id));
    let mut skill_map = vec![0x02000000 | trained.len() as u32];
    for (index, (id, _)) in trained.iter().enumerate() {
        skill_map.extend([*id, 5 + index as u32]);
    }
    let mut skill_objects =
        vec![
            Object::interpreted(
                0x233,
                &[
                    (
                        progression.map_or(0, |state| {
                            u32::from(skills.map_or(state.level().credits, |book| {
                                book.available_credits(state)
                            }))
                        }),
                        INT,
                    ),
                    (0, 0x82),
                    (0, 0xcd),
                    (0, INT),
                    (2, REF),
                    (skills.map_or(0, |book| book.untraining_id()), INT),
                    (3, REF),
                    (4, REF),
                ],
            ),
            Object::native(1, &[0]),
            Object::native(1, &[0]),
            Object::native(0x11, &skill_map),
        ];
    for (id, entry) in trained {
        skill_objects.push(skill_object(id, entry));
    }
    graph(args, &skill_objects);
}
/// WM_Skill::11 installs new counters while retaining the client's trained-skill table.
pub fn skill_counters(skills: &crate::skills::Book, progression: &crate::progression::Progression) -> Result<Vec<u8>, WorldError> {
    let mut args = Vec::new();
    let fields = [(u32::from(skills.available_credits(progression)), INT), (0, 0x82), (0, 0xcd),
        (0, INT), (2, REF), (skills.untraining_id(), INT), (3, REF), (u32::MAX, REF)];
    graph(&mut args, &[Object::interpreted(0x233, &fields), Object::native(1, &[0x02000000]),
        Object::native(1, &[0x02000000])]);
    script::private_call(0x82140011, &args)
}
pub fn skills_state(skills: &crate::skills::Book, progression: &crate::progression::Progression) -> Result<Vec<u8>, WorldError> {
    let mut args=Vec::new();
    skill_graph(&mut args, Some(skills), Some(progression));
    script::private_call(0x8214000e, &args)
}
