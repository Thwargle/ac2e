AC2:Unreal for Linux x86_64

Extract the .tar.gz into a folder you own. Open a terminal in the extracted
AC2-Unreal-Linux-x86_64-<version> directory and run:

  ./Play-AC2 --dat-dir "/path/to/Asheron's Call 2"

Use the folder containing portal.dat, cell_1.dat and local_English.dat. Keep
the original filenames and all DATs together. They are supplied by the player.
For later launches, run ./Play-AC2. Choose a server and sign in to select or create a character.
The launcher saves your DAT path. Enter your server password at sign-in.

For the optional VR preview, start your OpenXR runtime, connect your headset
and controllers and run ./Play-AC2 --vr. See the controls and setup guide at
https://github.com/Thwargle/ac2e/blob/main/Unreal/VR.md

This is a native x86_64 Vulkan client. Use a current Vulkan-capable graphics
driver, Python 3, system CA certificates and the ALSA runtime (libasound.so.2).
The launcher defaults to Vulkan SM5. To try SM6 on a compatible GPU, run
./Play-AC2 -sm6.
The network and audio helpers require glibc 2.34 or newer. For music that uses a
General MIDI instrument bank, set AC2_GM_DLS to your own local gm.dls file.

To enable automatic updates, run ./Play-AC2 --auto-update on. Use
./Play-AC2 --update to check and install once, or --auto-update off to disable
checks before play. Updates come from thwargle.com and are verified against
the download size and SHA-256 before installation. You can still launch your
installed version when the update service is unavailable. Keep using the same
Play-AC2 command after an update.

Launcher preferences are stored in ~/.config/ac2-unreal. Updated game versions
are installed under ~/.local/share/ac2-unreal/versions. The launcher respects
XDG_CONFIG_HOME and XDG_DATA_HOME. Game saves are stored in the Unreal user
directory. Updating preserves your settings and game data.

Project and source: https://github.com/Thwargle/ac2e
