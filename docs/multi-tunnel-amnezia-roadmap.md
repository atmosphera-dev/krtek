# Multi-tunnel, AmneziaWG, and Little Snitch roadmap

> High-level architectural overview, completed tracks, and next-step discussion items.
> For detailed code-level contracts and audit findings, see:
> - [amneziawg-transport-audit.md](amneziawg-transport-audit.md) — line-by-line audit of `krtek-awg-transport`.
> - [multi-tunnel-implementation-spec.md](multi-tunnel-implementation-spec.md) — crate/file/line integration spec for the multi-tunnel packet plane, 5-tuple `FlowContext`, Multi-Mullvad, and Android per-app / Little Snitch layers.

## 1. Vision and execution tracks (`A → B → (talk) → C`)

Krtek started with **one Mullvad tunnel + one private WireGuard ("Home") tunnel** alongside Local network rules and Split DNS.

The target direction expands Krtek into a **multi-tunnel Android router and outbound firewall** over Android's single `VpnService` TUN interface:

- **Track A (DONE — branch `krtek-awg-hardening`):** Audit & harden the AmneziaWG transport already merged to `main`:
  - Non-destructive packet-kind classification (`inspect_fixed` + `mac1`/`consume_cookie` verification before mutating buffer, falling through cleanly to `unwrap_data`).
  - Zeroization of ChaCha20 keystream/state and `Cookie.value`; cleared `last_sent` on cookie consumption so replayed cookies cannot extend lifetime.
  - Unbiased uniform random sampling for `<rc>`/`<rd>` CPS tags, strict CPS tag arity/syntax validation, `checked_sub` in `verify_mac1`, and shared `AmneziaConfig::transport_overhead()`.
- **Track B (DONE — branch `krtek-multi-tunnel`):** Multi-tunnel packet plane, 5-tuple `FlowContext` + conntrack seam, and N-tunnel routing/policy/worker core:
  - Raised `MAX_TARGETS` (`2 → 9`: Mullvad + up to 8 concurrent custom tunnels), removed `HOME`/`MULLVAD` special cases, generalized carrier-in-carrier nesting (`MAX_NESTING_DEPTH = 3`, cycle prevention, cascading retirement), per-target outbound byte caps, and `DeliveryBuffers` `_capture` expanded `2 → 3 MiB` within the existing 64 MiB root.
  - Added reactor-local 5-tuple `FlowContext` + 4096-slot intrusive-LRU `FlowTable` + fragment correlation cache + `FlowClassifier` trait (with future `uid` and `domain_id` hooks).
  - Lifted `home_tunnels.len() > 1` → `MAX_HOME_TUNNELS = 8`, allowed selectable `/0` default-route ownership (`0.0.0.0/0`, `::/0`) with cross-tunnel exact-prefix collision checks, longest-prefix match across all custom tunnels, fail-closed behavior for enabled/down default tunnels vs. clean Mullvad fallback when disabled, Partial capture default-route projection, multi-tunnel credential custody (`save_home_tunnel_for`, `delete_home_tunnel_by_id`), and N independent `HomeCarrier` worker tasks with stable `RelayTargetId` slots.
  - Kept deliberately orthogonal to sibling worktrees implementing AWG import / Vault v2 / `vpn://` links / Android AWG UI (`krtek-awg-import`, `krtek-awg-links`, `krtek-awg-screens`, `krtek-awg-detect`).
- **Track C (NEXT — talk first before coding):** Multi-Mullvad + advanced routing rules + Little Snitch:
  1. **Multi-Mullvad (`Mullvad/US + Mullvad/JP` alongside `AmneziaWG + Custom WireGuard`):** Spawn additional Mullvad-backed carriers onto `RelayTargetId(3..=9)` reusing Mullvad device keys, relay list, PQ/DAITA, and obfuscation (with same-relay exclusion and lightweight liveness checks), without duplicating upstream `TunnelStateMachine`.
  2. **Destination IP ranges + GeoIP geography range helper:** Let routing rules target either explicit CIDRs or country/region groups (for example: `Mullvad/JP` for Japanese IP ranges, `Amnezia` for European IP ranges, fallback to `Mullvad/US`) backed by a compact bundled/updatable country-to-CIDR prefix table compiled into an LPM trie.
  3. **Source / assigned IP routing ("source routing"):** Match on flow source IP (`FlowKey.source`, already captured in Track B's 5-tuple `FlowContext`!) in addition to destination, enabling policies keyed by assigned tunnel/local source address.
  4. **App split-tunneling / per-app routing:** Build on Krtek's existing app-exclusion list and Android 10+ `ConnectivityManager.getConnectionOwnerUid` (via a dedicated non-reactor JNI thread) to steer specific apps to specific tunnels (`Mullvad/US`, `Mullvad/JP`, `AmneziaWG`, `Custom WireGuard`, or `Direct/Local`) rather than only binary VPN-vs-excluded.
  5. **Domain routing + Little Snitch outbound firewall & live monitor:** DNS-attributed domain matching (`IpToDomainCache` or synthetic fake-IP pool), allow/block/route rules per `(App, Domain/GeoIP/CIDR, Source IP, Port/Proto)`, live connection monitor, and interactive alert notifications.

## 2. Unified architecture

```text
Android VpnService TUN (single fixed identity: 172.27.1.1/32, fdf0:ce4a:801d::172:27:1:1/128)
   │
   ▼
Capture Frontend + Bounded 5-Tuple Flow Table (Conntrack)   [Track B: DONE]
   │  Metadata: 5-tuple (src IP/port, dst IP/port, proto) + (Track C) App UID, GeoIP, domain_id
   ▼
Unified Policy / Rule Engine                                [Track B: LPM + /0; Track C: GeoIP, SrcIP, App, Little Snitch]
   │  Matches:  (App UID, Source IP, Destination CIDR / GeoIP / Domain, Port/Proto, Wi-Fi conditions)
   │  Actions:  Route(TargetId) | Local | Block(Drop / TCP RST) | [Hold / Prompt]
   ▼
Multi-Target AttachmentBroker (9 symmetric slots + generic carrier nesting)  [Track B: DONE]
   ├── Target 1: Mullvad / US      (gotatun + optional PQ / LWO / QUIC / Shadowsocks)
   ├── Target 2: AmneziaWG         (gotatun + AmneziaUdpTransportFactory)
   ├── Target 3: Custom WireGuard  (gotatun)
   ├── Target 4: Mullvad / JP      (Track C: Multi-Mullvad carrier)
   └── Targets 5..9: Additional custom or Mullvad carriers
```

## 3. Discussion points before starting Track C

1. **GeoIP range database source & update policy:** Bundle an offline CC0/permissive country-CIDR dataset (e.g., DB-IP Lite or RIR delegation tables compiled into a compact binary LPM blob, ~200–400 KiB) shipped with the app, or also support periodic background updates?
2. **Rule evaluation precedence:** Proposed priority order when multiple rules match a flow:
   `Reserved Mullvad gateway` → `Explicit Block (Little Snitch)` → `Per-App rule` → `Source-IP rule` → `Specific Destination CIDR / Domain (LPM)` → `GeoIP Country/Region rule` → `Local bypass` → `Selected /0 Default Exit (Custom or Mullvad fallback)`.
   Confirm whether per-app rules should override GeoIP/destination rules or be ordered explicitly by user priority!
3. **Domain routing strategy:** DNS-learned IP pinning (`IpToDomainCache`, zero NAT overhead, slight ambiguity on shared CDNs) vs. synthetic fake-IP pool (cleanly separates shared CDN domains across `Mullvad/US` and `Mullvad/JP`, extra NAT state).
4. **First slice of Track C:** Which piece to build first after merging Track A/B + sibling AWG UI branches — (a) GeoIP + Source-IP + Destination CIDR routing engine, (b) Multi-Mullvad (`Mullvad/US + Mullvad/JP`), (c) Per-app routing, or (d) Little Snitch monitor/firewall?
