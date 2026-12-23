# AC2 in VR

VR is opt-in. This build targets a PC headset running OpenXR with Touch-style controls. The default launch stays on the desktop. Start the headset runtime and connect the controllers before opening the game.

| Where | How to start |
| --- | --- |
| Windows source checkout | `Launch-AC2.bat -VR` |
| Windows launcher (0.11.11 or later) | Check **Play in VR (OpenXR)** and choose **Play** |
| Linux launcher (0.11.11 or later) | `./Play-AC2 --vr` |
| Direct game executable | Add `-vr` to your usual game arguments. Use `-nohmd` for desktop play. |

Select the server and its DAT folder as usual. VR uses the existing character, inventory, combat and chat commands. It sends no headset pose or special VR packets to the server. Login, avatar selection and creation, gameplay, and story panels share the same virtual screen.

## Using the interface

Point at a control with either hand and pull the trigger. Hold to drag and pull twice to use an item or world target. The right pointer is gold and the left is blue. Aim at a world object to see its name. The selected target appears above the interface with a health bar when the server reports health. Open **Keyboard** from the strip below the interface after selecting a text field. The keyboard opens opposite the text field. **Move** swaps the keyboard between the top and bottom of the screen. **Shift** stays on until pressed again. **Done** hides the keyboard without submitting the field.

Open **Menu** with the left stick click, left menu button or F10. **Views** opens the retail windows, including Skills for training and crafting, Quests, Social, Map, Inventory, Examine, Options and Chat. The Social window requires a server session. Choose **Cameras** for the close shoulder camera, front-facing self view, ground view, left swing and overhead map camera. Select the same temporary preset again to restore your normal third-person distance. In a headset, look down to see the ground from a raised camera. Indoor camera collision can limit the available height. **Map** opens the interactive map window separately.

**Shortcuts** shows the current bar and its assigned actions. Point at a shortened label for the full name. **Previous bar** and **Next bar** cycle through all ten bars. **Comfort** switches first and third person, adjusts third-person zoom, changes panel size and toggles movement options. **Recenter** puts the interface in front of you. Camera shake and forced shard orbit are suppressed in VR.

| Default | Action |
| --- | --- |
| Left stick | Head-relative movement |
| Right stick horizontal | Turn in 30-degree steps |
| Right stick vertical | Scroll the list under the pointer |
| Left stick click | VR menu |
| Right stick click | Jump |
| X / Y | Inventory / toggle combat |
| A / B | Use current target / back |
| Left grip / right grip | Next target / examine |
| Either trigger | Select, double-pull to use, hold to drag |

**Controls** has two pages. Select an action name to choose from a list, or use the arrows to step through the commands. **Reset controls** restores the button assignments, pointer hand and stick layout. Either trigger can still select menus, and the menu button and F10 remain available. VR controls and panel positions are saved separately from the desktop bindings and layout. Releasing an item over empty space in VR keeps it in the pack.

## Motion combat

Open **Menu → Weapons** to choose the weapon hand and set the full bow draw from 35 to 85 cm. The weapon hand is also the default pointer. Turn **Motion** off for the original point-and-click controls. Use **Controls** to bind **Draw / cast**, **Next spell**, **Previous spell**, **Motion combat** or **Weapons**. Either trigger still selects menus.

Equip an item and press **Y** to enter combat. The client waits for the server's stance and equipped items. Use first person for a controller-held weapon. In other views the avatar keeps its native animation and strikes are measured from the avatar. The server still chooses the animation, attacking hand, resources, hit, damage and recovery.

| Equipment | Action |
| --- | --- |
| Swords, axes, daggers, melee hammers, flails, scythes, hand weapons, claws and fists | Swing through the creature. Move the tip at least 18 cm at 1.4 m/s or faster. Pause for 0.15 seconds between strikes. An equipped second melee weapon can initiate a swing too. A shield is defensive. |
| Bow | Hold the bow in the support hand. Bring the draw hand within 30 cm, hold its trigger or grip, pull back until the indicator says **Release**, then release that button. Aim along the arrow from the string through the bow. |
| Empyrean missile orbs, javelins, thrown Chucks, boulders and other missile implements | Hold the weapon trigger to aim, then release. A quick tap cancels. Gunblades and hybrid implements follow their combat mode. |
| Staves, drums, magic orbs and other casting implements | Use **A** and **B** to cycle compatible trained skills on the active shortcut row. If the row has none, cycle trained skills. Raise and look at the support hand for the spell picker. Selecting a spell only prepares it. Aim the weapon hand at a creature and pull the trigger to cast. Helpful skills use normal friendly and self targeting. |

Use the retail shortcuts for special abilities, including deployment skills. Attacks use normal AC2 target IDs. Draw distance controls readiness and the visual string, and throwing uses aim at release. These gestures do not grant extra damage, generate local projectiles or send pose data. When the server starts your attack animation, the client asks it to stop repeating that attack. This keeps a single draw from triggering another shot while the first arrow is in flight. Changing targets also stops the old attack. A missing reply times out after eight seconds. Spells use the server clock for their own cooldown and any applicable shared recovery. On AC2E, successful Lifestone Recall starts 30 seconds of shared recovery.

In multiplayer, other players see your avatar move, turn toward a hostile target, change equipment and play AC2 combat animations. Projectiles and effects come from the server. Your headset and controller poses stay local, so another player sees the avatar's normal swing and draw animations. Leaning or raising your hands in place has no separate network animation.

Opening a VR menu, losing tracking, recentering, changing equipment, death or a portal cancels a pending draw. Lower the support hand to dismiss its picker. The main shortcut bar remains available for editing.

## Local checks

Use `Launch-AC2.bat -VRPreview` to drive the same virtual screen with a mouse and F10 on a monitor. Use `Launch-AC2.bat -VRSmoke -DatDirectory "path to DAT folder"` for the local editor check. It uses a temporary test avatar and writes panel captures under `Unreal/Saved/Diagnostics/VR`. The `AC2.VR` automation group checks controller input, calibration persistence, projection, swing and bow thresholds, and native weapon examples. The rendered smoke test injects controller poses and reads combat commands from a local pipe. It never logs in. For the two-player AC2E checks and retail packet comparison, see [Network checks](../Network/README.md#motion-combat).

A monitor cannot verify stereo comfort, runtime-specific button aliases, pose alignment or frame rate. Check both eyes, seated and standing recentering, both pointers, player movement, text input, target selection, drag and drop, and return from a portal in a headset before shipping.
