# AC2:Unreal and AC2E

AC2:Unreal is a Windows and Linux client for Asheron’s Call 2 built with Unreal Engine 5.9. It renders the world from the DAT archives on your computer. AC2E is the Rust multiplayer server in this repository, derived from Pyrealium. The client also has a separate profile for the community-operated Icefire server.

**[Download for Windows or Linux](https://thwargle.com/ac2-unreal/)** · [Host AC2E](AC2E/AC2E-README.md)

## Play

For the optional [VR preview](Unreal/VR.md), start your OpenXR runtime, connect your headset and controllers, then select **Play in VR (OpenXR)** on Windows or run `./Play-AC2 --vr` on Linux. Desktop play remains the default.

On Linux x86_64, extract the download and run `./Play-AC2 --dat-dir "/path/to/your/DATs"` from the extracted folder. Subsequent launches use `./Play-AC2`. For updates use `./Play-AC2 --update`, or opt in with `./Play-AC2 --auto-update on`. Linux requires Vulkan, Python 3 and the ALSA runtime.

1. On 64-bit Windows 10 or 11, run the setup program. Use a DirectX 12 graphics adapter with Shader Model 6 support. The installer offers Microsoft runtime prerequisites where needed.
2. Start **AC2 Unreal** and choose your existing Asheron’s Call 2 data folder. Keep the installation together. The client checks for `portal.dat`, `cell_1.dat` and `local_English.dat`. Game data must be supplied separately.
3. Select **Play**. Choose a server profile and sign in to select or create a character. Your account and characters belong to that server. AC2E’s local profile expects a server on your computer. For hosted play, use that operator’s address, account method and compatible DAT version. Icefire uses its own accounts and data revisions. Select the folder containing Icefire’s matching portal, cell and English DAT archives. A stock Legions folder can display the wrong NPC models, names and dialogue.
4. To receive client updates, use **Check for updates** in the Windows launcher or enable **Automatically download and install updates**. Automatic updates are off by default. The launcher checks on opening and every 15 minutes while idle, verifies the installer’s size and SHA-256, and gives you eight seconds to cancel before it closes for installation. Your DAT directory and player settings are stored separately from the installer.

## What works today

AC2E supports accounts, persistent characters, combat and skills, inventory and corpse loot, crafting, travel, chat, social groups, and playable quest routes. Coverage varies by creature, skill and quest. The atlas distinguishes guide evidence from implemented routes. AC2E and Icefire run different server implementations, so support on one can differ from the other. This is a community preview. The local UE 5.9 checkout passed the rain and scripted combat checks from blocks 5667 and C654 with both DAT profiles. See the [offline test results and remaining gaps](Docs/DAT_COMPATIBILITY_REVIEW.md#december-16-client-parity-review) for the scope of these checks. Players upgrading from 0.11.0 should run the current installer once to switch the launcher to Thwargle’s update service. [Release notes](https://thwargle.com/downloads/ac2/v0.11.10/RELEASE-NOTES.txt)

- [Client behavior, renderer and controls](Unreal/README.md)
- [Server setup, gameplay coverage and hosting](AC2E/AC2E-README.md)
- [Network profiles, account setup and protocol versions](Network/README.md)
- [World and quest atlas](Docs/Atlas/README.md)
- [Development and verification notes](DEVELOPMENT-NOTES.md)

## Build from source

Install Git, Rust via rustup, Python 3, Visual Studio with the MSVC C++ toolchain and a Windows SDK. Building the client also requires Unreal Engine 5.9. Clone the pinned dependency along with the project.

~~~powershell
git clone --recurse-submodules https://github.com/Thwargle/ac2e.git
cd ac2e
.\Launch-AC2.ps1 -Mode Play -DatDirectory 'D:\Games\Asherons Call 2'
~~~

To build and run the server separately, supply the Legions DATs for its world data. Defaults are loopback game port 9000 and account port 19400. The startup script keeps accounts and character state on the host.

~~~powershell
.\AC2E\Build-AC2E.ps1 -Test
.\AC2E\Start-AC2E.ps1 -DatDirectory 'D:\Games\Asherons Call 2'
~~~

The client build can be exercised with `.\Launch-AC2.ps1 -Mode Test -DatDirectory 'D:\Games\Asherons Call 2'`. For the distributable build and update feed, see [Windows and Linux release packaging](Release/README.md).

## Credits and licenses

AC2E retains Pyrealium’s AGPL-3.0-only license and notices. The standalone network and audio programs use the pinned AC2_Rusted project. Component licenses and corresponding-source instructions are included with the download. Unreal Engine is distributed under Epic’s terms. Original game assets and trademarks belong to their respective owners. [AC2E notices](AC2E/LICENSING.md) · [Network bridge](Network/Bridge/NOTICE.md) · [Audio renderer](Audio/Bridge/NOTICE.md)

