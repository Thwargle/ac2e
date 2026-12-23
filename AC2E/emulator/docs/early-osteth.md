# Early Osteth quest evidence

AC2E uses stock entity and visual IDs in the character journal and world. The bridge translates matched pairs for a patched Icefire client connected to a stock server. The live Icefire server owns its own content. No new network selectors are involved.

## What the recording establishes

Frame numbers here are zero-based reassembled messages in `pkt_2017-1-18_1484774003_log.pcap`. The client decompile of `gmQuestInfo::StreamPack` at `0060af00` puts challenge and timing after variable-length localized strings. Read the timing suffix from the end. In `82130024` the action reason and the quest status have different meanings. A counter change can carry reason `20000000` while the status remains `10000000`. The journal text in AC2E summarizes the objectives in English. The comparison checks fields and transitions, not byte identity of localized strings.

| Quest | Evidence | AC2E behavior |
| --- | --- | --- |
| Broth of Tanacha `40000022` | 67882, 68057–68065, 68411–86606 | Use the cauldron. Within six hours, kill, loot and give each of five distinct ingredients. Blood was given before the other four hunts. The first fourteen ingredient changes keep phase 1. The fifth hand-in advances to phase 2 with the clock running. |
| Brew and drink | 86616–86638, 86815–86821 | A separate Use grants 850 XP and the broth. The completed journal has no expiry and a 72,000 second retry. The cauldron is the source of the type 36 move. Drinking consumes that item and applies `700006e9` with player caster, item source, flags `42` hex and duration 3,600 seconds. The effect graph increases maximum vigor by 100. |
| Mist Opal `4000005b` | 31024, 31282–31292, 59277–59278, 60253–60254 | The shrine grants a Cracked Opal with a two-hour limit. Death fails the quest with reason `40000000`, status `20000000`, phase zero and 72,000 seconds until retry. The old stone is still present at 60419 and cannot advance a new attempt. The Jan 10 run `1484095101` also failed on death at 84539. |
| Incursion `4000008c` | 30199–30200, 34285–49477 | The Cobalt Drudge Prowler Spymaster starts a one-hour hunt. Five Prowlers and five Slinkers advance distinct counters. The last kill paid 1,100 quest XP in addition to kill XP. Retry after 72,000 seconds. Both DAT families distinguish the three death effects and the two variants per counter. |

| Broth target | Stock creature | Stock loot | Kill update | Loot update | Give update |
| --- | --- | --- | --- | --- | --- |
| Carrion Shreth | 47000f8b | 47000f53 | 68411 | 68504 | 68892 |
| Fierce Sandy Armoredillo | 47001276 | 4700109e | 69391 | 69605 | 86606 |
| Shear Beetle | 47000fc0 | 47000f79 | 74951 | 75067 | 86592 |
| Hamekh Scraven | 47000f8d | 47000f55 | 81488 | 81550 | 86575 |
| Elder Reedshark | 47000f96 | 47000f58 | 84257 | 84353 | 86554 |

## Reconstruction choices

* The [Broth guide](http://ac2hero.e5i5o.com/quest/osteth_brothoftanacha.html) supplies the level 8 gate and 800 quest points. The retry follows the capture. The server offers a missing ingredient on a qualifying kill and binds the claim to its owner and current attempt. If the player loses a claimed ingredient, another kill can replace it. Drop rates and group credit are unconfirmed.
* Neither Mist recording reaches a successful turn-in. The [Mist guide](http://ac2hero.e5i5o.com/quest/osteth_mistopal.html) supplies the level 11 gate, Fount exchange, shrine return, 800 XP, 250 quest points and Opal Boots. The DAT supplies the second phase and race-specific boots. AC2E uses the observed death retry for success and timeout too. Damage values, elapsed travel and the guard's exact facing are outside the comparison.
* The [Incursion guide](http://ac2hero.e5i5o.com/quest/osteth_incursion.html) lists a lower award. The capture contains both the XP difference and title receipt for 1,100. No separate quest points were inferred.
* `qk11` and `os1` are local store records. Older kills do not grant retroactive objectives. The server persists the item's identity, elapsed quest time and original potion effect start. A failed exchange does not consume its input or pay a reward.

## Repeat the checks

Build AC2E and the network bridge in release mode. Set `AC2_TEST_SERVER` to the local executable. Run `Network/test_osteth.py --client-data <Legions>` with `AC2_DAT_DIRECTORY` set to Legions. Then run `Network/test_osteth.py --later --client-data <patched Icefire>` with the original 7230 server DAT directory. The fixtures use local UDP, a temporary account, seeded starting XP, test travel, simplified encounter stats and prepared world positions. They exercise corpse pickup, native Give and Use, an actual death, boot equip, journal restore and ten server restarts. They do not test public accounts or continuous travel through the caverns.

Pass the extracted capture root and the two printed run directories to `Network/test_osteth_captures.py`. It compares 17 Broth, 11 Incursion and two Mist journal transitions per run. No private capture payloads or player conversations are included.

## Related quests

See [Kanten and the Shoushi crafting tutors](cavendo.md) for the Cavendo errands, the three Drudge tutorials and the profile-specific verification steps.
