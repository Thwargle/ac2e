# Kanten and the Shoushi crafting tutors

These are AC2E server quests. The local tests run the network bridge with patched Icefire data against stock 7230, and with Legions data against 7148. They do not log in to a public world.

## Kanten in Cavendo

A level 11 character can accept these jobs. The recorded challenge is 15. Each success pays the following amounts and starts a two-hour retry. Frame numbers are zero-based reassembled messages in the local January 2017 captures.

| Job and quest ID | Delivery | Time | XP | Gold | Recording and frames |
|---|---|---:|---:|---:|---|
| Reedshark Crisis `40000175` | 1 Reedshark Spike | 2 h | 500 | 125 | `1484774003` 88090â€“88205 |
| Fuel the Forge `40000179` | 250 Coal | 30 min | 500 | 250 | `1484095101` 124925â€“126253 |
| I Got A Customer `4000017a` | 1 Stump Drum | 30 min | 500 | 500 | `1484095101` 88698â€“89293 |
| Dye Another Day `4000017b` | Bronze Dye Plant, then Brown Dye Plant | 1 h | 500 | 400 | `1484119385` 19360 and `1484121002` 597â€“908 |
| Crafting Love `40000180` | 20 Flawless Pyreal | 2 h | 1,000 | 500 | `1484774003` 177297â€“177828 |
| Stealth and Speed `400001b5` | Talk to the Drudge Recluse without killing a Drudge | 30 min | 3,000 | 0 | `1484095101` 128100, 131547, 131550â€“131551 |
| Mucor Mushroom Experiment `400001b9` | Deliver one mushroom to the Cauldron of Tanacha, then speak to Kanten | 2 h | 1,500 and one potion | 0 | `1484119385` 10973 and `1484095101` 5705â€“5713, 5978â€“5990 |

The retail decompile of `gmQuestInfo::StreamPack` at `0060AF00` (admin 7148) and `005CBC10` (7160) places challenge and timer fields after the variable-length journal text. The bridge preserves the separate update reason. For dye, phase 2 has reason `20000002` while the status stays `10000000`. The failure in `1484948355` at 63847 has phase zero, status `20000000`, reason `40000000` and a 7,200 second retry. The mushroom timeout in `1484170269` at 47397 has the same two-hour retry. AC2E uses that retry for all seven jobs.

The type 36 Give at 88186 and reply at 88197 have distinct item identities. A partial Give preserves the original stack ID and removes the split quantity. The comparison checks journal fields, XP title references and amounts, and gold deltas. The local client receives English objective summaries. The check excludes time spent traveling, localized text bytes and intermediate collection reminders.

* Legions keeps the existing Gambling Debt and Beetle Hunt flow. AC2E offers these seven jobs in stable order. The recordings do not establish selection weights.
* Sabine sells Flawless Pyreal and Wolfgang sells Coal. Six 7230 store graphs differ from Legions by one trailing zero per offer. AC2E checks the template hashes and reuses the verified prices, bundles and currencies.
* On 7230 the Legions loot table is unavailable. Active jobs can supply one missing Spike from a Runt or Veteran and one Drum from a Veteran or Elder. These pairs come from `observed-loot.tsv`. Drop rates are AC2E policy. An overlapping Broth objective takes priority.
* The dye plants use two recorded Cragstone pickup locations. The interaction is per character.
* Talk to the Recluse (`47001c23`, 20.4N, 19.9E) to advance and finish Stealth and Speed in one interaction. The journal advances before the XP message. A credited Drudge kill fails the active job immediately and that failure survives restart. The 115 definitions marked `Eff_IncrementQuestKanten2` in the DATs serve as a proxy for the Drudge family, including Cobalt Robbers. The original Stealth kill filter is unknown.
* Buy a Mucor Mushroom from the quartermaster. Give it to the cauldron or use it on the cauldron. The recording shows a type 36 Give and an acknowledgment with the same item ID. This step consumes one mushroom separately from Broth of Tanacha. Kanten prioritizes the report over new offers. A full backpack leaves the report pending until a slot is free. The captured reward `47000b3e` maps to Mucor Mushroom Health Potion `47001745` in stock data.

## Drudge crafting in Shoushi

These NPCs and their recipes require the 7230 templates. The Legions client receives no Drudge apprenticeships. Recording `1484860325` shows the following private recipe notifications (`8206001b`) and quest updates (`82130024`).

| Tutor | Notify / accept | Quest | AC2E reward |
|---|---|---|---|
| Click | 10400 / 10403 | `80000303` | Seven board recipes |
| Clackety | 11015 / 11017 | `800002fb` | Minor and Major Drudge Armor spellbinding recipe unlocks |
| Chex | 12208 / 12209 | `800002fa` | Four helm recipes |

Both armor tutors announce Armor Practice. The registry contains a single shared entitlement. The acceptance records show challenge 13 and no expiry. The later status `80000000` at 131390â€“131402 in `1484948355` does not establish a successful completion. AC2E keeps the unlocks permanent. The archived AC2Hero walkthroughs for [Chex](http://ac2hero.e5i5o.com/quest/osteth_helmsmithingbychex.html), [Click](http://ac2hero.e5i5o.com/quest/osteth_weaponsmithingbyclick.html) and [Clackety](http://ac2hero.e5i5o.com/quest/osteth_spellbindingbyclackety.html) supply the level 15 gate, requested items, helper steps and 935 XP per quest. The guides describe seven-day timers, which the observed acceptances do not show.

* Collect a full ingredient amount before giving it to the tutor. Separate stacks can then be given individually. Veld Carenzi supply missing teeth, hearts and fur in that order for active lessons. The exact drop chances were not recovered.
* Walter and the corn farm use guide coordinates checked against the local terrain. The Shoushi placements, Crotchet and six Veld Carenzi come from captured object creates. The 7230 quartermaster includes basic lesson materials at AC2E supply prices.
* `drudge-recipes-v1.json` contains two profession curves and 15 recipes including two extractions. The first two are practice. At level 1 they require 13 Stone or 13 Crystal. Extra ingredients enter at levels 10 and 35. Both recipes have five weighted products. AC2E uses its existing skill checks and per-use XP rules.

## Clackety's enchantments

At a Spellbinding Workshop, select enchanted Drudge armor in your backpack, a qualifying trophy such as a Drudge Idol, Moonglass and the last ingredient below. Examine the armor for effects and spare slots. A Good Luck Charm can still give a crafted Spiked Cap a +3 workshop infusion. A drop with a spare slot accepts a compatible Totem or workshop infusion. Check the quantities at the selected recipe level before crafting.

| Extraction | 7230 recipe / mutation | Patched Icefire recipe / mutation | Minimum level setting | Last ingredient |
|---|---|---|---:|---|
| Minor | `6f005c64` / `368b` | `6f000ef8` / `1b08` | 1 | Flawless Pyreal |
| Major | `6f005c65` / `368a` | `6f000efa` / `1b07` | 20 | Gathered Deruwood |

**A valid attempt destroys the source armor and spends all three other inputs even if the roll fails.** Both branches have four `013f` operations. Invalid input and zero-chance requests spend nothing. Minor saves one random effect. Major saves each effect in its own Totem. AC2E checks space after accounting for ingredient remainders and before spending anything. Use the Totem on uninfused crafted armor or a free armor slot. The receiving piece keeps the effect and its spellcraft rank. Duplicate effects are rejected. Generic extraction cannot bypass Clackety's recipe. Legions has no Clackety lessons.

The 7148 decompile separates ingredient checks and crafting in `gmIngredientUI::UpdateCraftButton` (`00415900`), `gmCWInterface::RequestAddIngredient` and the `CM_Craft` notices at `00727900` and `007279d0`. `UpdateApparentDifficulty` (`004160B0`) uses the UI color bands. The 1,001 entries of the success table (`6f002fb9` in stock data and `6f000005` in patched Icefire) agree across the three DATs. AC2E uses effective rank including the existing creation tool bonus minus recipe difficulty. The minimum settings have difficulties 6 and 93 respectively. At equal rank the chance is 80%, at +11 it is 90.5%, at +29 it is 99.5% and at +30 it is 100%.

The patched DAT descriptions in `2500178c` (`9527b223` and `952fba23`) distinguish one random enchantment from all enchantments. Mutation keys 1.01, 1.99 and 2 select success branches and 1 selects failure. They do not give probability weights. The 7148 client requests the craft and receives the result. No server selection table was recovered from that code.

The original 352 PCAP files include lesson and practice grants and a registry in `1485164731` at 40167. No execution of the Drudge extraction recipe was identified. Nine patched Minor/Major pairs share packages `1b08` / `1b07`. For the related Minor recipes, `1484337616` (37227â€“37433) and `1484260167` (60889â€“67598) contain 16 requests (`82060012`) with one enchantment each. Inventory removal (`820e0058`) precedes the craft result (`8206001c`) on all 13 successes and both failures (40025). Each success creates a new Totem (`47000cc7` or `47000ccb`) with the same effect table as the source Examine. The rejection at 61130 (40018) left the same item available for the successful retry at 67316.

A separate sweep of 770 distinct recordings (PCAP, CAP, PCAPNG and ELOG, checked by SHA-256) found the same 16 requests. Every observed source had one enchantment. In all nine patched Minor/Major pairs, the short patched Minor template, the seven Legions pairs and the nine stock 7230 pairs, each of the four branches contains one result with threshold 1,000. Operation `0143` plays `4100051e` on success or `4100051c` on failure. The full recipes also carry operation `0147` and a native 106 string. The success keys distinguish one (`8f4550fb`) from all (`8f4554ff`), with `8a19b545` on failure. The localized description at key `a2f04c6e` in patched `25001cee` and stock/Legions `25007a50` describes a random choice. Checking both Minor root packages (`1b08` and `368b`) found no additional captured attempts. Neither the thresholds nor the messages specify relative weights.

In each checked recipe branch, `013e` (success) or `013c` (failure) identifies ingredient one and the current band. Neither field chooses a source enchantment. The 7148 `CM_Craft::SendNotice_ExecuteCraft_Done` handler receives the result. In the captures, the 13 successes and two failed rolls include a channel 8 `82050011` notice before completion. The input rejection has none. AC2E now sends the recipe's localized key in that order. The bridge maps table `25007a56` to `25001758` for patched Icefire. The Major success key comes from the DAT branch. Only the Minor notices were observed in this sample.

AC2E uses the general profession success and XP rules. Minor provisionally gives each of two occupied slots a 50% chance using a separate random bit. Tests exhaust the 200 half-percent tickets with both choices at every nonzero chance threshold, reverse the slot order and check unequal ranks. Begrudger's three modifiers stay together as one choice. At equal crafting rank and difficulty the complete transaction produces 160 Totems from each slot and 80 failures across 400 test inputs per combination. This includes two different armor spells that round to the same bonus and unequal bonuses where only the stronger one affects armor. These are deterministic test cases, not observed server frequencies.

### Observed armor

From the repository root, run `python AC2E/emulator/tools/recover_armor_magic.py <extracted-capture-root> <patched-Icefire> <Legions> <stock-7230> <output-dir>` to regenerate `armor-weights.tsv`, `armor-magic.tsv` and `armor-skills.json`. The scanner links open-container contents (`820e005d`) to Create (`10058`) and the first matching Examine (`820a0009`) by instance within each recording. It validates equipment slots against the patched DAT. The nested suffix key `5a43338d` identifies every named enchantment in this armor sample, including those on unexamined items.

| Armor slot | Opened | Enchanted | Observed share |
|---|---:|---:|---:|
| Head | 163 | 21 | 12.88% |
| Torso | 506 | 64 | 12.65% |
| Legs | 349 | 46 | 13.18% |
| Feet | 365 | 46 | 12.60% |
| Hands | 352 | 34 | 9.66% |
| Total | 1,735 | 211 | 12.16% |

These are estimates conditional on opening a container and finding armor. They cannot establish unconditional odds per kill. The 800 matching Examine panels overrepresent enchanted pieces (142 of 800, or 17.75%). Of those 142 pieces, 51 have a spare slot. Examples include Round Helm of Sturdiness in `1484337616` (67604, 67615) and Rags of Renitence in `1485116763` (29411, 29444).

| Effect | Stock definition | Opened | Examined | Armor bonus |
|---|---|---:|---:|---:|
| Sturdiness | `70000979` | 71 | 46 | 1 |
| Thickness | `70002365` | 57 | 34 | 2 |
| Renitence | `7000097d` | 36 | 25 | 3 |
| Impenetrability | `7000097b` | 9 | 7 | 4â€“5 |
| Imperviousness | `7000097c` | 18 | 15 | 5â€“7 |
| 16 compound effects | `armor-skills.json` | 20 | 15 | Skill and combat modifiers |

AC2E draws the enchanted share by slot, then weights eligible effects by the corresponding Create counts. The item level selects a ten-level band of observed minimum levels, starting with 1â€“10 and pooling 41 and higher. The roll samples a spellcraft rank and spare-slot flag together from panels for that effect and band. Plain pieces sample spare slots from plain panels. Draw Energy, Scheme and Harming appear only on Create. AC2E limits them to the top band and borrows rank and slot pairs from other compounds in that band. The data supports a single innate enchantment with an optional slot for a second. Cloaks have no sample.

### Combat modifiers

The 20 compound observations cover torso (7) and hands (13). The three DAT sets agree on all 16 sets of type-6 modifier curves, including the two indirect references in Equilibrium (`6f004394` in stock). AC2E interpolates and rounds each curve at the stored spellcraft rank. The effect and rank stay together on a Totem. A skill modifier raises the effective rank of a usable skill without granting training.

* Vigor Splash (`6f002930` patched, `6f0017aa` stock and Legions) identifies `40128` as a 25-point reduction. Vigor Cache (`7000224f` patched) uses the same type-6 modifier as armor and explicitly describes 10â€“25 points. AC2E subtracts points from paid skill costs across weapon types. A 32-point Flame Bolt costs 22 with a 10-point reduction. Free skills stay free, paid skills cost at least one, and basic attacks have separate costs.
* Pointy Teeth of Eep (`6f001da0` patched, `6f0018c3` stock and Legions) pairs `40127` with +15 damage. AC2E adds flat damage once on a direct weapon hit. It does not repeat that addition on periodic ticks, secondary area targets or pet damage.

The parent effect's field 34 agrees across the three DATs. Its child curves do not carry these categories. Patched controls include `6f002698` (Adept, 5000), `6f0028d9` (skill boosts, 5007), `6f000666` (item armor, 5002) and `6f002930` (vigor, 5031). Their descriptions rule out stacking with similar effects. The +25 damage control `6f002913` (5094) explicitly allows stacking.

AC2E keeps the strongest contribution for each stat in each category and adds different categories. Two Burning charges can therefore supply the higher Flame Bolt rank and the higher damage bonus separately. A different skill in the same category keeps its rank bonus. The five flat armor effects share `40262` in 5002 on the individual piece. The strongest applies on that piece. Both charges remain available for extraction. Separate pieces still contribute their armor and the workshop infusion is separate.

In the 7148 decompile, `CBaseQualities::AdjAndTruncateInt` at `0051AE70` accepts an integer delta and clamps the total. It does not convert the fractional curve or select the winning enchantment. AC2E interpolates integral DAT endpoints as a rational value, clamps rank to the curve and rounds each contribution to nearest with halves away from zero. This makes the displayed contribution and the combat calculation agree at half points. Both the tie rule and the strongest-per-stat interpretation are provisional. The available Examine packets identify effects and spellcraft but give no controlled before/after combat totals proving either rule. The minimum cost of a paid skill also remains an AC2E assumption.

### Timed buffs and combat ties

The 7148 and 7160 decompiles show `gmEffectsUI::Init` loading the effect list and `EffectUINode::SetDisabled` updating the display. The comparison is in the DAT script. In each profile, `EffectRegistry.14` calls `EffectRegistry.05` to rebuild the slot 11 index. The selector starts at bytecode offset 401708 in patched Icefire, 400032 in stock 7230 and 397160 in Legions. `Effect.6c` reads category (field 34). `Effect.7e` evaluates the field 28 table when either high flag is present and returns zero otherwise. Within a category the selector skips lower priority, then lower `EffectRecord` rank (slot 8), then an older or equal cast timestamp (slots 2–3). Exact ties keep the current candidate.

AC2E applies this order to timed attack, defense, armor and regeneration grants. Each known timed skill cast keeps its own timer and owner handle, including recasts by the same caster. Only the category winner changes the stat. On expiry the next eligible grant takes effect without a new cast. A repeat of the same application in the same server tick preserves the handle and original position. Item refreshes, unclassified effects and periodic heals keep their previous replacement rules.

The regeneration ledger formerly iterated by skill number. For example, at rank one, skills `5f8` and `67` both supply priority one in category 23. At an identical cast time, applying `5f8` first now keeps its 1.5× multiplier. Applying `67` first keeps 1.1×. After `5f8` expires at 120 seconds, `67` remains for another minute in either order. The regression checks reversed insertion and duplicate delivery. The tie behavior follows the DAT comparison. The server's iteration order in an exact tie is inferred.

`import_buff_priority.py` verifies 103 rows across 31 categories, including 51 remapped skill effect IDs. It follows each skill's effect list in Icefire because numeric IDs can be reused. Tenaciousness (skill `67`) sends `6f0010f2` on Icefire and `6f000333` on Legions. The two local support tests cast it again after the five-second reset and check for a new 180-second owner handle without early removal.

The audit separates directional connections and session headers inside each of 770 verified recordings. It clears pending pairs at a new character login. In 46 recordings from 2017 there are 4,680 overlapping pairs with the same caster and vigor effect (`6f0010f2` or `6f00114d`). All have distinct handles, equal ranks, no source item and distinct cast times. The gap between cast timestamps agrees with packet timing within a second. In `1485040629`, for example, two rank-50 grants of `6f0010f2` start 103.315 seconds apart. There are also 1,818 overlaps between the two definitions and 146 same-definition pairs from different casters, six with different ranks. These counts require more than one second of overlap and both removals within one second of their respective 180-second expiries. They count pairs, not unique casts. Across 11 verified effect definitions, including these two, the same check finds 12,817 pairs in 53 recordings. The handle embedded in each record agrees with the message argument. Of these pairs, 6,604 carry `0x452` on both grants and 6,213 carry `0xc52` on both. The interval is 120 to under 130 seconds for 12,139 pairs. This is consistent with periodic application. The captures establish independent lifetimes but do not distinguish manual casts from automatic reapplication. Extending this rule to direct recasts of registered timed skills is an inference. The five-second skill reset on Tenaciousness is independent of its aura schedule.

#### Periodic player auras

The 7148 and 7160 `EffectUINode::SetToggled` and `SetPulsed` routines set separate display flags. In 7148, `gmEffectsUI::RecvNotice_PulseMissed` handles a missed update. These UI flags are separate from the serialized EffectRecord flags. The DAT `AuraEffect` package (`1b11` patched, `36d2` stock and Legions) stores squared range in field 35 and child references in field 36. The importer follows both the skill and parent in all three installations. Eleven player skills have supported combat or regeneration children. Pet skills with a different radius and source are excluded.

The capture audit matched all 110 observed parent additions for these skills to their preceding hidden grants on the same connection, with the same caster, cast timestamp and rank. In `1485732337` the Tenaciousness child has handle `21d5d` and the parent has `21d5c`. AC2E allocates the parent first and sends it after the children. The parent carries its skill DID in slot 17, `0x251` in slot 20 and source kind 33. The owner gets hidden `0xc52` children. A recipient sees `0x452` children with the same caster in slots 4 and 15. A pulse creates fresh timed records without another parent, skill use, reset, vigor cost or animation.

AC2E uses 120 seconds from the last activation or renewal, with no catch-up burst. A manual recast refreshes the schedule. Current living fellowship members within 300 metres qualify at activation and each pulse. The timer and fellowship eligibility are approximations. Some recordings show another grant shortly after activation and the precise retail scheduler is unknown. The aura belongs to the active session. Death, departure or loss of the skill stops renewal and clears the owner's hidden children. Existing grants on other members can finish. Relog persistence and the retail rules for replacing or switching off active auras remain unverified.

#### Combat enchantments

All 16 imported armor compounds and the five flat armor effects have priority one on all three profiles. The flat effects share category 5002 on the piece. AC2E compares absolute rounded values per category and stat, then spellcraft for equal values. Burning at rank 1 and Insulting at rank 2 give +5 damage once, with rank 2 taking priority in Examine. Their separate skill bonuses remain +8 Flame Bolt and +5 Insult. Equal ranks stay tied because equipment lacks a reliable cast time. Using the registry rank rule on equal equipment contributions is an inference. No controlled armor tie was found. Slot order and item ID give no priority. Both charges remain eligible for extraction. Examine also reports the lower and winning ranks when both equal damage contributions come from one piece.

### Minor selection evidence

`MinorSpellbindingRecipe` contains initialization and an empty stub. `SpellbindingRecipe` slots 45 and 183 are traps in stock and Legions and return zero in the patched script. The 7148 `CM_Craft::SendNotice_ExecuteCraft_Done` dispatches the result. None supplies a selection distribution. The capture audit now pairs the input's Examine suffixes with completion status and checks single-output successes against distinct suffixes in pairs. The audit also checks every earlier word of craft requests and replies for a known Minor recipe ID. It found no alternate positions. All 16 attempts had one charge. For all 13 successes, the output suffix matched the input and the Examine, Create and reply arrived on the same incoming stream. The 13 successful attempts, two failures and one rejection provide zero two-charge draws. AC2E retains a uniform choice of whole charges, independent of the success ticket. The Drudge extraction recipes run on the 7230 server profile only.

The 7148 `gmEffectsUI`, `gEffectUINode::CallEFun_SetDisabled` and `EffectUINode::SetDisabled` paths display the server's decision. Patched string `25000014/c76bf530` describes an existing, more powerful enchantment. AC2E rejects a strictly weaker flat armor enchantment on an already enchanted loot piece before consuming the Totem. This comparison uses the rounded armor values and excludes compound effects and workshop infusions. Equal bonuses from distinct enchantments still use one contribution and retain both identities for extraction. Older saved pairs remain valid. Examine now labels a weaker third contribution as suppressed even if the other two tie. No captured transaction established retail's priority among equals or its override confirmation behavior.

The 7160 `EffectUINode::SetDisabled` path also updates a display flag. In 770 recordings, 51,676 `82080017` notifications yielded no direct match for the 21 supported armor effects. In `player.buffs.himself.elog`, casts `29e` and `29a` and their results identify Esprit and Acumen. Their `6f0004ae` and `6f0004aa` IDs are reused in patched Icefire for category 5007 effects. Applying that mapping to the older recording would create a spurious tie. The DAT and packet tests check both mappings. Server regression tests exercise equal contributions from distinct compounds at ranks 1 through 150 in both slot orders and keep both whole charges eligible for Minor.

### Kill-linked equipment

Run `python AC2E/emulator/tools/recover_kill_loot.py Saved/PacketCorpus/loot-audit-v2 <patched-Icefire> <Legions> <stock-7230> <output-dir>` from the repository root with the original recordings and v2 audit available. This regenerates `kill-equipment.tsv`, `kill-equipment-7230.json` and `kill-enchantments.tsv`. Run `python AC2E/emulator/tools/test_import_loot_tables.py` to check evidence admission.

The scanner links a death (`1006a`, field 3, value `00400030`) to a newly created corpse (`10058`, template `47000539`) within one second. The defeated instance ID comes from the corpse field mirroring `141`. The scanner checks the first complete `820e005d` against `1006c/2be`. In the 7148 decompile `gmWeenieDesc::InqBool` (`006027f0`) and `SetBool` (`00602890`) handle this as a mutable flag. The flag can be set during the current Use. In `1484260167`, selection at 122761 precedes Use at 122771, the flag at 122787, contents at 122789 and the Tower Shield at 122790. With an early flag, require a matching Use, a single true marker within five seconds, then contents within 250 ms. Missing times, reversed order and prior closes disqualify that sequence. Every listed item needs a distinct instance ID, matching container and Create. An explicit empty list counts. Unopened bodies, partial lists and conflicting observations do not. The scanner deduplicates corpse IDs across files and checks the victim name, visual and creature mapping against the DATs.

The first 2,454 matches grew by 293 through these checks.

* 95 mapped to equivalent creature variants. Within each edition the inherited rows, visuals and class records (`71`, `81`) must agree after removing each record's own ID. Multiple equivalent IDs share a single sample. The actual defeated ID still controls quest and area checks.
* 65 differed in the separately controlled trophy stream, including Revenant Legionary (32), Glissna Niffis (22) and Opor Nefane (11). Another 11 had no death loot profile on either side. Ambiguous variants must agree on stable inherited equipment properties and profile presence. The comparison excludes trophy slots and their rates. Version-dependent references must be present but can have different numbers.
* 122 mapped to 20 monsters with missing English strings in stock 7230. A unique stock monster must match the captured name key, AI, property keys, loot profile and stable values. The stock ID must be absent in Legions. These observations never assign a Legions monster by name alone.

One further witnessed kill is identifiable in `1484455493`. Both the cell `47950013` and Sable Carenzi definition `470022d5` start with byte `47`. When several candidates occur in a Create, the scanner accepts a unique `021f8001` class/definition pair only after verifying its class (`1169` here) and visual (`1f000c83`) against the patched DAT. This brought the earlier 7230-only sample to 123 witnessed kills. Admitting the verified Use/flag/contents order recovered 102 additional witnessed kills overall, including 12 more in the 7230-only sample.

| Observation | Count | Share |
|---|---:|---:|
| Matched kills among distinct first opens | 2,850 / 2,850 | 100% |
| Explicitly empty among matched kills | 168 / 2,850 | 5.89% |
| Body armor among matched kills | 958 / 2,850 | 33.61% |
| Enchanted body armor among matched kills | 109 / 2,850 | 3.82% |
| Enchanted pieces among body armor | 109 / 1,096 | 9.95% |

No conflicting duplicates were found across 770 recordings. Unobserved or unidentifiable kills never count as empty. The measured 3.82% applies to this mix of opened corpses and is subject to player selection. The paired counts in `kill-enchantments.tsv` are 12/107 head, 30/312 torso, 22/220 legs, 27/231 feet and 18/226 hands.

The shared sample requires ten matched kills across at least two recordings per creature group. The shared tables cover 1,660 observations in 79 groups for 85 creature definitions. Each row of `kill-equipment.tsv` gives one or more comma-separated creature IDs, a count and a joint outcome. Each pick records a hex equipment mask and optionally an exact item ID after a colon. Zero denotes a non-equipment template. `empty` records an explicit empty corpse and `other` a nonempty list without an identified pick. One draw preserves combinations. For example, Gurog Henchman (`4700105d`) has 23 empty opens, one leg piece and two foot pieces in 26 kills.

* Legions uses these rows for inferred equipment where a creature level is known or supplied and there is no native quantity rule. A unique matching item name and equipment signature gives a preferred definition. If generic gear cannot be identified or is unavailable, a compatible item in that slot may substitute. Drudge pieces, shields, jewelry and non-equipment require an exact eligible template. The rows include 196 shields, 72 jewelry picks and 188 non-equipment picks. Custom tables, levels, trophies and quest exclusions still apply.
* Non-equipment needs a matching creature or area observation, or a validated uncut gem. A shared profile alone cannot grant a special item. Only incidental items absent from that creature's paired sample keep the prior 35% attempt. For Runt, Reedshark Plate occurred twice in 12 opens, once with a Reedshark Spike. The regression checks that the Spike stays with the Plate and that a different area can withhold it.
* The 7230 profile uses the exact Drudge armor subset. It now includes Stinky Cloth from Browerk Burun (1/58), Sallet Helm from Gurog Gladiator (1/22) and Round Helm from Revenant Lictor (1/11). Runt (`47000f98`) has one Rags drop in 12, including the corpse in `1484095101` at frame 58748. When coverage would remove a known rare item, as for Carnage Shreth, it keeps the older sample. Run `python AC2E/emulator/tools/recover_drudge_armor.py <loot-audit-v2> <patched-Icefire> <stock-7230>` to regenerate `content/drudge-armor-loot.tsv`. Those 17 rows tie seven pieces to 16 creature definitions and use deduplicated nonempty corpse observations.

### Stock 7230 equipment

`kill-equipment-7230.json` has 98 tables covering 104 creature definitions. Of the shared sample, 78 groups cover 84 definitions including six aliases. Lesser Bloodstone (`47001d44`) had no exact supported equipment in its sample. The stock server never substitutes a generic item for an unidentified pick. It keeps the pick's probability as a miss. If every outcome is empty the importer omits that table.

Across 21 definitions unique to 7230 the scanner identified 135 witnessed kills. For sparsely sampled creatures it also admitted 31 complete first opens without a recorded death. They require a unique localized victim name and visual, agreement with any known actor, intact container membership, no evidence of prior access and an ordinary loot count within native bounds after trophy removal. These opens do not affect the 2,850-kill denominator, the Legions tables or the armor enchantment rates.

| 7230-only method | Creatures | Opens per sample |
|---|---|---|
| Witnessed kills | Silver Carenzi Pouchling, Veld Carenzi, Gurog Infiltrator, Gurog Collaborator, Burun Scout | 10, 11, 12, 14, 40 |
| Species with supplemental opens | Sable Carenzi, Sable Carenzi Pouchling, Veld Carenzi Pouchling | 11, 14, 10 |
| Pooled | Amethyst, Ivory and Jade Gromnie | 12 shared |
| Pooled | Amethyst and Ivory Gromnie Nestlings | 10 shared |
| Pooled | Silver and Wild Carenzi | 19 shared |
| Pooled | Wild Carenzi Pouchling | 23 shared |
| Pooled | Gurog Elder, including Gurog Shaman observations | 28 |

The nine pooled tables above are provisional. Each pool requires at least ten observations across two recordings, identical death loot profile, quantity bounds (`410002f5` and `410002f6`), variance (`41000276`), `410002f9` and quality relative to level (`41000275` minus ten times `41000173`). Pools share ordinary equipment only. They exclude trophies and Drudge-specific armor. Some donor observations also appear in independent samples, so the rows cannot be summed to count kills. The JSON records donors, sample size, recording count and whether each table uses a pool or only the minimum ordinary slot.

Three more definitions have provisional `minimum_only` tables. The DAT must guarantee one ordinary slot. Require at least two complete bodies, two distinct donors or recordings and two supported gear identities. Weight each ordinary item position once, retaining unsupported positions as misses. Roll at most one piece. No bundle frequency can be established from these small samples.

* Jade Gromnie Nestling (`47004472`) has four bodies from three files. Five positions give a Metal Dagger, Prismatic Orb, Banded Leather Breastplate and two misses. Reinforced Boots were ambiguous and the Singularity Key is outside the equipment table.
* Sentient Swarm (`4700460e`) and Sentient Master Swarm (`47004614`) share profile 410. One body each in a single recording gives one Hook Sword and one Spine Javelin. This estimates one weapon per roll, equally split. Actual retail odds remain unknown. The Exultant Sting has a separate quest trophy rule and is excluded from this equipment draw.
* Moarsman Deacon (`470045ff`) has a guaranteed Ancient Temple Amulet. Its only recorded body has no ordinary equipment, and no compatible pool establishes additional odds.

Of 129 exact equipment pairs, 114 passed the stock server's item checks and 113 appeared in the seeded roll test. The Stump Drum remains reserved for its lesson. Drudge armor shares a single draw with the other gear when every previously known piece is present. Otherwise only the older draw can supply Drudge armor. The bridge translates matched definition and visual pairs for patched Icefire.

The paired Legions draws and 7230 equipment tables use pooled kill-linked per-piece odds by slot. Other draws keep the broader opened-armor frequencies. Both use the broader sample for effect choice, rank and spare slots.

## Moarsman Mania and The Exultant Sting

AC2E uses the original 7230 server records. The bridge maps each definition and visual to the matching patched Icefire pair. Legions lacks these creatures and rewards, so its world omits the placements. The following indices count reassembled messages from zero.

| Quest | Recording | Observed sequence | XP |
| --- | --- | --- | ---: |
| Moarsman Mania (`80000324`) | `1485308826` | Journal 15912, shrine Use 41843, Deacon 41847, corpse 42200, amulet 42201, phase two 42220, Give 55352, return 55437 | 170,000 |
| The First Hivekeeper's Journal (`80000344`) | `1485116763` | Phases 170334 and 170356, key 170359, key on chest 209460, book 209578, completion 243459 | 60,000 |
| The Exultant Sting (`80000342`) | `1485116763` and `1485393895` | Phases 243487 and 243495 in the first recording. Master Swarm 59311, corpse 59883, nest 59887, Give 63028, return 63049 in the second | 60,000 |

Polauri starts Moarsman Mania at level 25. The recorded journal lists intended level 30 and a 24-hour limit. Use the shrine and stand clear for the Deacon. Rekemeua's quests start at level 26. Talk twice to receive the key, unlock the Battered Chest in Crumbled Sanctuary and take the Mysterious Book. Return it, then talk twice to start hunting the Sentient Master Swarm. All three completions report a six-day retry interval. XP uses the recorded amounts. The Deacon recording alone cannot establish an XP scaling curve.

Both creature definitions specify a trophy with probability 1.0 in the stock and patched DATs. The Deacon gives the Ancient Temple Amulet and the Master Swarm gives The Exultant Sting independently of its pooled weapon draw. Give returns each equippable trophy with its original instance ID. AC2E represents the separate `80000347` pickup check with a saved flag during the active hunt and prevents a second copy in the same inventory. This approximates the hidden quest's eligibility rules. The chest contents are private to the character. The key and book are consumed.

Examine 59896 includes Exultant Pain. The stock `6f005e63` and patched `6f001eca` graphs both multiply health regeneration by 1.8. AC2E applies this before rounding while the level-24 nest is wielded. It uses both hands, rolls 120–150 damage and costs 6 vigor on a normal attack. Examine reports the DAT's combat delay of 10. Timing still uses the existing weapon scheduler.

Crumbled Sanctuary's entrance and two exits are Create records 185470, 185772 and 210485 in `1485116763`. The recorded arrival in `06f9021b` at 185768 is airborne. The route uses the ground height observed at 205094. The exterior return uses the approach at 185765 as an estimate because the recording does not show an exit trip.

### Multi-effect evidence

Matching 2,829 Examine replies with repeated `414c08b6` markers (425 distinct instance IDs) against the first ingredient of craft requests found five candidates in `1485726704`. All five use `6f0056d0`, Armor Dyeing. Only four had a matching multi-entry panel before the request. In particular, the source at 7625 and request at 7629 share their item ID. The original 16 single-effect Minor requests still cannot distinguish weights. AC2E gives each of two occupied enchantments a 50% chance on success.

Seventeen panels across five recordings included two supported suffixes. All belonged to `8130000056746091`, including 7738 and 7771 in `1485835552`. Imperviousness and Thaumaturge affect different stats. In all three DAT sets, Burning and Insulting share the same nested damage fields, category 5007 and curve from +5 to +18. Their parent fields differ only at indices 5 and 19. The retail UI displays disabled effects. Neither the decompile nor those observations establish which source wins an equal-strength contest. AC2E counts the tied contribution once and preserves the unrelated skill bonuses from both sources.

### Island quest follow-ups

The quest journal layout follows `gmQuestInfo::StreamPack` in the 7148 decompile (0x0060AF00). It transmits the phase, status, challenge level and clocks. The server uses the 7230 kill and pickup callbacks and the following recorded completions. Times are in seconds. The level column is the challenge level displayed in the journal. Minimum level checks are separate estimates from the local guide.

| Quest | ID | Level | Limit | Retry | Recorded XP | Capture and completion |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| Ancient Amulet | `8000031c` | 30 | 86400 | 518400 | 100000 | 1485308826 / 81727 |
| Burun Interdiction | `8000031e` | 30 | 7200 | once | 180000 | 1485308826 / 55661 |
| Burun Punishment | `80000321` | 30 | 7200 | 259200 | 180000 and 2000 gold | 1485308826 / 97197 |
| Burun Orders | `80000348` | 30 | 86400 | once | 50000 | 1485308826 / 71773 |
| Punish the Glissna Nefane | `80000385` | 25 | none | 518400 | 43000 | 1485116763 / 251967 |
| Improve the Honey Crop | `80000346` | 25 | none | 518400 | 43000 | 1485116763 / 279347 |
| Fetch Dried Flowers | `80000343` | 25 | none | 518400 | 43000 | 1485116763 / 288674 |
| The Sieve of Asshmak | `80000377` | 29 | none | 518400 | 130000 | 1485116763 / 283625 |
| Who's the Bravest Warrior? | `80000374` | 29 | 604800 | 518400 | 200000 | 1485116763 / 250765 |
| Shenua the Cunning | `80000376` | 29 | none | 518400 | 130000 | 1485116763 / 286348 |

Polauri starts Ancient Amulet at 55425 in the same exchange that ends Moarsman Mania. Tuamoa returns each amulet unchanged. The Great Deru Shrine replaces the original at 78068. The final talk with Polauri leaves the shiny necklace in the backpack. Returning players who already finished Mania before this change have no retroactive journal entry.

Both patrols count 20 Burun Scouts. The Orders appeared at phase 20 (kill 19) in one run, with the player as the owner at 52226. AC2E uses that point as a provisional grant, with another opportunity on the last kill and a quest-bound corpse fallback when full. No drop probability can be measured from one occurrence. Keranua accepts the orders after Interdiction. Akkilea replaces the item with a translation, Keranua returns it and Ariatah consumes it.

Komeua counts ten Withered Blossoms. AC2E reuses its existing four-per-bush harvest and accepts partial deliveries. Retail shows repeated individual harvests and a single ten-unit delivery at 288659. The local harvest timing and partial deliveries remain approximations.

Shi Kahuawa sends the challenger to `03d70102` at 249230. The arena opponent is a distinct hostile template with the phase-five kill callback. The exit at `03d70105` goes to `c7a10007` at 250149. Challenge access requires updated server cells, the hostile spawn and a working exit. The original server cell set lacks these rooms. Shenua needs the duel reward and Gruu's spittle after the bucket exchange. Her two claws are awarded atomically. The reward behavior is described below. Legions lacks the trainers and items for these later chains.

### Return and effect evidence

Run `python AC2E/emulator/tools/audit_island_evidence.py Saved/PacketCorpus/loot-audit-v2/summary.json` to reassemble the 770 hash-checked recordings. The stock and Legions server DATs have byte-identical portal templates, portal visuals, exterior landblock and three interior room records. The portal placements load independently of the island NPCs. The two Sanctuary exits appeared three times with zero matched Use requests. In `1485116763` the three observed departures (191445, 202490, 211216) all go to `cc8b0027` from rooms `0299`, `0298` and `02a1` respectively. None starts in either exit room. Object `4006f9000000003c` appears in room `021a` twice. Object `4006f90000000001` appears in room `015f`. Message 211215 is the localized lifestone recall. The exterior approach at `c6ae000a` remains provisional.

All 16 matching Minor requests have one Examine marker on the source. There are 16 result packets. The `8208002e` messages contain 957 handles across 871 messages. Matching each handle within its recording against `82080017` adds and `82080016` removals resolves 953. None identifies the Burning or Insulting compound in either DAT mapping. Four remain unresolved. The client display flag in `EffectUINode::SetDisabled` does not establish the server's tie priority. These samples give no basis for changing either the equal Minor weights or the rule that a tied contribution counts once.

### Zu, Blackmire and Ankoro

The following ledger uses the last four hex digits of each `8000xxxx` quest ID. The receipt column gives the recording suffix and the XP message number in the extracted stream. `Network/test_cavendo_captures.py` checks the receipt against the corresponding journal completion, localized title, intended level, timer and retry interval. XP is fixed at the observed amount. These samples do not establish an XP curve or the exact minimum level for acceptance.

| Quest | ID | AC2E minimum / journal level | XP | Receipt |
| --- | --- | --- | ---: | --- |
| Eliminate the Ulu Sclavus | 00c8 | 25 / 23 | 22,000 | 1485054260 / 48311 |
| Eliminate the Faisi Sclavus | 00c9 | 26 / 24 | 30,000 | 1485116763 / 212453 |
| Thin the Marsh Armoredillos | 00ca | 27 / 25 | 44,000 | 1485116763 / 254600 |
| Release the Awaro-bal | 00b6 | 31 / 28 | 100,000 | 1485308826 / 70855 |
| Ero-Bal Remains | 035e | 22 / 22 | 15,000 | 1485116763 / 95990 |
| Revoke the Rea-Bal | 0360 | 22 / 22 | 15,000 | 1485116763 / 68942 |
| The Ruins of Hebian-To | 0363 | 25 / 25 | 43,000 | 1485116763 / 96602 |
| The Ruins of Lin | 0364 | 25 / 25 | 43,000 | 1485116763 / 114123 |
| The Ruins of Baishi | 038d | 27 / 30 | 215,000 | 1485308826 / 67702 |
| The Ruins of Yanshi | 038f | 31 / 30 | 215,000 | 1485336630 / 25230 |
| Ranger's Best Friend – Lasher Treats | 0379 | 30 / 30 | 200,000 | 1485308826 / 174587 |
| Ranger's Best Friend – Missing! | 037a | 30 / 30 | 200,000 | 1485308826 / 186626 |
| Ranger's Best Friend – Lasher Collar | 037b | 30 / 30 | 200,000 | 1485336630 / 6509 |

Both profiles include the first four hunts. Each needs ten kills and has a 72,000 second retry. Sister Nell Palnos offers Faisi after Ulu. Marsh kills can also count for Kahuawa. The remaining nine use later templates and a 518,400 second retry. All thirteen are untimed. The shared hunts use title tables `25008af1–3` and `25008adf` in the original data and `25001615–7` and `25001603` in Icefire.

The ruins chests grant a relic directly on Use at the required phase. A full pack permits a retry. A separate chest loot step remains unverified. Showing the Rusty Blade, Muddy Wheel, Lost Key or Aged Jade preserves its instance ID. The Blade also opens Lin. The Burun High Shaman must die before the Yanshi cache can be used. Baishi placements require updated cells `0bf20100` and `0bf20107`. Recording `1485308826` shows three round trips at 59459/61616, 61804/64541 and 64794/65804, all arriving at `0bf20100` inside and `d4900027` outside.

Bartholis takes Olthoi Grub Meat, then sends the player to the Shady Den. AC2E places Scraps near Bartholis for the final interaction. The escort behavior and the guaranteed quest-only meat drop from the two grub templates are provisional. The Mucor Claw uses the 50% chance in the creature data (`410002fc/d`). Six claws can be handed over together or in parts, followed by fifteen Devolved Mucor kills. Recording `1485308826` shows a single delivery at 195170 and the collar appears at 6517 in `1485336630`.

### Ero-Bal Remains and the final ruins

Shi Andauri and the Tumerok Grave resolve by their NPC tables (`NPCTable_Zu_Andauri` and `NPCTable_TumerokGrave`). Their template pairs are `4637/33e6` and `4649/33ec` in stock 7230 and patched Icefire. The item is `464a/1baa`. Stock `1baa` is an unrelated skeleton. Recording `1485054260` at 71264 has the first phase. In `1485116763`, 21412/21433/21448 link the corpse, Use and item. The grave appears at 94882 in `d68c0017`. The five-unit Give at 95071 and receipt at 95081 carry the same item and target IDs. Phase two follows at 95083. The return to Andauri in Zu gives XP at 95990 and completes the journal at 95991.

The fifteen stock descendants of `47001b81` and `47001dd5` use their inherited 5% trophy slot. Patched `470023e2` and `470023e9` instead specify 33% and 100% respectively. AC2E rolls the stock probability and supports the five-unit stack seen in Icefire and the capture. The hand-in consumes five at once. Returning to Andauri grants the reward once.

The Icefire journal `25001815` for Tou-Tou (`038e`) names the Slithis, artifact, trainer and assembly objectives. The Life Sapper (`46e9/2ba3`) advances phase two. The Dusty Chest (`46ea/0f4d`) requires `10000002` and the Broken Arrow (`4686/1ba4`) advances phase three on acquisition. Showing it to Shi Ehrietawa retains its identity. The native recipe `6f00603f/6f0020c8` consumes the Rusty Blade, Muddy Wheel, Lost Key, Aged Jade and Broken Arrow in slot order. The reward `46ed/1ba8` requires level 35 and a completed journal. Its base damage is 147–196 and its ordinary vigor cost is 15.

The [quest listing](https://20oz.net/index.php/Special%253ASearch/Quests.html) places Tou-Tou after Yanshi at level 35 with 1,500,000 XP and a six-day retry. The capture sweep found no Tou-Tou journal or matching 2017 recipe request. Requiring all four earlier relics to start, granting the recipe on showing the arrow and paying on assembly are provisional. The base world preserves the Yanshi repeat if Tou-Tou is unavailable. Legions lacks the later templates.

### Tou-Tou Lighthouse reconstruction

In `pkt_2017-1-22_1485116763_log.pcap`, events 11285 and 11946 place Door `47001176` / `1f00089b` on the tower in `de95001d` at (67.535, 93.178, 163.331). Its two meshes match stock `470045cc` / `1f001d95` vertex for vertex. The 7148 `LandDefs::gid_to_game_map_coords` function (`006202C0`) converts grid positions. A map label alone cannot establish a door transform. The separate Peninsula Vault should not be used for this crossing.

The capture audit found 53 creates for that Door, zero matching Use requests and no creates or movements in blocks `0bf0` or `0bf1`. An aligned search for every room ID in the other messages only found lookalikes at byte offset 12 in object stamps. The proposed route uses `0bf10100` at the head of a 33-room descent. The terminal chamber `0bf10120` contains the Sapper and Dusty Chest. The return portal uses the existing Zu gateway landing in `de950035`. The crossing, choice of dungeon, interior placements and return point are inferences. The route has no extra level gate. The quest retains its prerequisites.

To enable the reconstruction, pass `--lighthouse-client <patched-Icefire-directory>` to `Network/prepare_content.py` with the separate 7230 server profile described below. The preparer requires matching tower and dungeon records on both ends and all eleven room meshes in the client. Set `AC2_LIGHTHOUSE_DATA` to that same patched directory when starting AC2E. The mixed server profile has the cells but its portal archive lacks the room collision meshes. AC2E compares the 33 room records byte for byte and requires all 33 interiors to load. Only block `0bf1` uses the extra geometry source. Without collision, the encounter, the chest or either route the server closes the summit entrance and withholds the quest. The exit stays usable if an encounter is missing. Original 7230 and Legions cells omit these rooms.

### Reward behavior and open questions

Effect pairs below use the low words of the original and Icefire `6f00xxxx` records.

* The Shiny Temple Amulet grants Moarsman Vim (`5f46/1c47`, +50 maximum vigor) and Peace (`5f47/1c46`). Removing it clamps current vigor to the new limit. Peace prevents known Moarsmen from acquiring the wearer as an initial target. They can still retaliate.
* The Lasher Collar requires trained Ranger's Adept. Remembrance of Scraps (`619f/192d`) adds three effective ranks to Ranger's Adept and Toughen Hide while worn. It does not change purchased ranks.
* Mild Honey Potion (`5e51/1ecd`) heals 250 through the existing consumable path. Shenua's claws require level 28 and completion of Shenua the Cunning. Each weapon contact uses 155 with 25% variance. The left claw has `41000327` and the right has `41000328`, each 1.10. The descriptions name Decay and Martial respectively. The `410002f9` family labels are 2 for Decay and 3 for Martial in enum `23000121` on stock and Legions, `2300010f` on Icefire. AC2E applies the matching bonus on the attacking hand and rounds once to nearest before skill additions. The rounding is provisional.

### Paired Shenua attacks

The stock `810046a4/5` and Icefire `8100184f/51` qualities allow slots 64 and 128, with parenting locations 1 (RHand) and 17 (LHand2). Both require the Unarmed implement bit `200` and select martial arts mode `4100000f`. Neither item is part of the Legions quest set. The two Tumerok animation maps `0300001c` and `03000034` agree across all three profiles. `claw-sequences.tsv` records the hook ordinal, animation marker, clip time in milliseconds, projectile speed and raw attack mask. The timing check resolves each animation through behavior table `44000001`, the rig and the martial arts selector.

In builds 7148 and 7160, `StoryManager::HandleAnimHook` (`005154B0` and `005034C0`) counts `40000002` markers. `DoCurrentStoryHooks` (`005152E0` and `005032F0`) drains matching hooks in order. `StoryHookData::SetWeaponID` (`006AD7D0` and `00646A40`) stores an optional weapon instance. The capture audit decoded 871,501 stories. Among 702,054 stories with damage, no damage hook specified its optional weapon ID. Each of the 16,654 basic Zealot attacks had two damage hooks. Variants `330/331/332` occurred 5,491, 5,499 and 5,664 times, including repeats. All used story mask `36`, behavior mask `605` and damage ordinals 0 and 1. The explicit playback rate was above unity 10,186 times and below it 6,468 times. Captured Bruise and Shred Hope had two contacts, Onslaught three and Blur four.

AC2E chooses the three normal forms uniformly for paired Tumerok auto-attacks, sends one animated story and resolves damage on each due marker, including multiple hooks sharing one marker. The server sends the explicit playback rate and still emits separate victim damage notices. Each auto-attack draws one speed for both hands. Flurry multiplies the rate by 1.2 at windup. AC2E divides both marker offsets and the larger of the configured attack interval and the clip length by that same transmitted float, rounding deadlines up to milliseconds. It charges the existing four vigor once, rolls each contact separately and cancels remaining contacts if either weapon changes. The mapping from attack field 19 (`1002` off hand, `2002` main hand) is inferred from the other weapon skills. The exact selection odds, hand assignment and vigor policy remain unconfirmed. This does not enable the alternate Fanaticism variants.

Builds 7148 and 7160 serialize `BehaviorParams::mTimeScale` under bit 4 after the optional behavior ID (`00679220` and `006235F0`). Both Tumerok rigs give clips of 1,875 ms for `330` and `332` and 2,042 ms for `331` on all three DAT profiles. The previous schedule let the next swing start just after the last contact, before the end of these clips.

`audit_island_evidence.py` collapses byte-identical damage stories across captures before measuring speed. Of 7,193 distinct basic stories, 6,956 belonged to eight actor groups with at least 100 new stories in a recording. Relative to the median within each group, the quartiles were 0.95005 and 1.05012. AC2E models this central spread as a uniform ±10% at base speed. The tails (0.89051 and 1.61896 at the 0.5th and 99.5th percentiles) include unexplained variation. This does not recover the original random generator or all speed modifiers.

For adjacent auto-attacks within four seconds, the median gap was 2.1601 s below the actor median rate and 1.9741 s at or above it. Multiplying each gap by the first rate gave medians of 2.0326, 2.1974 and 2.0342 s for `330`, `331` and `332`. The difference between variants agrees with their clip lengths. Packet timing includes scheduling and player input. No fixed extra delay was inferred.

The family audit checks 900 stock and 893 Legions combat definitions including inherited values. On 7230, Bone Golem (`47001f7d`) and Indomitable Bone Golem (`47001fcd`) change from 1 to 2 and Drudge Deathdealer (`4700270d`) changes from unspecified to 3. Icefire's corresponding template groups agree. The Sapper inherits family 2. The server chooses these values from its gameplay data profile. A second equipped claw does not add its multiplier to the first claw's hit.

The sweep covered 770 verified recordings. The 16 byte-distinct Minor attempts used 15 distinct input IIDs counted within recordings. Each had only one source marker even using the maximum over every Examine of that input IID in the recording, with 13 matching outputs, two failures and one rejection. Checking both root recipe and trailer yields nine Minor recipes in stock 7230, ten in Icefire and seven in Legions. The FE01–FE03 trailers belong to another root (`01d7`). The 7148 `CM_Craft::SendNotice_ExecuteCraft_Done` (`007279D0`) reports the object, recipe and result, with no charge-selection roll. AC2E keeps the provisional equal choice between two whole charges.

Run `python AC2E/emulator/tools/audit_island_evidence.py Saved/PacketCorpus/loot-audit-v2/summary.json --damage-data <stock-7230> <patched-Icefire> <Legions>` to check every category and stat used by the 16 supported armor compounds. Each profile has 382 matching graphs, including 325 for stat `40127` in category 5007. No resolved handles in 871 reference messages matched those 382 candidates. All 63 numeric matches came from outside the 2017 set (`6f0004aa` and `6f0004ae`). None matched a resolved handle in `8208002e`. The four requests with multiple markers on the first input's prior Examine were all Armor Dyeing (`6f0056d0`).

All 51,676 effect additions (`82080017`) were 192 bytes long. Of these, none directly matched either mapped damage compound. Of 957 references, 953 resolved. The remaining four had no addition anywhere in their own recording, even allowing late or previously removed effects. The 7148 and 7160 `EffectUINode::SetDisabled` implementations (`00607CF0` and `005C8B90`) change a display bit. For every supported compound at ranks 1–150, equal magnitudes in the same category and stat also have equal signs. They give no ordering between equal contributions. AC2E still counts equal rounded contributions to the same stat in the same category once and retains unrelated modifiers.

The login scan also decodes the `82120027` EffectRegistry (`014f`), resolving each `014e` record through its slot 14 singleton, even when multiple effects share that singleton. The 261 profiles included 56 empty registries, 1,165 records and 1,155 slot 11 index entries. Ten additional records had the same DID, rank and flags as the indexed record. All ten indexed casts were newer. In all three Champion pairs the item references in slots 18 and 19 were distinct. These are equal-rank applications of one mastery effect in category 1541. The pairs cover Champion (three), Renewed Focus (two), Courage, Speed, Vengeance and Obelisk Ward (two). Counts describe observations, which may overlap between recordings. None establishes a combat winner between different compounds with equal bonuses.

AC2E keeps the newest application of each identical Explorer boon and Renewed Focus. The effect packets now include the player's caster ID, rank one, no source item, flags `42` and the matching embedded effect handle. Examples include `1484598119` event 28438 and `1485087416` event 2689. AC2E still represents a refresh as removal and replacement of the visible grant. A retail login may retain historical records. The slot 11 choice alone does not establish that both records contributed to combat.

### Restoring the vitals strip

In both decompiles, `gmEffectsUI::Init` (7148 at `004391C0`, 7160 at `00439A10`) reads the current list and calculates timed deadlines from the cast time plus the duration. The stock, Icefire and Legions portal DATs have identical `7000014e` and `7000014f` layouts. The local effect definitions differ. Field 34 gives the category used in slot 11 of the registry.

| Grant | Stock and Legions | Patched Icefire | Category | Stat keys in hex |
|---|---|---|---:|---|
| Courage | `6f000259` | `6f001df7` | 11 | 40107 |
| Speed | `6f00025a` | `6f001df8` | 103 | 30127, 30128 |
| Vengeance | `6f00025b` | `6f001df9` | 31 | 40127 |
| Obelisk Ward | `6f00025c` | `6f001dfa` | 21 | 40125 |
| Sound Heart | `6f000223` | `6f001b0f` | 15 | 40107 |
| Flurry | `6f00020b` | `6f001a9f` | 27 | 30129 |
| Renewed Focus | `6f00022a` | `6f001b1f` | 17 | 40108 |
| Tanacha's Boon | `700006e9` | `700006e9` | 13 | 40108 |
| Preservation | `700009ac` | `700009ac` | 5009 | 800002 |

AC2E sends these active grants in argument 6 of `82120027` and seeds the live effect handles from that snapshot. Recasts and removals use those handles for the rest of the session. Compare `1484267572` event 49 for all four obelisk effects and `1484464962` event 14 for null maps. The records use the login type tags. Live grants mark the assigned time, caster and any item source separately, as in `1484598119` event 54677, `1484948355` events 110134 and 113909, and `1484774003` event 86817.

The bridge clears the strip on an empty registry and uses the indexed handle when an identical definition also has historical copies. It retains other definitions when a category map is incomplete. The category index controls presentation. AC2E leaves the optional character-specific set in slot 10 null and does not persist transient skill effects. Tanacha's Boon has a live application in the recordings. Its login entry follows the DAT category and the common registry layout.

To replay the captured registries, add `--effect-replay Saved/SkillParity/registry.json` to the audit command above. The export isolates the graph and zeros identity fields. Set `AC2_EFFECT_REPLAY` to the absolute output path and run `cargo test --manifest-path Network/Bridge/Cargo.toml captured_login_strips -- --include-ignored`. Set `AC2_CRAFT_DAT` to each client data directory and run the same command with the filter `quest_grants_resolve` to verify the names, icon IDs and categories of live and restored grants.

Run the two profile commands below with `--hunts` for the shared hunts. On 7230 use `--islands` for amulet equip, restart and removal, `--patrol` for the patrols and `--ranger` for the full collar chain. For `--zu` and `--arena` use an isolated server directory with the original 7230 portal and English data and the updated Icefire `cell_1.dat`. `--zu` checks the four hunts, Rea-Bal, four ruins, both cellar directions and the first two Ranger quests. These are local UDP checks using the bridge, disposable level fixtures, accelerated kills and seeded loot. They do not require a public account.

## Repeat the checks

Run `python AC2E/emulator/tools/import_buff_priority.py <stock-portal.dat> <icefire-portal.dat> <legions-portal.dat>` to check the generated table. Add `--write` to regenerate it. Run `Network/test_support_skills.py --pulse` with `AC2_DAT_DIRECTORY` set to Legions, then with stock 7230 and `--later --client-data <patched-Icefire>`. To inspect the registry and recipe methods use `ac2-retail-probe <DAT-directory> --code EffectRegistry EffectRecord Effect AuraEffect MinorSpellbindingRecipe SpellbindingRecipe`. Match the method IDs through `function_ids`, which are separate from vtable slots.

Build the server and bridge in release mode. Set `AC2_TEST_SERVER` to the local server executable. Run from the repository root.

1. Run `python Network/test_cavendo_dats.py <stock-7230> <patched-Icefire> <Legions>` to check skill tables, modifier units, extraction branch thresholds, recipe mappings, ingredient quantities, outputs, trader shelves and trainer availability.
2. Set `AC2_DAT_DIRECTORY` to Legions and run `python Network/test_cavendo.py --client-data <Legions>`.
3. Set `AC2_DAT_DIRECTORY` to stock 7230 and run `python Network/test_cavendo.py --later --client-data <patched-Icefire>`.
4. Run `python Network/test_cavendo_captures.py <extracted-capture-root> <run-directory-1> <run-directory-2>` with the two output directories. This also checks the 16 related Minor requests against the inventory and craft results.
5. With Legions selected, run `python Network/test_weapon_loot.py` to check seeded Bone Bracers with Insulting, spellcraft 53, +2 Insult, +18 combat damage and an open slot. It checks Examine on the corpse, the Take All response, the new backpack identity and persistence across restart. Run `python Network/test_specialties.py` for the existing workshop transfer paths.
6. For each client directory, set `AC2_CRAFT_DAT` and run `cargo test --manifest-path Network/Bridge/Cargo.toml --bin ac2-network-bridge craft_catalog::tests -- --ignored`. The bridge recognizes the two local extraction mutations directly as well as through the AC2E mapping.

Add `--sanctuary` to either client check to run the entrance and both exits in isolation. Use the same 7230 server and patched client with `--later --patrol` for the patrols and village quests. Use `--later --arena` to isolate the duel and Shenua on a server data directory containing the original 7230 portal and language archives and updated Icefire `cell_1.dat`. Keep this test profile separate from the original server data. The island runs use one-hit combat fixtures for quest progression. The arena test earns both claws as a Tumerok, equips them, restarts and checks both parents. It then requires two health updates between consecutive animated auto-attacks on a separate 2,000-health target. They do not test combat balance.

Use `--later --remains` with the stock server and patched client to test the grave and reward across restarts. This run seeds five remains. The server test `remains_rolls_once_for_ero_bals_and_is_stackable` checks the drop separately. Use `--later --tachi` with the same separate mixed test profile as `--arena`. The test reads the prepared lighthouse placements, exercises both portals and the chest, then checks the craft, restart and equip. It uses test movement between rooms. The DAT check matches all 33 pairs of transformed doorway polygons, excludes one branch at a time and requires continuous upward-facing floor samples every half metre on the other branch. Each change of room must cross its paired opening. Adjacent samples may differ in height by at most 36 cm. The Rust geometry test also checks native ground and body clearance at the four interior placements and the return landing. The separate `lighthouse_stair_round_trip` test drives a human body with native motion and collision. It steers around the six 270-degree stair sections, takes each branch to the Sapper and chest, then follows the same path back to the exit. Each run places the body once at the authored entrance. Every physics step goes through the client position encoder and AC2E movement and landing checks. The two round trips together visit all 33 cells without fall damage. This verifies one traversable line around the outside of the stairs. Some tighter turns catch on risers. The creature walking check remains conservative. The exact retail crossing and destination remain unconfirmed.

For the island route, also run `python Network/test_cavendo.py --later --islands --client-data <patched-Icefire>` with the stock 7230 server DAT directory selected. The test grants progression XP, uses simplified combat and moves between objectives. It checks both portal directions, quest rewards and titles, persistent trophy IDs and equipping both pieces. It does not seed any of the island quest items.

The UDP fixtures use disposable accounts, test travel, simplified combat, starting XP and gold. Legions seeds a stack of spikes and a drum. The 7230 test loots both from Reedsharks and takes a tooth and Bone Leggings from the same Veld Carenzi, then checks the leggings ID after restart. It seeds some raw materials, extra trophies and specific practice products to keep the hand-ins independent of random rolls. It also executes both practice recipes, crafts an Athame for Kybee, completes the helper exchanges, crafts a Spiked Cap and a Short Board and checks the resulting inventory after restart. No quest flags or recipe entitlements are seeded.

The 7230 run replays prior days of Spellbinding experience and rank raises on a disposable character for a deterministic rank 130 test. It checks invalid inputs, Minor extraction, application to a second cap and Major extraction, with restarts between operations. A seeded Runt drop supplies Rags of Sturdiness with an open slot. The test fills it and forks the stopped journal. Minor returns one charge in the copy. Major returns both in the original run. The test checks the localized one/all notices before completion, material quantities, persisted identities and transfer of the original rank to a new Spiked Cap. Legions checks that the unavailable lessons stay absent. Run steps 2 and 3 again with `--fail-stealth` to kill a Cobalt Robber, verify the failure after restart, then finish the mushroom experiment via UseWith and verify that only the mushroom quest pays out. Use only the successful hand-in directories for step 4.
