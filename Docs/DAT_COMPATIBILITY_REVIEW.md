# DAT compatibility and gameplay readiness

Reviewed November 13–14, 2026 using the installed Legions archives, the locally patched
Icefire snapshot, the client runtime decoders, AC2E content validators, and the
available retail decompile. Neither the archives nor player saves were modified.
No live Icefire connection was made for this review.

**The client and AC2E are not yet complete retail implementations.** Every indexed
archive record was readable; all animation graphs now load, including the eight
previously unsupported procedural-controller graphs.
The server loads its implemented content successfully; that does not establish
complete skill execution, quest progression, population, or multiplayer behavior.

## Measured archive support

The stock set is `Asheron's Call 2 - Legions/`. The Icefire set is the saved
server-data snapshot `revision-1794449780219139600`, including the previously
downloaded portal revisions 138–139 and English revisions 10–11. Counts below
include records in each archive separately, including high-resolution overrides.

- **Stock:** 287,445 records across five archives, all readable; 39,762 texture
  surfaces decoded to pixels without rejection; 65,025 terrain records decoded.
- **Icefire:** 281,198 records across five archives, all readable; 39,940 texture
  surfaces decoded to pixels without rejection; 65,024 terrain records decoded.
- Both sets decode all 14 native UI layouts. Stock decodes 1,729 particle
  descriptors; Icefire decodes 1,560. The sampled environment, hidden-helper,
  body-texture and high-resolution fallback checks pass for both sets.
- Stock decodes 2,465 setups, 4,501 geometry records, 6,504 visual descriptions,
  and 1,136 appearance tables. Icefire decodes 2,473 setups, 4,302 geometry
  records, 6,615 visual descriptions, and 1,186 appearance tables.
- Stock decodes 130 material templates and 2,401 instances. Its projected
  framebuffer template `2B000065` and instance `31000323` sample the opaque
  scene through the authored camera-space UV transform and second-stage
  opacity mask. Icefire decodes 122 templates and 2,348 instances. Every
  runtime-selected material layer in both sets has a supported rendering path.
  Both profiles use the high-detail anisotropic lookup from `2B000051` for
  five material instances. Stock also includes this technique in `2B000083`.
  These passes generate the two lookup coordinates at each vertex from the
  surface normal, view direction and directional light, then interpolate them
  across the surface. A material which ignores the sun uses the view direction.
  Stock still contains 35 alternate pixel-shader 1.1 passes and Icefire has 34.
  Retail class-2 hardware enables 28 stock and 27 Icefire passes on high
  detail, and seven in each profile on medium detail. None applies on low.
  The Unreal selector uses a supported authored technique for these materials
  independently of Unreal graphics quality. The remaining passes require the
  native pixel program and its vertex outputs. Common bump-mapped programs
  also require native tangent frames that the procedural mesh path discards.
- Texture loading preserves the supplied DAT mip levels, including levels from
  different archives in the same chain. Missing levels are generated between or
  below them. The stock distribution contains 4,353 multilevel texture records
  and Icefire contains 4,299. Material instances inherit the template's texture,
  tint, alpha, UV transforms and addressing defaults before applying overrides.
- All 22 stock and 23 Icefire FX scripts decode after the pre-roll fix below.

These are parser and focused runtime checks. They do not establish correct
appearance for every asset, complete cross-reference resolution, correct
collision along every route, or native behavior for every decoded UI control.
Asset prefixes are interpreted within their dataset: `41xxxxxx` in a cell
archive is a location, not a texture surface.

## Decompiled-client comparison, 2026-11-13

The available `decompiled-admin7148.zip`, `decompiled-legions7160.zip` and
`decompiled-client0930.zip` bundles were compared with the bridge and Unreal
handlers. Bundle names identify the sources; they do not certify compatibility
with every version of a remote server. The read-only AC2_Rusted reference also
supplies recovered protocol structures. The GUN wrapper is available, but the
original GUN DLL and Icefire server source are not.

This pass corrected these concrete differences:

- `ECM_Physics::RecvEvt_DoFX_Private` / `CPhysicsObj::DoFX_Private`: the native
  event has no object address and plays each supplied FX on the current player
  at scalar 1. The bridge previously discarded the event. It now forwards it,
  and Unreal resolves its player target while still rejecting stale addressed
  events.
- `CBaseQualities::UnPack`: PlayerDesc now forwards all ten decoded quality
  tables through the same conversion as subsequent updates. Previously only
  integers, floats and long integers survived the initial snapshot. Shared
  skill-recovery timestamps now arrive at login, private object updates resolve
  to the local player, 64-bit IDs remain exact, and non-finite numeric values
  are rejected. This is transport coverage, not implementation of every property.
- `ModeTracker::ReleaseBehavior` and `BehaviorTracker::StopLayer`: releasing an
  existing action is distinct from starting its optional replacement. The
  bridge preserves that order and the original behavior ID. Unreal releases
  the existing hold without restarting it and stops only the addressed native
  layer. Both operations validate incarnation stamps and preserve corpse poses.
- `BehaviorTracker::DoBehavior`, `BehaviorTrack::Update` and
  `ReleaseBehavior`: the global character template selects hold behaviors.
  The body motion map supplies the clip's normalized loop bounds. Playback
  crosses the intro once, repeats that interval and finishes from the current
  phase when released. The skill presentation signals completion after the
  requested repeat count while the track continues to play. The stock and
  Icefire starter matrices both use a 0.01–0.99 loop for Human, Lugian and
  Tumerok Recall charges and a 0–0.99 loop for Drudge and Empyrean.
- `SkyObject::StreamPack` / `CDayDesc::GetSky`: `obj_name` is a local replacement
  key, not a global sun/moon enum. Across all inspected day records the stock
  sun/moon keys are 6/5, while Icefire uses 5/7 and adds other sky objects.
  Lighting now resolves their role from the base celestial graphics
  `04000023`/`040000B6`, preserving replacements and ignoring fully transparent
  objects. Unrecognized sky content retains the authored light-key direction.
  Quarter-hour checks cover the entire day against the rendered mesh centers.
- AC2E GUN presence updates now retain the latest game-world snapshot while the
  social service is busy, instead of silently losing login/logout changes when
  its state lock is held. The service retries delivery; the TCP integration test
  deliberately holds that lock during both presence transitions.

### December 16 client parity review

This pass used the local Legions installation and Icefire server data
`revision-1796681563767140300`. The archive counts at the top of the page
describe the older snapshot identified there. This is a development build.

Both installed profiles passed all 130 UE 5.9 data, login, network and retail
tests, including the ten creation defaults generated by RetailProbe for each
installation. All 22 rendering tests and four additional D3D12 HUD checks
passed per profile. The HUD checks repeat four of the data tests with rendering
enabled. Icefire's inventory test deliberately exercises error diagnostics.
The Rust bridge passed 98 default tests, all 20 optional checks in the Icefire
run and the 17 applicable checks in the Legions run. The optional checks include
historical recordings shared between the runs.

- **Target selection.** The two default keymaps agree with Admin 7148
  `gmSelectionUI::Select` at `00423DA0`. L (`41000028`) restores the previous
  selection and K (`4100002A`) selects the most recent hostile attacker.
  Existing custom bindings win on upgrade. Neither key initiates combat.
- **Animation and movement.** The client reads slider ownership from
  `2F000000`, preserves instance-specific tracks across visual changes and
  uses constant-rate ramps. Snapshots carry velocity while individual
  `DoSlider` commands carry time. The color and opacity channels modulate
  the existing appearance. Local targeted impulses use the 3D distance,
  falloff and independent lift from `CPhysicsObj::AddTargetedImpulse`
  (`004E33D0`). Hover overrides reset at -1.
- **Movement terrain.** Each profile references 59 physics materials from
  its land, road and water definitions. The client reads `40000036` from
  the matching physics material. Land uses the nearest vertex and its slope
  band. `CLandBlock::OnRoad` (`004883D0`) also determines where scenery
  must leave road space clear. Water temporarily takes precedence per
  `CCollisionManager::UpdateWaterTerrain` (`004F6940`). Road 3 uses
  `37000037` on Icefire and `3700001F` on Legions. Both resolve to
  `81000039`. Room property `4000005F` is scoped to each cell. Room
  `0AFC0110` uses `37000045` on Icefire and `37000042` on Legions, which
  both resolve to `81000011`. The footstep sound index remains separate.
  A read-only scan checked the entity link count before the cell property
  collection. Every count was zero. Icefire supplied a material for 21,869
  of 54,501 cells and Legions for 24,201 of 57,984 cells. Each used 27
  distinct room material IDs. The parser leaves unsupported nonempty link
  lists alone.
- **Approach.** The bridge retains stamps and order across start and stop
  messages. The client supports position paths, local offsets, turning,
  failure distance, slowing and manual cancellation. The Scout test keeps
  the original pair of messages with the same move stamp. With cylinder
  distance enabled, `Position::cylinder_distance` (`006200F0`) accounts for
  both radii and the lower object's height. The two archives contain 4,938
  setups in total. All have finite, nonnegative dimensions after their
  sphere lists. Both dimensions use visual and instance Z scale. Physics
  placement continues to use the Unreal capsule.
- **Behavior FX.** Attached effects start with a successful animation.
  Script cues follow that track's rate and hold range. Replacement, explicit
  cancellation and completion clean up owned effects. The tests exercise
  an interrupted script and a blade trail on an actual avatar.
- **Player data.** A private description retains the package table and
  embedded metadata. A name, entity or icon can fill an incomplete player
  object without replacing its world pose or instance. Session teardown
  clears this state.
- **World presentation.** Light rain uses the full input range from
  `LScapeRender::UpdateRain` (`00554DE0`). The local shelter test stops at
  the top of the particle volume. The fixed melee test now finds supported
  positions with line of sight before attempting damage. Both archives
  contain dungeon `0AFC0110` with all 69 room transforms matching Legions
  block `5960`. Mirrored solid geometry uses a mirrored collision cook.
  A type `40000002` record with class `17A` and property `4100001E`
  describes a server generator. The renderer leaves it out of static
  scenery and waits for the server to create the spawned objects.
- **Grass shadows.** Grass bounds allow 75 cm of horizontal deflection and
  15 cm of vertical movement in world space. A thin card no longer multiplies
  the width of the whole batch. The D3D12 foliage test checks a flat card,
  a 20 m batch and the contact response.
- **Terrain shadows.** The original terrain triangles supply the collision
  and shadow draw. Tiled material sections render the ground and receive
  shadows. At 1600×900, the Lost Wish caster comparison measured 7,733 / 1,884
  darkened pixels before / after camera movement on Icefire and 4,926 / 1,359
  on Legions. Both exceeded the 100-pixel threshold in both views.
- **World and map checks.** Both profiles completed the rendered gameplay
  route starting at 5667 and C654 with a two-block streaming radius. The route
  checks rain, combat, block travel, swimming, dungeon traversal, five moving
  creature species and native FX. Named Shreth and Reedshark previews use the
  shared animated parent models. Both map runs passed after waiting for the
  portal arrival animation to release input before checking movement.
  After the room parser change, the Icefire C654 and Legions 5667 runs
  checked land, water `8100000C` and room `81000011` in sequence. All three
  checks passed on both runs.

#### Follow-up on specialized skills, animation transitions and FX

The reference for this pass was the local Admin 7148 decompile and the
installed Icefire and Legions script libraries. All checks ran offline.

- **Skill reactions.** `StoryManager::DoStoryHook` (`00514FF0`) calls
  `ggmCWInterface::CallIFun_GetFXAndBehaviorInformationFromWsl` (`0045A140`,
  IFun `00B400BF`). The retained script bodies are at `BD860` on Icefire
  and `B9A2C` on Legions. Each selects the same five AttackHook fields by
  result. The table gives zero-based offsets. An unknown result adds no
  scripted reaction.

  | Result | Attacker FX | Target FX | Held item FX | Target behavior | Held item behavior |
  | --- | ---: | ---: | ---: | ---: | ---: |
  | `40000008` | 18 | 15 | 27 | 29 | 7 |
  | `4000000B` | 28 | 20 | 9 | 14 | 26 |
  | `40000009` | 5 | 30 | 4 | 8 | 25 |

  To inspect the getters use RetailProbe with `--code Player+ AttackHook+`.
  The bridge retains hook order and result codes in local JSON. The wire
  format is unchanged. A victim-only health update without an animation,
  hook index or implement still updates damage and last-attacker state
  without restarting the cast. Slithering Flames (`65`) has a windup and
  two separate missile hooks. Those hooks resolve to `470004C2` on Icefire
  and `47000D10` on Legions.
- **Callback lifetime.** `HandleAnimHook` (`005154B0`) and
  `HandleBehaviorDone` (`005154F0`) use the driver's animation progression.
  The client counts actual key crossings, including holds. Natural completion
  and replacing a story flush pending cues. Cancelling or replacing the
  underlying action drops its callbacks. Instance checks protect reused
  object IDs. Sustained action effects are released at track termination
  following `TriggerUpdate::OnTrackTerminated` (`006894D0`).
- **Transitions.** `BehaviorTable::GetNextTransitionAlongModePath`
  (`00684B00`) and `ModeTracker::StartTransitioning` (`0068B1D0`) use the
  ordered mode graph and a per-edge ramp, behavior and start/stop effect.
  Both profiles have 594 transition records. Examples include avatar hover
  (`4100000F`, effect `8100026C`), ground/water entry and exit
  (`810000E1` and `810000E2`) and closing an openable (`41000006`).
- **AC2E combat.** Eruption and Charged Air now use a 10 m radius around
  the selected enemy. Scintillating Blades and Energy Vortex use 5 m around
  the caster. Dust Devil and Hurricane use 6 m around the caster. These
  single-impact hooks use the first attack-hook field for radius and
  ActiveSkill field 70 bit `2000` for the caster-centered variants. Tests
  cover both AC2E content tables, distance boundaries, exclusion of the
  primary victim, and one vigor charge per cast. The existing selection and
  range checks for initiating a cast still apply.
- **Selection.** Both native `CPlayer::Select` probes suppress a repeated
  target. Legions sends only `82120016` on selection. Icefire also sends
  `82040001` and requests a summary. Both pass the selected 64-bit ID to
  `82040008` when entering combat. The bridge selects its notification
  sequence from the loaded WLib.

| Offline verification | Icefire | Legions |
| --- | ---: | ---: |
| Attack hooks decoded / independently counted | 2,723 / 2,723 | 2,706 / 2,706 |
| UE 5.9 data, login, network and retail tests | 131 / 131 | 131 / 131 |
| Offscreen D3D12 rendering tests | 22 / 22 | 22 / 22 |
| Applicable optional bridge checks | 20 / 20 | 19 / 19 |

Icefire's `InventoryGiveAndDrop` test intentionally produced diagnostic
warnings. The rendered flight test streams the shooter's cell and verifies
visible, lit pixels and movement on three frames. The bridge also passed
105 default tests across its two binaries. AC2E passed 396 default library
tests and two optional replays. The separate extracted terrain corpus test
was not run. Local test reports are under `Saved/SkillParity`.

These checks establish decoding and representative playback. They do not
establish live server timing or exhaustive visual equivalence for every
transition.

#### Multi-hit skills, combos and specialized effects

`StoryManager::HandleAnimHook` (7148 `005154B0`) counts `40000002` triggers.
`DoCurrentStoryHooks` (`005152E0`) drains hooks in order. The behavior
completion path (`005154F0`) flushes pending hooks. AC2E uses the zero-based
attack index and the one-based marker from AttackHook field 13. Field 23
supplies projectile speed. `AC2.Data.SkillTiming` compares the checked-in
schedule with behavior table `44000001` and animation maps `14/16`, `18/33`
and `1C/34` in each installation. The first pass checked 72 impacts across 23 skills on
both rigs for the skill's race. Slithering Flames releases two missiles
at 869 ms. The first record is setup. A trained Flurry → Cascade → Deluge →
Avalanche test produced 3, 4, 5 and 6 impacts, with one swing and one
vigor charge per cast.

Both DAT sets have the same 16 reviewed self-effect durations. The value-row
class is `1B8D0000` in the Icefire snapshot and `31ED0000` on Legions.
Seventeen of these 23 skills have different high-rank damage curves between
Icefire and Legions. AC2E uses the selected server profile for damage.
Paired Attack's second strike reaches 75 at rank 10 on both. The server
uses admission for attempted-use combos. The follow-up below handles
successful hits separately. The existing encounter tick, projectile flight bounds,
directional sector boundaries and integer rounding remain server policy.

`FXNode::StreamPack` (`006A6180`), `FXManager::DoSliderFX` (`005052D0`),
`DoColorFX` (`00505210`) and `StopFX` (`00507650`) drive model-local
slider and color tracks. Temporary color returns over 100 ms to the
underlying server values. A replacement owns its channels independently.
The FX tables contained 28 slider nodes on Icefire and 27 on Legions,
with nine color nodes each. Child propagation was exercised with a synthetic
node on an installed model. No top-level node in this sample set the flag.

`CameraFX::StreamPack` (`00577F80`), `CameraManager::DoCameraFX`
(`00575F20`) and `CameraFxManager::GetDistortion` (`00578A10`) cover all
seven installed camera records per profile. The client now resolves one
distance-attenuated shake and six screen flashes using the source model
and player-only flag. Shake uses Unreal's Perlin noise with retail octave
weights. Exact noise samples may differ. Neither profile contained impulse
entries in standalone FX scripts (23 Icefire, 22 Legions).

AC2E's 7230 presentation import recovered 908 profiles with zero rejected
records. All 1,714 source hashes matched both the original and converted
server archives. The separate Legions catalog has 906 profiles. All 11
readiness groups passed for those three server directories with
`PYREALIUM_UNREAL_LEGIONS_DATA=1` for stock Legions. Icefire verification
used the saved client DAT revision `1796681563767140300` offline.

| This pass on UE 5.9 | Icefire | Legions |
| --- | ---: | ---: |
| Data, login, network and retail tests | 132 / 132 | 132 / 132 |
| D3D12 offscreen rendering tests | 22 / 22 | 22 / 22 |

The Icefire inventory rejection replay logged its expected warnings.
The editor's separate MCP listener could not bind port 8000 during startup.
All automation results were exported under `Saved/SkillParity/seqlogic`
and `Saved/SkillParity/seqrender`. The AC2E library passed 406 default
tests, both recording replays and the optional terrain corpus test.
The 7230 runtime, 7230 coverage and status FX integration tests also passed.
These checks exercised local simulation and installed data. Server-side
timing on public Icefire remains unverified.

#### Hit-dependent combos, temporary targets and animation impulses

The installed Icefire snapshot and Legions each confirm ten direct damage
links across 19 skills. The importer checks the skill's target list (field 58) and its
individual attack hooks (field 24). In a conditional effect, the required
class is in field 39, the matching child in field 37 and the optional
alternative in field 42. The expanded import pins 93 records on
Legions and 96 on Icefire and 7230, including Expel and the team combo.
AC2E uses the selected server archive. The Icefire import is a comparison
against a client snapshot, independent of the server tables.

| Opener | Follow-up with a matching mark |
| --- | --- |
| Bide | End Game |
| Barbed Spear | Gore |
| Bruise | Shred Hope |
| Shred Hope | Soft Flesh |
| Maim | Shatter |
| Rend Armor | Maul |
| Conduct | Parallax |
| Sigil | Ire |
| Penumbra | Eclipse |
| Phantom Blow | Triumphant Shout |

A miss cannot open a window. Cast-wide effects use the first successful
primary hit. Hook-specific effects stay on their assigned strike. Marks
expire on the encounter clock and are cleared on death, evade or removal.
AC2E scopes the direct links to one caster and victim. The cross-class
marks below can come from allies. Reuse until expiry and damage applied
after mitigation remain server policy. The conditional leaves training,
faction, equipment and PvP restrictions in place.

Bruise and Shred Hope strike at 892 and 1,215 ms. Soft Flesh has a single
impact on Legions. Icefire and 7230 use two at 704 ms and attach the
conditional only to the second. At rank 50 its child changes from 75 to
300 damage on a marked target. The expanded timing check covers 76 hooks
across 25 skills on Legions and 78 across 26 on Icefire, on both rigs.
Tests also exercise the Rend Armor miss, a Maul kill with one loot event,
expiry, target changes and a trained Tumerok chain.

The 7148 decompile connects `CPhysicsObj::DoBehavior` (`004EA500`),
`PHYSICSOBJREP::GetVDescToClone` (`004F26F0`),
`FXManager::DoTargetAndCloningFXs` (`00506680`) and
`CPhysicsObj::ClearFXTarget` (`004E2860`). The client uses the existing
behavior descriptor (flag `00010000`) to pass the visual and appearance
through the local bridge. The wire format is unchanged. Table `1E000057`
has the same six target callbacks in both releases. `81000289` and
`81000330` hide the original and attach a copy at different holding points,
`810002AD` hides and clones, and `8100028B` clones. `8100028A` releases the
copy and runs target FX. `8100028C` destroys the temporary target. Cleanup
restores hidden components on interruption. Replicated actors retain
ownership and collision throughout.

Human clips `0500002E` and `0500002F` and Tumerok clips `050000C2` and
`050000C3` contain both parent and unparent cues in both installations.
AC2E now populates the native clone descriptor for a validated drop,
ground pickup or individual loot item. Only a ground pickup carries the
original world ID (flag `00002000`). A container never becomes the hidden
target. Take All keeps the plain reach. The server uses the item's base
visual and an empty appearance hash. A client receiving additional native
appearance values also applies them to the clone. The durable transfer
still occurs at AC2E's existing midpoint. These cues establish presentation
timing, not the retail server's transaction time.

`ImpulseTrigger::StreamPack` (`00689210`), `TriggerUpdate::AddImpulseTrigger`
(`006893B0`), `CPhysicsObj::UpdateAnimation` (`004E9700`) and
`set_velocity` (`004E4430`, slot `330`) identify the local movement path.
Each profile contains seven jump cues. A pending jump is tied to its
animation instance and fires when the cursor crosses its marker. Canceling
the instance discards the pending launch. Vector cues switch to the air
state and replace world velocity, with metre-to-centimetre conversion and
the native speed limit. This is a separate path from `AddImpulseLocal`
(`004DE700`). `ImpulseTrigger::operator==` (`00689180`) compares the phase,
jump flag and vector, ignoring the cue number. A clip and its attached
script share equivalent callbacks on the same track. Neither
profile supplied a vector cue or standalone script impulse, so those
branches use controlled fixtures. Remote movement remains server-driven.

| UE 5.9 offline verification | Icefire | Legions |
| --- | ---: | ---: |
| Data, login, network and retail | 133 / 133 | 133 / 133 |
| Offscreen D3D12 | 22 / 22 | 22 / 22 |
| Focused rerun including actual pickup and putdown clips | 4 / 4 | 4 / 4 |

The last row repeats cases from the first. Reports are in
`Saved/SkillParity/{callbackFinal,callbackRender,callbackItem}`.
Icefire's inventory rejection replay produced expected warnings.
InteractionAudio passed in isolation but missed the asynchronous voice
read in two full runs. Its positive checks now allow up to three seconds
for the worker. The silence interval and runtime mixer are unchanged.

AC2E passed 412 default tests, three opt-in tests and four integration
checks. The bridge passed 106 default tests, 20 Icefire fixture checks and
19 Legions fixture checks. The two-client `Network/test_world_drops.py`
test passed on localhost with Legions and the 7230 compatibility archive.
It verifies clone IDs on both peers, pre-contact cancellation, concurrent
pickup, ownership after restart and expiry. The harness defaults to
`PYREALIUM_UNREAL_LEGIONS_DATA=1` for Legions. Use `0` for 7230 with its own
server validation rules. Forcing Legions checks on 7230 rejects the Nature
recipe. No public Icefire server behavior was exercised.

#### Phantom Blow and Expel

The installed client archives agree on Pin (`319`), Localized Destruction
(`1AC`), Phantom Blow (`146`) and Triumphant Shout (`14C`). Pin prevents
movement for 3–10 seconds. Its separate five-second root immunity prevents
an immediate repeat from renewing the root or its own immunity. Pin's
team mark (`2F65`) lasts 1–10 seconds. Localized Destruction evaluates that
mark on each hit in the caster's 10 m radius, even when the main target was
missed. It grants class `2F6C` to qualifying victims. A successful Phantom
Blow grants `27B` for 5–10 seconds and avoids forced retaliation. It leaves
existing aggression intact. Triumphant Shout checks `27B` for extra damage.

The conditional children of Phantom Blow differ by archive.

- Legions turns `2F6C`, `2F6D` and `2F6E` into the corresponding ten-second
  marks `2F6F`, `2F70` and `2F71`.
- Icefire (`6F001119`) and the 7230 server profile (`6F0047FD`) point all
  three conditions at the same compound class `2EFF`. AC2E resolves that
  class once. The first child zeroes movement and attack speed for 2.5 s.
  The second changes kill XP for the same interval. The third deals
  10, 500 or 1,500 immediate damage at ranks 1, 50 or 150 respectively.
  The fourth deals 2, 6 or 18 per second at those ranks for 30 seconds.
  The impact and lasting visuals are `41000674` and `41000032`.

The kill XP interpretation comes from the same type-9 modifier on stat
`000C0138` in Inflation, Lasting Inflation and Ultimate Inflation. Their
English descriptions say 3% more XP and their value is 1.03. Compare
Icefire `6F00263A`, `6F00263B`, `6F00263D` with Legions `6F001FFF`, `6F00212D`, `6F00530F`.
Icefire's Hint of Power (`6F0010DA`, class `2EF4`) has value 1.26. AC2E
applies that multiplier once, including on a lethal initial hit, rounds
down and then splits the reward among eligible fellows. Child order
supports this interpretation. Rounding, simultaneous mark handling and
the order of sharing remain server policies. With a base of 101 XP the
tests award 127 on contact or after 2,499 ms and 101 at 2,500 ms. They
reopen the store to check each player's share.

Expel (`4F4`) uses the monster-compatible target mask and impulse
`70000862` (type `806`). Field 36 remains the magnitude on all three
archives. It rises from 10 at rank 1 to 40 at rank 50. AC2E follows
`CPhysicsObj::AddTargetedImpulse` (7148 `004E33D0`) to normalize the
caster-to-victim vector in three dimensions. No extra lift or distance
falloff was established for this record. A level strike on flat ground
retains its one-step contact displacement. On a rise the vertical component
can carry a mobile creature clear of the floor.

`UpdateMovementInternal` (`004E6FF0`) integrates velocity with half the
acceleration times the squared time step. The server reads air gravity,
drag and the speed cap from the creature's motion descriptor. The simulation
uses 9.8 m/s² gravity and small collision steps. It checks the elevated body
and a walkable path beneath it. Blocking walls stop horizontal travel.
The reserved column protects the landing point and the grounded route lets
an evading creature retrace its steps. This conservative approach limits
flight over gaps and supports terrestrial creatures only. It does not
model free flight, water impacts or PvP.

`RecvEvt_Position` (`004ED470`), `InterpolateAndImpulse` (`004DEAD0`)
and `ApplyImpulse` (`004E3310`) distinguish impulse velocity from a jump.
The first native PositionPack carries flag 8 and the velocity. In-flight
samples have no contact or jump flag. Landing restores contact (4).
The bridge passes the existing contact field to Unreal. Remote creatures
suspend the floor correction during an impulse and restore it on contact.
Missing streamed collision by itself never starts a knockback.

The rank-one test casts from the lower floor in Shelter cell `02990109`
toward a victim 0.86 m higher. Both archives produced 0.928 m peak ground
clearance and 900 ms of simulated flight at 100 ms ticks. A mid-flight kill
left one loot event and a grounded corpse. Both native decoders checked
each position sample. A second cast along the floor displaced the victim
by (−0.361, 0.920, −0.026) metres. Tests also exercise zero terminal speed,
occupied space, wall stops and capped velocity.

#### Additional Phantom Blow setups

| First successful hit | Required class | Second successful attack | Phantom Blow condition |
| --- | --- | --- | --- |
| Pin | `2F65` | Localized Destruction | `2F6C` |
| Precision Targeting | `2F66` | Orb Volley | `2F6D` |
| Blindside | `2F67` | Sneaky Assault | `2F6E` |

Each class follows the creature. The first successful impact of a multi-hit
skill checks the window once. A missed attack, a different victim or the
expiry boundary cannot advance the chain. Blindside grants a 3–10 second
stun and separate five-second immunity. Immunity does not suppress the
team mark. Precision Targeting is available to qualified Lugians.

Orb Volley and Blindside belong to Empyreans. Sneaky Assault belongs to
Drudges. Both races use the regular creation, grant and training paths.
Retail `gmCharGenResult::SetPhysTypeValue` (006011F0) stores float bits by
physique key. `gCharacterGenSystem::CallIFun_InqRaceSexInfoData` (0046C100)
and matrix 70000390 identify the body, aspects and starter items.
`gmSkillTreeUI::RecvNotice_CloseConfirmationDialog` (004477C0) submits a
train request. AC2E checks race, level, credits, required skills and
excluded specializations on that request.

The 191 expansion skills in the Icefire snapshot match the native 7230
server table on race, level, credits, cap, kind and dependencies. Legions
has 185 expansion entries. AC2E uses the matching server identifiers.
Drudges use the three outdoor points in the selected creation matrix.
Empyreans use the captured 03D8 instance when its entrance and exit are
available.

The regression covers Precision Targeting → Orb Volley → Phantom Blow
and Blindside → Sneaky Assault → Phantom Blow. A disposable store awards
XP and supplies a shield and a second sword. The server trains each
prerequisite and reloads the characters before the encounter simulation.
Separate loopback runs use the Unreal bridge to check native character
creation, skill updates and equipment persistence on each profile.
The Icefire check uses cached data and a local AC2E server.

The expansion pass ran 422 unit and 55 integration tests, followed by six
opt-in tests for packet replays, terrain and local networking. All passed.
Five characters per profile trained both combo paths and raised their
last skill through the bridge. The second restart preserved their invested
XP and equipment. Neither server rejected a packet. The UE 5.9 data,
login, network and retail suites passed 133/133 per profile. The Icefire
inventory test deliberately injects a server error. Local reports are under
`Saved/SkillParity/five-verified`.

### Drudge outdoor start and Champion's Blessing

The [retail training guide](https://www.20oz.net/index.php/Rescue_the_Shelter_Hold.html)
describes a level-one outdoor start without Shelter training. AC2E keeps
Drudge creation open on fresh accounts. The character starts with Whack,
three backpack items, zero XP and an empty journal. The localized greeting
and `@quest shelter` use the Drudge key `65FDD6B3`. Players can accept
regular Explorer quests by speaking to those NPCs.

#### Starting points

The 7148 decompile of `gmCharGenResult::GetStartingPosition` (00601210)
queries valid areas for a default request, then looks up a position. In
`70000390`, root slot 6 maps area `40000009` to the Drudge package.
Its three Position records provide the cells, coordinates and facing.

| DAT | First cell | Second cell | Third cell |
| --- | --- | --- | --- |
| Legions / stock 7230 | `6DB9000A` | `73BB0039` | `8EB70014` |
| Cached Icefire | `66AF0025` | `75B90031` | `8EB70014` |

The third point also changes facing between builds. AC2E rotates the first
choice by character ID and skips blocked or wet ground. It saves the landing
before world entry. The server reads its own matrix by default. Set
`AC2E_DRUDGE_START_DATA` to a directory containing a compatible `portal.dat`
to use that matrix on a stock server. Terrain and collision still come from
the server. Existing saved positions take priority.

#### Scene and wire evidence

A search of 1,190 captures found movement near the outdoor points. It did
not establish retail selection weights, a Drudge creation exchange or a
physical Drudge shard. AC2E plays the scene when the first world is ready.
That trigger and the rotation policy are reconstructions. There is no
additional tutorial portal or quest reward.

* Message 88 in `creating.empyrian.starter.dungeon.elog` establishes the
  welcome format, `82120024` with integer zero and a localized StringInfo.
  The Drudge key lives in `25000CF0` or `25001040` depending on the build.
* The captured shard sequence and `gmSceneInfo::StreamPack` (00609A80)
  establish the award `82130023`, scene list `82130021` and completion
  `82130013`. The bridge remaps presentation resources locally and echoes
  the original list. The server checks the issued list allowing for the
  client-local reference ID. Completion or Escape ends the introduction.
  Interrupting it before acknowledgment allows a retry on reconnect.
* Master `70001A87` contains scene `40000068`, act `40000008`, number 3.
  Its 25 frames run for 104.5 seconds. The local narration and music track
  uses `2C00044D` → `61000052` on Legions and stock 7230, and
  `2C000192` → `61000023` on Icefire. Audio stays in the player's DATs.
  Missing English captions use short summaries. The stock data references
  a missing final image, `4100A865`. The viewer holds the preceding image
  for the remaining 6.4 seconds with the final caption and audio.

#### Local verification

Set `AC2_TEST_SERVER` to the built executable and `AC2_DAT_DIRECTORY` to the
server DAT directory. Run `python Network/test_drudge.py` for Legions or
add `--later` for stock 7230. Add `--client-data PATH` with 7230 to exercise
the cached Icefire data and its placement matrix. The test creates both
sexes, checks all three starts and the scene against independent DAT reads,
interrupts playback, checks the starter item IDs across restarts and
verifies the completed scene stays closed. It moves directly to prepared
Explorer locations to test quest acceptance and persistence. The Unreal
story and audio tests exercise local playback and Escape with
`-AC2DrudgeStory` in the test world.

### Explorers and Obelisk Searches

| Menhir exit | Explorer on the prepared AC2E map | Introduction | Search |
| --- | --- | --- | --- |
| Human | Arwic, 45.7 N 7.8 W | `40000085` | `40000016` |
| Lugian | Esper, Legions 45.5 N 14.6 W or 7230 37.9 N 19.8 W | `40000086` | `40000018` |
| Tumerok | Lost Wish, 44.0 N 11.3 E | `40000087` | `40000017` |

The three `porting.from.shardroom` recordings give the introduction in
messages 105, 107 and 73 respectively. The Human filename says Lost Wish,
but the packet identifies Arwic. The three-hour assignment is optional.
Talking to a different Explorer leaves it alone. The first matching search
within the deadline completes it. The full Empyrean exit keeps its Arwic
introduction. Quick exits and outdoor Drudge starts skip the introduction.

The 7148 decompile of `gmQuestInfo::StreamPack` (0060AF00) distinguishes
status, phase, intended level, original timestamps and remaining durations.
`gmJournalQuestsUI::RecvNotice_UpdateQuests` (0043F1E0) handles the journal
update. The native `82130024` message carries a separate reason. Captures
show status `10000000` during all four live phases and reasons `20000002`,
`20000003`, `20000004` as the obelisks advance. Unreal matches the phase
before using the advancement effect `410004E0` from WLib `56000005`. The
search displays intended level 4 and accepts players at level 1. The
introduction and the Overseer referral use the unrestricted value -999.

#### Captured progression

* In `quest.completed.and.restart.elog` messages 11, 19 and 20 the
  introduction completes, the Explorer speaks and the new search starts.
* The Arwic run in `pkt_2017-1-22_1485083715_log.pcap` spans messages 10–540.
  The Lost Wish run in `pkt_2017-1-22_1485102264_log.pcap` spans 15–652.
  The Esper run in `pkt_2017-1-16_1484598119_log.pcap` spans 28314–28905.
  Each shows 86,400 seconds to finish, 72,000 seconds until retry, an
  80 XP receipt, three 7,200-second blessings and a 10,800-second Ward.
  The existing 100 quest points per region remain guide-based.
* Explorer and obelisk tells use `82050017`, a nested tagged player name,
  localized speaker and actual object identity. The success keys are
  `2AE6122C`, `9AA212DB`, `A3033C8E` and `A3030C8E`. The separate XP
  message uses `DAA117F4` and the nested search title. AC2E keeps readable
  journal literals for incomplete English installs and its earlier map.
* Stock and patched DATs assign different resources to the same actors.
  The bridge maps stock Explorer, obelisk, portal and Overseer appearances
  for patched clients. The server instance IDs stay unchanged. The blessing
  display resolves names and icons from the selected DAT, including stock
  7230 where the later effect IDs alone give empty labels.

#### Locations and verification

The earlier server towns and portal destinations are retained. In
particular the newer Arwic text directs players to 44.9 N 7.1 W. The
prepared Explorer is at 45.7 N 7.8 W. Journal directions use the actual
prepared NPCs. The clearance report lists source captures and zero-based
message numbers. Arwic and Lost Wish use all three recorded horizontal
anchors. Esper uses the server gameplay profile to choose its route.

* On Legions the Explorer remains at Northeast, as in the earlier
  `ac2_lugi_noobzone_port_vom_scherbenraum_nach_ost(esper).elog` #35.
  Northwest and Southwest use recorded anchors. The older Emerald uses
  the 37.8 N 19.9 W listing in Pyreal's `Npc.dat.sql`. Its exact transform
  is still unconfirmed.
* On 7230 the Explorer is at Millstone (`1485104940` #137). The three
  obelisks appear in `1484698303` #2038, #2171 and #2287. Emerald is at
  `5FA50036`, X 129.98445, Y 104.59134, server Z 90.560135 m. AC2E uses
  the captured horizontal coordinates and the installed server ground
  heights. The Icefire client terrain at the Explorer is 1.24 m higher.
  The patched English text still describes the earlier route, so AC2E
  supplies corrected directions in the journal and NPC tells.

Run `Network/test_starters.py` with the Legions server DAT and optionally
`--client-data PATH` for a cached Icefire client. Run
`Network/test_exploration_quests.py` for Legions or add `--later` for 7230.
Use `--client-data PATH` with 7230 for the Icefire pairing. Both scripts
use `AC2_TEST_SERVER` and `AC2_DAT_DIRECTORY`. The search test moves between
interaction points, uses all twelve real portals and restarts the server
after the first Ruby and after the Overseer. Pass the extracted corpus
directory and one or more resulting run directories to
`Network/test_explorer_captures.py` to compare the five journal transitions
per region and check the recorded timers, effect records and reward.

#### Higher-level rewards

For the three searches, Arwic Mines and Kehan Windmill, AC2E applies full XP up
to ten levels above the challenge level, then subtracts 15 percentage points
per additional level. It floors the rate at 1% and truncates fractional XP.
This is inferred server policy. The retail client receives the award.
Lost Wish at level 18 earned 32 of 80 XP (`1484860325` #3802) and level 22
earned zero (`1484948355` #52025). Other fixed quests support the intermediate
rates of 85% at +11 (`1485525936` #292950) and 55% at +13
(`1485831459` #10010). These rates do not apply to the Miller's unrestricted
30 XP introduction. Use `--scaled` on the search regression to exercise
both reductions in a disposable character store.

#### Arwic Mines and Crafting

The January 16 recording `pkt_2017-1-16_1484598119_log.pcap` shows these
steps, using zero-based reassembled message numbers.

| Messages | Observed behavior |
| --- | --- |
| 30021–30024 | Close the referral and accept level 5 quest `400000C1`. |
| 39378–39392 | Collect a Crude Flat Hammer and advance to phase 2. |
| 41937–41999 | Use the Overseer, receive 20 Iron and learn the sword recipe. |
| 42061–42070 | Use the hammer as helper and put Iron in ingredient slot 1. The January 22 run `1485087083` #718 also accepts Iron as helper. |
| 42082–42109 | Give the sword with move type 36. Withdraw the recipe through `82060018`, pay 150 base XP and start the 72,000-second cooldown. |
| 42111–42120 | Give the book and glyph in order and start untimed `400000C2`. |
| 42914–42915 | Award 30 XP for meeting the Miller. |

The Icefire WLib names `CPlayer::RecvCEvt_RemoveRecipe_Done`. Its recipe
is `6F0002A6` and its Iron is `470006C1`. Stock AC2E uses `6F001F0E`
and `470010F3`. The bridge resolves local artwork and ingredient choices
while retaining the server recipe and instance IDs. The 48-byte examination
request at #42057 adds a ten-bit mask and zero tail to the older format.
AC2E validates both forms.

Run `Network/test_arwic_mines.py` with the same DAT switches as the
Explorer test. Add `--scaled` for a level 22 test with normal Outcast
combat stats. Pass the extracted corpus and run directories to
`Network/test_mines_captures.py` for the seven journal updates, reward
items, recipe removal and dialogue checks. New `q10` and `m3` records
preserve the earlier `q9`, `m1` and `m2` replay paths.

#### Miller of Kehan, windmill and Esper Warder

The 7148 decompile supplies the wire fields in `gmQuestInfo::StreamPack`
(0060AF00), `VisualDesc::StreamPack` (0063D7F0) and
`PartGroupDataDesc::StreamPack` (006443C0). The DATs supply the item,
recipe, effect and dialogue records. These January 2017 captures establish
action order and values. Numbers are zero-based reassembled messages.

| Recording and messages | Evidence |
| --- | --- |
| 1485087345 #175–225 | 30 XP for meeting the Miller. Learn `6F005D72`, accept level 6 quest `400000C7` for 86,400 seconds, craft with a null helper and no ingredients. |
| 1484598119 #15822–15881 | Give the map, receive the same ID during portal space and arrive in `8FB40015` at (40.4, 81, 108.54505), heading byte 86 hex. Player and server position packets agree. |
| 1485087416 #777–1192 | Use the map and quarry. Give 82 Stone, withdraw the recipe and receive one gear. #18539–18557 in 1484598119 instead transfers one Stone with a fresh split ID. |
| 1485087416 #2326–2355 | Give the gear by move 36 to recipient type `2004F`. The `1009F` update applies key `4100000C` at 1.0 in appearance table `200001B0`. |
| 1485087416 #2683–2698 | Glyph, 10,800 seconds of Renewed Focus, 200 XP, 72,000-second retry and a 172,800-second introduction `400000CB`. |
| 1485104940 #19–37 | Complete the introduction without XP, begin level 7 `400000D0` and teach Bow, Staff and Sword. 1484598119 #43506–43508 teaches Drum, Spear and Sword. |

The January 16 CreateObject at #22052 and January 22 #2134 have a
`102` visual descriptor. This shifts the placement to word 19. Server
position #2144 confirms cell `8EBB000B` and (34.097698, 50.136600,
148.143997) metres. Both scenery entries in `8EBBFFFE` share this pivot
and identity rotation. The pivot sits inside the building. Validate the
recorded approaches at (33.801, 43.323, 149.579) and (37.652, 46.665,
149.579) against native collision. AC2E accepts a seven-metre reach for
this fixture based on the longer recorded approach. The exact retail
cutoff remains unknown.

In build 7148, `VisualDesc::ModifyPGDTreeBasedOnApr` (0063F930)
resolves appearance replacements by part key. The mill uses an alternate
root key `81000001` and the default root `40000001`. Both refer to the
same broken assembly at scalar 0. AC2 Unreal selects a single assembly
to avoid overlapping geometry.

| Profile | Visual | Appearance table | Broken setup | Repaired setup |
| --- | --- | --- | --- | --- |
| Legions and stock 7230 | `1F000D95` | `2000025F` | `040006C2` | `04000317` |
| Patched Icefire | `1F000770` | `200001B0` | `04000538` | `04000317` |

In `1484598119`, #23604 changes scalar `4100000C` to 1 and #23770
returns it to 0 after 20.012 seconds. AC2E uses 20 seconds. Sharing the
change with observers and refreshing the timer on subsequent repairs
are server decisions. A restart clears this temporary appearance.
The quest itself stays repaired. The separate rotor uses `03000068`
and continues moving. UE test `AC2.Data.MillRepair` checks rotor motion
and the two, five and two mesh counts on the three successive states.

The windmill grants 200 XP in `1484598119` #26171 and `1485087416`
#2692 at starting levels 5 and 10. Neither capture establishes the
higher-level rate. The starter estimate pays 200 through level 16,
then 170, 140, 110, 80, 50, 20 and finally 2 from level 23 on.
The journal and XP receipt use the award calculated at turn-in.
The 30 XP introduction and 150 quest points remain independent.
For comparison, The Illuminated Manuscript pays 4,000 at level 23
(`1484948355` #150737), 1,600 at 29 (`1485174825` #36) and 40 at 50
(`1484775789` #44140). Other quests have different rules.

Legions offers the map directly. Its portal uses the later recorded
destination and a fallback line. The 7230 server supports a repeat
conversation for clients without the patched recipe.

Run `Network/test_windmill.py` using the Explorer DAT switches, then repeat
with `--whole-stack`. Set `--turn-in-level` to 16 through 23 to advance the
disposable character after repair. The test uses a training fixture, local UDP
and test travel for the walk between sites. The Miller portal, harvesting,
hand-ins and rewards use gameplay requests. Pass the extracted corpus and
run directories to `Network/test_windmill_captures.py` to compare journal
transitions, dialogue, item roles, repair timing, XP and recipe grants.
Add `--scaling` to compare five additional fixed-quest XP examples.
The patched Icefire client uses the local 7230 AC2E world. These checks
do not log into public servers.

#### Esper Warder and Kehan repair quests

The 7148 decompile of `gmQuestInfo::StreamPack` separates challenge level,
status, phase, expiry and retry. `EffectUINode::StreamPack` carries the cast
time and duration independently. The recordings below are reassembled
January 2017 message indices. They establish the client-visible results.
AC2E reconstructs eligibility and repeat rules where server scripts are missing.

| Recording | Observed behavior |
| --- | --- |
| 1484598119 #15891–16770 and 1485087416 #708–710 | Two survey text keys per check. The first describes distance and the second describes progress. |
| 1485104940 #25–73, #3933, #4151–4212 | Camp phases 1–3. Give the Cadre Bone by move 36 to type 2004F. Sound Heart lasts 10,800 s. Three recipe withdrawals, 320 XP, Esper Glyph and a Cragstone introduction follow. |
| 1484598119 #54668–54692 | Same hand-in and award with Tumerok recipes. |
| 1485105947 #94–106, 1485106531 #259–270, 1485107775 #195–196 | Each introduction lasts 48 hours, has challenge -999 and retries in 20 hours. No separate XP message accompanies the Scout introduction. |
| 1484774003 #25522–25603, #31183–31213, #104072–104073 | Notebook kill and loot are separate transitions. Move 36 hands in the Notebook. The three items and 800 XP precede the Captain visit for 2,500 XP. Challenge levels are 12 and 15. |
| 1485657679 #107834–140367 | Pumping Iron, six phases, challenge 45. Ferrous Pyreal #134646 at 81890028. Four move-36 gifts, including a split gem. Level 42 earns 2,707,670 XP. |
| 1484337616 #253349–328163 | The same six phases and a capped payout of 6,352,899 XP. Both runs show a 518,400-second retry. |

The two local language tables for the Miller's survey are `25001B52`
(Icefire) and `25007C5C` (stock). The fixed 70 m discovery radius is
unchanged. Intermediate thresholds are estimates. One reading per player
and map is kept until logout or replacement, with no persistent tracking.

Sound Heart is `6F001B0F` in patched Icefire and `6F000223` in Legions
and stock 7230. Both graphs add 40 to stat `40107`. This stacks with the
obelisk health bonus. Completion time determines expiry even after a restart.
At levels above 17 the Camp uses the estimated starter curve. The observed
320 XP, 150 quest points from the retained reward catalogue and the glyph
are distinct awards. The level-20 result of 176 XP is an AC2E estimate.

Pumping Iron is quest `40000330` in packages `6F0008CF` and `6F002C7C`.
The acceptance floor of 40 comes from the retained guide. AC2E uses 10%
of the current level span with the recorded cap. The ground item is a
shared location with one pickup per eligible character per run. A retail
respawn schedule is unknown. The six-day timer starts on the return to
Jomer. The separate mill repair and pump hand-ins share an NPC and use
different item checks. The old standalone iron, stone and timber journal
strings `400000C8` through `400000CA` have no matching quest updates in
the inspected recordings. They do not create extra objectives.

The checks below cover the initial referral route. The following section
covers the additional Warder tasks and vault.

Run the following tests for each local DAT profile with the Explorer switches.
Use the output directories to compare saved events with the captures.

- `Network/test_esper_camp.py` both normally and with `--turn-in-level 20`
- `Network/test_warder_notebook.py`
- `Network/test_nature_gathering.py --pump-level 42` and `--pump-level 49`
- `Network/test_warder_captures.py Saved/PacketCorpus/extracted <run directories...>`

The tests use temporary AC2E stores, local UDP, test travel, weakened
encounters and explicit level setup. They acquire the quest items in play.
Headless UE 5.9 checks exercise inventory gifts and the windmill model.
No public service login is required.

### Empyrean starting room and Quick Exit

`gCharacterGenSystem::CallIFun_InqStartingPosition` (0046C2F0) and
`gmCharGenResult::GetStartingPosition` (00601210) reference the creation
matrix. List 40000007 in 70000390 includes six instances from 03DD to
03D8 in Legions, native 7230 and the cached Icefire revision.
`creating.empyrian.starter.dungeon.elog` shows server position 10086
and client position 1008E in 03D80212 at Z 16.31752. The matrix hint is
16.52782. Both Unreal collision and the AC2E ray hit the platform at
16.314 metres. The room floor below is at 11.501 metres.

`CEnvCell::InitStaticObjects` (00484680) loads the platform separately
from the room. When a downward interior BSP ray hits without a normal,
AC2E samples four nearby points in the same cell to estimate the slope.
It rejects penetration, missing neighbors and steep surfaces. The
Unreal mesh reader skips triangles with repeated indices while preserving
the polygon IDs used for portal boundaries.

The entrance capture supplies six actor positions. The server uses
`StringInfo::ApplyMetasToPlayerName` (00650900) semantics for Aleax's
nested name variable 15B20D98. The English entries matched across the
three data sets after accounting for Icefire's different table IDs.

| Entry | Legions and 7230 | Icefire | Key |
| --- | --- | --- | --- |
| Aleax greeting | 250084CF | 250029B5 | 29D5CC4E |
| Movement | 2500163E | 25002887 | 6C459364 |
| Quest Panel | 2500163F | 25002888 | 6C459364 |
| Exit warning | 2500169E | 25002891 | 6C459364 |
| Skull before and after warning | 2500164F | 25002886 | 63691D8F, 2824FD4C |
| Quick Exit to the Arwic Outlands | 2500158C | 25001B44 | 80F70EC1 |

The name identifies Arwic. AC2E reuses the Human landing in 74BA0008
and saves normal travel without awarding the unrelated Human quest.

### Empyrean Servitors and Vault of the Sundering

The localized instructions establish the two gifts and the order of the
journey. All 42 English entries in the five Servitor tables have matching
keys and normalized text across Legions, the installed 7230 data and the
cached Icefire snapshot. The table numbers differ.

| Interaction | Legions and 7230 | Icefire | Key |
| --- | --- | --- | --- |
| Bester | 250084D0 | 250029B6 | 98A44633 |
| Calatin | 250084D1 | 250029B7 | 98A44633, 4FA4A000, A1EEB159 |
| Devlin accepts the heart | 250084D2 | 250029B8 | 86A0560A |
| Devlin restores his eye and gives the glyph | 250084D2 | 250029B8 | D378968A, D37B968A |
| Devlin refuses an unsuitable offering | 250084D2 | 250029B8 | B8F59544, 1E699D43, 468D3F04 |
| Exodus | 250084D3 | 250029B9 | 466B19FD, E5334E92 |
| Security portal and Vault | 2500158C | 25001B44 | 1021FEC9, E9B15F86 |
| Shard of the Sundering | 25001572 | 25001B46 | D23077E8, 1FC1451B |

`empyrian.starter.dungeon.first.portal.elog` records the departure in
03D80223 and arrival in 03D80225. It sends a localized teleport notice
(25000014/ADE9426F, kind 8), transit and movement flags, portal space,
owner effects 410004FA and 41000010 and object activation 41000044.
The client acknowledges rendering before Enter World FX stops. AC2E
also uses the recorded departure as the return destination. The reverse
trip is inferred. The vault landing uses pad 522 in the matching 03D8
instance, checked against the native floor.

`gmQuestInfoList::UpdateQuestInfo` (0060B3D0) replaces the entry with
the same quest ID. `gmQuestInfo::InqExtraText` (0060ACA0) and
`gmJournalQuestsUI::RecvNotice_UpdateQuests` (0043F1E0) distinguish
underway and terminal entries. The tower quest is **Return From The
Sundered Lands**, ID `800001C6`. Its WState is `6F004273` in Legions
and `6F000AB0` in the cached Icefire archive. Both the heart and the
eye carry this ID in property 2CB. Property 2CC identifies their taking
conditions as `10000003` and `10000005`. The journal has eight objectives.

| Objective | Action |
|---|---|
| 1–2 | Meet Bester, then Calatin |
| 3–4 | Recover the heart, then take it to Devlin |
| 5–6 | Recover the eye, then return to Devlin |
| 7 | Use the glyph and speak to Exodus in the Vault |
| 8 | Activate the shard |

The inventory determines the pickup phases. The server commits glyph
removal with vault relocation. Confirmed Quick Exit retires the active
quest item and closes the journal entry as skipped. AC2E gives three
starter potions and 40 XP for the heart and 65 XP at Exodus. The potion
counts and XP are existing AC2E policy. No packet in this review established
a separate Empyrean quest rating award. Message 14 in
`quest.completed.2.elog` establishes the XP notification format.
`82050011` carries table `250007FA`, key `DAA117F4`, a 64-bit amount,
a nested quest title and chat kind 8. AC2E uses the actual XP change.

#### The Sundered Lands

The story master `70001A87` contains scene `40000067`, number 2 in act
`40000008`. The 33 frames total 94.5 seconds. The layout follows
`gmSceneInfo::StreamPack` (00609A80) and `gmActInfo::StreamPack` (0060B920).
The first frame sets picture, narration and caption. Subsequent frames
change picture and caption while retaining the recording, consistent with
`gmStoryUI::Play` (0042C2D0).

| DAT | Caption table | Voice | Local recording |
|---|---|---|---|
| Legions and original 7230 | 250014BE | 2C00044C | 61000051 |
| Cached Icefire | 250018A3 | 2C000191 | 61000022 |

The server builds the A4 list from its own story master and marks the
scene playable. The bridge selects local pictures, voice and caption
references by frame identity. It retains the original graph for
`82130013` on completion or skip. A valid late receipt can finish
reassembly during logout. It cannot perform any gameplay action.
The stock English archives tested lack the private caption strings.
The bridge supplies short English summaries for missing captions and
keeps authored blank frames clear. Icefire resolves its own subtitles.
The bridge also resolves the stock Servitor tables, training stones,
warning, skull and quest title when using patched Icefire client data.

#### Overworld handoff and evidence limits

In the 2017 trace `pkt_2017-1-10_1484094662_log.pcap`, reassembled
message 10 contains the completed tower, Find the Arwic Explorer
(`40000085`) and Arwic Obelisk Search (`40000016`). They appear in
that order by bestowal time. The direct Empyrean shard crossing remains
unobserved. AC2E uses the ten-second activation and scene envelope from
the three other starter captures. The Human trace
`human.porting.from.shardroom.to.lost.wish.elog` gives the Arwic
landing in message 104, cell `74BA0008`, position
(5.11786, 154.12006, 266.00510), heading byte 95. Message 105 starts
the three-hour Explorer introduction. AC2E infers the shared landing
from this trace, the Empyrean journal history and the Quick Exit name.
Devlin and Exodus face the entrance to their respective rooms. Exact
later actor pivots, facing, encounter tuning and retail rewards still
need direct evidence.

New full exits persist the original referral start time with the landing
in `sx5`. An Explorer interaction within the window completes the
introduction as Arwic Obelisk Search starts. Replay preserves this first
completion across subsequent Obelisk runs. Old `sx4` exits remain
readable without granting a new timer or retroactive rewards.

#### Local verification

Set `AC2_TEST_SERVER` to the built executable and `AC2_DAT_DIRECTORY`
to the server data directory. Run `python Network/test_sundering.py`
with Legions or add `--later` for original 7230. Use `--client-data PATH`
with 7230 to test a cached Icefire client. The optional
`--portal-capture PATH` checks the original Empyrean first portal
and the Human Arwic recording under `dungeons.and.vaults/start.areas`
when available. This loopback test uses the release bridge, normal combat
and hand-ins, and direct movement between landmarks. It restarts after
receiving the glyph, entering the vault, leaving the tower and meeting
the Explorer. `Network/test_expansion_characters.py` checks Quick Exit
and both forms of address. No public server account is used.

UE 5.9 checks the walking paths with `AC2.Data.StarterClearance`, all
33 illustrations and transitions with `AC2.Data.MenhirPresentation`
and decoded audio in a test world with `AC2.Data.InteractionAudio`
and `-AC2EmpyreanStory`. All 133 checks passed per profile, including
the expected Icefire warning in InventoryGiveAndDrop. The local AC2E
run passed 431 unit tests, 55 integration tests and six opt-in checks.

### Expansion skill timing

The timing check follows `StoryManager::HandleAnimHook` (`005154B0`),
`DoCurrentStoryHooks` (`005152E0`) and `FireMissile` (`00514A90`).
The Empyrean body clips carry FX. Both rigs supply the missile hooks
through child part `8100000c`, map `03000187` on Legions and `030000d6`
on patched Icefire. `TriggerUpdate::AddWeenieHook` (`0062A350`) collects
track crossings. `StoryManager::HandleAnimHook` (`005034C0` in 7160)
counts type `40000002` from one. At normal speed the E2 orb releases at
1134 ms and Strike (7A) at 837 ms. Orb Volley (F2) uses the first two
crossings at 350 and 671 ms. Its third marker at 808 ms has no additional
missile. All three skills use 35 m/s. Waiting for the 1300 ms Volley body
clip to finish would incorrectly launch both missiles together.
The two Drudge bodies share a map and strike at 132 and 433 ms.
The `team-sequences.tsv` files name the maps for each release. At rank 150,
Orb Volley and Sneaky Assault have per-hit bonuses of 400 and 300 in
Legions and 500 each in the Icefire and 7230 data. The two new setups use
the same release-specific Phantom Blow resolution as the first.

#### Specialized callback verification

The four keys in drinking motion `05000031` clone once, attach the
existing copy, release it and destroy it. Target fades `81000287` and
`81000288` can resolve a live target without borrowing its ownership.
Nested scripts keep their source action and retire on cancellation.
Reaching the particle budget no longer suppresses unrelated callbacks.
Root particle bursts and spawned visuals marked for water use the cell
water plane when no bone or holding point supplies the transform.

On UE 5.9 the focused tests passed 5/5, the data, login, network and retail
tests passed 133/133 and the offscreen D3D12 tests passed 22/22 on each
profile. The five focused tests are included in the 133. One Icefire
inventory rejection test logged its expected warnings. Reports are under
`Saved/SkillParity/phantom-focused` and `Saved/SkillParity/air-{logic,render}`.

The earlier airborne pass ran 421 AC2E unit tests plus the three opt-in checks for two recorded
transactions and the terrain corpus. All four profile, coverage and status
integration tests passed. The six geometry tests passed on each client
snapshot, as did the trained Expel test. The installed-population motion
test used Legions. All 11 readiness groups passed on stock Legions and
the original and converted 7230 archives. The three-player test isolates
the two server catalogs in separate processes. A separate encounter test
checks that a missed first target cannot suppress a hit on a pinned
secondary victim. All five movement checks and the two-client localhost
movement and reentry test also passed. The bridge passed 101 tests in its
main binary, then 20 Icefire and 19 Legions fixture tests. The extra Icefire
fixture checks Scout hand-in direction.

The Icefire import checks the installed client snapshot. No live
Icefire server, retail server or player account participated.

#### Remaining limits

- UE 5.9 still logged a non-Nanite virtual shadow map marking queue overflow
  while streaming C654. The visible shadow test passed. This does not rule
  out a performance cost. Shadow resolution and warning settings are unchanged.
- Rooms with no physics material, unknown property layouts and objects
  without an available setup still use fallback values. Move-away commands, callback
  offsets and remote impulse simulation between server positions need
  additional coverage.
- General script callbacks beyond the reviewed story results, clone variants
  outside the six observed target nodes, direct confirmation of the Empyrean
  landing and rewards, and remote prediction between server positions remain open.
  Faction and PvP rules remain separate.
- The alternate shader programs, authenticated DirectPlay friends service,
  consignment UI and the wider gameplay and audio limits below remain open.
  The custom friends transport remains disabled.

No live Icefire session was used in this pass, as requested. Its previously
reported interaction/loot server-error GUIDs cannot be declared resolved by
offline testing. AC2E quest/loot/skill implementation is a separate question
from client packet and DAT compatibility: the decompiled clients do not supply
all authoritative server rules.

## Procedural animation implementation

Stock now loads all 5,123 animation graphs; Icefire loads all 5,045. The recovered
`Animator::Create` and controller implementations supplied the missing behavior:

- `0500002A`: `AMLook` (`40000005`), the procedural look controller.
- `050002FD`: `AMAngle` (`4000000A`), the angle controller.
- `05000275` and `050003F3`: `AMRandom` (`40000007`).
- `050000FF`, `0500010D`, `050003E1`, and `050003F0`: dependent graphs that now
  resolve their random controllers.

Random controllers retain per-object slider state, duplicate-child probability
weights and interpolated transitions. Retail resets the idle delay after a ramp
completes and evaluates its variation on inactive updates. Repeated pose, period
and FX queries at one timestamp cannot reroll the choice. Look uses native bone
roles and axis-angle weights; ground angle uses authored bone weights, limits and
the recovered transition. Initial procedural behaviors now run alongside locomotion.
Replicated look-at/direction events preserve instance stamps and target IDs.

Tests sample the eight affected graphs and exercise actual meshes using movement
maps `03000023` / `0300004D`, as well as Human/Tumerok rigs at different scales.
The strict render-record audit now passes. Camera-driven outgoing look updates
now use the native half-second reporting interval and change threshold. A target
behind the player or more than ten metres away is released after more than two
seconds without clearing the combat selection. Head tracking uses three quarters
of a creature's scaled height and the midpoint of other objects. Camera tracking
uses the orbital displacement in metres, the asymmetric side-view remap and
per-axis body scale from `LookAtManager::Update` (0930, `0x005073A0`). Target
tracking reproduces the acquisition and release weights and the pitch division
in `LookAtLogic` (`0x0050732B`). Camera sliders take 0.1 or 0.2 seconds per axis,
and replicated direction sliders take 0.5 seconds.

## Fixes made during this review

- **Compound skill effects:** rating bundles preserve every component and its
  own expiry, including both caster and target ratings when targeting self.
  Health/vigor periodic components preserve independent cadence and duration;
  refreshing a bundle replaces its prior components together. Capacity checks
  reserve queued effects before persistence. Recognized separate health/vigor
  regeneration records with the same recipient and timer are combined rather
  than rejected. Unknown effect components still reject the cast rather than
  charging vigor for a partial implementation.
- **Native stat operations and recipients:** the v3 importer follows compound
  children and keeps each stat operation, including explicit zero values. Both
  builds use stat magnitude field 36; build 7230's vital magnitude uses field 37.
  Supported rating multipliers/additions and regeneration multipliers execute;
  unsupported override/stack operations remain rejected. Instant health/vigor
  restoration can affect the caster and another recipient without double-applying
  when both are the same player. The native 7230 archive was separately validated,
  including its record hashes, rather than substituting Icefire's different DAT.
- **Status FX replication:** newly visible objects carry active, unexpired FX in
  their native PhysicsDesc snapshots. Entering visibility no longer requires a
  fresh effect-start event to display an existing status. Multi-recipient status
  admission is atomic, and expired effects are excluded. Tests round-trip the
  snapshots through the network bridge for ordinary, parented and full-appearance
  objects. This does not add cross-session persistence of temporary effects.
- **Particle lighting and lifetime:** emitters with the native lighting flag use
  ambient and the first five local lights with the recovered attenuation. Source
  FX lights participate in that sample. Unlimited emitters remain until StopFX;
  unshared emitters stop producing particles but retain existing particles for
  their authored lifespans. Shared emitters retain their distinct release rule.
  The old unconditional 15-second cutoff is removed. In particular, `41000031`
  is ongoing vigor-damage status FX, not a one-shot Lightning Bolt impact.
- **Particle motion and geometry.** The PSDesc renderer applies emitter fades,
  three-axis spin, authored world rotation and the native streak time to triangle
  and quad particles. Portal and particle waveforms share the retail seeded
  gradient-noise implementation. Each installed profile contains six presets
  using the repulsion controller. FX table `1E000057` supplies six attraction
  or repulsion fields, including a 3.5 metre field gated by movement. Model FX
  and streamed scenery register their authored fields. Controller 3 evaluates
  their range, velocity threshold, constrained axes, damping and return spring
  at the preset's simulation step.
- **Weapon trails.** Model startup FX and appearance overrides provide the two
  endpoints, material, fade duration and sampling thresholds of each blade ribbon.
  Avatar swing cues in shared FX table `1E000057` activate or release the
  corresponding held attachment. The renderer samples both edges in world space,
  advances texture U by distance travelled and fades the strip after the swing.
  The archive scan found 1,240 trail definitions in Legions and 1,211 in the
  Icefire distribution, including weapons with two independent strips.
- **FX scalar ramps:** audio and appearance scalar updates follow authored ramp
  time, including retargeting and removal. The recovered particle scalar callback
  is a no-op, so it does not justify inventing particle-count or brightness scaling.
- **Blood-decal profile lookup:** the ordinary-hit splatter presentation now
  resolves the native Decapitate decal variants from the installed FX tables.
  Stock uses table `1E000076`; Icefire uses `1E000077` and a different green-blood
  material. Gore/hue gates, ground projection, fade and expiry remain intact. The
  underlying Decapitate asset is native; its reuse on ordinary hits is AC2E policy.
- **Startup and FX audio:** placed scenery and model startup sounds now use
  their native origin, scalar, day/night/player gates and interior visibility.
  Streaming updates do not restart finished one-shots; preview models do not
  duplicate world audio. Looping FX volume changes retain their playback context
  and follow authored ramp times. MusicInfo flags route Music and Player Music
  separately. Offline PCM tests and installed scenery tests cover both DAT sets.
- **Icefire FX script `5700000C`:** its first cue has authored phase `-0.01`.
  The decoder previously rejected the entire script. Retail `FxScript::GetTriggers`
  accepts cues already due at the first update. The client now retains pre-roll
  cues and dispatches them once on the first advancing update. Tests cover the
  installed record's event fields, the subsequent cue, and non-repetition.
- **Appearance opacity atoms:** the appearance reader previously skipped these
  records. It now resolves priorities, equal-priority replacement, and the retail
  `-999` applied-scalar sentinel. Appearance FX update opacity on existing meshes;
  zero hides a section, removing the effect restores its base appearance, and
  fractional values use a translucent material. Native material templates are
  version 24. Neither installed DAT contains these atoms, so this is recovered
  format support, not evidence that it fixes an existing asset in these sets.
  Unit tests and rendered 1.0 / 0.5 / 0.0 opacity checks cover both native texture
  stages and the fallback path in world and preview materials.
- **Profile-aware server coverage:** `Runtime::coverage()` now reads the same
  stock or 7230 skill table as the runtime. Previously a 7230 runtime could report
  stock IDs. A separate integration test validates every reported 7230 skill,
  record ID and race against that profile's table.
- **Repeatable diagnostics:** the inspector now supports all-record reads,
  surface-pixel decoding, and a scan through the actual render decoders. The new
  `dat_readiness` example uses the server's bootstrap and content validators
  offline without opening a socket or player store. The environment fixture now
  uses a body material valid in both profiles, rather than assuming the same
  numeric ID has the same meaning in Icefire.

## AC2E gameplay readiness

The stock server audit reports client version 7148, the `legions` content
profile, available geometry, and **11 passing validation groups**: bootstrap,
skills, skill effects, skill presentation, emotes, starter gear, Shelter quest
items, quest definitions, potion recipes, professions, and loot.

The loaded catalogs contain 26 crafting disciplines, 364 recovered production
recipes, 861 additional item profiles, 146 observed creature loot tables with
222 compatible items, 69 treasure-weapon profiles, 344 native trophy rules, and
312 native loot-quantity rules. No entries were withheld by those loot loaders
in this run. These counts describe implemented catalogs, not all retail content.
Retail random affixes and the complete treasure-weight formulas remain
unrecovered; observed bundles alone cannot establish the complete loot system.

The Legions skill audit covers 2,112 definitions.

- 677 have executable core effects, including 330 core profiles for the five
  playable races. This category does not promise all specialized behavior of a skill.
- 437 need specialized effect handlers.
- 29 need recall destinations or entitlement rules.
- 959 have no executable active effect decoded. This includes passive definitions.
- Nine have implemented passive mastery behavior; one uses bound-lifestone recall.

The separately validated 7230 profile reports 691 executable core definitions
(340 for the five playable races), 476 specialized definitions, 29 pending travel
definitions and 937 without a decoded active effect, again including passives.
Neither coverage count certifies area, multi-hit, combo or summon behavior.

There are 230 known NPC dialogue profiles and 121 recovered quest profiles.
Dialogue text and definition validation are not proof that every NPC starts a
quest, that each objective advances, or that all rewards and repeatability rules
work. See [content recovery](ADMIN_CONTENT_RECOVERY.md) and the
[gameplay implementation record](NATIVE_GAMEPLAY_PASS.md) for the implemented
flows and their documented limits.

The work still needed before calling this a fully functional game includes:

1. Verify the full native locomotion/action transition set in gameplay, including
   visual comparisons of camera-driven head poses across playable rigs.
2. Complete specialized skills: area and multi-hit targeting/timing, combos,
   summons, stacking categories, additional status effects, and travel rules.
3. Connect remaining NPC scripts to executable quest states and verify complete
   starter-to-overworld and later-region journeys, with valid placement,
   collision, respawns, quest drops, turn-ins and persistent rewards.
4. Recover and implement the remaining loot formulas and item modifiers rather
   than treating observed drops as complete retail treasure tables.
5. Complete expansion player races and their creation, equipment, skill and
   starter content. Their preview models do not establish server support.
6. Continue protocol/UI integration checks for Icefire inventory, interaction,
   chat, targeting and late updates. This offline review does not certify those
   reported live problems as fixed.
7. Verify remaining presentation paths: alternate native shaders, water and shore
   rendering, light/shadow stability, remaining FX callbacks, and audio
   event coverage. Some referenced audio data is absent from both installed sets;
   for example, the quest-completion chain references missing wave `0C00088F`.
   See [audio limitations](../Audio/README.md).

## Icefire interaction and missile follow-up (2026-11-13)

- The bridge previously discarded `PhysicsStory` missile preparation/fire hooks
  (kinds 2/3). Retail `StoryManager::CreateAndParentMissiles` / `FireMissiles`
  creates local visuals without requiring a network `CreateObject`. The bridge
  now preserves these hooks and their animation/attack-hook indices. The client
  reads missile definitions from the selected DAT, launches at native AnimInfo
  story triggers (`40000002`), follows the target, and destroys the transient
  visual on arrival. Stop/cancel removes queued releases; replacing a story
  flushes its remaining releases, following `FinishStory`.
- Javelin `316` and arrow `CF` definitions resolve in both installed sets, with
  native speeds of 25 and 35 m/s. This implementation covers the reviewed base,
  linear and parabolic attack-hook layouts; flight currently uses the existing
  target-following integrator, not full native parabolic/MissileParameters
  behavior. Kind-2 preparation uses the already equipped visual. Neither this
  work nor the test below certifies every missile/skill variant.
- Icefire's training Menhir Glyph is `47001AED` (Empyrean `47001AEC`), whereas
  stock uses `47001582`. `gmEntity::IsMultiItemUse` reads integer quality `2D0`.
  Item parsing and instance updates now retain that quality, and one-target
  items send the selected object's ID. A glyph without a selected target sends
  no request. Multiple-target collection still needs its native UI workflow.
  The tutorial journal instructs players to double-click the glyph, then click
  the Menhir Portal. The backpack now waits for that click and uses its exact
  target. Escape or a short right-click in the world cancels targeting. The
  native usage constructor with a one-element target list also runs in the
  offline probe. The tool hand-in uses a backpack drag onto the Shelter Scout
  or her visible name, including her selected name during a drag. These checks
  exercise client input and outgoing requests. Icefire owns quest advancement.
- Ordinary world hover keeps the native selection cursor. Local target and
  stance notices are removed, and generic UsageDone string `25000014/4E1AEC40`
  is quiet. Custom reply text, dialogue and errors are retained.
  AC2E also stops sending generic stance, pickup, drop and loot-success notices;
  inventory/animation events, quest replies and transaction amounts are preserved.
- All six `AC2.Network` tests pass on each DAT set (stock: two warnings; Icefire:
  none), including native equipment/glyph targeting, stale instances, death
  poses, missile launch/cancel/replacement and private player events. Bridge
  tests pass: 79 main plus five capture tests. Five additional opt-in DAT-oracle
  tests pass for Icefire selection/use, stance, individual transfer and bulk
  inventory descriptors.
- `AC2.Render.StoryMissileFlight` exercises the native Tumerok throw hook and
  captures a separate projectile at three positions with a graphics device.
  Stock and Icefire reports and frame evidence are under
  `Saved/IcefireInteraction/render-story-*` and
  `Unreal/Saved/Screenshots/StoryMissiles/` (ignored by Git).
- The initial constructor checks left the corpse errors and Scout dialogue
  unresolved. The subsequent capture comparison below identified differences
  in object movement, single-item pickup and the NPC recipient field. Client GUID-error logs
  include the last twelve whitelisted gameplay requests with timestamps and
  numeric object IDs, excluding credentials, names and chat. No live Icefire
  login or player message was performed in this pass.

### Icefire Human tutorial in 0.11.5

One continuous retail session now covers the Human route from the Drudge Digger
to the overworld. The source is `pkt_2017-1-22_1485083221_log.pcap`, SHA-256
`5a53b1c9ac8c50b0d6cf8aaf318d5efb9e5b4e97121dcf2e199c047b108ae407`.
The following numbers are zero-based reassembled game-message ordinals. The
replay compares complete outbound script descriptors after remapping VM-local
reference indices. It feeds the recorded replies through the native-profile
bridge decoder. The English strings below come from the Icefire installation.

1. **Drudge and tool, messages 1040–1080.** The Digger has a distinct corpse
   in cell `0298010B`. Opening the corpse lists the Imbued Digging Tool
   (`47001AF1`). The client uses the contained item's instance with no target
   (`82160016`). The server sends an approach and stop, advances quest
   `40000088` to phase 4, then confirms the same item moved from corpse to
   backpack with status 0 and direction 20. The reported Icefire room is
   `0299010B`. In Icefire's `cell_1.dat`, the Digger room, Scout room, portal
   room and vault (suffixes `010B`, `0112`, `0118` and `014D`) have identical
   payloads in blocks `0298` and `0299` after the four-byte record ID.
2. **Scout, messages 1338–1391.** Talking to the Scout and giving her the tool
   are separate actions. The give (`820E0036`) carries the same tool instance,
   the player's confirmed bag slot, quantity one, and the Scout's instance
   (`47002E03`, recipient type `0002004F`). The server confirms direction 36,
   sends the Scout's acknowledgement (`25002884/11DED2D4`), grants three
   distinct items, and advances the journal to phase 5, “Fight the Drudge
   Sentinels.” The DAT also has the Guard referral. The successful hand-in
   selects a different line.
3. **Glyph, messages 1904–2310.** Taking the Sentinel's Menhir Glyph
   (`47001AED`) advances phase 6. Using the backpack glyph with the Menhir
   Portal (`47001CE8`) as its single target advances phase 7. The server
   places the player in the vault (`0298014D`), consumes the same glyph and
   returns success. The client UI test exercises double-clicking the glyph and
   then clicking the portal.
4. **Shard, messages 2346–2679.** Speaking to the Advance Shelter Scout advances
   phase 8. Using the Menhir Shard (`47001BFF`) itself with no target starts
   scene `40000021`. The server moves the same player outdoors to `75B90031`
   and marks the shelter quest complete. The client subsequently acknowledges
   the scene. An older Human recording ends in `74BA0008`. The destination is
   supplied by the server in both recordings.

Independent retail recordings cover a Digger kill in `combat/brief.fight.1.elog`,
single-item looting in `quests/quest.step.begin.brief.fight.item.loot.msgbox.elog`,
and an NPC gift in `quests/ac2_quest_stepp_itemgive_to_npc_with_lvlup.elog`.
The gift descriptor agrees with retail `gm3DItemsUI` and the Icefire
`CInventorySystem` bytecode. Loot All uses a separate `820E0068` request in
`combat/brieft.fight.and.loot.elog`.

**Opening and closing a corpse.** In the January 2017 capture, client messages
1055 and 1904 use the Digger and Sentinel corpses with no target (`82160016`).
The server replies with contents (`820E005D`). Closing the loot window sends
`820E000C` with the corpse IID (1082 and 1942) and receives `820E0060` for
the same IID (1084 and 1944). The December 2005 quest-item capture has the
same exchange at messages 116, 157, 187 and 189. In both installed DATs,
`gmCWInterface::UpdateOpen(true)` sends `820E0047` for an explicit open,
and `UpdateOpen(false)` sends `820E000C`. The 2005 sample can be added to
the replay below with `--loot-2005 <path-to-quest.step.begin.brief.fight.item.loot.msgbox.elog>`.

**Reported errors.** In Icefire's usage table, 57 means the approach to the item
failed (`25000014/C88E374B`). In the inventory table, 1047 means that the
item was absent from the specified source container (`250004A9/C05FD0FE`).
Neither occurred in the January 22 tutorial recording. The retained Icefire
client log `AC2Play-20261125-022543` records a 57 during an overworld session.
A separate January 16 retail capture links a 57 to an overworld object use in
block `9CBE`. Neither identifies the reporter's transaction. The available
play logs contain neither of the reported GUIDs nor a matching 1047 reply.
Tests inject both rejections during a pending pickup and check retry and
ownership handling.

The instrumented 0.11.5 client writes `ShelterIntro-*.log` during the tutorial.
The Windows launcher uses `%LOCALAPPDATA%\AC2Unreal\Saved\Logs` and the Linux
launcher uses `~/.config/Epic/AC2Unreal/Saved/Logs/`. For a failure report,
attach the file from that session.
Each request line records the quest phase, item instance and template, source
and destination containers, bag slot, actual recipient, and Scout instance
where applicable. A transfer reply records both item IDs when a stack splits.
Use the reply's `requests=` field to find the numbered send and its original
phase, even if the player has since closed the corpse or selected another NPC.
The numbers are assigned by the client. Identical outstanding requests are
listed together. Missing ownership or target fields are marked partial when
one request fits. A GUID-only server notice has no request assignment.
A `local_refusal` identifies an attempt stopped before sending.

**Reproduce offline.** From the client checkout, prepare the reviewed subset
of the external recording in an existing local output directory and run the
opt-in bridge test.

```powershell
python Network/prepare_human_intro_replay.py <path-to-the-pcap> Saved/human-intro-replay.json
$env:AC2_HUMAN_INTRO_REPLAY = (Resolve-Path Saved/human-intro-replay.json).Path
cargo test --locked --manifest-path Network/Bridge/Cargo.toml --bin ac2-network-bridge recorded_human_intro_matches_pickup_gift_glyph_and_exit -- --ignored
```

Before the diagnostic change, the installed Windows 0.11.5 game and network
bridge matched the original Shipping artifacts by SHA-256. Ten Unreal automation tests passed with the Icefire DATs,
covering backpack input, inventory ordering, the journal, glyph targeting, the
shard camera and portal arrival. The replay establishes the recorded retail
server's decisions and the client's handling of them. The public Icefire
server's quest decision for the affected character remains unknown.

### AC2E comparison with the Human recording

The stock and Icefire DATs use different templates for the same interaction.
The stock Digging Tool is `47001587` and the Scout is `47001580`. Their Icefire
counterparts are `47001AF1` and `47002E03`. The bridge reads the active
DAT's inventory script packages for bulk loot, transmutation, and stopping an
attack. Account-service authentication alone does not identify the DAT family.

AC2E puts the tool and glyph in the eligible killer's corpse loot. Taking the
listed item, giving the tool, using the glyph on the portal and using the shard
are distinct actions. The journal reports phases 3–8 along that route and phase
0 on completion. It reconstructs the tool and glyph objectives from saved
inventory on login. The stock quest keeps its existing AC2E journal identity.
The server validates the actual backpack slot, item, recipient, range, and
quest state before exchanging the tool for three potions. The Scout replies by
localized tell. The client records the teller IID supplied by the server.

Both server profiles use the contained item's native Use request. AC2E also
accepts a conversation hand-in for clients that predate giving. Its corpse
currently reuses the dead creature instance and its temporary loot IID changes
on pickup. The move receipt includes both the corpse item and the owned item so
reports can be followed across that change.

`Network/test_starters.py` exercises this sequence on loopback with the stock
DAT. For the independent capture check, run `Network/prepare_human_intro_replay.py`
with the recording and a local output path, set `AC2_HUMAN_INTRO_REPLAY` to
that output, and run the ignored bridge test
`recorded_human_intro_matches_pickup_gift_glyph_and_exit` and server test
`recorded_scout_gift_decodes_and_returns_the_captured_receipt`. The latter
compares the pickup and Scout receipts byte for byte apart from the VM's local
reference ID.

## Verification and reproduction

- Unreal Editor and game targets, network bridge release and isolated server
  release builds: passed. The already running server was left untouched.
- Stock `AC2.Data`: 101 passed, including 16 with warnings; zero failures with
  the DAT directory explicitly configured. Warnings remain visible in the report.
- Focused opacity, FX-script and graphics tests: three passed, zero failures.
  The graphics test checks native RGB, direct-light shadows, base color and fades.
- Server suite: 358 passed across 26 suites, four ignored, zero failures. Fresh
  isolated UDP scenarios also pass corpse rename/inspection, combat-to-loot stance
  restoration, conversion, ownership/range checks, replay protection, inventory
  persistence, fellowship lifecycle, allegiance consent/reconnect and local,
  General, tell and membership-restricted chat delivery. No public chat was sent.
- Network bridge: 82 passed (77 main and five capture tests), seven ignored,
  zero failures. Tests cover initial qualities, private FX, ordered behavior
  release, object identity and existing inventory/chat/transport behavior.
- Nine focused Unreal tests pass on each DAT set: all six `AC2.Network` tests,
  full-day celestial lighting, interaction audio and scenery startup audio. Stock
  has three warnings; Icefire has none. These tests use the real DAT resources
  without connecting to a remote server.
- `AC2.Render.ServerTimeSkyCycle` also passes on both DAT sets with D3D12/SM6,
  capturing 06:00, 12:00, 18:00 and 23:00. It verifies visible, changing sky
  imagery and clock behavior, not complete sky-material or shadow parity.
- Audio bridge: six offline PCM/rendering tests passed; this does not test the
  physical output device or every gameplay audio event.
- Comprehensive DAT audits: both stock and Icefire pass every archive, pixel,
  terrain and strict render-record decoder check, with zero rejected records.
  The subsequent framebuffer change covers the last two stock selected-layer
  fallbacks. Unsupported alternate shader layers are counted independently.
- The combined Icefire `AC2.Data` + `AC2.Network` run completed 107 tests:
  90 passed (one warning) and 17 failed. `ConcurrentWindows` was rerun with its
  required Icefire crafting fixture and passed. The original invocation omitted
  `-AC2CraftFixture`. Sixteen groups were still failing at the end of that run.
  Earlier audio failures from a `-nosound` invocation passed with audio enabled.

On November 14, focused runs against both installed sets decoded every graph
and checked every motion-map binding (5,123 graphs and 11,659 bindings for
Legions, 5,045 and 11,752 for Icefire). All ten race/sex models passed the
selection and pickup/putdown checks. Tests for equipped weapons during running,
mounted and swimming clips, casts, combat, death, animation FX triggers,
native controller tables and looping FX timing passed on both profiles.
The projectile script test checks a different effect count and duration on
each profile. The portal test streamed a dungeon arrival and outdoor
destination across 1,603 frames on Legions and 1,745 on Icefire. These are
offline client results. A two-client AC2E test exercised the native Enter_World
effect for the arriving player and an observer. Both installed DAT profiles
also rendered the effect, drained its particles after StopFX, and snapped a
nearby avatar to a new teleport stamp before resuming movement interpolation.

Four retail portal captures place the owner in portal space, lock movement and
play Portal_Use and Enter_World on the traveler, followed by Activate on the
portal. AC2E implements that sequence for ordinary routes and the Menhir
Glyph. A three-client UDP test measured 1.50 seconds to transfer and verified
effect order for the owner, a nearby observer, and an observer arriving during
travel. Movement resumed after the owner acknowledged the destination. Recall
uses a separate native sequence, with a release at eight seconds and transfer
at ten. Both DAT profiles resolve the avatar and portal effects to particles.

NativeWindowLayouts, ProfilePanels, NativeCursors, ConcurrentWindows and
LiveExamination also passed on both DAT sets. A local AC2E server and two
clients exercised live monster vitals and the equipped weapon's chance to hit,
item inspection before and after loot transfer, and rolled item stats after a
restart. An observer examining another player's equipped staff received the
same 115 damage, treasure level 56 and level 1 requirement as its owner.
Examination and combat now use the same damage lookup for rolled weapons and
the Arwic and Esper quest weapons. The hit percentage comes from the combat
resolver and includes active
attack and defense modifiers. It describes the examining character's normal
attack against that living target.

On November 14, `NativeCharacterMatrix` and `SkillEquipmentFeedback` passed on
both profiles. The character importer reads slot and armor qualities from the
active DAT and matches both the original entity and qualities records before
using recovered pile/worn apparel metadata. Three Icefire Linvak scrolls reuse
Legions Guardian armor template numbers. The regression checks that they have
no armor or equip slot, verifies seven actual wearables on both profiles, and
exercises six starter weapon types with their native hotbar artwork.
`NativeEquipmentLifecycle` also passed on both profiles. Dressed and undressed
Tumerok rigs at the shortest/widest and tallest/thinnest scales had a maximum
tail seam gap of 0.00095 cm across the sampled animations. D3D12/SM6 captures
of both sexes and scale extremes passed against both DAT sets.

Both vault-arrival walk-away routes and the retail radar tests passed on both
DATs. The Icefire fixture had loaded stock entity and visual IDs. The vault
fixture now resolves the shard, scout and exit in the active archive, and the
client identifies portal markers using that archive's radar category. A stock
portal ID also names a Thunderstorm pet in Icefire.

The November 13 Icefire run identified these regression groups.

- Academy scenery and stair repair expectations (`AcademyStairCollision`).
- Fonts, map resources and numbered/item shortcut frames (`NativeFonts`,
  `NativeMapResources`, `ItemShortcuts`, `TextShortcuts`).
- Prop icons and material culling fixtures (`WorldPropsAndInventoryIcons`,
  `NativeMaterialCulling`).

On December 16, all 113 `AC2.Data` tests passed on each DAT set under UE 5.9.0.
The page-ten shortcut now sends its private message with the original punctuation
and spacing. Both archives place the same two mushroom meshes in cell
`03FD012A` using different entity IDs. The client now grounds both pairs and
loads the map backdrop from the active UI layout. The map tests exercise
Icefire’s standalone navigation window and grouped Arwic gateway label, and
the font checks use each creator layout’s own font IDs. The D3D12 tent tests
load the circus tent placed in block `6EAD` and check exterior, interior wall
and roof views in both world and preview lighting. These checks use local DATs
and a captured outgoing chat command. Legions still references the missing
sound record `2A0008BE`.

The next effect audit traced that reference to quest effect `410004E1` in
`1E000057`. Legions supplies particle `39000457` alongside the missing sound.
Icefire supplies both sound `2A000424` and particle `390002A2` for the same
key. The client now resolves the selected sound when it schedules playback.
A missing cue can skip audio while the effect’s particle still runs.
`FXNode::GetSoundID` and `GetParticleID` preserve the native list order,
duplicates and silent entries. `FXManager::DoStartupFX` and `DoTargettedFX`
check for a particle before `DoParticleFX` selects the emitter. Startup model
effects use the terrain-specific node for lighting and particles as well as sound.

On the rebuilt UE 5.9.0 client, each archive passed all 114 `AC2.Data` tests
and the D3D12 `NativeEffectLighting` and `StoryMissileFlight` tests with zero
automation warnings. The earlier Legions data run reported 210 unrequested
lookups of `2A0008BE`. The regression exercises both an unplayed reference
and a direct request for the missing cue. Reports and frames are under
`Saved/EngineMigration/5.9/retail-fx-playback` and `retail-fx-render`.

Full generated reports and logs are local under `Saved/DatReview/` and
`Saved/Tests/compat-*` (ignored by Git). Rust output is in
`Saved/test-compat-{server,bridge}.log`; the fresh local scenarios are recorded in
`Saved/test-compat-{corpse-loot,social}.log`. Reproduce from the repository root,
using the locally configured Unreal and Rust toolchains:

```powershell
$editor = 'C:/Program Files/Epic Games/UE_5.9/Engine/Binaries/Win64/UnrealEditor-Cmd.exe'
$project = Join-Path $PWD 'Unreal/AC2Unreal.uproject'
$data = Join-Path $PWD "Asheron's Call 2 - Legions"
& $editor $project -run=AC2Inspect "-AC2DatDir=$data" `
    -FullRecords -SurfacePixels -FullTerrain -NativeAssets -Environment -RenderRecords `
    "-Output=$PWD/Saved/DatReview/ac2e-audit.json" -NullRHI -unattended

# Repeat the inspector with the Icefire snapshot as $data and a separate output.
# Both recorded strict inspector runs now exit 0 with no rejected records.

$env:PYREALIUM_UNREAL_LEGIONS_DATA = '1'
cargo run --manifest-path AC2E/emulator/Cargo.toml --example dat_readiness -- `
    $data Saved/DatReview/server.json
cargo run --manifest-path AC2E/emulator/Cargo.toml --example skill_coverage
cargo run --manifest-path AC2E/emulator/Cargo.toml --example skill_coverage -- --7230
cargo test --manifest-path AC2E/emulator/Cargo.toml
```

Use stock `$data` for `dat_readiness`: Icefire is a client compatibility target,
not an AC2E content profile. A successful catalog check has the limited scope
recorded beside it; `fully_functional_game_verified` remains false. Likewise,
read Unreal automation's JSON test results: process exit zero alone does not
mean every automation test passed.

## Icefire giving and ground drops (2026-11-13)

The inventory drag handler previously sent a ground drop even when released over
an NPC. It now resolves the release target and sends a separate give request for
a living creature/player. Invalid, stale or dead recipients cancel the transfer.
Equipped items must first be moved into the backpack.

The admin 7148, Legions 7160 and client 0930 decompiles show
`gm3DItemsUI::FinishFind3DTarget` using a null IID for ground and the picked IID for
a recipient. `FinishItemDrop` passes target slot zero. The installed DAT's
`InvMoveDesc::3F` preserves unsigned IDs and ordinals; its
`CInventorySystem::DirectiveMoveItem` branches assign move type 33 for
creature-to-world and 36 for creature-to-creature. Icefire requests now follow
those descriptor types and destinations. AC2E's existing bounded ground-drop
protocol is preserved; NPC giving on AC2E is not implemented by this pass.

Confirmed whole-item outgoing replies release local ownership once. Rejections
leave the item intact; split replies leave the original stack for authoritative
quantity updates. There is no optimistic inventory deletion.

Validation: 80 bridge tests and five capture tests passed; four independent
constructor/setter oracle checks passed (give/drop on each DAT); all seven
`AC2.Network` tests passed with stock and patched Icefire data, including actual
Slate inventory dragging and transfer lifecycle cases. Client, editor and release
bridge builds succeeded. Ignored logs/oracles are in `Saved/IcefireInteraction/`.

Limits: the UI transfers whole stacks and does not yet show retail's quantity
picker. The oracle executes the descriptor constructor and move-type setter, not
the full stateful native UI transaction. No live Icefire connection was made;
server acceptance, NPC rewards/dialogue and previously reported corpse error GUIDs
remain unverified by this pass.

## Dropped-item visibility and examination traffic (2026-11-13)

Inventory objects retain their visual description while contained, but a native
world-position notice did not recreate that model. The client now restores it
at the server's location when the item becomes a world object. Position before
inventory removal, removal before position, and full world creates overriding
stale bag ownership are covered. Removal alone does not invent a placement.
Object incarnation checks and wrapping position stamps prevent delayed movement
from resurrecting an item after pickup; container recreation clears its old
world placement.

The recent Icefire log contains server error
`0cc7fea5-036e-47d3-9dd7-51587c024832`, preceded by twelve consecutive examination
requests for one object at approximately half-second intervals. The client had
polled every visible examination panel even when nothing changed. It now
refreshes on received quality, death, visual and inventory changes, retaining
one outstanding request and coalescing changes that arrive during it. Explicit
examination still works; closed or removed targets do not poll. The server error
remains visible and is not treated as a successful operation.

Validation: the client and editor builds succeeded. All seven `AC2.Network`
tests and `AC2.Data.LiveExamination` passed on stock and patched Icefire data.
Drop tests instantiate actual DAT geometry and verify position, both packet
orders, pickup, duplicate/stale packets, instance zero and stamp wraparound.
Examination tests cover changing health/vigor, equipment, corpse transitions,
pending replies, closed panels and timeouts. Reports are under the ignored
`Saved/IcefireDropReview/` directory. Stock fixtures reported missing resource
`2A0008BE`, and the synthetic equipment fixture reported `00000000`; neither
caused a failed assertion.

Limits: no live Icefire connection was made. The GUID correlation does not prove
that examination caused the server exception, nor that every Drudge death or
loot transaction is fixed. Icefire's exception trace for that GUID is still
needed to determine the underlying server failure.

## Retail inventory packet comparison, November 27, 2026

The local capture sweep deduplicated 773 files by SHA-256. The reassembler
recovered application messages from 760. It reported 17,260 invalid fragment
bounds, 915 incomplete assemblies at end of file and three unsupported
containers. The two client/server script envelopes accounted for 90 distinct
request selectors and 125 reply selectors. The numbers below apply
to recovered messages in these inputs. They do not establish what the entire
shutdown archive contains.

- All 655 captured ground-drop requests used `0x820e0036`, move type 33, a
  zero target IID and destination slot zero. AC2E now uses its authoritative
  player position for placement. A checked-in request/reply pair from
  `dropping.item.elog` verifies the type-33 `0x820e005e` receipt.
  The 374 observed NPC gifts used move type 36. The bridge now builds the
  same drop and gift descriptors for both login paths.
- A corpse opens with `Use` on the corpse IID. Picking up one item sends
  `Use` on that item's IID with target zero. Closing sends `0x820e000c`
  with the container IID. The sweep counted 2,286 closes. Both normal double-click and the explicit
  bridge open command send Use. The bridge and AC2E
  have retired the HTTP login flag that previously selected the single-item
  pickup protocol.
- All 1,626 backpack rearrange requests used the same 51 field tags. Source
  slot and quantity are typed unsigned even at slot zero or quantity one.
  The request leaves icon, definition and physical appearance unset. Retail
  sends counts up to 100,000 on ground drops. AC2E now decodes the full wire
  quantity and validates against its inventory when applying the request.
  Saved quantities are 32-bit and AC2E has 78 backpack slots.
- The sweep found 166 take-all requests, 25 Legions transmute-all requests
  and 3,384 Icefire transmute-all requests. The shared selector numbers have
  different meanings across the two WLibs. AC2E uses the Legions selectors.
  The bridge verified 12,091 captured inventory messages. The AC2E comparison
  covered 5,016 applicable messages, validating request decoding and reproducing
  the reply payloads after substituting the capture's VM handles. The replay
  includes complete and partial results, independent per-item and operation
  codes, retained items, and an early rejection with null list references.
- All 42 recovered character-creation submissions used queue 4. The bridge
  selects that queue for character creation and uses the codec's queue for
  other messages. An equip reply can contain a nonzero value in slot zero
  during a successful equipment swap. The bridge now reads the equipped
  location and no longer reports that value as a rejection.
- Eleven backpack-to-chest deposits used move type 34. The retained examples include
  `dropping.item.into.chest.elog` and `drop.item.into.chest.and.pick.it.up.again.elog`.
  The two recorded recipient types are `0x103` and `0x20103`.
  Four deposits moved 100,000 units. Single-item pickup used `Use` on the
  stored IID and a type 20 move receipt. AC2E journals each whole-stack
  transfer between the backpack and an open, unlocked placed chest. The
  server honors `Container_MaxItems` in the DAT (40, 50 or 100 on the
  placed chest templates with overrides). It uses a local replication bound
  of 256 when that property is absent. The Legions DATs give
  24 materials an individual stack limit of 1,000,000.
  `Network/test_chest_storage.py` exercises shared visibility, journal
  compaction, restart and pickup by a second player over loopback UDP.
- The Icefire capture set contains 159 Take All requests / 157 replies
  (`820E0068` / `820E006C`) and 3,384 Transmute All requests / 3,375
  replies (`820E0065` / `820E006A`). Legions contains seven Take All
  exchanges (`820E0068` / `820E006A`) and 25 Transmute All exchanges
  (`820E006C` / `820E006D`). These are observed messages from 760 readable
  captures out of 773 distinct files.
- AC2E now binds the reply to the validated request package throughout
  the reach and transfer. Legions uses `20EF` and `234B`. Icefire uses
  `1B58` and `1B59`. This also covers the Sentinel corpse before the
  Explorer handoff. The protected Menhir Glyph stays available for pickup.
- In the Legions capture with SHA-256 beginning `589419aa`, Take All moves
  five items, returns 33 individual type-20 move failures (1085, target slot
  78), then reports detail 1085 and overall success with both IID lists.
  Both DATs map 1085 to backpack capacity (`250004A9/1DD93C43`) and 1105
  to quest-item protection (`250004A9/3BA435C6`). The fully occupied AC2E
  test applies the recorded all-items-refused convention to 1085. The replay
  contains no Take All completion with overall status 1085.
- `ac2_loot_allmoney_btn.elog` shows a contain event, a type-20 money-bag
  move, a gold balance update and an item removal for each sale, followed by
  the bulk result and backpack contents. AC2E now commits placed-chest bulk
  moves in one journal record. It reads the DAT item value and quest flag,
  uses an existing AC2E sale price where the DAT value is absent, and retains
  items without a supported price. A full pack can transmute eligible items
  without allocating a slot. The bridge distinguishes money-bag moves from
  acquisitions and decodes the receipt's gold amount. The Icefire capture
  `quest bestow.pcapng` also records the money-bag move. The per-item
  wire fixtures include both DAT families.
  `Network/test_chest_storage.py` exercises partial and full packs, a second
  viewer, retained quest loot, retries and restart over local UDP.
- Partial chest deposits use the same quantity-bearing type-34 request. Across
  the 11 captured deposits, ten Legions replies and one Icefire reply moved a
  whole stack or item with its original IID. The Icefire request/reply is
  69680/69688 in `pkt_2017-1-26_1485420790_log.pcap`. Its optional second
  heap object is present in the retail reply. Running the constructor and
  move-type setter on both installed DATs reproduced the 70,001-unit request
  used by the regression. The test supplies the captured recipient type and
  normalizes the VM-local heap handle.
- The direct chest split and merge receipts are inferred from the shared
  `InvMoveDesc` representation. Legions `splitting.a.stack.elog` (2/4)
  and `stacking.items.elog` (1/2) show backpack splits/merges. Icefire
  `pkt_2017-1-29_1485726704_log.pcap` (6654) shows a 5,000-unit split,
  and `pkt_2017-1-14_1484442361_log.pcap` (6188) shows a seven-unit
  merge. Split receipts carry a new IID in field 28 and the source IID
  in field 44. Merges clear field 28, leave the existing destination IID
  in place and send its quantity as public integer quality `0x106`.
  Icefire also uses the split/source IID pair in cross-owner moves
  (`pkt_2017-1-27_1485555779_log.pcap`, 94420). Retail `gmStackUI` and
  `gm3DItemsUI` pass the selected quantity to `MoveItem`.
- AC2E merges only at the requested slot when the item definition, appearance,
  roll and stack rules match. A full chest can accept that merge. AC2E rejects
  quantities above the source count or destination capacity without changing
  either stack. Previous whole-stack journal records retain their original
  insertion behavior. A new split or merge commits both quantities and IIDs
  in one record. The two-player restart test follows 100,000 Hide through an
  initial 70,001-unit split, a 12,345-unit merge, a final 17,654-unit merge
  and pickup by the other player.
- Chest-to-backpack double-click uses `Use`. Legions
  `drop.item.into.chest.and.pick.it.up.again.elog` #67 and #103 show two units
  moving with the original IID. Icefire `pkt_2017-1-29_1485705509_log.pcap`
  #184840 and #184850–184853 show a pickup absorbed into an existing stack:
  the type-20 receipt names the chest source, property `0x106` updates the
  destination, and the server destroys the source. Icefire Take All shows the
  same sequence in `pkt_2017-1-27_1485500185_log.pcap` #111952–111955.
  The two absorbed receipts have byte-level regression fixtures.
- For a quantity chosen by dragging, retail `ContainerDisplay::FinishListBoxDrop`
  supplies the source and destination containers, both slots and the count to
  `MoveItem`. The Icefire and Legions DAT classifiers select type 20 for a
  chest-to-player move. Both native constructors were checked with 70,001
  units. The recovered captures have no client-originated type-20 drag or
  type-20 receipt retaining a partial source. The explicit split implementation
  uses the DAT request layout and the observed inventory split/merge conventions.
- AC2E journals both sides before acknowledging a withdrawal. A split into a
  free cell retains the chest IID and gives the backpack portion a new IID.
  A merge keeps the backpack IID. With a full backpack, a compatible stack
  can receive units up to its cap. A move requiring a new cell returns 1085.
  Take All can absorb multiple stacks and leave incompatible items in the
  chest. The two-player UDP regression checks counts, IIDs, observer state,
  retries and journal replay after server restarts.
- At the stack limit, Icefire `pkt_2017-1-24_1485308826_log.pcap`
  #94009–94012 shows Take All increasing a Shadow Totem stack from 9 to
  its DAT cap of 10 and destroying the source IID. At #185094–185096 the
  next totem keeps its own IID and changes owner to the player. Single
  pickup #188997–188999 increases that second stack from 1 to 2 while
  the first stays at 10. Single pickup of a Singularity Key also shows
  9 to 10 in `pkt_2017-1-29_1485680694_log.pcap` #25112–25113.
- The overflow review included variable-length move receipts with optional
  appearance data. All 772 successful single pickups and 375 successful
  Take All item receipts in the reviewed Icefire set moved one unit
  (type 20, excluding sales). Legions has six two-unit pickups of the
  Eater of Souls Token (`470033f5`, native cap 25) in
  `drop.item.into.chest.and.pick.it.up.again.elog`. The captures do not
  establish retail behavior when two incoming units compete for one unit
  of headroom. Legions does establish the capacity reply: `589419aa…`
  #3814 and #26284 report 1085 for single pickup with target slots 11,
  24 and 50 all set to 78 and flag 41 set to 1. Bulk failures in the same
  file (e.g. #2823) use 78 with flag 41 cleared.
- For this unobserved crossing, AC2E keeps an automatic pickup whole.
  Single Use and Take All look for a compatible stack that fits the
  entire quantity, then for a free cell. With neither available, the
  source stays in the chest. The UDP regression starts with 24 tokens
  in the backpack and two in the chest, and checks counts and both IIDs
  after restarting for each pickup method and capacity. It also checks
  an exact fit and a second compatible stack in a full backpack.
- Native DirectPlay GUN login
  remains unimplemented. AC2E and Unreal have retired the custom friends
  world transport. Neither private selector appeared in the recovered calls.
  The account website and launcher are separate services.

To reproduce the comparisons, run
`python Network/prepare_inventory_replay.py <capture inputs> --output inventory-replay.json`
and set `AC2_INVENTORY_REPLAY` to the absolute output path. Run the ignored
Cargo tests `recorded_inventory_requests_and_bulk_results` in the bridge and
`stock_bulk_wire_matches_recorded_inventory` in the emulator. The JSON
contains the selected inventory messages and source digests for local testing.
Each reported replay ordinal refers to a reassembled application message.
To verify pack boundaries, add `--pack-output packs.json` for 2017 captures
with player-load messages. Set `AC2_PACK_REPLAY` to its absolute path and run
the ignored bridge test `captured_player_pack_layouts`. The extractor checks
the four RList references against the two-integer heap descriptors. The
January 23, 28 and 29 sample yielded six distinct layouts, including empty
and full secondary packs. Keep the raw player-load fixture local.
The three extensionless captures under `Veg_AC2_Packets` were passed as
individual inputs alongside the extracted directory. No live Icefire login
was used. Unreal automation exercised giving/dropping, inventory ordering
and the Friends panel with Legions and the saved Icefire DAT revision
`1794814197304811200`. The Icefire diagnostic test intentionally injects a
server error to exercise its logging path.

#### Warder missions and Esper Vault

AC2E supports [solo and fellowship routes](../AC2E/emulator/content/README.md#warder-missions-and-the-esper-vault).
The 7148 decompile of `gmQuestInfo::StreamPack` separates status, phase,
challenge, expiry and retry. The update reason is outside that record.
The comparisons use reassembled message indices in the January 2017 logs.

| Recording and messages | Evidence used |
| --- | --- |
| 1485105947 #103, 229, 291–292, 315, 406, 410–412 | Cragstone challenge 10, five phases, no deadline, Flurry and 1,000 XP |
| 1484948355 #104347, 107058, 107291, 113193, 113227 | Recipe grant, three distinct fragments and a separate helper, library portal, return and Blueprints |
| 1485106531 #264 and 1485106933 #2836, 8810, 11975–11979 | Fort challenge 12, three phases, no deadline, 1,700 XP and Cobalt Glyph |
| 1484948355 #117096, 117567, 120997, 125299–125301 | Tunnel portal, map, exit and three Mystics |
| 1484774003 #104078, 108382–108509, 108882, 109036, 110303, 118725–118734 | Potion Raid challenge 12, guard and chest placement, kill, key, potion, 1,500 XP and referral |
| 1484774003 #142570–142573, 156143, 160292, 164433–164437 | Dantry introduction earns 600 XP, challenge 15 book pickup starts behind the boss, 4,000 XP and Counselor referral |
| 1484948355 #54048–54049, 62208, 62855, 78123, 78151–78152, 150778–150779 | Counselor visit advances the referral before the head hunt. Both challenges are 20. Give uses move 36 and receiver class 2004F. Rewards are 13,000 and 5,000 XP. Repeat timers are 72 and 20 hours. |
| 1485174537 #28–29 and 1485174980 #7, 3186–3187 | Second confirmation of hunt and referral rewards |
| 1484598119 #57925, 61305, 61625, 61745–61801, 61989 and 1485105545 #2705 | Esper dungeon entrance, two inner portals, use of portal 1C, vault exit and Keeper |
| 1485106933 #11975–11979 and 1484774003 #31194–31200, 118722–118728, 164422–164491 | Reward quests 4000010A through 4000010D. Challenge −999, one hour to claim, no retry. The helper uses Dantry to claim the Sigil. |
| 1484948355 #103048, 110001–110022, 110058, 110082–110110 | Emblem Use on Order Cache, five item creates, Talisman pickup, four transmutations for 33 gold and Close |
| 1484948355 #119514–119528 | Sentry death, two militia and their two attached weapons |
| 1485105545 #3004–3009, 3241–3254, 3265–3276, 3365 | Portal to shard room, shard Use, Activate, AwardScene, PlayScenes and completion graph |

Stock recipe `6F001F15` corresponds to `6F0002BE` on patched Icefire.
Flurry uses `6F00020B` and `6F001A9F` respectively. Both effect graphs carry
stat `30129`, duration 10,800 seconds and factor 1.2. AC2E applies the
factor to attack recovery. It keeps the old journal policy for `qsc1`,
writes new Prosper interactions as `qsc2`, and reconstructs `wm1` actions
from saved inputs. No additional client opcode is needed.

The Esper Keeper's DAT death effect completes `40000038`. The archived
Esper Vault guide supplies the level recommendation and 800 XP / 400 point
award. The level gate, award on the kill, 20-hour vault retry, one-minute
chest unlock and per-player access are AC2E choices. Fragment rates are
sample estimates. Base XP matches the cited runs. No complete level scaling
curve has been established.

**Fellowship credit.** The 7148 decompile of `FellowshipHelper::UpdateXP`
gets the XP hash from `gmCWInterface::GetFellowXPHash`. Neither that path
nor the quest journal gives a server-side quest distance. In the paired
Emerald Mines recordings 1485557660 #132531 and 1485555779 #100813, both
clients receive quest 4000018B with the last observed player positions
60.75 meters apart in block 565E. Position updates can be several seconds
old. These observations support testing a longer range, but cannot establish
the Warder cutoff. AC2E uses a provisional 64 meters in 3D between players
for these quests. Combat XP sharing keeps its 40-meter limit.

Each credit checks the current objective, life state, visibility, world
and distance separately. Loot rotation and XP sharing do not gate quest
progress. Each eligible character has a separate durable transaction.
Recording 1484775789 shows the carrier using the loose book (#39831) and
giving that item to Dantry (#44113). Its helper in 1484774003 was about
1.03 meters away at pickup and 2.25 at hand-in. Both progress through the
introduction and book objective. Only the carrier acquires the book and
receives the Sigil immediately. Helpers can collect their own Sigil from
Dantry for an hour. The original start time persists through logout.
Old deferred returns keep their previous behavior on replay.

**Order Caches.** `AC2E/emulator/tools/recover_order_caches.py` joins
the local placement and loot audits to reassembled 820E005D item lists,
checks the 40000044 Emblem lock and generator in both archives, and
validates individual gold changes against 820E006A totals. The item map
uses 44 pairs. The quality-10 Mundane Celestrum variant matches on geometry
after excluding renumbered resource IDs. The 470011B4 / 47000F1F pair
matches on nested strings, physical record, visual and all qualities except
the resource ID and appearance icon.

The 7148 and 7160 client decompiles of `gmCWInterface::LootAllFromContainer`
and `TransmuteAllFromContainer` pass the container ID to the game interface.
The client displays the server's list. Its generator labels and chest
templates establish the profile and key, but do not supply drop weights.

| Generator | Location cells | Evidence and AC2E behavior |
| --- | --- | --- |
| 1008 Standard Low | 05F9012F, 07F30140 | Eleven complete openings from 1484095101, 1484774003 and 1484948355. Nine have five items and two have seven. |
| 1013 Weapons Low | 7CB9013B | 1485732337 #174639 is the one populated opening. Randomized rolls retain four weapons, two armor drops and one other item. |
| 1001 Armor High | 858D012A | Five to seven drops with a majority of armor, including shields. |
| 1009 Trinkets High | 70970119 | Seven drops, four to six of them jewelry or potions. |
| 1010 Trinkets Low | 9AB5012A | Five drops, three or four of them jewelry or potions. |

Standard Low draws one observed opening for size and first slot, then
draws each remaining slot independently from the same slot in all records
of that size. Repeated observations give proportionally greater weight.
This keeps the observed item frequencies in expectation while allowing
new combinations. Each sampled price stays with its own drop. Zero in
the price array means no observed individual sale. All 66 instances have
a separate Examine value, and the known sales agree with those values.

Weapons Low keeps the role order from #174639. Across the twelve
openings AC2E has 28 weapon, 26 armor and 12 other occurrences. A draw
takes four, two and one respectively without replacement. Every weapon
occurrence now has inclusion probability 4/28 per opening. Previously
the fourth weapon could only come from the three openings that had a
fourth weapon. Source order only controls display after selection.
A Decoy has one of twelve remaining tickets in this model.
Seed 106991268 reproduces all seven original items and 131 gold. Seed 7
gives a different opening with two different Stump Drums.
The Weapons Low response at 1485762287 #10288 had no listed items. It
cannot establish the probability of receiving an empty chest.

**Item instances.** Run `AC2E/emulator/tools/recover_order_cache_rolls.py`
with the corpus root, Icefire folder and Legions folder after rebuilding
the base tables. The importer follows the full 64-bit IDs in each
820E005D list through CREATE (10058) and Examine (820A0009), including
repeated template IDs. It resolves the nested 7556141B name using both
English DATs, checks the implement and equip mask, and compares the eight
effect graphs across editions. Preservation on singleton 700009AC uses
2500128F on Icefire and 250014B2 on Legions.

The private K grant saves the unique CREATE index in the versioned
catalog. Keep those indexes stable for journal replay. The game receives
the resolved English name and value through gmWeenieDesc::StreamPack
bits 4 and 1000 hex, in the order used by both 7148 and 7160.
Each drop keeps its own price, name and Examine stats. Weapon damage
samples the recorded integer range uniformly. Basic attacks use the
captured vigor cost. Existing equipment appearance and race checks still
apply. Delay, shield rating and enchantment slot counts are descriptive.

**Suffixes and rank evidence.** The importer checks eight singletons
in both editions and writes `order-cache-effects-v1.json`. The graphs
use value row 31ED on Legions and 1B8D on Icefire. Magnitude lives at
field 38 or 37 respectively for periodic vitals. Both use field 36
for stat modifiers. The parent weapon graphs 70000987, 7000099B and
700009E2 carry 1.0 at field 31. Their applied children carry 0.1.
The local Pyreal EmpProperties names Effect_ProbabilityOfApplication.
The decompiled client exposes the equip and loot actions through
gmCWInterface (7148 at 004504F0 and 00450730, 7160 at 00451630 and
00451870). These take the item and slot, or the container, without
choosing rewards or rolling an effect.

AC2E reads the applied child factor as the chance per successful
damaging direct weapon hit. The 10% probability remains an inference.
The capture scan found no usable set of paired hits and activations
for these three effects. A repeated trigger refreshes the duration.
Damage over time cannot trigger another effect.

For each pair below the 820A0009 target matches the full source ID
at slot 18 of the 82080017 EffectRecord. Slot 8 is a float. In all
seven cases its integer part matches Examine Spellcraft. Preservation
uses the item as both source and caster with flags C1 and an indefinite
duration. Potions use the player as caster and flags 42.

| Recording | Examine → effect | Displayed Spellcraft |
| --- | --- | --- |
| 1484948355 | 110046 → 110134, 147079 → 147115, 177154 → 177168 | Preservation 9, Devotion 59 and 88 |
| 1484979989 | 42760 → 42787 | Preservation 21 |
| 1484860325 | 15689 → 15695 | Inner Calm 81 |
| 1484095101 | 94608 → 94679 | Recovery 1 |
| 1484598119 | 62142 → 62155 | Recovery 1 |

AC2E uses each cache item's observed integer Spellcraft with the
piecewise linear DAT curves and clamps at the endpoints. Exact fractions
are unavailable for the cache potions. AC2E rounds health, vigor and
defense to the nearest integer. Regeneration retains its multiplier.
The captures establish the rank input and duration, not the original
server rounding rule.

| Effect | Singleton | AC2E behavior for recorded rolls |
| --- | --- | --- |
| Sickness | 7000098C | Drains 4 vigor each second for 15 seconds |
| Smoldering | 700009A0 | Drains 5 health each second for 15 seconds |
| Stream | 700009E7 | Multiplies creature combat speed by 0.9 for 15 seconds |
| Sturdiness | 70000979 | Adds 1 armor on supported worn apparel |
| Preservation | 700009AC | Spellcraft 9 gives +4 magic defense in the neck slot |
| Recovery | 70000A00 | Spellcraft 4 restores 9 health each second for 120 seconds |
| Devotion | 70000A18 | Spellcraft 40 reaches 50 vigor each second for 30 seconds |
| Inner Calm | 70000A1C | Spellcraft 89 multiplies vigor regeneration by 1.945 for 300 seconds |

In 1484948355 the successful 820E0051 at #110135 uses slot 400 hex.
The talisman is restored from inventory on login and loses its effect on
removal. The protection affects only magic defense (800002), including
when another defense buff is active. The Beldam, Pain, Sorrow and Torment
Crone templates have normal magic attacks in both DATs and in 100A8
stories #59333, #136448, #58906 and #56479. AC2E uses magic for those
basic strikes (730 on 7230, 1E7 on Legions), keeping the existing range,
timing and damage rules. This does not reproduce the complete mixed
spell rotations. Other creatures retain their previous melee resolution.

**Estimates.** The archived AC2Wiki Order Cache article describes favored
categories with occasional other items. It includes shields in armor
and identifies jewelry and potions for the trinket locations. No populated
openings were recovered for 1001, 1009 or 1010. AC2E borrows the counts of
total and favored slots from nine openings of the related Singularity
Trove armor profile 1014 in 1485500185 #187124–188294. The Linvak scroll
slot becomes an ordinary off-category slot. The item definitions, affixes
and prices from that trove are excluded. High and Low trinkets use its
seven- and five-item samples respectively. This tier distinction is an
AC2E choice. Each item occurrence in the twelve populated Order Cache
openings gets one ticket. The two pools are drawn without replacement
per ticket, so repeated templates can yield distinct items. The current
trinket pool covers a Gold Ring, Blessed Talisman and Potion.

The original generator weights and unobserved tiers remain unknown. Closing discards leftovers.
The opener has five minutes before expiration. Asheron's Cache uses a
separate lock and is outside these tables.

**Placements.** `PositionPack::StreamPack` (7148 address 0069BE20) packs
the heading into the upper byte of the motion word. PositionPack 10086
provides the arrival cell, coordinates and facing for Old Cragstone Library
and Underground Tunnels (1484948355 #113191 and #120993), the manuscript
cave (1484775789 #30589) and the four successive Esper crossings
(1485105545 #122, #2675, #3030, #3286). The loose manuscript position
comes from 1484775789 #35055.

| Crossing | Evidence |
| --- | --- |
| Cragstone Library exit | `cragstone.excavation.library.exit.elog` #29–43 reaches 78A5001E facing 220. This agrees with pad 675 and the Far Exit in 1485732337 #199728. The near exit still uses pad 676. |
| Cragstone and Warder Hideout entrances | 1485732337 #192095 and 1484774003 #98885 |
| Warder Cache | Portal 4007F30000000012 at 07F30146. 1484095101 #96628, #112434 and 1484774003 #118970–118985 agree on 07F3013C. |
| Exit to Surface from Warder Cache | 1484095101 #112571 names portal 4007F30000000011. Its return to 91990017 uses the Hideout surface pad 136. |
| New Arwic Mines | 1485732337 #176050, #176573–176643 and 1484598119 #41451. AC2E keeps the arrival XY and heading 84 and uses the local ground at 166.6725 m. The recorded client fell from 167.867 to 166.690 m immediately after transport. |

The surface destination of the Warder Cache, the Underground Tunnels
exit (pad 156) and the early Esper exit (pad 108) still rely on the
matching historical telepads. All three sources are confirmed by
CREATE messages. The name keys 4D3DB83C, 8FE5C6EE and 1BECABCF resolve
through 25001B44 on Icefire and 2500158C on Legions. The tunnel portal
comes from isle.of.tears.elog #16 and the Esper Surface Exit comes from
1485105545 #1577. The latter shares the recorded shard destination.
The archived pad 156 rotation gives heading 148 after converting the
quaternion to clockwise turns and truncating to the upper motion byte.
Landing heights use the local floors. No direct crossing for these three
exits was identified.
The two long-distance returns from the Mystic room after combat are
insufficient evidence for the portal at the entrance.

The sentry DAT has three helper effects. The recorded death produced two
militia. Each sentry controls a separate pair of dormant spawn points. One
recorded point moves 0.5 m east for native collision clearance. The second
post uses estimated offsets checked against the ground in all three DATs.

The decompiled gmSceneInfo::StreamPack and gmCWInterface::HandlePlayScenesDone
agree with the Esper A4 scene and its echoed receipt. Doom of Linvak uses
scene 4000000B from 70001A86, with 15 frames over 91.5 seconds. The bridge
selects pictures and voice 2C000168 or 2C00018B from the player's DATs and
retains the issued graph for completion. Caption-only frames hold the last
picture. English strings take priority over summaries where the selected
archive lacks private captions. No audio or pictures are bundled.

For each DAT profile run `Network/test_warder_missions.py` with
`--route library`, `fort`, `vault`, `raid`, `party`, `returns` and `cache21` through
`cache25`. To check a specific Standard Low Take All, add `--opening`
with its recorded message number to `--route cache21`. Use `--route cache21 --mix`
to verify a new seven-item combination, including two Stump Drums with
separate prices of 3 and 6 gold in a 42-gold bulk sale. Use
`--route cache22` to reproduce the original sale, add `--opening 174639`
to take those items, or use `--route cache22 --mix` for the mixed pickup.
The opening checks compare every item panel before pickup and after
restart. Opening 110012 also verifies equipping, restarting, then removing the talisman. Openings 113500, 113810 and 113934 also exercise the potions.
Use `--telepads <path-to-pyreal.sql>` with the comparison script to check
the three inferred destinations against the archive. The runner uses
isolated AC2E stores, local UDP, test travel, starting XP, weaker enemies
and a fixed loot seed. The party test includes helpers at 60.5 and 64.5
meters and both sides of Dantry's transaction. Vault XP includes 31 test
kill XP. Pass the run directories to `Network/test_warder_mission_captures.py`
after the extracted corpus directory. It compares 57 journal transitions
per profile, paired distances, portal arrivals, cache results and the Esper
frames. The vault objective is checked separately against the DAT. The
geometry test checks nineteen landings, cache approaches and helper
positions on Legions, original 7230 and patched Icefire. Headless Unreal
checks use the local resources with sound output disabled.

### Early Osteth hunts and Lost Wish Curse of the Undead

The local audit covers 1,188 unique packet files. Of those, 156 contain
2,741 reassembled `0x82130024` journal updates spanning 256 quest IDs.
Use `Network/test_early_captures.py Saved/PacketCorpus/extracted --census`
to reproduce the ID list. The check compares each source count with the
existing packet audit. The reader flagged 508 invalid fragment bounds and
530 unfinished assemblies across the source files. The audit counts complete
quest messages only. The count includes partial runs and subgoal notices.
A journal entry alone does not establish its starting condition.

The 7148 decompile of `gmQuestInfo::StreamPack` at `0060AF00` places
challenge level and timing after the current journal StringInfo. Lost Wish
embeds three separate counters there. Reading the level at byte 96 as for
a simple update instead reads the first substitution key. The comparison
reads the fixed suffix from the end of the 2017 message.

| Recording and message numbers | Observed behavior |
|---|---|
| 1485083892 #488, 1508, 1556, 1609 | Arwic hunt introductions. Shiela, Grey, Krestovmik and Oriona use IDs `800000B2` through `800000B5` respectively. Challenge levels are 5, 6, 7, 7. |
| 1485085945 #1664–2510 and #5403–7515 | Grey and Oriona count down five kills and ask the player to return in phase six. The other two hunts use that progression by analogy. |
| 1485087083 #592–593 and #1224–1227, 1485106933 #10873–10875 and #10943–10944 | Four untimed hunts, each with a 20-hour reset. The observed XP values are 100, 150, 200 and 315 in ID order. AC2E uses these fixed values. A single example per hunt cannot establish a scaling curve. |
| 1484598119 #17956–54213 | Beetle Slayer and Wasp Bane count down ten targets. Their challenge levels are 3 and 6. Existing use requirements stay separate. |
| 1484095101 #10841–19469, 1484774003 #66814–73601 | Red Soldier Wasp and Dank Vermin incursions each have an hour to kill five and a 20-hour reset. |
| 1485085945 #4648–13116, 1484095101 #40535–72779 | Drudge Taskmaster and Hive Queen each have two-hour deadlines, a 20-hour reset and awards of 320 and 440 XP. |
| 1484170269 #5013–26113, 1484095101 #43700–66803, 1484598119 #87684–112852 | All three Lost Wish runs agree on bestowal, 25 objective kills, two crafting steps, pattern use and 500 XP. |

**Lost Wish.** The first qualifying death starts `40000115` with 48 hours
remaining. The player still needs ten Undead Carrion Shreths, ten Empowered
Drudge Outcasts and five Mounted Skeletons. The player can mix Undead Venom
and Infectious Slime from the start. Finishing the hunt ends the deadline
and earns one Teal Leather Hide. AC2E defers delivery while the bag is full,
including across a server restart. The pattern takes an antidote, the
earned hide and a Diseased Saddle, in that order. January 11 #26083 uses
a null helper with three explicit ingredient IIDs. Using the resulting
pattern consumes it, retires the pattern recipe, teaches three saddle
recipes and starts the 20-hour reset. Recipe costs in both DATs are 60,
75 and 100 gold. The bridge maps stock recipes `6F001F1C–1D` and
`6F001F22–24` to local Icefire records `6F0002A8–A9` and `6F0002AE–B0`
for display and retains server instance IDs.

**Save compatibility.** `qh8` marks new NPC hunt conversations. Old
Arwic save keys remain internal and an existing run retains its accepted
reward and expiry. `qk10` records kills under the revised deadlines and
starts Lost Wish without retroactive credit. `lw1` replays hide, crafting
and learning actions with their original item IDs. These are local storage
records. All network operations use existing quest, inventory, use and
craft selectors.

**Verification.** Run `Network/test_hunting_quests.py --arwic`,
`Network/test_lost_wish.py` and `Network/test_incursion_quests.py` with
`--quest` for each of `40000009 4000000a 4000008f 4000009d 400000e6 400000eb`.
Repeat the first two elixir quests with `--natural-start`. Use Legions as
both server and client data, then the original 7230 server with
`--later --client-data` pointing to the patched Icefire directory.
Pass the resulting run directories after the extracted corpus path to
`Network/test_early_captures.py`. The comparison covers 84 distinct
journal transitions and 11 XP receipts per profile. It compares ID, phase,
status, level, expiry flag, FX flag and update reason. Both elixir starts
also passed through corpse pickup, use, kills, completion and restart.
The Lost Wish test uses production homes with test travel, reduced monster
health and four restarts. It also checks swapped inputs, learned recipes
and crafting the Ephemeral saddle.

**Evidence limits.** This is solo credit. The tests do not establish
fellowship sharing, retail drop probabilities, the random curse effect
or riding. AC2E supplies missing Lost Wish materials on the corresponding
creatures. The 7230 server profile uses the recorded elixir and carrier
pairs in the recorded blocks while the Legions profile uses its existing
loot tables. AC2E sends readable journal objectives to both editions
and omits the extra zero-status subgoal clear messages. The capture
comparison covers the active parent quest and completion. Broth of
Tanacha (`40000022`, 1484774003 #68065–86636) is a separate level-ten
multi-objective chain for a subsequent pass.
