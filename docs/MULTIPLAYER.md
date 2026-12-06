# Full-Game Co-Op Multiplayer

Status: shipped across the entire game (`Playing`, `BossFight`, `CityPlay`, `CasinoPlay`, `ClubPlay`, `LexieBattle`, `CraftPlay`), compiled to static WASM/WebGL2 on GitHub Pages with **zero self-hosted backend or relay server**.

## 1. Architecture Overview

Multiplayer is **enabled by default on boot** across the whole adventure (whenever Online is active — toggleable anytime via **Solo** or `?mp=off`): players connect into the same **5-player distributed WebRTC DataChannel mesh + P2P voice chat** shard (`MESH_MAX_REMOTES = 4`) from the Title Screen onward and stay in that same shard through Level 1, Mom's Fight, Cedar Rapids, Pub 217 / Tendy Palace Casino, Velvet Disco Club, Lexie's RPG Showdown, and Voxel Craft World.

1. **Zero-Server Bootstrap (`meshTransport` in [`rust/index.html`](../rust/index.html)):**
   - Connects to **3 public WebTorrent WebSocket trackers** (`wss://tracker.openwebtorrent.com`, `wss://tracker.webtorrent.dev`, `wss://tracker.files.fm:7073/announce` — dead trackers removed) **plus** a pure-JS **MQTT 3.1.1 over WSS fallback** (`wss://broker.emqx.io:8084/mqtt`, topic `tendy-quest/v1/<info_hash>`) using exact **20-byte** deterministic room shard hashes (`TQCR1-MAIN____-S0000`, `TQCR1-MAIN____-S0100`, ...) and public STUN servers (`stun:stun.l.google.com:19302`, `stun:stun.cloudflare.com:3478`, `stun:stun1.l.google.com:19302`). On Android/cellular links, signaling staggers down to at most **2 active WSS relays** (1 primary WebTorrent tracker + MQTT fallback) with standby tracker failover.
   - Serializes offer generation through a single-flight `prepareOfferPool` queue (waiting on ICE gathering), rotates offers across relays (`rot = idx % ready.length`), keeps advertising offers whenever `openConnCount() < MESH_MAX_REMOTES` so trackers can reach missing peers after partial joins, and hashes MQTT broadcast fan-out offer selection by `myPeerId` to avoid multi-way collisions.
   - **Android 5G / Cellular Radio Hardening:** Uses demand-driven WebRTC initiation (`0` idle `RTCPeerConnection` allocations while alone until a peer/swarm count > 1 is observed via lightweight presence announces), strictly sequential `1`-offer / `1`-STUN gathering with automatic STUN failover and `iceCandidatePoolSize: 0`, per-peer exponential retry backoff (`5s -> 60s` for symmetric-CGNAT/1-hop bridged peers), and `navigator.connection.type`-only network handoff handling (ignoring `effectiveType`/`downlink`/`rtt` 5G NR↔LTE jitter) guarded by exponential flap backoff and a `20 s` circuit breaker (`>= 4` flaps in `60 s`).
   - Resolves simultaneous SDP glare deterministically (`myPeerId < peer_id` remains the offerer), protects active in-flight WebRTC answers (`< 4.5 s` desktop, `< 9 s` mobile) from duplicate cross-tracker offers, prunes stalled half-open connections after `10 s` (`16 s` mobile) and unanswered offers after `45 s` (`90–120 s` mobile), and suppresses network sockets/WebRTC entirely when toggled to **Solo** (`#mp-panel` / Pause Menu / `?mp=off`).
   - Automatically overflows to the next shard (`Shard 1` -> `Shard 2` -> ... -> `Shard 16`) on receiving `T_FULL` or when `incomplete + complete > 5` with zero open peers after a `16 s` grace window from first relay readiness.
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

## 2. Constraints & Design Choices

| Constraint | Decision |
|---|---|
| Static GitHub Pages hosting; zero self-hosted server | Public WebTorrent WSS trackers + public MQTT-over-WSS (`wss://broker.emqx.io:8084/mqtt`) perform SDP matchmaking; gameplay & voice travel directly browser-to-browser via WebRTC, with 1-hop peer bridging for partial NATs. |
| Single-threaded WASM + frame-rate dependent physics | State replication (~15 Hz over unordered `st` channel + reliable `ev` channel for events/meta/sync chunks) owns local movement cleanly with 120 ms sender-clock interpolation and 250 ms bounded extrapolation in `net.rs`. |
| Sandbox safety & low overhead | Zero remote collision/physics, remote avatars reuse character rigs without story/cutscene markers (`TjAnkleCast`, `TjLegPivot`), and no free-form text chat exists (Craft World `[Y]` save sync uses strictly validated structured JSON + `TQCW1\|...` coordinates). |

## 3. Wire Protocol (`rust/index.html` <-> `rust/src/net.rs`)

Binary packets are little-endian, versioned, and max 64 bytes per message (plus reliable UTF-8 text chunks for `TQCS1` Craft World save syncing). Every binary message begins with a 12-byte header:

| Bytes | Field |
|---|---|
| `0` | Version: `1` (direct) or `129` (`1 \| 0x80`, 1-hop bridged, TTL = 1) |
| `1` | Type: `1 STATE`, `2 HELLO`, `3 BYE`, `4 EVENT`, `5 PING`, `6 PONG`, `7 META`, `8 FULL`, `9 MOM` |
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
- **Chunked Craft World Save Sync (`TQCS1|<fromId>|<seq>|<bridged>|<idx>|<total>|<b64chunk>`):** Sent over reliable channels (`window.tendyNet.sendCraftSync`) when pressing **`[Y]`** or triggering Derek Hyperfocus in Craft World; up to 16 UTF-8 Base64 chunks carrying a validated `TQCW1|...` save snapshot, deduplicated and 1-hop mesh-bridged via `maybeBridgeCraftChunk`.

`window.tendyNet.drain()` returns a `Float64Array` with `HEADER_W = 7` header floats (`[now_ms, peers, n, local_char, flags_mask, avg_rtt_ms, shard_idx]`, where `flags_mask` encodes `bit 0 = online`, `bit 1 = transport active`, `bit 2 = is_anchor`, `bit 3 = char_select_open`) followed by `n` records of width `REC_W = 20` (`[..., char_id]`). `T_STATE` packets are withheld until `charLocked == true`.

## 4. Safety & Privacy

- **Untrusted Input Hardening:** Non-`ArrayBuffer` binary payloads (other than strictly prefixed/validated `TQCS1|` chunk frames), unknown versions/lengths, NaNs, out-of-bounds coordinates (`|x|,|z| > 136`, `y` outside `-3..61`), invalid character/mode enums, and bursts above the per-sender token bucket (`35 msg/s`, burst `40`) are dropped before allocating slots. `net.rs` clamps again on decode.
- **Spoofing Prevention:** Direct WebRTC links bind `conn.boundId` on the first packet and reject mismatched `senderId`s; `VER_BRIDGED` packets are ignored if an open direct connection exists to that peer and cannot trigger re-forwarding.
- **No Free Text:** No typed usernames or text chat messages are transmitted; players appear solely as `STAN`, `NATE`, `GLENN`, `TJ`, or `DEREK` (plus `P6` overflow tint in local `?mp=tabs` tests).
- **IP Address Visibility:** Direct browser-to-browser WebRTC exposes peers' public/LAN IP addresses to squadmates in the same shard. Players who want single-player or strict privacy can switch to **Solo** in the Pause Menu, toggle via `#mp-pill`, or launch with `?mp=off`.

## 5. URL Parameters & Local Testing

| URL Query | Effect |
|---|---|
| *(default)* | Auto-joins `MAIN` Shard 1 via Distributed P2P (`mesh`), collapsed top-center badge. |
| `?free_roam=1&mp=off` | Starts Cedar Rapids Free Roam in Solo (`onlinePref = false`), zero network sockets. |
| `?free_roam=1&mp=tabs` | Opens `BroadcastChannel` room `MAIN` across tabs/windows of the same browser (crew claiming, rig swap, and `[Y]` Craft sync active!). |
| `&mp_room=XYZ` | Uses custom alphanumeric room name (`<= 12` chars) instead of `MAIN`. |
| `?free_roam=1&mp=rtc` | Opens manual copy/paste WebRTC invite panel. |
| `&mp_stun=stun:host:port` | Appends a custom STUN server URL. |
| `&mp_trackers=wss://...` | Overrides default public WebTorrent WebSocket tracker list (comma-separated). |
| `&mp_safe=1` / `&mp_safe=0` | Forces on (`1`) or bypasses (`0`) the Android 5G / cellular-safe WebRTC profile (auto-enabled on cellular or non-Wi-Fi Android). |

## 6. Files Touched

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
