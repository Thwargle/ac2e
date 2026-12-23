// SPDX-License-Identifier: AGPL-3.0-only
//! WM_Quest scene playback. The client returns the scene list to the server
//! when gmStoryUI finishes playback (including a player skip).
use ac2_net::protocol::{
    pack_values, unpack_values, ClientEvent, GmSceneInfo, NativeObject, PackValue, ServerEvent,
};
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct StoryScenes {
    pending: Option<Vec<GmSceneInfo>>,
}

impl StoryScenes {
    pub(crate) fn receive(&mut self, event: &ServerEvent) -> Option<Value> {
        let ServerEvent::Interp {
            function: 0x82130021,
            arguments,
            object: None,
        } = event
        else {
            return None;
        };
        let decoded = unpack_values(arguments);
        let scenes = match decoded.as_deref() {
            Ok([item]) => match item.as_native() {
                Some(NativeObject::GmSceneInfoList(scenes)) => Some(scenes),
                _ => None,
            },
            _ => None,
        };
        let Some(scenes) = scenes.filter(|list| !list.is_empty()) else {
            return Some(json!({"event":"error","message":"Invalid native story scene list"}));
        };
        let rows: Vec<_> = scenes.iter().map(|scene| {
            let frames: Vec<_> = scene.keyframes.iter().map(|frame| json!({
                "number":frame.frame_num, "duration":frame.duration,
                "video":frame.video_fragment, "audio":frame.audio_fragment,
                "voice":frame.voice_fragment, "text":crate::events::string(&frame.text_fragment),
                "movie":frame.movie_fragment_filename, "tracks":frame.defined_tracks,
            })).collect();
            json!({"id":scene.id,"name":crate::events::string(&scene.name),"act":scene.act_id,
                "number":scene.scene_num,"hidden":scene.is_hidden!=0,"playable":scene.is_playable!=0,"frames":frames})
        }).collect();
        self.pending = Some(scenes.clone());
        Some(json!({"event":"story_scenes","scenes":rows}))
    }

    pub(crate) fn finished(&self, id: u32) -> Option<ClientEvent> {
        let scenes = self.pending.as_ref()?;
        if scenes.first()?.id != id {
            return None;
        }
        Some(ClientEvent::Interp {
            function: 0x82130013,
            arguments: pack_values(&[PackValue::native(NativeObject::GmSceneInfoList(
                scenes.clone(),
            ))]),
            encrypted: false,
        })
    }

    pub(crate) fn clear(&mut self) {
        self.pending = None;
    }
}

// Icefire renumbered the artwork and localization tables. Bind by scene,
// frame and caption identity. Only the presentation copy is changed. The
// original native list above is retained for PlayScenesDone.
struct Expansion {
    id: u32,
    name: u32,
    count: usize,
    voices: [u32; 2],
}

const ESPER: u32 = 0x4000000b;
const EXPANSIONS: [Expansion; 3] = [
    Expansion { id: ESPER, name: 0xd41385e2, count: 15, voices: [0x2c000168, 0x2c00018b] },
    Expansion { id: 0x40000067, name: 0xdebef74e, count: 33, voices: [0x2c00044c, 0x2c000191] },
    Expansion { id: 0x40000068, name: 0xf016863c, count: 25, voices: [0x2c00044d, 0x2c000192] },
];

fn expansion_frames<'a>(event: &'a mut Value, spec: &'static Expansion) -> impl Iterator<Item = &'a mut Value> {
    event["scenes"].as_array_mut().into_iter().flatten()
        .filter(move |s| s["id"] == spec.id && s["name"]["key"] == spec.name)
        .filter_map(|s| s["frames"].as_array_mut())
        .filter(move |frames| frames.len() == spec.count)
        .flatten()
}

pub(crate) fn local_artwork(event: &mut Value, data: &ac2_dat::DatDataset) {
    for spec in &EXPANSIONS {
        let mut frames = expansion_frames(event, spec).peekable();
        if frames.peek().is_none() { continue; }
        let Ok(Some(master)) = data.read_packed(ac2_dat::DatFileKind::Portal, if spec.id == ESPER {0x70001a86} else {0x70001a87}) else { return };
        let words: Vec<_> = master.chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        let Some(start) = words.windows(3).position(|w| w == [0xffff00a3, spec.id, spec.name]) else { continue };
        let Some(scene) = words.get(start+1..start+10+spec.count*12) else { continue };
        if scene[8] as usize != spec.count || !(if spec.id == ESPER {scene[2] == 0x25000a57} else {matches!(scene[2], 0x250014be | 0x250018a3)}) { continue; }
        for frame in frames {
            let Some(n) = frame["number"].as_u64().filter(|&n| n > 0 && n <= spec.count as u64) else { continue };
            let offset = 9 + (n as usize - 1) * 12;
            let local = &scene[offset..offset+12];
            // Esper begins with a voice and picture but no text. Two later
            // captions hold the previous picture. Preserve those track masks.
            let caption = local[11] & 16 != 0;
            if local[0] == scene[0] && local[1] as u64 == n && local[4] >> 24 == 0x41
                && frame["tracks"] == local[11] && frame["video"] != 0
                && (!caption || (frame["text"]["key"] == local[7] && local[8] == scene[2]))
            {
                frame["video"] = local[4].into();
                if spec.voices.contains(&local[6]) && spec.voices.iter().any(|&id| frame["voice"] == id) {
                    frame["voice"] = local[6].into();
                }
                if caption { frame["text"]["table"] = local[8].into(); }
            }
        }
    }
}

// Some English installs lack the private strings referenced by the main
// table. Keep native text where present, with short summaries for missing lines.
pub(crate) fn missing_subtitles(event: &mut Value) {
    for spec in &EXPANSIONS {
        for frame in expansion_frames(event, spec) {
            fallback_caption(&mut frame["text"]);
        }
    }
}

fn fallback_caption(text: &mut Value) {
    if text["literal"].is_string() || text["resolved"].as_str().is_some_and(|s| !s.trim().is_empty()) {
        return;
    }
    let Some(key) = text["key"].as_u64() else { return };
    let caption = match key {
        0xc96e8b33 => "After the Sundering, the Gurog and the Lugians kept an uneasy peace for decades.",
        0xc9688b33 => "At last the truce broke.",
        0xc96a8b33 => "The Lugians made their stand on the slopes of Linvak Tukal.",
        0xc9658b33 => "They had beaten such odds before. This time the Gurog were stronger.",
        0x40bcc81e => "Dark power sustained the Gurog. On the fifth day, they won.",
        0x40bcca1e => "Blood ran down the mountain.",
        0x40bccc1e => "The Lugian chanters remember that defeat in song.",
        0x40bcce1e => "Why did Linvak fall so swiftly? What gave the Gurog their strength?",
        0x40bcc01e => "Who stood cloaked above the field, laughing at the slaughter?",
        0xed6888ed | 0xe5fa82b6 => "",
        0xed6b88ed => "A champion has come to ask for a blessing.",
        0x64ba69c0 => "You have my blessing.",
        0x64ba6fc0 => "The stars predict great deeds for you.",
        0xed6a88ed => "Do you think all Drudges are alike?",
        0x64bb69c0 => "Each of us has a talent.",
        0x64bb6fc0 => "Some prefer their teeth.",
        0x64bb6dc0 => "Some sneak up with a blade.",
        0x64bb63c0 => "Some prefer fire.",
        0x64bb61c0 => "Each believes their own way is best.",
        0xed6d88ed => "Would a Biter take a bite out of a Slinker?",
        0x64bc69c0 => "Would a Slinker turn a blade on a Burner?",
        0x64bc6fc0 => "Would a Burner set the whole lot ablaze?",
        0xed6c88ed => "Certainly!",
        0x64bd69c0 => "Drudges please themselves.",
        0x64bd6fc0 => "Even our own rules rarely last.",
        0x64bd6dc0 => "We answer to nobody.",
        0x64bd63c0 => "Neither do you.",
        0xed6f88ed => "Let the world see what a Drudge can do.",
        0x64be69c0 => "A plank and a nail will do nicely.",
        0xed6e88ed => "Find something to whack!",
        0x64bf69c0 => "So say the stars.",
        0xe5fa82ba => "Darkness gathers over Dereth.",
        0xe5fa82be => "Few remain to defend the Light.",
        0x614ca5f9 => "I remember a different world.",
        0xe5fa82a2 => "A thousand years ago the Empyreans ruled here.",
        0xe5fa82a6 => "Yalain held dominion over the seas.",
        0x614ca5e1 => "We defeated the Hopeslayer.",
        0x794ca5e1 => "After the Undead fell, we believed ourselves invincible.",
        0xe5fa82aa => "Our emperor ordered us to open a forbidden portal.",
        0x614ca5ed => "The Olthoi poured through.",
        0xe5fa82ae => "Even our greatest spells failed us.",
        0x614ca5e9 => "We lost our heroes, our homes and the Light.",
        0xe5fa8292 => "Asheron saved a few survivors.",
        0xe5fa8296 => "His magic divided the world.",
        0x614ca5d1 => "We fled to the Sundered Lands, leaving the war behind.",
        0x794ca5d1 => "We were wrong.",
        0xe94ca5f3 => "We have awakened again.",
        0x6645c9bd => "Who summoned us to Auberean?",
        0x6675c9bd => "What awaits us among the ruins?",
        0xe14ca5f3 => "Asheron might have answered.",
        0x6e45c9bd => "Asheron might have answered, but he has vanished.",
        0x6e75c9bd => "Today we call ourselves the Free Yalaini.",
        0x6e65c9bd => "We choose our own future.",
        _ => return,
    };
    text["resolved"] = caption.into();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac2_net::protocol::{GmKeyframe, StringInfo};

    fn play(arguments: Vec<u8>) -> ServerEvent {
        ServerEvent::Interp {
            function: 0x82130021,
            arguments,
            object: None,
        }
    }

    #[test]
    fn ordered_scenes_keep_native_tracks_and_completion_uses_the_presented_list() {
        let frame = GmKeyframe {
            scene_id: 17,
            frame_num: 0,
            duration: -1.0,
            video_fragment: 23,
            audio_fragment: 0,
            voice_fragment: 8,
            text_fragment: StringInfo::default(),
            movie_fragment_filename: String::new(),
            defined_tracks: 21,
        };
        let scene = GmSceneInfo {
            id: 17,
            name: StringInfo::default(),
            act_id: 9,
            scene_num: 2,
            is_hidden: 0,
            is_playable: 1,
            keyframes: vec![frame],
        };
        let args = pack_values(&[PackValue::native(NativeObject::GmSceneInfoList(vec![
            scene.clone(),
            GmSceneInfo { id: 18, ..scene },
        ]))]);
        let mut playback = StoryScenes::default();
        let display = playback.receive(&play(args.clone())).unwrap();
        assert_eq!(display["scenes"][1]["id"], 18);
        assert_eq!(display["scenes"][0]["frames"][0]["tracks"], 21);
        assert_eq!(display["scenes"][0]["frames"][0]["duration"], -1.0);
        assert!(playback.finished(18).is_none());
        assert_eq!(
            playback.finished(17),
            Some(ClientEvent::Interp {
                function: 0x82130013,
                arguments: args,
                encrypted: false
            })
        );
        playback.clear();
        assert!(playback.finished(17).is_none());
        assert_eq!(
            playback.receive(&play(vec![5, 0, 0, 0])).unwrap()["event"],
            "error"
        );
        assert!(playback.finished(17).is_none());
    }

    #[test]
    #[ignore = "Set AC2_MENHIR_CAPTURE_DIR to the directory containing the reassembled retail play and completion messages"]
    fn replay_all_three_racial_training_exits() {
        let path = std::path::PathBuf::from(std::env::var_os("AC2_MENHIR_CAPTURE_DIR").unwrap());
        for race in ["human", "lugian", "tumerok"] {
            let trace = std::fs::read(path.join(format!("menhir-travel-{race}.wire"))).unwrap();
            let expected = std::fs::read(path.join(format!("menhir-done-{race}.wire"))).unwrap();
            let mut events = crate::events::SelectionReturn::default();
            let mut playback = StoryScenes::default();
            let mut output = Vec::new();
            let mut bytes = trace.as_slice();
            while !bytes.is_empty() {
                let length = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                let event = ServerEvent::decode(
                    &bytes[4..4 + length],
                    ac2_net::protocol::Build::Legions7160,
                )
                .unwrap();
                if let Some(scene) = playback.receive(&event) {
                    output.push(scene);
                } else {
                    output.extend(events.convert(event));
                }
                bytes = &bytes[4 + length..];
            }
            assert_eq!(output[0]["event"], "story_scenes", "{race}: {output:?}");
            let scene = &output[0]["scenes"][0];
            assert_eq!(scene["id"], 0x40000021u32);
            assert_eq!(scene["act"], 0x40000008u32);
            assert_eq!(scene["frames"].as_array().unwrap().len(), 19);
            let fields = |event: &str, key: &str| {
                output
                    .iter()
                    .filter(|v| v["event"] == event)
                    .map(|v| v[key].clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                fields("portal_space", "active"),
                [json!(true), json!(false)]
            );
            assert_eq!(
                fields("fx", "fx"),
                [
                    json!(0x4100000fu32),
                    json!(0x8100028eu32),
                    json!(0x410004fau32),
                    json!(0x41000010u32)
                ]
            );
            let cells = fields("position", "cell");
            let expected_cell = match race {
                "human" => 0x74ba0008u32,
                "lugian" => 0x6cb90034u32,
                _ => 0x8db70024u32,
            };
            assert_eq!(cells.len(), 2);
            assert_ne!(cells[0], cells[1]);
            assert_eq!(cells[1], expected_cell);
            let (queue, done) = playback.finished(0x40000021).unwrap().encode();
            assert_eq!(queue, 3);
            // The sender allocates its own VM heap reference when echoing the list.
            assert_eq!(expected[..20], done[..20]);
            assert_eq!(expected[24..], done[24..]);
        }
    }
}
