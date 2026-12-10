# Full-Game Co-Op Multiplayer

Status: shipped across the entire game (`Playing`, `BossFight`, `CityPlay`, `CasinoPlay`, `ClubPlay`, `LexieBattle`, `CraftPlay`), compiled to static WASM/WebGL2 on GitHub Pages with **zero self-hosted backend or relay server**.

## 1. Architecture Overview

Multiplayer is **enabled by default on boot** across the whole adventure (whenever Online is active — toggleable anytime via **Solo** or `?mp=off`): players connect into the same **5-player distributed WebRTC DataChannel mesh + P2P voice chat** shard (`MESH_MAX_REMOTES = 4`) from the Title Screen onward and stay in that same shard through Level 1, Mom's Fight, Cedar Rapids, Pub 217 / Tendy Palace Casino, Velvet Disco Club, Lexie's RPG Showdown, and Voxel Craft World.

1. **Zero-Server Bootstrap (`meshTransport` in [`rust/index.html`](../rust/index.html)):**
   - Connects to **3 public WebTorrent WebSocket trackers** (`wss://tracker.openwebtorrent.com`, `wss://tracker.webtorrent.dev`, `wss://tracker.files.fm:7073/announce` — dead trackers removed) **plus** a pure-JS **MQTT 3.1.1 over WSS fallback** (`wss://broker.emqx.io:8084/mqtt`, topic `tendy-quest/v1/<info_hash>`) using exact **20-byte** deterministic room shard hashes (`TQCR1-MAIN____-S0000`, `TQCR1-MAIN____-S0100`, ...) and public STUN servers (`stun:stun.l.google.com:19302`, `stun:stun.cloudflare.com:3478`, `stun:stun1.l.google.com:19302`). On Android/cellular links, signaling staggers down to at most **2 active WSS relays** (1 primary WebTorrent tracker + MQTT fallback) with standby tracker failover.
   - Serializes offer generation through a single-flight `prepareOfferPool` queue (waiting on ICE gathering), rotates offers across relays (`rot = idx % ready.length`), keeps advertising offers whenever `openConnCount() < MESH_MAX_REMOTES` so trackers can reach missing peers after partial joins, and hashes MQTT broadcast fan-out offer selection by `myPeerId` to avoid multi-way collisions.
   - **Android 5G / Cellular Radio Hardening:** Uses demand-driven WebRTC initiation (`0` idle `RTCPeerConnection` allocations while alone until a peer/swarm count > 1 is observed via lightweight presence announces), strictly sequential `1`-offer / `1`-STUN gathering with automatic STUN failover and `iceCandidatePoolSize: 0`, per-peer exponential retry backoff (`5s -> 60s` for symmetric-CGNAT/1-hop bridged peers), and `navigator.connection.type`-only network handoff handling (ignoring `effectiveType`/`downlink`/`rtt` 5G NR↔LTE jitter) guarded by exponential flap backoff and a `20 s` circuit breaker (`>= 4` flaps in `60 s`).
   - Resolves simultaneous SDP glare deterministically (`myPeerId < peer_id` remains the offerer), protects active in-flight WebRTC answers (`< 4.5 s` desktop, `< 9 s` mobile) from duplicate cross-tracker offers, prunes stalled half-open connections after `10 s` (`16 s` mobile) and unanswered offers after `45 s` (`90–120 s` mobile), and suppresses network sockets/WebRTC entirely when toggled to **Solo** (`#mp-panel` / Pause Menu / `?mp=off`).
   - Automatically overflows to the next partially-occupied (or lowest open) shard (`Shard 1..16`) via `switchShard` on receiving `T_FULL`, sustained full-shard directory occupancy (`4 s`), or `incomplete + complete > 5` with zero open peers after `16 s`, and **consolidates fragmented shards (Issue #34)** whenever players join/leave at different times:
     - **Room-Wide Shard Directory (`tendy-quest/v1/dir/<ROOM>`):** Reuses the existing MQTT-over-WSS socket (zero extra WebSockets or idle `RTCPeerConnection`s) to exchange compact deduplicated `sdir` member-set heartbeats (`TTL 14 s`).
     - **Deterministic `<= 5`-Player Merging & Race-Free Packing:** Whenever `totalKnownPlayers <= 5` across `>= 2` shards, smaller shards automatically merge into the largest active squad (tie-broken by lowest shard index). Above `5` players, only the single smallest under-filled donor shard packs into the largest shard where `count + donor.count <= 5`, eliminating oscillation; empty higher-shard fallbacks also return to `Shard 1` after `18 s`.
     - **Coordinated Squad Migration (`T_SHARD_MOVE = 10`):** When a connected squad moves, its elected anchor broadcasts a reliable `T_SHARD_MOVE` packet so all squadmates migrate together cleanly (preserving character claims for `resolveCharClaims`), unsubscribe old MQTT shard topics, and send WebTorrent `event: "stopped"` before joining the target shard.
   - Exponential backoff (`4s -> 60s`) prevents unreachable relays from spamming retries.

2. **RTT Latency Probing, Anchor Election & 1-Hop NAT Bridging:**
   - Each direct WebRTC link exchanges `T_PING` / `T_PONG` every 2.5 s and maintains a rolling 5-sample median RTT (`rttMs`).
   - Peers gossip direct-connectivity maps via `T_META` and deterministically elect the lowest-latency mutual peer as room anchor (preferring full connectivity, lowest average RTT with a small mobile bias, then lowest `senderId`).
   - After a `2 s` link warmup, if two peers inside a shard fail direct NAT traversal while sharing connected mutual peers, `maybeBridgePacket` / `maybeBridgeCraftChunk` forwards one **1-hop bridged** copy (`VER_BRIDGED = 129` for binary packets, or `TQCS1|...|1|...` for Craft World save sync) from the lowest **25 ms bucketed** combined-RTT mutual peer (`Math.floor((rtt(self, src) + rtt(self, dst)) / 25)` with `midId < myId` tie-breaking). Bridged packets are accepted only when no direct open link exists and are never re-bridged.

3. **5-Hero Squad Roles (`STAN`, `NATE`, `GLENN`, `TJ`, `DEREK`), Scene Isolation & Voice Chat:**
   - Level 1 (`Playing`) and Mom's Fight (`BossFight`) lock every player to `0 = STAN` while tracking individual `12/12` tendy completion (`level1Ready`) and scaling Mom's integer HP (`200 + (players - 1) * 120`).
   - Upon entering Cedar Rapids (`CityPlay` after Mom's victory or Free Mode), each 5-player shard chooses from all **five** crew members: `0 = STAN` (Cyan `#2ef5ff`), `1 = NATE` (Blue `#4da6ff`), `2 = GLENN` (Red-Orange `#ff5c33`), `3 = TJ` (Green `#52eb63`), `4 = DEREK` (Gold `#ffd23f`).
   - **Character Select Modal (`#mp-char-select`):** Opens **CHOOSE YOUR CHARACTER** (`1–5` hotkeys or click/tap). Characters actively played by connected peers (`charLocked == true`) are marked **`IN USE`** and disabled in real time. While picking (`char_select_open`), gameplay inputs are gated, `T_STATE` packets are withheld, and keepalives broadcast `T_META` with `charLocked = false` so unchosen players never spawn ghost avatars.
   - **Scene Isolation & Relative Level Coordinates (`scene_id`):** `0` is reserved for menus/cutscenes/legacy cached builds, while `1 = Playing`, `2 = BossFight`, `3 = CityPlay`, `4 = CasinoPlay`, `5 = ClubPlay`, `6 = LexieBattle`, and `7 = CraftPlay`. Distant level stages (`CasinoPlay`, `ClubPlay`, `CraftPlay`) transmit origin-relative positions around `CASINO_LEVEL_ORIGIN`, `CLUB_LEVEL_ORIGIN`, and `CRAFT_LEVEL_ORIGIN` in `net.rs` so wire bounds stay compact across every level. `net.rs` hides any remote avatar whose `scene_id == 0` or `scene_id != local_scene_id`.
   - **Whole-Squad Prompts, Club Rescue & Native WebRTC Voice:** Pressing **`ORDER 10 BEERS`** in Pub 217 or launching the **Stargate Coaster** in the Casino supports squad warps (`EVENT_CASINO_WARP_ALL`, `EVENT_COASTER_WARP_ALL`); **Velvet Disco Club** coordinates multiplayer Narcan rescues; **MIC** (`#mp-mic-pill` / native `RTCPeerConnection` audio transceivers) streams optional P2P voice chat without signaling renegotiation.

4. **Online / Solo Toggle & Fallback Transports:**
   - **Pause Menu (`Esc` / `H` / `Start` / `HELP`):** `FREE ROAM: ONLINE (P2P)` / `FREE ROAM: SOLO` button toggles P2P connectivity immediately and restores Stan when returning to Solo.
   - **Collapsible Top-Center Badge (`#mp-pill`):** Shows live role (`PICKING` while choosing), squad count, and average RTT (`ONLINE: NATE (3/5 | 34ms)` or `SOLO (OFFLINE)`), plus `#mp-panel` with `PICKING` / `P<slot> PICKING` badges, **Change character**, transport switchers (`Distributed P2P`, `Browser tabs`, or `Invite code`), and the stamped **Build** SHA (`window.TQ_BUILD_ID`).

## 2. Verizon 5G / Android Cellular WebRTC Deep Dive (Issue #26)

### What We Discovered on Real Verizon 5G Hardware

Testing via USB ADB (`logcat -b radio`, `dumpsys connectivity`, `TelephonyDebugService`, and Chrome DevTools Protocol) on a **Pixel 11 Pro** running Android 17 on **Verizon (`311480`)** revealed how Verizon's cellular data stack interacts with aggressive browser WebRTC meshes:

1. **Verizon's Dual-Stack + Multi-PDN Architecture (`VZWINTERNET` + `IMS`):**
   - Verizon assigns the default internet bearer (`VZWINTERNET`, `wwan1`/`wwan3`, `QCI 8`, `MTU 1428`) **both** a Carrier-Grade NAT IPv4 `/32` (`100.64.0.0/10`) and a public IPv6 `/64` (`2600:1014:...`), while keeping a separate IPv6-only `IMS` bearer (`wwan2`, `2600:1000:101e:...`, `QCI 5`) active for VoLTE/VoNR signaling.
   - In 5G Non-Standalone (`NR_NSA` / `NR_ADVANCED` anchored on `EUTRAN` LTE), Chrome's ICE agent enumerates **every** local interface address — IPv4 CGNAT, `VZWINTERNET` IPv6, and `IMS` IPv6 — for both UDP and TCP candidates, and probes every configured STUN server across those interfaces.
2. **Why the Pre-Fix Build Caused Carrier-Initiated PDN Teardowns:**
   - Immediately on load (and on every tab foreground resume), the original code created **3 parallel `RTCPeerConnection`s**, each configured with **all 3 STUN servers** (`stun.l.google.com:19302`, `stun1.l.google.com:19302`, `stun.cloudflare.com:3478`), an audio transceiver, and 2 DataChannels — generating **27+ simultaneous UDP/TCP ICE candidates** and parallel dual-stack STUN bindings in ~250 ms — while opening **4 concurrent WSS relays** and immediately transmitting an **8,157-byte 3-SDP `announce`** payload (fragmented across Verizon's `1428`-byte MTU).
   - Within **~600–890 ms**, Verizon's network/modem tore down the entire `VZWINTERNET` PDN from the network side (`mInvokedDataDeactivation=false`):
     ```text
     RECV MSGID=420b [DATA_MD_DEACT_CALL_IND]
     [RmmDcUtility] ESM CAUSE: 0x140D24
     DataCallResponse: { cause=REGULAR_DEACTIVATION(0x24) ifname=wwan3 ... }
     DisconnectedState: Data network disconnected. mEverConnected=true
     ```
   - That 3GPP ESM Cause `#36` (`REGULAR_DEACTIVATION(0x24)`) dropped the phone's `5G` icon completely for ~3 seconds while Android executed a fresh `setupDataCall` (`VZWINTERNET`) and received a new CGNAT IP + IPv6 prefix on an alternating interface (`wwan3` ↔ `wwan1`).
3. **Why It Flapped Continuously (The Reconnect Death Spiral):**
   - Every PDN teardown — as well as routine 5G NSA radio shifts (`NR_ADVANCED` ↔ `LTE_CA`) that only change `effectiveType`/`downlink`/`rtt` — fired Chrome's `navigator.connection` `change` event.
   - The original listener responded after just **350 ms** by tearing down all sockets/PCs and immediately spawning **another** burst of 3 parallel PCs × 3 STUN servers + 8 KB announces, triggering another `REGULAR_DEACTIVATION(0x24)` ~10 seconds later in an endless loop.

### How We Fixed It (`rust/index.html`)

| Mitigation | What Changed | Why It Keeps Verizon 5G Stable |
|---|---|---|
| **Auto Cellular-Safe Profile** | `isAndroidCellularConstrained()` activates on any `cellular`/`saveData` link and defaults Android devices to safe mode unless `nc.type` is explicitly `"wifi"` or `"ethernet"` (`?mp_safe=1\|0` override). | Handles Android Chrome builds that report `nc.type === "unknown"` on 5G. |
| **Demand-Driven WebRTC (`0` Idle PCs)** | While alone in a shard (`offerPoolTarget() === 0`), **zero** `RTCPeerConnection`s are created and **zero** STUN packets are sent; relays carry only tiny presence announces (`numwant: 5`, no SDP offers) until another peer (or swarm count `> 1`) is detected. | Completely eliminates idle STUN/ICE/8 KB SDP traffic on boot and while exploring solo. |
| **Sequential 1-PC / 1-STUN Gathering** | When a peer is present, `activeGentleGather` enforces at most **1** in-flight ICE gather at a time using **1** STUN server (`stun:stun.l.google.com:19302`, with automatic round-robin failover to Cloudflare/Google backup if no `srflx` arrives), `iceCandidatePoolSize: 0`, `>= 500 ms` allocation spacing, and a cap of `4` PCs per `30 s`. Unused pending offer PCs close immediately on `ev.onopen`. | Replaces the 3×3 parallel STUN/ICE burst with a single, paced negotiation. |
| **2-Relay Cap** | Limits Android 5G signaling to **2** active WSS sockets (`openwebtorrent` + `emqx` MQTT with `45 s` keepalive), keeping extra trackers (`webtorrent.dev`, `files.fm:7073`) as standby failover only. | Cuts concurrent TLS/WSS churn in half during radio handoffs. |
| **`nc.type`-Only Handoff Filtering** | Ignores `effectiveType`, `downlink`, and `rtt` jitter on `navigator.connection` `change`; only resets signaling on true transport switches (`wifi` ↔ `cellular`) or `offline` → `online` transitions. | Prevents normal 5G NR ↔ LTE modulation shifts from resetting active sessions. |
| **Flap Backoff & 20 s Circuit Breaker** | Escalates reconnect delays (`1.2 s → 3 s → 7 s → 12 s`) and pauses WebRTC allocation for `20 s` if `>= 4` flaps occur within `60 s` (`"5G signal settling (cooling down WebRTC)..."`). | Breaks any carrier-flap feedback loop instead of amplifying it. |
| **Per-Peer Failure Backoff** | Backs off failed direct P2P attempts per peer (`5 s → 60 s`) so symmetric-CGNAT peers stop retrying dead direct paths and ride the existing 1-hop mesh bridge cleanly. | Prevents repeated STUN/ICE retries against unreachable carrier NATs. |

### Real-Device Verification (Pixel 11 Pro on Live Verizon 5G)

| Scenario (Same Verizon 5G Session) | Build | Result | `VZWINTERNET` Drops (`REGULAR_DEACTIVATION`) |
|---|---|---|---|
| Live P2P WebRTC (Pixel 5G ↔ Desktop Chrome, 30 s total, 18 s active DataChannel + voice) | Patched (`a537880` / `c63d719`) | Paired in 12 s, stayed connected cleanly (`netId=222`) | **0** |
| Production room `MAIN` idle/searching (15 s) | Patched (`a537880` / `c63d719`) | `trackersUp: 2`, `pcCreatedCount: 0`, `netId=222` | **0** |
| Live GitHub Pages load (12 s) | Pre-fix (`6c570b8`) | Flapped twice (`netId 222 → ? → 223 → ? → 224`) | **2** |

## 3. Constraints & Design Choices

| Constraint | Decision |
|---|---|
| Static GitHub Pages hosting; zero self-hosted server | Public WebTorrent WSS trackers + public MQTT-over-WSS (`wss://broker.emqx.io:8084/mqtt`) perform SDP matchmaking; gameplay & voice travel directly browser-to-browser via WebRTC, with 1-hop peer bridging for partial NATs. |
| Single-threaded WASM + frame-rate dependent physics | State replication (~15 Hz over unordered `st` channel + reliable `ev` channel for events/meta/sync chunks) owns local movement cleanly with 120 ms sender-clock interpolation and 250 ms bounded extrapolation in `net.rs`. |
| Sandbox safety & low overhead | Zero remote collision/physics, remote avatars reuse character rigs without story/cutscene markers (`TjAnkleCast`, `TjLegPivot`), and no free-form text chat exists (Craft World `[Y]` save sync uses strictly validated structured JSON + `TQCW1\|...` coordinates). |

## 4. Wire Protocol (`rust/index.html` <-> `rust/src/net.rs`)

Binary packets are little-endian, versioned, and max 64 bytes per message (plus reliable UTF-8 text chunks for `TQCS1` Craft World save syncing). Every binary message begins with a 12-byte header:

| Bytes | Field |
|---|---|
| `0` | Version: `1` (direct) or `129` (`1 \| 0x80`, 1-hop bridged, TTL = 1) |
| `1` | Type: `1 STATE`, `2 HELLO`, `3 BYE`, `4 EVENT`, `5 PING`, `6 PONG`, `7 META`, `8 FULL`, `9 MOM`, `10 SHARD_MOVE` |
| `2..3` | Sequence number (`u16`) |
| `4..7` | Sender ID (per-tab random non-zero `u32`) |
| `8..11` | Sender clock in ms (`performance.now() >>> 0`, `u32`) |

Fixed payload lengths by binary message type (anything mismatched is dropped unread):
- **`T_STATE` (44 B):** `f32 x,y,z` (origin-relative for `scene_id` 4, 5, 7) | `i16 qx,qy,qz,qw` (×32767) | `i16 vx,vy,vz` (cm/s) | `u16 scale` (×1000) | `u8 mode` (`0..=4`, packed with `sceneId << 4` in `drain()`) | `u8 flags` (`0..=255`) | `u8 action` (×255) | `u8 charId` (`0..=4`). *(Withheld while `charLocked == false` so picking players do not spawn ghost avatars.)*
- **`T_HELLO` / `T_BYE` / `T_FULL` (12 B):** header only.
- **`T_EVENT` (20 B):** `u8 code` (`1 = trick`, `2 = beer`, `3 = enter Mom boss`, `4 = Mom damage`, `5 = crew unlock`, `6 = casino warp all`, `7 = Lexie RPG battle`, `8 = Lexie RPG move`, `9 = coaster warp all`, `10 = Lexie battle commit`, `11 = Club overdose`, `12 = Club Narcan pickup`, `13 = Club overdose revive`, `14 = Club overdose death`, `15 = Mom action`, `16 = Lead bomb spawn`, `17 = Lead bomb defused`, `18 = Pub Code Brown`, `19 = Car PvP hit`, `20 = Grenade blast`, `21 = Craft voxel edit`), 3 padding bytes, `u32 value`.
- **`T_PING` / `T_PONG` (16 B):** `u32 txMs`.
- **`T_META` (36 B):** `u8 charId` (`0..=4`), `u8 metaFlags` (`bit 0 = touch`, `bit 1 = veteran`, `bit 2 = roomFull`, `bit 3 = charLocked`, `bits 4..6 = sceneId (0..=7)`, `bit 7 = level1Ready`), `u16 avgRttMs`, `u8 directCount`, `u8 claimAgeSec` (seconds since character lock, `0..=255`, `0` while unlocked), `3 × (u32 peerId + u16 peerRttMs)`.
- **`T_MOM`:** Authoritative Mom boss fight HP/action/state snapshot synchronized across Level 1 -> `BossFight` squads.
- **`T_SHARD_MOVE` (16 B):** `u8 targetShard` (`0..=15`, 3 padding bytes) — broadcast reliably by the elected shard anchor to migrate its squadmates together cleanly into another shard during Issue #34 consolidation.
- **Chunked Craft World Save Sync (`TQCS1|<fromId>|<seq>|<bridged>|<idx>|<total>|<b64chunk>`):** Sent over reliable channels (`window.tendyNet.sendCraftSync`) when pressing **`[Y]`** or triggering Derek Hyperfocus in Craft World; up to 16 UTF-8 Base64 chunks carrying a validated `TQCW1|...` save snapshot, deduplicated and 1-hop mesh-bridged via `maybeBridgeCraftChunk`.

`window.tendyNet.drain()` returns a `Float64Array` with `HEADER_W = 7` header floats (`[now_ms, peers, n, local_char, flags_mask, avg_rtt_ms, shard_idx]`, where `flags_mask` encodes `bit 0 = online`, `bit 1 = transport active`, `bit 2 = is_anchor`, `bit 3 = char_select_open`) followed by `n` records of width `REC_W = 20` (`[..., char_id]`). `T_STATE` packets are withheld until `charLocked == true`.

## 5. Safety & Privacy

- **Untrusted Input Hardening:** Non-`ArrayBuffer` binary payloads (other than strictly prefixed/validated `TQCS1|` chunk frames), unknown versions/lengths, NaNs, out-of-bounds coordinates (`|x|,|z| > 136`, `y` outside `-3..61`), invalid character/mode enums, and bursts above the per-sender token bucket (`35 msg/s`, burst `40`) are dropped before allocating slots. `net.rs` clamps again on decode.
- **Spoofing Prevention:** Direct WebRTC links bind `conn.boundId` on the first packet and reject mismatched `senderId`s; `VER_BRIDGED` packets are ignored if an open direct connection exists to that peer and cannot trigger re-forwarding.
- **No Free Text:** No typed usernames or text chat messages are transmitted; players appear solely as `STAN`, `NATE`, `GLENN`, `TJ`, or `DEREK` (plus `P6` overflow tint in local `?mp=tabs` tests).
- **IP Address Visibility:** Direct browser-to-browser WebRTC exposes peers' public/LAN IP addresses to squadmates in the same shard. Players who want single-player or strict privacy can switch to **Solo** in the Pause Menu, toggle via `#mp-pill`, or launch with `?mp=off`.

## 6. URL Parameters & Local Testing

| URL Query | Effect |
|---|---|
| *(default)* | Auto-joins `MAIN` Shard 1 via Distributed P2P (`mesh`), collapsed top-center badge. |
| `?free_roam=1&mp=off` | Starts Cedar Rapids Free Roam in Solo (`onlinePref = false`), zero network sockets. |
| `?free_roam=1&mp=tabs` | Opens `BroadcastChannel` room `MAIN` across tabs/windows of the same browser (crew claiming, rig swap, and `[Y]` Craft sync active!). |
| `&mp_room=XYZ` | Uses custom alphanumeric room name (`<= 12` chars) instead of `MAIN`. |
| `&mp_shard=N` | Starts in zero-based shard index `N` (`0..15`, i.e., `0 = Shard 1`, `1 = Shard 2`) for shard-consolidation testing. |
| `?free_roam=1&mp=rtc` | Opens manual copy/paste WebRTC invite panel. |
| `&mp_stun=stun:host:port` | Appends a custom STUN server URL. |
| `&mp_trackers=wss://...` | Overrides default public WebTorrent WebSocket tracker list (comma-separated). |
| `&mp_safe=1` / `&mp_safe=0` | Forces on (`1`) or bypasses (`0`) the Android 5G / cellular-safe WebRTC profile (auto-enabled on cellular or non-Wi-Fi Android). |

## 7. Files Touched

- `rust/index.html`: `<head>` build-ID updater (`./version.json`, Service Worker / `CacheStorage` wipe, `window.tqClearCacheAndReload`, Start-Menu-safe `isActiveFreeRoamScene` guard), `window.tendyNet` multi-tracker + MQTT WSS mesh transport, native P2P voice chat, `TQCS1` Craft World save-sync chunking, single-flight offer pool & rotation, glare/duplicate-offer/shard-overflow guards, RTT probing/anchor/bridging, `#mp-char-select`, and collapsible `#mp-panel`.
- `rust/src/audio.rs`: `net_*` and `craft_sync` WASM/native bridge functions.
- `rust/src/net.rs`: `NetPlugin`, dynamic `scene_id` isolation (`1..=7`), origin-relative sync (`CasinoPlay`, `ClubPlay`, `CraftPlay`), `EVENT_CRAFT_VOXEL = 21`, `char_select_open` syncing & avatar suppression, 5-hero avatar spawning/tiebreak hot-swap, Mom boss sync, and procedural stride animation.
- `rust/src/state.rs`: `char_select_open` and multiplayer state flags on `PlayerStats`.
- `rust/src/controls.rs`: `ONLINE (P2P)` / `SOLO` toggle and `CLEAR CACHE (KEEPS SAVE)` in the Pause Menu, plus pause/modal gating during Character Select and Craft Sync.
- `rust/src/craft.rs`, `rust/src/club.rs`, `rust/src/fentanyl.rs`, `rust/src/lexie_battle.rs`, `rust/src/weapons.rs`, `rust/src/city_events.rs`, `rust/src/casino.rs`: squad warps, Lexie RPG turn sync, Club Narcan rescue events, grenade blasts, Lead Bomb / Code Brown events, and Craft World `[Y]` save sync / live voxel replication.
- `rust/src/player.rs`, `rust/src/city.rs`, `rust/src/scooter.rs`, `rust/src/pub_portal.rs`: gameplay movement, pause, vehicle/scooter, and Pub 217 interaction gating during `char_select_open` / modals.
- `rust/src/ui.rs`: `hydrate_beaten_free_roam_stats` keeping beaten-save progress/credits/license intact across Free Roam and `?free_roam=1` reloads.
- `rust/src/nate.rs`, `rust/src/glenn.rs`, `rust/src/tj.rs`, `rust/src/derek.rs`: reusable crew rigs without cutscene markers, `CrewStrideLeg`/`CrewStrideArm` pivots, and pub-greeting guards when hidden.
- `.github/workflows/deploy-pages.yml`: deploys `dist/web/` on pushes to any branch (`branches: ["**"]`) and stamps each deploy's short commit SHA into `dist/web/version.json` and `dist/web/index.html`.
- `rust/src/main.rs`, `README.md`, `docs/MULTIPLAYER.md`: plugin comments and spoiler-free documentation.
