# Private paths: Linux test network

Tests a home WireGuard tunnel, Local rules and split DNS beside Mullvad's real
daemon, without an account and without the internet. Every "nothing leaked"
check rests on what the servers received. That something is blocked or reachable
is sometimes the client's own result, for example in Q1 (reverse path) and in
lockdown mode.

**Only run this in a disposable VM.** It takes over routes, firewall, DNS and
network managers, and deletes a firewall table and a tunnel by Mullvad's names.
`guard.py` therefore refuses, before anything is changed, unless the machine is a
VM that `setup.sh` prepared and no VPN is installed, running or logged in.

```
./setup.sh --this-vm-is-disposable     # packages, daemon, CLI, engine
sudo python3 test_units.py             # the logic that needs no network
sudo ./run.sh all          # build the network, run every question, remove it
sudo ./run.sh 2 3          # only some questions
sudo ./run.sh up           # leave the network up to look around, then: down
sudo ./run.sh down         # also after a run that was interrupted
```

With `PP_SYSTEM=native` in front of `./run.sh`, the crate `krtek-native-paths` sets routes,
rules and firewall in place of the stand-in, for every plan without Local rules or DNS. Its
questions are 2, 3, 5, 13 and 14. To switch a protection off, the crate is killed first, or it
would put it back.

`PP_WORK` (default `/home/tester/work/private-paths`) holds keys, logs and
`evidence/<time>/`; `PP_BIN` (default `/home/tester/work/bin`) the programs.

## The network

```
 client = the machine itself
  phys1 --- pp-lan1    192.168.1.0/24, gateway + DNS .1, device .20, neighbor .30 --+
  phys2 --- pp-lan2    another LAN with the same addresses -------------------------+-- pp-inet
  management link: exempt from every rule                                           |   web 192.0.2.80
  (no DNS, no other hosts; what leaves is logged,                                  |
   what is stopped is counted)                                                     |
            pp-mullvad 198.51.100.10, stand-in relay, inside 10.64.0.1 -------------+   DNS 192.0.2.53
            pp-home    198.51.100.22, home server, LAN 192.168.50.0/24 -------------+
                       device .20, DNS .53
```

IPv6 runs next to it on every host. Both WireGuard servers accept any inner source address,
so a leaked packet is visible after decryption instead of being dropped.

## What is real and what stands in

| Part | |
|---|---|
| Mullvad's daemon, CLI and exclusion tool | Real, built from this repository. Kernel WireGuard, unless a check says GotaTun |
| Relay | A plain WireGuard server through `relay set custom`. No obfuscation, DAITA or multihop |
| Krtek's Linux adapter | The crate with `PP_SYSTEM=native`. Otherwise a stand-in in `client.py`: `ip`, `nft` and commands |
| Hooks in Mullvad's routing, firewall and DNS code | Not built. A loop re-applies rules every 100 ms; Q4 also uses a proof-only patch |
| Marking excluded apps while Mullvad is off | A hand-made copy of Mullvad's rule |
| Wi-Fi | Simulated radios (`mac80211_hwsim`) with real supplicants |

## Files

| File | What |
|---|---|
| `guard.py` | Refuses to run anywhere but in a prepared VM |
| `net.py` | Builds and removes the network, exempts and watches the management link |
| `node.py` | One per namespace: echo and DNS servers, and a log of every packet |
| `probe.py` | Client traffic: one datagram, one connection, or a flood |
| `client.py` | Mullvad's daemon, and a stand-in for Krtek's Linux adapter whose protections can be switched off |
| `native.py`, `openings.py` | Drive the crate, and stand in for the hook in Mullvad's firewall |
| `check.py` | Reads the servers' logs, keeps the results |
| `forwarder.py` | Throwaway DNS forwarder |
| `nl80211.py`, `kernel_events.py` | Read Wi-Fi names, associations and events from the kernel |
| `wifi.py` | The simulated networks |
| `gate.py`, `closer.bpf.c` | Tie a Local permission to one confirmed association (Q12) |
| `test_units.py` | Unit tests |
| `engine/` | One process with one or more GotaTun devices |
| `qNN_*.py` | One question each |

## Adding a leak check

Send traffic, call `leaks(since)`, and expect nothing. Then switch the
protection off in `Krtek` and record the same call with `report.control`, which
fails when the leak is *not* seen. A check without a control proves little.

## Changing the engine's gotatun version

A WireGuard server refuses a handshake that looks older than the last one from
the same key. gotatun up to 0.9 is 27 seconds ahead of later versions and of
the kernel, so do not mix versions within half a minute: the later one cannot
connect until the difference has passed.

## When home goes silent and nothing leaked

The test servers write a log line before they answer. A slow disk therefore looks like a
tunnel that stopped. Then the servers log everything at once when the disk is back.

## Daemon patches

Q4 and Q10 also use `mullvad-daemon-openings` and
`mullvad-daemon-second-device` when `PP_BIN` has them; `setup.sh NAME=PATCH`
builds one. Without them those two checks are noted as not run.
