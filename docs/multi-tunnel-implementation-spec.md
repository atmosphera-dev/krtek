# Multi-tunnel, AmneziaWG, and Little Snitch — Code-Level Implementation Spec

> Companion to [multi-tunnel-amnezia-roadmap.md](multi-tunnel-amnezia-roadmap.md) and [amneziawg-transport-audit.md](amneziawg-transport-audit.md).
> Captures exact file/line touchpoints, binary formats, memory budgets, and Android/JNI contracts verified against `main` (`df696f2fad`), `krtek-core-tests` (`1b01037e34`), and `krtek-awg-transport`.

---

## 0. Alignment with active worktrees

Before starting Phase 1 implementation, reconcile two sibling branches already in this repository:

1. **`krtek-core-tests` (`1b01037e34`):**
   - Already extracts `pub(crate) trait HomeCarrier` in `mullvad-daemon/src/local_network/home.rs:35-56` (`configure`, `spawn`, `revoke`, `stop`, `state`, `pin_dns`), adds `RoamingRuntime` (`home/roaming.rs`), adds 1,138 lines of deterministic Linux lifecycle tests (`home/tests.rs` with `FakeCarrier`), and adds `mullvad-daemon/src/local_delivery/decision_tests.rs`.
   - **Action:** Rebase/branch Phase 1 directly on top of `krtek-core-tests` so all N-tunnel lifecycle, condition-pause, and routing-precedence tests run fast on Linux via `FakeCarrier`.
   - **Minimal trait evolution:** Require `type Runtime: Clone + Send + Sync + 'static` (or `Arc<C::Runtime>`) so N per-tunnel worker tasks share one `RoamingRuntime`, and pass `target: RelayTargetId` into `HomeCarrier::spawn` (or `configure`).
2. **`krtek-awg-transport` (`/home/user/Projects/krtek.awg`):**
   - Already implements `talpid_types::net::amnezia::AmneziaConfig` + `HeaderProtectionKey`, `tunnel-obfuscation/src/amnezia/{framing,codec}.rs` (including ChaCha20 header protection, random trailers, `I1`–`I5` CPS, and `mac1` + `mac2` cookie interception), and `AmneziaUdpTransportFactory<F>`.
   - **Action:** Apply the audit fixes in [amneziawg-transport-audit.md](amneziawg-transport-audit.md) (especially Findings #1–#6) before merging `krtek-awg-transport` into Phase 2.

---

## 1. Phase 1 — Multi-Target Packet Plane & 5-Tuple `FlowContext` Seam

### 1.1. `talpid-types/src/relay_flow.rs`
- Raise `pub const MAX_TARGETS: usize = 2;` (`:217`) -> `pub const MAX_TARGETS: usize = 9;` (`1` primary Mullvad slot + up to `8` auxiliary carriers: `RelayTargetId(2)..=RelayTargetId(9)`).
- Derive `Hash, Ord, PartialOrd` on `RelayTargetId` (`:214`). Keep `RelayTargetId::MULLVAD = Self(1)` and `RelayTargetId::HOME = Self(2)` (slot 0), adding `pub fn auxiliary_slot(index: usize) -> Option<Self>` for `0..8 -> Self(2 + index as u64)`.
- Add `TargetOptions { pub pmtu_feedback: bool, pub blocking_backpressure: bool }` on `Attempt` (`:615-623`), exposing `RelayAttempt::pmtu_feedback(&self) -> bool` (defaulting `pmtu_feedback = (target != RelayTargetId::MULLVAD)`).
- Expose `RelaySocketContext::target(&self) -> RelayTargetId`, `mtu(&self) -> u16`, and `sources(&self) -> RelaySources` (`:857-882`) so `pinned_ingress` and `ManagedUdpSocket` never hardcode `RelayTargetId::MULLVAD`.

### 1.2. Removing hardcoded `MULLVAD` / `HOME` assumptions

| File & Lines | Change |
|---|---|
| `talpid-netstack/src/address_translation/pmtu.rs:10-18` | Replace `attempt.target() != RelayTargetId::HOME` with `!attempt.pmtu_feedback()`. Any auxiliary/nested/AWG target with `mtu < sink.mtu` gets ICMPv4 Frag Needed / ICMPv6 PTB feedback. |
| `talpid-tunnel/src/packet_attachment.rs:157, 297, 427-437, 1095-1140` | Generalize `home_epoch` / `HomeCaptureAdmission` -> `independent_epoch` / `CaptureAdmission` (re-export `HomeCaptureAdmission` alias). Add `target_ready(&self, target: RelayTargetId) -> bool` and `acquire_independent(&self, admission, target, sources, mtu, options)` (`home_ready`/`acquire_home` delegate to `RelayTargetId::HOME`). |
| `talpid-tunnel/src/packet_attachment.rs:175-202, 2136-2169` | Replace `self.target == RelayTargetId::HOME` in `PendingIngress` with `pmtu_feedback` and `blocking_backpressure` flags. Gate synthetic ICMP on `pmtu_feedback && !matches!(packet, OutboundPacket::Pinned(_))`. Only primary Mullvad blocks the TUN reader; auxiliary targets drop-on-full. |
| `talpid-tunnel/src/packet_attachment.rs:1462-1468, 1586-1591` | In `cancel_configuration()` and `begin_handover()`, iterate all `0..MAX_TARGETS` slots rather than checking only `MULLVAD` or `HOME`. |
| `talpid-tunnel/src/packet_attachment.rs:1728-1736, 1773, 1833-1848` | Pass `target: RelayTargetId` to `ingress_original()`, pass `context.target()` (not `MULLVAD`) in `pinned_ingress()`, and apply IPv4/IPv6 family checks (`:1833`) to all attached targets. |
| `talpid-tunnel/src/android_frontend/mod.rs:508, 513, 537` | In Partial mode, drop `Tunnel(RelayTargetId::MULLVAD)` while admitting any attached auxiliary target whose routes are in `PartialConfig`; check `packet.blocks_reader()` instead of `target == RelayTargetId::MULLVAD`. |

### 1.3. Generic carrier-in-carrier nesting (`mullvad_carrier.rs` + `managed_udp.rs`)
- Generalize `MullvadCarrierCandidate` / `MullvadConnected` / `MullvadCarrierAdmission` (`mullvad_carrier.rs`) into `CarrierCandidate` / `CarrierConnected` / `CarrierAdmission` (keep `MullvadCarrier*` type aliases for TSM).
- Replace `Inner::mullvad_changes` (`packet_attachment.rs:400`) with `carrier_changes: Mutex<HashMap<RelayTargetId, watch::Sender<Option<CarrierAdmission>>>>` and `pub fn carrier_changes(&self, target: RelayTargetId)`.
- Replace `CarrierUses::home: Option<Weak<Attempt>>` (`mullvad_carrier.rs:99`) with `children: Vec<Weak<Attempt>>` + `bind_child(&self, child: &AttemptControl) -> Result<(), AttachmentError>`:
  - Enforce acyclic nesting under `inner.state.lock()` (lock order `state -> uses`): reject self-loops, ancestor cycles, and depth `> MAX_NESTING_DEPTH` (`3`).
  - `CarrierAdmission::retire()` synchronously revokes all scopes and calls `child.retire()` on every live child, cascading cleanly through at most 3 hops.
- In `managed_udp.rs`:
  - Replace `self.control.attempt.target != RelayTargetId::MULLVAD` (`:212`) with an `AtomicUsize` `managed_udp_count` on `Attempt` (`load(Acquire) == 0` fast-path skip).
  - Key `Replies::tuples` by `(attempt_id: u64, Tuple)` and filter fragment-host matching (`:137`) by `attempt_id` to prevent cross-carrier fragment corruption when multiple carriers share `ROUTER_IPV4`/`ROUTER_IPV6`.
  - Look up parent carrier via `context.target()` everywhere (`:290, 348, 385, 431`).
- Generalize stacked MTU math (`talpid-wireguard/src/gotatun/home_tunnel/roaming/nested.rs:13-21`):
  ```rust
  let wg_ip_udp = if endpoint_is_ipv6 { 80 } else { 60 };
  let budget = parent_mtu.saturating_sub(wg_ip_udp).saturating_sub(extra_overhead); // extra_overhead = AWG S4 or LWO
  ```

### 1.4. `DeliveryBuffers` (64 MiB) memory accounting — critical OOM & starvation fixes
Current `DeliveryBuffers::new()` (`mullvad-daemon/src/local_delivery.rs:43-59`): `root = 64 MiB` (`local = 30 MiB`, `_application = 22 MiB`, `_control = 8 MiB`, `_capture = 2 MiB`, `_metadata = 512 B`, leaving **2 MiB − 512 B unallocated slack**).

1. **`_capture`: `2 MiB → 3 MiB`** (from root slack):
   - Each `Bridge` reserves `CHANNEL_STORAGE = 139,264 B` (`packet_attachment.rs:30`). With `MAX_TARGETS = 9` + roaming overlap (worst case ~18 concurrent bridges = `2.39 MiB`), the existing `2 MiB` region would OOM with `AttachmentError::Full`. Expanding `_capture` to `3 MiB` gives clean headroom.
2. **New `conntrack` region: `1 MiB`** (from remaining root slack; trim `local` by 4 KiB to preserve exact 64 MiB root fit):
   - Prepaid once at frontend start for `MAX_CONNTRACK_FLOWS = 4096` slab entries (`~776 KiB`).
3. **`_application` (`22 MiB`) starvation guard:**
   - Track `queued_bytes: AtomicUsize` per `Bridge` with soft caps (`4 MiB` primary `MULLVAD`, `2 MiB` per auxiliary target). Worst case across 9 saturated targets leaves headroom for `ManagedUdpSocket`s, translation copies, and DNS exchanges so one stalled tunnel cannot starve others.
4. **`_control` (`8 MiB`) multi-carrier discipline:**
   - Share `HomeUdpPorts` (`303 KiB`) and `HomeTcpPorts` (`422 KiB`) across custom tunnels (keying `Namespace` by `(RelayTargetId, assigned, resolver)`).
   - For Phase 3 secondary Mullvad carriers, do **not** allocate `4 MiB` `ManagedControl` each—use a lightweight `secondary_ping_network` (`~55–256 KiB` from `_control`, allowing 7 secondary Mullvad carriers with `> 1.4 MiB` free).

### 1.5. 5-Tuple `FlowContext` & reactor-local slab-LRU conntrack seam
- In `talpid-tunnel/src/android_frontend/config.rs` + new `flow.rs`:
  - Add zero-allocation `extract_flow_context(bytes, src, dst) -> FlowContext` walking IPv4 IHL/fragment flags or IPv6 extension headers (`0 | 43 | 44 | 60`) without rejecting ICMP/ESP/GRE/fragments or recomputing checksums.
  - `FlowKey { source, destination, protocol, source_port, destination_port }`, `FlowContext { key, tcp_flags, is_non_initial_fragment, fragment_id, uid: Option<u32>, domain_id: Option<u64> }`.
  - Replace `CaptureClassifier = Arc<dyn Fn(IpAddr, IpAddr) -> CaptureDisposition + Send + Sync>` with `trait FlowClassifier: Send + Sync { fn policy_revision(&self) -> u64; fn classify(&self, flow: &FlowContext) -> CaptureDisposition; }` + `impl<F: Fn(IpAddr, IpAddr) -> CaptureDisposition + Send + Sync> FlowClassifier for F` for backwards-compatible tests.
- Own a fixed-slab intrusive-LRU `FlowTable` (`4096` slots + `64`-entry fragment cache) inside `DriveBuffers` (`android_frontend/mod.rs:262-267`):
  - Single-threaded reactor ownership = **zero lock acquisitions on flow hits**.
  - TTLs: TCP established `300s`, TCP `FIN`/`RST` `5s`, UDP `60s`, ICMP/other `15s`.
  - `DeliveryAuthority` maintains `policy_revision: AtomicU64`, bumped on policy/observation/target-readiness changes; hits compare `entry.policy_revision == rev` with a single `Acquire` load.

---

## 2. Phase 2 — Wiring AmneziaWG, Vault v2, `vpn://` Import & N Custom Tunnels

### 2.1. Vault v2 binary layout (backwards-compatible with v1 65-byte `Credentials`)
Current v1 (`mullvad-daemon/src/settings/home_tunnel.rs:15-42`): 65 bytes (`[psk_present, priv[32], psk[32]]`).

Add **v2 (98 bytes)** for profiles carrying a 32-byte `HeaderProtectionKey`:
- `[0] = 0x02` (version byte; unambiguous vs. v1 `len == 65, byte[0] ∈ {0, 1}`)
- `[1] = flags` (`0x01 = HAS_PSK`, `0x02 = HAS_HEADER_KEY`, `(flags & !0x03) == 0`)
- `[2..34] = private_key` (32 B)
- `[34..66] = preshared_key` (32 B; all-zero when `HAS_PSK == 0`)
- `[66..98] = header_protection_key` (32 B; all-zero when `HAS_HEADER_KEY == 0`, constant-time non-zero when `1`)

Emit v1 (65 B) when `header_key.is_none()` and v2 (98 B) when `header_key.is_some()`. Keep `Credentials` backed by `Zeroizing<[u8; 98]>` + `len: usize`.

**CRITICAL lockstep fixes required in JNI & Kotlin (currently hardcoded to 65 bytes!):**
1. `mullvad-jni/src/home_vault.rs:55, 72`: Replace `&[0; 65]` zeroization with dynamic length (`vec![0i8; len]` / `[0i8; 98]` sliced to `..len`) so 98-byte v2 payloads don't leave unzeroized heap tail or throw `ArrayIndexOutOfBoundsException`.
2. `android/lib/talpid/src/main/kotlin/net/mullvad/talpid/HomeTunnelVault.kt:53-58, 120-147`: Replace fixed `CREDENTIAL_SIZE = 65` / `SEALED_SIZE = 93` with bounded allowed sizes (`MIN = 65`, `MAX = 16 * 1024`, or exact `setOf(65, 98)` -> sealed `setOf(93, 126)`). Keep `KEY_ALIAS = "krtek-home-tunnel-v1"`, directory `home-tunnel-v1`, filename `${profile}-${secret}.sealed`, and AAD `"krtek/home-tunnel/v1/$reference"` unchanged (zero key migration; N profiles already supported!).

### 2.2. `HomeTunnel` settings, validation & default-route ownership
- In `mullvad-types/src/settings/local_network_access/home_tunnel.rs`:
  - `pub const MAX_HOME_TUNNELS: usize = 8;`, `pub const MAX_TUNNEL_NAME_CHARS: usize = 64;`
  - Add additive serde fields to `HomeTunnel`:
    - `#[serde(default)] pub name: String`
    - `#[serde(default, skip_serializing_if = "Option::is_none")] pub amnezia: Option<AmneziaConfig>`
    - `#[serde(default, skip_serializing_if = "std::ops::Not::not")] pub has_header_protection_key: bool`
  - Lift `tunnels.len() > 1` -> `tunnels.len() > MAX_HOME_TUNNELS`; enforce unique `id` and `secret_ref`, name length, and `amnezia.validate(has_header_protection_key)`.
  - **Default-route (`0.0.0.0/0`, `::/0`) support:**
    - Allow canonical `prefix() == 0` in `routed_prefixes`.
    - Enforce cross-tunnel exact-prefix uniqueness (`TunnelRouteCollision`), automatically guaranteeing at most one tunnel claims `0.0.0.0/0` and at most one claims `::/0`.
    - **Critical `reserved` fix (`mullvad-daemon/src/local_network.rs:534`):** Split `selected_home_specific_routes()` (`prefix() > 0`) from default-route ownership so `0.0.0.0/0` NEVER enters `ManagedHome.reserved` (which would otherwise block all Local bypass grants!).
    - In `local_network.rs:419-447` (`partial()`): when Mullvad is disconnected and an enabled custom tunnel owns `/0`, include `0.0.0.0/0` / `::/0` in `PartialConfig.routes` so Android captures default internet traffic for that tunnel.
    - In `local_delivery.rs` (`capture_destination`): use longest-prefix match across `home_tunnels`. For a `/0` match, check `selects_local(dst)` first; if the `/0` tunnel is enabled & ready, route to its `RelayTargetId`; if enabled & unready, fail closed (`Drop(NoTarget)`); if disabled, fall through to `RelayTargetId::MULLVAD`.

### 2.3. AWG `.conf` & `vpn://` parsing (`mullvad-daemon/src/settings/home_import.rs`)
- Add `flate2 = "1"` to `mullvad-daemon/Cargo.toml` (already in `Cargo.lock`).
- Extend `Section::Interface` with `Jc`, `Jmin`, `Jmax`, `S1`–`S4`, `H1`–`H4` (single `u32` or `min-max`), `I1`–`I5` (`SignaturePacket::parse`), `HeaderProtectionKey` (Base64 32 B -> Vault v2), `RandomTrailers`, `RekeyAfterTime`, `RekeyTimeout`, `KeepaliveTimeout`, `RejectAfterTime`, `MaxHandshakeAttempts`.
- Auto-detect `vpn://` in `home_import::text()` (and add explicit `HomeImportVpnUri` proto source):
  1. Bound raw input to `MAX_INPUT_BYTES` (64 KiB), strip `vpn://`, Base64URL-decode (unpadded tolerant) into `Zeroizing<Vec<u8>>`.
  2. Read 4-byte BE uncompressed length (`qCompress`); reject `0` or `> MAX_INPUT_BYTES` **before** allocation (zip-bomb guard).
  3. Inflate via `flate2::read::ZlibDecoder::new(...).take(declared_len + 1)` into `Zeroizing<Vec<u8>>` and verify exact length match.
  4. Parse JSON (never echoing `serde_json::Error` text), locate default/first `amnezia-awg` or `amnezia-wireguard` container (returning `ImportError::UnsupportedProtocol` if only Xray/OpenVPN/Cloak exist), extract `last_config["config"]` (falling back to structured fields if absent), and validate via `home_import::text()`.
- Extend `Imports::confirm` and `save_home_tunnel` with `name: Option<String>` and `replace_id: Option<Uuid>` (`None` = append up to 8; `Some(id)` = rotate keys/config preserving `id` and Split DNS bindings).
- Update `delete_home_tunnel(vault, profile_id, expected)` to target a single `profile_id` and refine the Split DNS guard to only block deletion when Split DNS references *that* `profile_id` (existing 16-byte `home-tunnel-retirement` journal stays compatible).
- Update `HomePolicyOwner<C>` (`mullvad-daemon/src/local_network/home.rs`) to manage a `BTreeMap<Uuid, TunnelIntent<C>>` with dedicated per-tunnel worker tasks, free `RelayTargetId(2..=9)` slot pool, independent condition evaluation, and per-profile status in `HomeTunnelStatus`.

### 2.4. Wiring `AmneziaUdpTransportFactory` into `talpid-wireguard`
- Add `AmneziaTransportConfig { config: AmneziaConfig, header_key: Option<HeaderProtectionKey> }` to `HomeRoamingConfig` and `HomeDeviceConfig`.
- Wrap `PreparedUdp` (`talpid-wireguard/src/gotatun/home_tunnel/roaming/udp.rs`) in a monomorphic `enum HomeUdpFactory { Plain(PreparedUdp), Amnezia(AmneziaUdpTransportFactory<PreparedUdp>) }` so both Direct and Nested paths inherit revocation safety (`attempt.with_live` / `attempt.cancelled`) on every prelude/junk datagram.
- Apply `amnezia_timer_params(&awg.config.timers)` via `peer.dangerously_with_timer_params(...)` in `HomeDevice::start_inner` (`home_tunnel.rs:244-246`).
- Subtract `s4 = awg.config.transport_overhead()` from MTU in both `Worker::build` (direct: `min(1500 - ip_udp_wg - s4)`) and `Worker::build_nested` (`effective_carrier_mtu`), and apply `nested_assigned_sources` in both paths so IPv6 is disabled cleanly whenever effective MTU drops `< 1280`.

### 2.5. Protobuf & Android changes for Phase 1 + Phase 2
- `management_interface.proto`:
  - `HomeTunnel`: add `name = 15`, `AmneziaConfig amnezia = 16`, `bool has_header_protection_key = 17` (all user/AWG fields `[ (redacted) = true ]` + `skip_debug` + `redacted_debug!`).
  - `HomeImportRequest`: add `HomeImportVpnUri vpn_uri = 3 [ (redacted) = true ]`; `HomeImportConfirm`: add `optional string name = 4`, `optional string replace_profile_id = 5`; `HomeImportPreview`: add `AmneziaConfig amnezia = 12`, `bool has_header_protection_key = 13`, `optional string suggested_name = 14`.
  - `DeleteHomeTunnelRequest`: add `string profile_id = 2`.
  - `HomeTunnelStatus`: add `repeated HomeTunnelEntryStatus tunnels = 9` (keyed by `profile_id`).
- `mullvad-management-interface/src/types/conversions/local_network_access.rs`: lift `home_tunnels.len() > 1` -> `> MAX_HOME_TUNNELS`; keep lossless CAS round-trip for `AmneziaConfig`.
- Android UI & QR (`android/lib/feature/lansharing/`):
  - `HomeScanInput.kt:121`: set CameraX `ResolutionSelector` to `1280×720`+ so dense `vpn://` QR codes (Version 15–30) scan reliably; add `TRY_HARDER` + inverted fallback in `HomeQrDecoder.kt`.
  - Replace all `homeTunnels.singleOrNull()` assumptions (`HomeTunnelSection.kt:62`, `HomeTunnelSettings.kt:107, 128, 237, 239`, `HomeConditions.kt:49-54`, `SplitDnsDraft.kt:54, 115, 252`, `ConnectUiState.kt:60`) with `profileId: UUID`-keyed multi-tunnel cards, a Default Internet Exit selector, AWG protocol badge/summary, collapsible AWG manual fields, and per-tunnel Split DNS selector.

---

## 3. Phase 3 — Multi-Mullvad (`Mullvad/US` + `Mullvad/JP`)

Attach secondary Mullvad profiles as independent carriers on `RelayTargetId(3..=9)` without cloning upstream's singleton `TunnelStateMachine`:

- **Shared device identity:** Read `PrivateAccountAndDevice` (`wg_data.private_key` + `addresses`) from `AccountManagerHandle::data()` and subscribe to `PrivateDeviceEvent` (revoke all secondary carriers on `Logout`/`Revoked`, rebuild on `RotatedKey`). Each carrier translates `ROUTER_IPV4`/`ROUTER_IPV6` <-> assigned Mullvad IP inside its own `TargetPacketPath`, so sharing the same assigned `10.64.x.y` causes zero IP conflict.
- **Stateless relay selection & same-relay exclusion:**
  - `RelaySelector::get_relay_by_query(&self, query: RelayQuery)` (`mullvad-daemon-relay-selector`) is already stateless over `Arc<RwLock<AnnotatedRelayList>>`.
  - **CRITICAL:** Maintain an `ActiveRelayRegistry` (`Mutex<HashMap<RelayTargetId, Vec<String>>>`) tracking hostnames in use by primary TSM + all secondary Mullvad carriers and filter them out in `RelayQuery` so two simultaneous tunnels using the same device public key never collide on the same relay and evict each other's WireGuard/PQ ephemeral peer.
- **Reusing obfuscation & PQ/DAITA:**
  - Implement `HomeNetworkSocketBypass` (`impl talpid_net::bypass::SocketBypass`) calling `platform.prepare_home_socket(fd, network.token())` under `network.with_current(...)`. This reuses `obfuscation::create_obfuscation` (LWO v1/v2, QUIC, Shadowsocks, Udp2Tcp, Multiplexer), `gotatun::obfuscation::transport_factory`, and `ephemeral::negotiate_ephemeral_peers_cancellable` **unchanged** for Direct mode (and `PreparedUdp::inside_carrier` + LWO for Nested mode).
  - Refactor `create_devices` (`talpid-wireguard/src/gotatun/mod.rs:877-960`) to be generic over `(IpSend, IpRecv)` and `UdpTransportFactory` so secondary Mullvad carriers support singlehop, multihop, DAITA, and LWO v2 timers with zero duplication.
  - Use a lightweight `secondary_ping_network` (~55–256 KiB from `_control`) + `connectivity::Monitor` for health checks, and publish `CarrierAdmission` on connect so other tunnels can nest inside or query DNS through any Mullvad profile.

---

## 4. Phase 4 — Per-App Routing & Little Snitch Layer

### 4.1. Non-blocking Android 10+ `getConnectionOwnerUid` JNI bridge
Never call `ConnectivityManager.getConnectionOwnerUid` synchronously inside `drive_epoch` (`android_frontend/mod.rs:277-382`) and **never acquire `TalpidVpnService`'s `synchronized(this)` monitor** (used by TUN handover).

- **3-layer pipeline:**
  1. **Rust 5-tuple `FlowTable`** (Phase 1): hot-path hits resolve `(uid, packages, disposition)` in ~50 ns with zero JNI.
  2. **Dedicated OS JNI worker pool (2–4 threads):** attaches to JVM once as daemon, caches `JMethodID`, receives `UidLookupRequest` on miss, posts `UidLookupResult` back to `drive_epoch`'s `tokio::select!`. When per-app routing/blocking/alerting is active, park up to 4 packets/flow (max 128 pending flows, 500 ms expiry) in a bounded `PendingOwnerQueue`; in monitor-only mode, dispatch immediately and backfill telemetry asynchronously.
  3. **Kotlin `ConnectionOwnerResolver` + `PackageUidBridge`:**
     - Exact JNI signature on `TalpidVpnService` (unlocked): `fun resolveConnectionOwnerUid(protocol: Int, srcIp: ByteArray, srcPort: Int, dstIp: ByteArray, dstPort: Int): Int` (`"(I[BI[BI)I"`). Passing raw 4/16-byte `ByteArray` avoids `InetSocketAddress` JNI churn and guarantees zero DNS lookup.
     - Return codes: `>= 0` UID; `-1` (`INVALID_UID`); `-2` (API < 29 -> optional throttled `/proc/net/{tcp,udp}*` fallback on API 28, else degrade to `OsBypassOnly`); `-3` (`SecurityException` during transient VPN handover -> do not poison negative cache).
     - Proactive `uid ↔ Vec<String>` snapshot pushed to Rust on `TalpidVpnService.onCreate()` and updated via `ACTION_PACKAGE_{ADDED,REMOVED,REPLACED,FULLY_REMOVED}` (re-querying `getPackagesForUid(uid)` so shared-UID removals never wipe co-resident packages).
- **Special UIDs:**
  - `uid ∈ {0, 1000, 1051 (AID_DNS), 1073 (AID_NETWORK_STACK)}` on port 53/853 -> `PacketOwner::SystemDns` (exempt from generic app blocks).
  - Attribute per-app domains by cross-referencing the app's TCP/UDP flow UID with a daemon-side `IpToDomainCache` (populated from intercepted DNS responses with TTL) and/or passive TLS `ClientHello` SNI / HTTP Host sniffing.

### 4.2. Rule model, precedence & UI/gRPC contracts
- Keep `SplitTunnelSettings` (`addDisallowedApplication`) as **OS Bypass** and add `TrafficControlPolicy` for **In-TUN Managed** routing/blocking/alerting, surfacing the distinction clearly in the UI (and disabling OS Bypass with an explanation when Android VPN Lockdown is active).
- **Deterministic precedence:** (1) OS Bypass -> (2) Temporary Alert rules -> (3) App + Destination (exact domain/IP > suffix/CIDR > port) -> (4) Global Destination (Local LAN, Custom Tunnel CIDRs, Domain rules) -> (5) Per-App Default Action -> (6) Global Default Exit -> (7) Firewall unmatched fallback (`MonitorOnly` / `AlertNew` / `StrictDeny`).
- **gRPC streams:**
  - Add on-demand `rpc WatchTrafficEvents(TrafficWatchRequest) returns (stream TrafficEventBatch)` (initial ~500-flow ring-buffer snapshot + 150–250 ms coalesced batches, opened with `SharingStarted.WhileSubscribed(5_000)` — **never** spam `EventsListen()`).
  - Deliver low-volume interactive prompts via `FirewallPromptEvent` + `rpc ResolveFirewallPrompt(FirewallPromptDecision)`, surfaced as an in-app banner (foreground) or `FIREWALL_ALERTS` notification with direct `Allow Once` / `Allow Forever` / `Block` actions (background), auto-expiring to `alertTimeoutAction` so parked flows never leak memory.
- **UI evolution:** Evolve `android/lib/feature/splittunneling/impl/` into a 4-tab **Traffic Control** workspace (`Apps`, `Rules`, `Live Monitor`, `Alerts`) showing shared-UID badges, rule-match traces, and 1-tap quick rules from live monitor rows.
