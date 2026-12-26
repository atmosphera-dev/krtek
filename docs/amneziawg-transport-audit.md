# AmneziaWG Transport Audit (`krtek-awg-transport`)

> Read-only engineering & security audit of the uncommitted worktree `/home/user/Projects/krtek.awg` (branch `krtek-awg-transport`), covering `talpid-types/src/net/amnezia.rs`, `tunnel-obfuscation/src/wireguard.rs`, `tunnel-obfuscation/src/amnezia/*`, and `tunnel-obfuscation/src/gotatun_transport/amnezia.rs`.
>
> All 5 vectors in `tunnel-obfuscation/src/amnezia/reference-vectors.txt` (Initiation, Response, Cookie, Data, Initiation-with-MAC2) were independently verified end-to-end with Python (ChaCha20 counter=0 header protection, BLAKE2s `mac1`/`mac2`, XChaCha20-Poly1305 cookie decryption with `mac1` AAD).

## Confirmed strengths

- **Byte-exact wire framing & crypto against `amneziawg-go` v3.1:**
  - `HeaderProtectionKey` ChaCha20 uses the first 12 bytes of prefix padding as the 96-bit nonce, initial block counter `0`, and protects `148` / `92` / `64` / `16` bytes for Initiation / Response / Cookie / Data (`framing.rs:81-83, 134-136, 153-176`).
  - `mac1` (`BLAKE2s256("mac1----" || pubkey)`), `cookie_key` (`BLAKE2s256("cookie--" || pubkey)`), `mac2`, and XChaCha20-Poly1305 cookie decryption (nonce `8..32`, ciphertext `32..48`, tag `48..64`, AAD = wire `mac1`) match the WireGuard + AmneziaWG spec (`wireguard.rs:100-165`).
  - **Solves `mac2` without patching `gotatun`:** Consuming `CookieReply` inside `Codec` (`codec.rs:78-89, 111-117`) and writing `mac2` on the next outbound handshake gives full under-load cookie support with stock `gotatun`.
  - Zero-copy receive path via `BytesMut::advance(padding)` and `truncate` (`framing.rs:159-162`).
  - Prelude order (`I1`–`I5` before `Jc` junk), exclusive `min..max` junk length (`min` when `min == max`), `<t>` big-endian wrapping Unix timestamp, and `TRAILER_WINDOW = 500` match `amneziawg-go` v3.1 (`framing.rs:140-148, 193-241`; `codec.rs:163-173`).
- **Redaction & lint hygiene:**
  - `redacted_debug!` (`talpid-types/src/net/amnezia.rs:99-120`) prints only type names for all 8 config/key types; `ConfigError`/`SignatureError` emit only static field names.
  - `HeaderProtectionKey` omits `Serialize`/`Deserialize`/`Display`/`PartialEq`, checks all-zero in constant time (`subtle::ConstantTimeEq`), and wraps `[u8; 32]` in `Zeroizing`.
  - No `unsafe`, no `unused_async`, and clean adherence to workspace lints.

---

## Findings (ranked by severity)

### High

#### 1. `AmneziaRecv::enable_udp_gro` forwards GRO without `recv_many_from` — corrupts coalesced bursts on GRO-capable sockets
- **Location:** `tunnel-obfuscation/src/gotatun_transport/amnezia.rs:50-65` (compare `lwo.rs:136-172` and `transport.rs:53-65`).
- **Problem:** `AmneziaRecv` sets `type RecvManyBuf = ()` and leaves `recv_many_from` at the default (single-packet `recv_from`), yet forwards `enable_udp_gro()` to `self.inner`. On any GRO-capable socket (e.g. GotaTun's Linux `UdpSocket` / `BypassedUdpRecv`), `UDP_GRO` coalesces multiple datagrams into one read with `gso_size` in ancillary `cmsg`. Calling `inner.recv_from` ignores `cmsg` and hands concatenated datagrams to `Codec::decode`, which strips only the first `S4` prefix and leaves trailing coalesced datagrams appended to the Data payload—failing Poly1305 AEAD and dropping the entire burst. *(Masked today only because Krtek's current `CarrierRecv` leaves `enable_udp_gro` unimplemented, but `AmneziaUdpTransportFactory<F>` is generic.)*
- **Throughput note:** Not delegating `send_many_to` / `recv_many_from` also forfeits `sendmmsg`/`recvmmsg`/GRO batching compared to `LwoSend`/`LwoRecv`.
- **Fix:**
  - **Preferred:** Mirror `lwo.rs`: set `type RecvManyBuf = R::RecvManyBuf`, implement `recv_many_from` with `start = packets.len()` + `retain_mut` decoding only newly received entries; set `type SendManyBuf = S::SendManyBuf`, forward `max_number_of_packets_to_send`, and implement `send_many_to` (encoding data packets in place and flushing prelude datagrams on Initiation, dropping `None`).
  - **Minimal stopgap:** Remove the `enable_udp_gro` override so it returns `Err(Unsupported)` like `ObfuscatingRecv`.

#### 2. Destructive first-match-wins classification drops valid `Data` / `Response` packets when `S1..S4` differ and `H1..H3` are wide ranges
- **Location:** `tunnel-obfuscation/src/amnezia/framing.rs:37-38, 64-70, 152-190`; `tunnel-obfuscation/src/amnezia/codec.rs:97-123`.
- **Problem:** `Framing::detect` tests `Kind::IN_RECEIVE_ORDER = [Initiation, Response, Cookie, Data]` and commits destructively (`advance` + `truncate`) on the first `Kind` matching length and 4-byte masked header at offset `S_k`.
  - With `random_trailers = true` and unequal `S1..S4` (which `AmneziaConfig::validate` permits and `tests.rs:17-29` exercises), `accepts_len` accepts any `Data` packet `>= S1+148` / `S2+92` / `S3+64`. Checking `packet[S1..S1+4] ^ mask` inspects random `S4` prefix bytes or misaligned ciphertext. With typical AWG 2.0/3.x wide `H1..H3` ranges, **up to ~55% of valid Data packets** are misclassified as Initiation/Response/Cookie, truncated, fail `verify_mac1`/`consume_cookie`, and silently dropped before `Kind::Data` is ever tried.
  - Even with `random_trailers = false`, the same drop happens whenever a Data packet's length equals `S1+148`, `S2+92`, or `S3+64`, or when `S1+148 == S2+92`.
- **Fix:** Evaluate candidate `Kind`s non-destructively in `Codec::decode_at` before mutating `packet`:
  - For fixed-size `Initiation` (148 B) and `Response` (92 B), decrypt into a stack buffer and commit only if `verify_mac1` succeeds.
  - For `Cookie` (64 B), decrypt into a stack buffer and consume/drop only if `index` matches `last_sent` and `decrypt_cookie` authenticates.
  - If authentication fails, continue testing remaining `Kind`s so `Kind::Data` is still reached.

---

### Medium

#### 3. `AmneziaConfig::timers` is unwired to `gotatun::noise::TimerParams` and lacks value/ordering validation
- **Location:** `talpid-types/src/net/amnezia.rs:59-66, 207-222`; `tunnel-obfuscation/src/gotatun_transport/amnezia.rs`.
- **Problem:**
  1. `AmneziaConfig::timers` is never read anywhere at runtime.
  2. `gotatun 0.9.0`'s `TimerParams` supports 4 `RangeInclusive<Duration>` fields (`keepalive_timeout`, `new_handshake_timeout`, `rekey_timeout`, `rekey_after_time`) and has **no** fields for `reject_after` (`RejectAfterTime`) or `handshake_attempts` (`MaxHandshakeAttempts`).
  3. `Timers::validate` only checks `is_empty()`, accepting `0..=0` for nonzero timers and `rekey_after >= reject_after`.
- **Fix:**
  - Add `pub fn amnezia_timer_params(timers: &Timers) -> Option<TimerParams>` in `gotatun_transport::amnezia` (deriving `new_handshake_timeout = (keepalive.start + rekey_timeout.start)..=(keepalive.end + rekey_timeout.end)` when either is overridden), and log a one-time warning or explicitly document/reject `reject_after` and `handshake_attempts` until `gotatun` exposes them.
  - In `Timers::validate`, reject `0` for nonzero timers and enforce `rekey_after.end() < reject_after.start()` when both are present.

#### 4. Missing `S4` transport MTU overhead method & nested-tunnel MTU interaction
- **Location:** `talpid-types/src/net/amnezia.rs:9-12, 189-205`.
- **Problem:** `S4` (`padding.transport`, mandatory `>= 12` with `HeaderProtectionKey`, up to `844`) adds `S4` bytes to every transport packet, yet `AmneziaConfig` exposes no `transport_overhead(&self) -> u16`. Without subtracting `S4` in `HomeRoaming` (both direct and nested via `effective_nested_mtu`), outer packets exceed carrier MTU (e.g. `1320 + 60 + 12 = 1392 > 1380`).
  *(Note: GotaTun's 4096 B `PacketBufPool` easily accommodates `S4 <= 844 + 32 + 1500 = 2376 <= 4096`.)*
- **Fix:** Add `pub fn transport_overhead(&self) -> u16` on `AmneziaConfig` and wire it into direct and nested MTU budgets in `talpid-wireguard`.

#### 5. `ChaCha20` state and `Cookie.value` are not zeroized
- **Location:** `tunnel-obfuscation/Cargo.toml:25`, `framing.rs:134, 153, 172-176`, `codec.rs:131-134`.
- **Problem:** `chacha20 = "0.9.1"` is enabled without `features = ["zeroize"]`, so every `wrap()`/`unwrap()` copies `HeaderProtectionKey` into an unzeroized stack `ChaCha20` struct. `Cookie.value: [u8; 16]` is also not wrapped in `Zeroizing`.
- **Fix:** Enable `chacha20 = { version = "0.9.1", features = ["zeroize"] }` in `tunnel-obfuscation/Cargo.toml` and wrap `Cookie.value` in `Zeroizing<[u8; MAC_LEN]>`.

#### 6. `HandshakeState::last_sent` is not cleared after consuming a `CookieReply`
- **Location:** `tunnel-obfuscation/src/amnezia/codec.rs:150-160`.
- **Problem:** Leaving `self.last_sent` intact after `consume_cookie` succeeds lets an on-path attacker replay the same `CookieReply` to repeatedly reset `received_at: now`, extending a stale cookie past its 120-second lifetime after peer cookie-secret rotation.
- **Fix:** Clear `self.last_sent = None;` inside `consume_cookie` once decryption succeeds (and optionally on matching `Kind::Response`).

---

### Low / edge cases

#### 7. `SignatureTag::parse` ignores trailing tokens and nested `<`
- **Location:** `talpid-types/src/net/amnezia.rs:241-293`.
- **Problem:** `split_whitespace()` reads only `kind` and one `value`, silently accepting `"<t extra>"`, `"<r 4 99>"`, and `"<b 0x12 <t>"`. Also rejects uppercase `0X` and parses lengths via `isize` (accepting `"+5"`). Note that legacy AWG 1.5 `<c>` counter tags are rejected with `UnsupportedTag` (matching `amneziawg-go` v3.1, Issue #120)—document this explicitly for users importing legacy 1.5 configs.
- **Fix:** Enforce exact token arity (`fields.next().is_none()`), reject `<` inside a tag body, and parse lengths as `usize` without leading `+`.

#### 8. Modulo bias in `append_random` for `<rc>` and `<rd>`
- **Location:** `tunnel-obfuscation/src/amnezia/framing.rs:243-253`.
- **Problem:** `alphabet[usize::from(*byte) % alphabet.len()]` introduces modulo bias (`256 % 52 != 0`, `256 % 10 != 0`).
- **Fix:** Sample via `alphabet[rng.random_range(0..alphabet.len())]` and pre-reserve `BytesMut::with_capacity` in `render_signature`.

#### 9. Defensive hardening nits
- `wireguard.rs:124-150`: Use `checked_sub` in `verify_mac1` so future callers cannot panic on short buffers.
- `framing.rs:153-158`: Return `None` explicitly if `self.header_key.is_some() && cipher.is_none()` rather than relying indirectly on `padding >= 12`.
- Zero-length prelude datagrams: Reject `Jc > 0 && Jmax == 0` (or skip empty prelude packets) if 0-byte UDP sends are unintended.
- `codec.rs:61-63, 108`: Outgoing `Kind::Cookie` is dropped and incoming `mac2` is zeroed (intentional for single-peer client mode; document that `Codec` is client-only).
