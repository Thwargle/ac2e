// SPDX-License-Identifier: AGPL-3.0-only
//! Render server StringInfo with the selected DAT's native strings, number
//! formats and grammar. Concatenating text fragments loses numeric variables
//! (including item values), nested names, plurals and dialogue substitutions.
use ac2_db::{RenderInfo,RenderVar,ResourceStore,StoreStringTables};
use serde_json::Value;

pub(crate) struct Localization(Option<StoreStringTables>, bool);
impl Localization {
    pub fn load(directory:&str)->Self {
        let tables=ac2_dat::DatDataset::open(ac2_dat::DatOpenOptions::for_retail_install(directory))
            .ok().map(|data|StoreStringTables::new(ResourceStore::new(data),0x58000000));
        use ac2_db::StringTables;
        let patched = tables.as_ref().is_some_and(|t| t.table(0x25002a37)
            .is_some_and(|v| v.get(0x9aa212db).is_some()));
        Self(tables, patched)
    }
    pub(crate) fn patched(&self) -> bool { self.1 }
    pub(crate) fn quest_effect(&self, did: u32, row: &Value) -> u32 {
        // Both the original AC2E timed grants and retail rank-one grants
        // need local WState resolution when the wire and client DATs differ.
        if !matches!(row["flags"].as_u64(), Some(2 | 0x42)) {
            return did;
        }
        let (stock, patched, duration, category) = match did {
            0x6f00020b | 0x6f001a9f => (0x6f00020b, 0x6f001a9f, 10800., 27),
            0x6f000223 | 0x6f001b0f => (0x6f000223, 0x6f001b0f, 10800., 15),
            0x6f00022a | 0x6f001b1f => (0x6f00022a, 0x6f001b1f, 10800., 17),
            0x6f000259 | 0x6f001df7 => (0x6f000259, 0x6f001df7, 7200., 11),
            0x6f00025a | 0x6f001df8 => (0x6f00025a, 0x6f001df8, 7200., 103),
            0x6f00025b | 0x6f001df9 => (0x6f00025b, 0x6f001df9, 7200., 31),
            0x6f00025c | 0x6f001dfa => (0x6f00025c, 0x6f001dfa, 10800., 21),
            _ => return did,
        };
        if row["duration"].as_f64() != Some(duration)
            || row["order"].as_u64().is_some_and(|key| key != category)
        {
            return did;
        }
        if self.1 { patched } else { stock }
    }

    pub fn event(&self,mut value:Value)->Value {
        if let Some(tables)=&self.0 {
            if self.1 { ringway_resources(&mut value); }
            else if value["event"] == "chat" && value["format"] == "tell" {
                // AC2E's 7230 world also accepts the unpatched client, whose
                // Miller and Warder lack these two later StringInfo entries.
                let line = match (word(&value["text"],"table"), word(&value["text"],"key")) {
                    (0x250016aa, 0xe3800d93) => Some("I'll send you toward the quarry. Keep your map."),
                    (0x250016b9, 0xad7154ed) => Some("Bring the Drudge Cadre Bone back to me."),
                    _ => None,
                };
                if let Some(line) = line { value["text"]["literal"] = line.into(); }
            }
            let story = value.get("event").and_then(Value::as_str) == Some("story_scenes");
            if story { crate::story_scenes::local_artwork(&mut value, tables.store().dataset()); }
            visit(&mut value,tables,0);
            if story { crate::story_scenes::missing_subtitles(&mut value); }
        }
        value
    }
}
// AC2E keeps server inventory and instance identities stable. The later
// Icefire DAT assigns different entity, visual and speaker IDs to these
// landmarks. Match both stock IDs, since either ID alone can be reused.
const RINGWAY: [(u32, u32, u32, u32, u32, u32); 46] = [
    // stock entity, model, name table, patched entity, model, name table
    (0x159f, 0xd8a, 0x1692, 0x31e6, 0x101f, 0x2a34),
    (0x15a0, 0xd8b, 0x1693, 0x31e8, 0x1020, 0x2a35),
    (0x15a1, 0xd8c, 0x1694, 0x31ea, 0x1021, 0x2a36),
    (0x0872, 0x6b8, 0x0eaf, 0x31ec, 0x0f53, 0x2a37),
    (0x0877, 0x6ba, 0x0eb3, 0x31ed, 0x0f55, 0x2a38),
    (0x087b, 0x6bb, 0x0eb2, 0x31ee, 0x0f54, 0x2a39),
    (0x086b, 0x6b8, 0x0eb4, 0x31ef, 0x0f53, 0x2a3a),
    (0x0865, 0x6ba, 0x0eb5, 0x31f0, 0x0f55, 0x2a3b),
    (0x0866, 0x6bb, 0x0eb6, 0x31f1, 0x0f54, 0x2a3c),
    (0x0881, 0x6b8, 0x0eb9, 0x31f2, 0x0f53, 0x2a3d),
    (0x0893, 0x6ba, 0x0eba, 0x31f3, 0x0f55, 0x2a3e),
    (0x087c, 0x6bb, 0x0ebb, 0x31f4, 0x0f54, 0x2a3f),
    (0x2884, 0x13af, 0x79ea, 0x3010, 0x0f78, 0x2945),
    (0x288b, 0x00f0, 0x79f0, 0x301b, 0x00f0, 0x294a),
    (0x2301, 0x050e, 0x75d5, 0x31d0, 0x101d, 0x2a29),
    (0x230b, 0x073a, 0x75dd, 0x31d9, 0x101e, 0x2a30),
    (0x2309, 0x0051, 0x75dc, 0x31e5, 0x0051, 0x2a33),
    (0x22fe, 0x03a2, 0x75d2, 0x31cc, 0x03a2, 0x2a26),
    (0x2305, 0x03a4, 0x75d9, 0x31d4, 0x03a4, 0x2a2d),
    (0x15be, 0x0036, 0x16c7, 0x23b9, 0x0036, 0x2505),
    (0x088a, 0x36, 0x0f7d, 0x332b, 0x36, 0x13ba),
    (0x127e, 0x1ec, 0x0f8f, 0x22b4, 0x1ec, 0x24a7),
    (0x15ca, 0xd93, 0x16ca, 0x33ca, 0x10d7, 0x2afa),
    (0x07a1, 0x36, 0x1552, 0x2397, 0x36, 0x24f6),
    (0x15bc, 0x36, 0x16c6, 0x238d, 0x36, 0x24f2),
    (0x15bb, 0x36, 0x16c5, 0x238b, 0x36, 0x24f0),
    (0x15d3, 0x36, 0x16ce, 0x238c, 0x36, 0x24f1),
    (0x1557, 0xdd5, 0x163d, 0xf5d, 0x862, 0x1d8a),
    (0x154b, 0xdd5, 0x1632, 0xf51, 0x862, 0x1d7e),
    (0x1553, 0xdd5, 0x163a, 0xf59, 0x862, 0x1d86),
    (0x1554, 0xdd5, 0x163b, 0xf5a, 0x862, 0x1d87),
    (0x1552, 0xdd5, 0x1639, 0xf58, 0x862, 0x1d85),
    (0x15d0, 0x36, 0x16cc, 0x239b, 0x36, 0x24f7),
    (0x15d2, 0x36, 0x16cd, 0x080e, 0x36, 0x24d9),
    (0x15d1, 0xdea, 0x170f, 0x2335, 0xc9c, 0x24ca),
    (0x15e5, 0x36, 0x16d9, 0x23b8, 0x36, 0x2504),
    (0x15d5, 0x27, 0x16d2, 0xf4b, 0x27, 0x1d78),
    (0x15c8, 0x0d92, 0x16ae, 0x33c8, 0x10d6, 0x2af9),
    (0x15bd, 0xdf0, 0x16cf, 0x238e, 0x0ca7, 0x24f3),
    (0x15c0, 0xd8e, 0x16c8, 0x2f7e, 0x0f51, 0x28fb),
    (0x15c6, 0xd91, 0x16c9, 0x2fd0, 0x0f65, 0x2924),
    (0x15cc, 0xd94, 0x16ab, 0x33cc, 0x10d8, 0x2afb),
    (0x15c2, 0xd8f, 0x16b9, 0x2fa9, 0x0f5f, 0x290c),
    (0x15ce, 0xd95, 0x16cb, 0x2de8, 0x0770, 0x1ace),
    (0x15c4, 0xd90, 0x16aa, 0x2fbc, 0x0f60, 0x291d),
    (0x15ad, 0xd8d, 0x169c, 0x2f39, 0x0f38, 0x28d9),
];

fn ringway_resources(event: &mut Value) {
    if long_id(event) == Some(0x8140d500470015ce)
        && word(&event["visual"], "did") == 0x1f000d95
        && (event["event"] == "visual" || (event["event"] == "object" && event["entity"] == 0x470015ce)) {
        // Same appearance key, different resource table in patched Icefire.
        event["visual"]["did"] = 0x1f000770u32.into();
        if event["event"] == "object" { event["entity"] = 0x47002de8u32.into(); }
        for field in ["aspects", "icon_aspects"] {
            for aspect in event["visual"][field].as_array_mut().into_iter().flatten() {
                if aspect["table"] == 0x2000025f && aspect["key"] == 0x4100000c {
                    aspect["table"] = 0x200001b0u32.into();
                }
            }
        }
        return;
    }
    match event["event"].as_str() {
        Some("object") => {
            let entity = word(event, "entity");
            let visual = word(&event["visual"], "did");
            if visual == 0x1f00031e {
                // The two stock portal bases F09 and F0C have distinct patched templates.
                match entity {
                    0x4700079d => event["entity"] = 0x4700114cu32.into(),
                    0x47001451 => event["entity"] = 0x47001154u32.into(),
                    _ => {}
                }
            }
            if (entity,visual)==(0x4700079a,0x1f00031c) && long_id(event)==Some(0x8140fc1000aea451) {
                event["entity"]=0x47001bffu32.into();
                return;
            }
            if let Some(&(_, _, _, local, model, _)) = RINGWAY.iter().find(|&&(id, did, ..)|
                entity == 0x47000000 + id && visual == 0x1f000000 + did)
            {
                event["entity"] = (0x47000000u32 + local).into();
                event["visual"]["did"] = (0x1f000000u32 + model).into();
            } else if (entity, visual) == (0x47001454, 0x1f000d09)
                && matches!(long_id(event), Some(0x8140000000010015..=0x8140000000010020)) {
                event["entity"] = 0x4700114du32.into();
                event["visual"]["did"] = 0x1f0006ddu32.into();
            }
        }
        Some("chat") if word(&event["text"], "table") == 0x25007a56
            && matches!(word(&event["text"], "key"), 0x8f4550fb | 0x8f4554ff | 0x8a19b545) =>
                event["text"]["table"] = 0x25001758u32.into(),
        Some("chat") if word(&event["text"], "table") == 0x250079f0
            && matches!(word(&event["text"], "key"),0xc4ed468e|0x60a44a29) =>
                event["text"]["table"] = 0x2500294au32.into(),
        Some("chat") if word(&event["text"], "table") == 0x25007c5c && matches!(
            word(&event["text"], "key"), 0x382785d1 | 0x81ebe5bb | 0xee1d47e8 | 0x9cf9a076 |
            0x0b6b893e | 0x8d4763b1 | 0x6e289969 | 0x9a8f597a | 0xfcce9d30 | 0x682099d9 | 0x928fe97c
        ) => event["text"]["table"] = 0x25001b52u32.into(),
        Some("chat") if event["format"] == "tell" => {
            let table = word(&event["text"], "table");
            let key = word(&event["text"], "key");
            let lesson = match table {
                0x2500169c => matches!(key, 0x8cf4023e | 0x8cf40232 | 0xa3031c8e),
                0x250016aa => matches!(key, 0x08e5983e | 0x2b6bfc7c | 0xf2b69daa | 0x0cecb6e5 | 0xe3800d93 | 0x19202c96 | 0x658e310e | 0x8913db98),
                0x250079ea => matches!(key, 0x6103e404 | 0x645bab5b),
                0x250016b9 => matches!(key, 0xad7154ad | 0xad7154cd | 0xad7154ed | 0xa3031c8e),
                _ => false,
            };
            if word(&event["speaker"], "table") != table ||
                !(lesson || matches!(key, 0x2ae6122c | 0x9aa212db | 0xa3033c8e | 0xa3030c8e)) {
                return;
            }
            if let Some(&(_, _, _, _, _, local)) = RINGWAY.iter().find(|&&(_, _, stock, ..)| table == 0x25000000 + stock) {
                for field in ["speaker", "text"] {
                    event[field]["table"] = (0x25000000u32 + local).into();
                }
            }
        }
        _ => {}
    }
}

fn long_id(event: &Value) -> Option<u64> {
    event["id"].as_str()?.parse().ok()
}

fn word(v:&Value,key:&str)->u32 {v[key].as_u64().unwrap_or(0) as u32}
fn long(v:&Value)->u64 {v["value"].as_str().and_then(|s|s.parse().ok()).unwrap_or(0)}
fn info(v:&Value,depth:usize)->RenderInfo {
    if depth>32{return RenderInfo::default()}
    RenderInfo {
        string_id:word(v,"key"),table_id:word(v,"table"),
        literal:v["literal"].as_str().map(|s|s.encode_utf16().collect()),
        variables:v["variables"].as_array().into_iter().flatten().map(|var|{
            let value=match word(var,"kind") {
                2=>RenderVar::Int(word(var,"value") as i32),
                3=>RenderVar::FormattedInt{value:word(var,"value") as i32,grouping:word(var,"grouping") as i32,base:word(var,"base") as u16},
                4=>RenderVar::Float{value:f64::from_bits(long(var)),precision:word(var,"precision") as u16},
                5=>RenderVar::FormattedFloat{value:f64::from_bits(long(var)),precision:word(var,"precision") as u16,grouping:word(var,"grouping") as i32,base:word(var,"base") as u16},
                6=>RenderVar::UInt(word(var,"value")),
                7=>RenderVar::FormattedUInt{value:word(var,"value"),grouping:word(var,"grouping") as i32,base:word(var,"base") as u16},
                9=>RenderVar::Info(Box::new(info(&var["text"],depth+1))),
                10=>RenderVar::LInt(long(var) as i64),
                11=>RenderVar::FormattedLInt{value:long(var) as i64,grouping:word(var,"grouping") as i32,base:word(var,"base") as u16},
                12=>RenderVar::ULInt(long(var)),
                13=>RenderVar::FormattedULInt{value:long(var),grouping:word(var,"grouping") as i32,base:word(var,"base") as u16},
                _=>RenderVar::Skipped,
            };(word(var,"key"),value)
        }).collect(),
    }
}
// Stock AC2E can serve a client using a patched Icefire archive. Only
// translate known tower tables on that pairing, preserving incoming IDs for
// consumers of the original StringInfo (and avoiding 2500164F's two uses).
fn tower_string(mut value: RenderInfo, tables: &StoreStringTables) -> RenderInfo {
    use ac2_db::StringTables;
    // A quest XP receipt carries a nested title. The Legions root points
    // to an absent private English table, while Icefire has the full entry.
    if (value.table_id, value.string_id) == (0x250007fa, 0xdaa117f4) {
        for (key, var) in &mut value.variables {
            let RenderVar::Info(title) = var else { continue };
            // These 2017 quest names have different keys, including four
            // distinct Arwic titles. Older English DATs lack the private rows.
            if *key == 0x23562d3a {
                let fallback = match (title.table_id, title.string_id) {
                    (0x250015d0, 0xd4ffffdb) => Some("Crush the Sandy Armoredillos"),
                    (0x250015d1, 0xe5f2d01a) => Some("Destroy the Tanglefoot Vermin"),
                    (0x250015d2, 0x3c76afd9) => Some("Exterminate the Green Phyntos Wasps"),
                    (0x250015d3, 0x0569009e) => Some("Put down the Carrion Shreth"),
                    (0x250009e1, 0xa8607cec) => Some("Beetle Slayer"),
                    (0x250009e3, 0xa8607cec) => Some("Wasp Bane"),
                    (0x25001556 | 0x25001578 | 0x2500155a, 0xa8607cec) => Some("Incursion"),
                    (0x250015e6, 0xa8607cec) => Some("Kill the Drudge Taskmaster"),
                    (0x250015f2, 0xa8607cec) => Some("Kill the Hive Queen"),
                    (0x250017c8, 0x3fff6be7) => Some("Stealth and Speed"),
                    (0x250017c8, 0x3fff6b29) => Some("Mucor Mushroom Experiment"),
                    (0x250017c8, 0x3fff6b27) => Some("Reedshark Crisis"),
                    (0x250017c8, 0x3fff6ba7) => Some("Fuel the Forge"),
                    (0x250017c8, 0x3fff6b2b) => Some("I Got A Customer"),
                    (0x250017c8, 0x7fff6b2b) => Some("Dye Another Day"),
                    (0x250017c8, 0xbfff6b2a) => Some("Crafting Love"),
                    (0x2500150b, 0xa8607cec) => Some("Moarsman Mania"),
                    // The XP template supplies the definite article.
                    (0x25001501, 0xa8607cec) => Some("Ancient Amulet"),
                    (0x25001503, 0xa8607cec) => Some("Burun Interdiction"),
                    (0x25001506, 0xa8607cec) => Some("Burun Punishment"),
                    (0x25001505, 0xa8607cec) => Some("Burun Orders"),
                    (0x25001716, 0xa8607cec) => Some("Punish the Glissna Nefane"),
                    (0x25001712, 0xa8607cec) => Some("Improve the Honey Crop"),
                    (0x2500170f, 0xa8607cec) => Some("Fetch Dried Flowers"),
                    (0x25001718, 0xa8607cec) => Some("Sieve of Asshmak"),
                    (0x25001707, 0xa8607cec) => Some("Who's the Bravest Warrior?"),
                    (0x25001717, 0xa8607cec) => Some("Shenua the Cunning"),
                    (0x25001819, 0xa8607cec) => Some("Revoke the Rea-Bal"),
                    (0x25001813, 0xa8607cec) => Some("Ruins of Hebian-To"),
                    (0x25001814, 0xa8607cec) => Some("Ruins of Lin"),
                    (0x25001812, 0xa8607cec) => Some("Ruins of Baishi"),
                    (0x25008af3 | 0x25001617, 0xbed0de0b) => Some("Thin the Marsh Armoredillos"),
                    (0x25008adf | 0x25001603, 0xc9e4347f) => Some("Release the Awaro-bal"),
                    (0x250013d7, 0xdc005f6c) => Some("Ranger's Best Friend - Lasher Treats"),
                    (0x250013d7, 0xdc003f6c) => Some("Ranger's Best Friend - Missing!"),
                    (0x25008af1 | 0x25001615, 0x1bb6efe0) => Some("Eliminate the Ulu Sclavus"),
                    (0x25008af2 | 0x25001616, 0xc2ca63d7) => Some("Eliminate the Faisi Sclavus"),
                    (0x25001817, 0xa8607cec) => Some("Ero-Bal Remains"),
                    (0x25001815, 0xa8607cec) => Some("Ruins of Tou-Tou"),
                    (0x25001816, 0xa8607cec) => Some("Ruins of Yanshi"),
                    (0x250013d7, 0xdc001f6c) => Some("Ranger's Best Friend - Lasher Collar"),
                    (0x25001710, 0xa8607cec) => Some("First Hivekeeper's Journal"),
                    (0x2500170e, 0xa8607cec) => Some("Exultant Sting"),
                    (0x25001782, 0xa8607cec) => Some("Helmsmithing by Chex"),
                    (0x25001785, 0xa8607cec) => Some("Spellbinding by Clackety"),
                    (0x25001791, 0xa8607cec) => Some("Weaponsmithing by Click"),
                    (0x2500144e, 0xa8607cec) => Some("Broth of Tanacha"),
                    (0x250016c8, 0xa8607cec) => Some("Mist Opal"),
                    (0x2500141f, 0xa8607cec) => Some("Lost Wish Curse of the Undead"),
                    _ => None,
                };
                if let Some(name) = fallback {
                    if !tables.table(title.table_id + 0x20000).is_some_and(|t| t.get(title.string_id).is_some()) {
                        **title = RenderInfo { literal: Some(name.encode_utf16().collect()), ..Default::default() };
                    }
                    continue;
                }
            }
            if *key == 0x23562d3a && title.string_id == 0xa8607cec &&
                matches!(title.table_id, 0x25001698 | 0x25001699 | 0x250016ad | 0x250016b7 | 0x250079e0 | 0x250016a8 | 0x250016a6 | 0x250016d0 | 0x250016d1 | 0x250016a4 | 0x250016a7 | 0x250016df | 0x250016e2 | 0x25000f8e) {
                let (patched, name) = match title.table_id {
                    0x250016d0 => (0x2500146e, "Old Cragstone Excavation"),
                    0x250016d1 => (0x250014c6, "Isle of Tears Drudge Fort"),
                    0x250016a4 => (0x25001806, "Drudge Potion Raid"),
                    0x250016a7 => (0x2500180b, "Seek out Dantry the Warder"),
                    0x250016e2 => (0x25001809, "Seek the Drudge Counselors"),
                    0x25000f8e => (0x250017bd, "The Slavetaker's Head"),
                    0x250016df => (0x25001804, "The Illuminated Manuscript"),
                    0x250016a8 => (0x2500180c, "The Warder Scout's Notebook"),
                    0x250016a6 => (0x2500180a, "Seek the Warder Captain"),
                    0x250079e0 => (0x25001527, "Pumping Iron"),
                    0x250016b7 => (0x25001493, "Drudge Outcast Camp Quest"),
                    0x250016ad => (0x250014b4, "Kehan Windmill Quest"),
                    0x25001699 => (0x2500140a, "Find the Miller of Kehan"),
                    _ => (0x25001409, "Arwic Mines and Crafting Quest"),
                };
                if tables.table(patched + 0x20000).is_some_and(|t| t.get(title.string_id).is_some()) {
                    title.table_id = patched;
                } else if !tables.table(title.table_id + 0x20000).is_some_and(|t| t.get(title.string_id).is_some()) {
                    **title = RenderInfo {
                        literal: Some(name.encode_utf16().collect()),
                        ..Default::default()
                    };
                }
                continue;
            }
            if *key == 0x23562d3a && title.string_id == 0xa8607cec
                && (0x25000a7e..=0x25000a80).contains(&title.table_id)
                && !tables.table(title.table_id + 0x20000).is_some_and(|t| t.get(title.string_id).is_some()) {
                let index = (title.table_id - 0x25000a7e) as usize;
                let name = ["Arwic", "Esper", "Lost Wish"][index];
                **title = RenderInfo {
                    literal: Some(format!("{name} Obelisk Search").encode_utf16().collect()),
                    ..Default::default()
                };
                continue;
            }
            if *key != 0x23562d3a || title.table_id != 0x250084f8 || title.string_id != 0xa8607cec {
                continue;
            }
            if tables.table(0x2502164f).is_some_and(|t| t.get(title.string_id).is_some()) {
                title.table_id = 0x2500164f;
            } else if !tables.table(0x250284f8).is_some_and(|t| t.get(title.string_id).is_some()) {
                **title = RenderInfo {
                    literal: Some("Return From The Sundered Lands".encode_utf16().collect()),
                    ..Default::default()
                };
            }
        }
    }
    let target = match (value.table_id, value.string_id) {
        (0x250084cf..=0x250084d3, _) => value.table_id - 0x250084cf + 0x250029b5,
        (0x2500163e..=0x25001647, 0x6c459364) => value.table_id - 0x2500163e + 0x25002887,
        (0x2500169e, 0x6c459364) => 0x25002891,
        (0x2500164f, 0x63691d8f | 0x2824fd4c) => 0x25002886,
        (0x250014be, 0xdebef74e | 0xf016863c) => 0x250018a3,
        (0x25000cf0, 0x65fdd6b3) => 0x25001040,
        _ => return value,
    };
    if tables.table(0x250029b5).is_some_and(|t| t.get(0x29d5cc4e).is_some())
        && tables.table(target).is_some_and(|t| t.get(value.string_id).is_some())
    {
        value.table_id = target;
    }
    value
}

fn visit(v:&mut Value,tables:&StoreStringTables,depth:usize){
    if depth>40{return}
    if v.get("table").is_some() && v.get("key").is_some() && v.get("variables").is_some(){
        // Failed/missing tables retain their original data for the UI fallback;
        // never replace a valid message with a native diagnostic string.
        if let Ok(text)=ac2_db::inq_string(tables,&tower_string(info(v,0), tables),false){
            v["resolved"]=Value::String(String::from_utf16_lossy(&text));
        }
    }else{match v{
        Value::Object(fields)=>for child in fields.values_mut(){visit(child,tables,depth+1)},
        Value::Array(items)=>for child in items {visit(child,tables,depth+1)},
        _=>(),
    }}
}

#[cfg(test)]mod tests{
    use super::*;
    use ac2_net::protocol::{StringInfo,StringVariable};
    #[test]fn native_variables_preserve_signed_unsigned_float_and_nested_data(){
        let s=StringInfo{variables:vec![
            (1,StringVariable::Word{kind:2,value:(-7i32) as u32}),
            (2,StringVariable::Long{kind:12,value:u64::MAX}),
            (3,StringVariable::LongShort{value:12.25f64.to_bits(),c:2}),
            (4,StringVariable::Nested(Box::new(StringInfo{literal:Some("Drudge".into()),..Default::default()}))),
        ],..Default::default()};
        let result=info(&crate::events::string(&s),0);
        assert_eq!(result.variables,vec![(1,RenderVar::Int(-7)),(2,RenderVar::ULInt(u64::MAX)),
            (3,RenderVar::Float{value:12.25,precision:2}),
            (4,RenderVar::Info(Box::new(RenderInfo{literal:Some("Drudge".encode_utf16().collect()),..Default::default()})))]);
    }
    #[test]
    #[ignore="Requires AC2_LOCALIZATION_DAT pointing to a stock or Icefire installation"]
    fn selected_dat_renders_native_tell_receipt_and_emote() {
        let renderer = Localization::load(&std::env::var("AC2_LOCALIZATION_DAT").unwrap());
        for (key, name_var, text_var, body, expected) in [
            (0x47b869af, 0x1c069478, 0x9b4e3800, "Hello, Ω!", "You tell Other Player, \"Hello, Ω!\""),
            (0x9222ab42, 0x9d066c50, 0x2b367d48, "waves hello", "Other Player waves hello"),
        ] {
            let nested = |value: &str| StringVariable::Nested(Box::new(StringInfo {
                literal: Some(value.to_owned()), ..Default::default()
            }));
            let info = StringInfo { table_id: 0x25000002, string_id: key,
                variables: vec![(name_var,nested("Other Player")), (text_var,nested(body))], ..Default::default() };
            let line = renderer.event(crate::events::string(&info));
            assert_eq!(line["resolved"].as_str().map(str::trim_end), Some(expected));
        }
    }

    #[test]
    #[ignore = "Requires AC2_LOCALIZATION_DAT pointing to a stock or Icefire installation"]
    fn tower_dialogue_uses_the_selected_dats_tables_and_player_gender() {
        use ac2_db::StringTables;
        let renderer = Localization::load(&std::env::var("AC2_LOCALIZATION_DAT").unwrap());
        let tables = renderer.0.as_ref().unwrap();
        let icefire = tables.table(0x250029b5).is_some_and(|t| t.get(0x29d5cc4e).is_some());
        let base = if icefire { 0x250029b5 } else { 0x250084cf };
        let render = |table_id, string_id, variables| {
            let s = StringInfo { table_id, string_id, variables, ..Default::default() };
            let line = renderer.event(crate::events::string(&s));
            line["resolved"].as_str().unwrap_or_else(|| panic!("Missing {table_id:08x}/{string_id:08x}")).to_owned()
        };
        for (male, title) in [(true,"master"), (false,"mistress")] {
            let tagged = ac2_db::apply_meta_tags_to_name(&"Vale".encode_utf16().collect::<Vec<_>>(), male);
            let name = StringVariable::Nested(Box::new(StringInfo {
                literal: Some(String::from_utf16(&tagged).unwrap()), ..Default::default()
            }));
            for (offset, key, hint) in [
                (0, 0x29d5cc4e, "Servitor Bester"),
                (1, 0x98a44633, "Servitor Calatin"),
                (2, 0x98a44633, "Servitor Devlin"),
                (3, 0x86a0560a, "potions"),
                (2, 0x42e60a37, "nothing"),
                (3, 0x01a0a3d3, "new Eye"),
                (3, 0x1e699d43, "not a new Eye"),
                (3, 0x468d3f04, "given me enough"),
                (3, 0xd37b968a, "Sundering Glyph"),
                (3, 0xbd799d64, "Vault"),
                (4, 0x466b19fd, "Menhir Shard"),
            ] {
                let line = render(base + offset, key, vec![(0x15b20d98, name.clone())]);
                assert_eq!(render(0x250084cf + offset, key, vec![(0x15b20d98, name.clone())]), line);
                assert!(line.contains(hint) && line.to_lowercase().contains(title), "{line}");
                if offset == 0 || offset == 4 { assert!(line.contains("Vale"), "{line}"); }
            }
        }
        for (stock, patched, key, hint) in [
            (0x250084cb, 0x25001fde, 0xa8607cec, "Crystalline Eye"),
            (0x250084cc, 0x25001fdf, 0xa8607cec, "Olthoi Grub's Heart"),
            (0x250084e9, 0x25001ac6, 0xa8607cec, "Sundering Glyph"),
            (0x2500885b, 0x25002693, 0xa8607cec, "Weakened Olthoi Grub"),
            (0x2500885c, 0x25002694, 0xa8607cec, "Newborn Olthoi Worker"),
            (0x2500158c, 0x25001b44, 0xe9b15f86, "Vault of the Sundering"),
            (0x25001572, 0x25001b46, 0x1fc1451b, "Free Yalaini"),
        ] {
            let line = render(if icefire { patched } else { stock }, key, vec![]);
            assert!(line.contains(hint), "{line}");
        }
    }

    #[test]
    #[ignore="Requires AC2_LOCALIZATION_DAT pointing to a stock or Icefire installation"]
    fn selected_dat_renders_chat_and_numeric_examination_variables(){
        use ac2_db::StringTables;
        let renderer=Localization::load(&std::env::var("AC2_LOCALIZATION_DAT").unwrap());
        let tables=renderer.0.as_ref().expect("Load selected DAT string tables");
        let mut checked=false;let mut speech_checked=false;
        for did in tables.store().dataset().ids_in_range(ac2_dat::DatFileKind::Local,ac2_db::STRING_TABLE_FIRST,ac2_db::STRING_TABLE_LAST) {
            let Some(table)=tables.table(did) else {continue};
            if table.get(0xd85e9379).is_some(){
                let speech=StringInfo {table_id:did,string_id:0xd85e9379,variables:vec![
                    (0x9b4e3800,StringVariable::Nested(Box::new(StringInfo{literal:Some("Hello, Dereth!".into()),..Default::default()})))
                ],..Default::default()};
                let out=renderer.event(crate::events::string(&speech));
                assert_eq!(out["resolved"].as_str().map(str::trim_end),Some("You say, \"Hello, Dereth!\""));speech_checked=true;
            }
            for (key,entry) in &table.strings {
                if !entry.text().contains("coin") || entry.variables.len()!=1{continue}
                let value=StringInfo {table_id:did,string_id:*key,variables:entry.variables.iter()
                    .map(|id|(*id,StringVariable::Word{kind:6,value:27})).collect(),..Default::default()};
                let out=renderer.event(crate::events::string(&value));
                let rendered=out["resolved"].as_str().unwrap_or_else(||panic!("Resolve actual value template {did:08x}/{key:08x}: {}",entry.text()));
                assert!(rendered.contains("27"),"{rendered}");checked=true;
            }
        }
        assert!(checked,"No native numeric item-value template tested");
        assert!(speech_checked,"No native speech template tested");
    }
}
