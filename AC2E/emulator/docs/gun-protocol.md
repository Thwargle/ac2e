# GUN networking and capture replay

## Compatibility status

Retail GUN uses a separate DirectPlay 8 session. AC2E currently supports
offline decoding of that transport. The Friends panel reports that the service
is unavailable. Existing `gun-users.json` files stay on disk for future use.

The world listener and client have retired the AC2E-only friend selectors
`0x7EAC2001` and `0x7EAC2002`. Both legacy adapter bind flags accept `off`.
Specifying an address produces a startup error. The original application
messages include `GetFriendsList`, `FriendAdd`, `FriendDelete`, `Flags`,
`FStart` and `FriendStat`. The offline decoder lives in `Network/GunFriends`.

## Retail evidence reviewed (2026-10-31)

The local Legions 7160 and admin 7148 decompiles show `TurbineGun::Init` loading
`GunDll.dll`, `TurbineGunUtils::GunCreateInstance` resolving `DllGetClassObject`,
and `TurbineGun::RequestConnect` calling its connection interface. The Legions
addresses are 0x005C6DA0, 0x005C8620 and 0x005C69A0 respectively. These are client
wrappers, **not the DLL implementation**. No GunDll binary/decompile was found in
the available checkout, extracted references or Downloads. The archived 2017
client contains `chatclient.dll`, which is not evidence of GunDll compatibility.

The archived 2005 `.elog` PCAPs independently establish the actual network:

- `launcher/launcher.login.until.char.overview.elog`, SHA-256
  `1ffabcf6401a70b0ee86086aca8f7b3e91a586be6cd29d2c4e473b6613ea372b`:
  UDP port 2310, connection packets beginning `88 01` / `88 02` / `80 02`, system
  32-bit core message types 0x000000C1/0x000000C2/0x000000C3, then the 16-bit
  GUN XML opcode 0xC350. XML negotiation
  proceeds through Connect, ConnectRes (RSAKey), ConInfo (CdKey/Random),
  ConInfoRes, PresentTicketCmd (Ticket), PresentTicketRes. Heartbeats/ACKs and
  sequencing continue around the messages. TCP length framing is absent.
- `adding.to.friendslist.elog`, SHA-256
  `498b2c038ac52800c105ed26c8ee8a97133fce8ad9dcbd92cd4ac02c630d2fd8`:
  native requests use `Cx` and `User`, results use `Cx` and `HR`; the list result
  has `Cnt` and `FriendStatus` children with `User`, `Mode`, and `Location`.
- `friend.add.elog`, SHA-256
  `71a571cd0e1923d364b7dfca12cb6056560484e86cf06d3ce1ff427fefd18887`:
  the same UDP/schema behavior, including packets requesting acknowledgements.
- Across the 501 unique captures in the recovered `Packets` directory, the native
  Rust replay decodes 5,169 of 5,171 UDP datagrams and recovers 303 XML messages.
  Eight messages required fragment reassembly; 89 duplicate frames are suppressed.
  These are offline observations, not a successful native client login.

Pyreal R&D's `Network/GUN/GunSever.cs`, `Packets/Header.cs`, `Packets/Packet.cs`,
`Packets/GunPacketLib/Client.cs`, and `Message/Messages/ConnectRes.cs` corroborate
UDP framing and RSAKey negotiation. That code has hardcoded handshake values and
an explicitly incomplete fragment implementation; it is reference material, not
a complete reliable transport to copy. Pyreal's newer `Network/GunBase` TCP
proxy/account service is a different layer and must not be confused with the
native DLL's network protocol.

The actual transport is DirectPlay 8. Its published
[data frame layout](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-dpl8r/97f93510-ca87-4df6-9af1-af5d930e42fa),
[CONNECT layout](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-dpl8r/b3c67ec1-f73c-4c47-bd06-95cd4a3b4219),
[CONNECTED layout](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-dpl8r/2377d224-85b7-4c1a-8677-bd18a08dc5da),
and [SACK layout](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-dpl8r/9ca3f71c-1040-40b0-9866-2e2e40cf65b0)
resolve several misleading names in Pyreal:

- The two bytes called `Magic` are separate `bSeq` and `bNRcv` sequence/ACK values.
  Data frames have separate command and control bytes, not a single 16-bit flag.
- `80 06` is a selective ACK, not an Alive message. ACKs do not consume sequence
  numbers. Actual keepalive data frames carry the session identifier on version
  1.5 and later connections; captures contain version 1.5 and 1.6 negotiation.
- Core session message types are 32-bit. The `06 00 01 00` and `05 00 01 00` in
  connection frames are protocol versions, not GUN application opcodes.

Pyreal R&D's `MsgMgr.cs` unconditionally accepts ConInfo and PresentTicketCmd,
while `Utility/Crypto/RSA.cs` explicitly describes itself as unused test code.
Its hardcoded key/challenge and unconditional success do not establish working
RSA authentication and have not been copied into a live service.

## Implemented native codec and capture replay

`src/gun/native/` now provides bounded unsigned connection/data/ACK decoders,
connection and ACK encoders, message fragmentation, and a receive window for
reliable sequential messages. The receive window handles out-of-order delivery,
8-bit sequence rollover, retries, message boundaries, session-checked keepalives,
and the end-stream flag. Coalesced payload decoding honors header and payload
alignment. Optional ACK/send masks are decoded but their sender-side semantics
are not yet implemented. Unordered/unreliable delivery is explicitly unsupported.
The 4 KiB datagram, 64 KiB message and 64-frame receive limits are local bounds.

GUN XML is NUL-terminated after its 0xC350 opcode. Forty-five decoded messages
have eight extra bytes after that terminator. Reading those bytes as XML made
valid ConnectRes, FStart and other responses appear malformed in the earlier
single-datagram audit. The new codec retains the eight-byte trailer separately;
its purpose and any validation requirements remain unresolved. Unknown trailer
lengths are rejected. The recovered XML retains `Cx`, `HR`, `User`, `Cnt`,
`FriendStatus`, `Word` and child `Val` fields without adapter field translation.

The full replay reports 2,465 ACK frames, 2,640 data frames, 14 CONNECT frames,
50 CONNECTED frames, 77 keepalive frames and 303 complete XML messages, including
339 FriendStatus entries. The replay checks friendship requests, result codes,
rosters, presence and state flags using the same typed decoder as the server
and bridge. It does not export entry values. Two four-byte
end-stream frames in `logout.completely.elog` remain unresolved: their keepalive/
correlate bit needs the negotiated version, which that capture does not include.
They are reported as truncated under the replay's explicit default version 1.6;
the decoder does not silently reinterpret them as a legacy connection.

Build and run against local captures (nothing is sent over the network):

```powershell
cargo build --manifest-path AC2E/emulator/Cargo.toml --target-dir AC2E/target/game --example gun_replay
python AC2E/emulator/tools/replay_gun_captures.py PATH_TO_PACKETS_DIRECTORY --decoder AC2E/target/game/debug/examples/gun_replay.exe --output Saved/gun-native-replay.json
```

The Python reader passes packets through stdin to the Rust codec; no raw capture
fixtures, tickets or identities are written to the repository. Reports contain
only hashes, counts, allowlisted schema names and static error categories. Each
capture and direction has separate receive state. Missing fragments and conflicting
retries cannot be combined into an apparently complete message.

The earlier lightweight Python audit remains available for individual datagrams;
it omits fragments and does not handle the newly identified XML trailer:

```powershell
python AC2E/emulator/tools/audit_gun_captures.py PATH_TO_CAPTURE.elog --output Saved/gun-audit.json
```

## Work required for a retail connection

Wire the codec into a UDP session lifecycle with sender ACK processing, selective
retransmission, timers, cancellation masks, negotiated versions, and complete
disconnect handling. Implement the DirectPlay core session/name table exchange.
Then reproduce the Connect/ConInfo RSA challenge exchange and validate native
tickets without treating them as our web account tokens. Native XML serialization
must preserve `Cx`/`HR`, `User`, `Cnt`, `FriendStatus`, `Word` (Flags request), and
child `Val` fields. Finally wire the client callbacks and test a real DLL login,
friends/ignore changes, presence, tells, packet loss, reconnect and shutdown.
The captures support this work, but do not by themselves establish the full
crypto, COM ABI, or reliable-session implementation. The native frame decoder
is used by the offline replay. Signed DirectPlay connections and native ticket authentication remain
unimplemented.

## Historical AC2E adapter

The former TCP adapter used length-prefixed messages and an AC2E account ticket.
Its roster and test fixtures document earlier emulator behavior. Production
builds expose only the native capture decoder. Existing roster files can be
preserved when upgrading.
